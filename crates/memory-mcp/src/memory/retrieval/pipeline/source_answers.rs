use super::super::filtering::filter_facts_by_constraints;
use super::super::params::DefaultContextParams;
use super::retrieval_candidate_limit;
use crate::error::MemoryError;
use crate::memory::retrieval::RetrievalContext;
use crate::memory::retrieval::admission::QueryEvidence;
use crate::models::{AssembledContextItem, Episode, RetrievalEvidence, SourceContext};

use chrono::{DateTime, Utc};
use serde_json::json;
use std::collections::{HashMap, HashSet};

/// Short answers can omit the words in the user's query. Use a matching
/// question in the same producer-declared stream to retain its response and,
/// for a follow-up question, the preceding answer from the same speaker.
pub(super) async fn append_source_answers(
    service: &RetrievalContext,
    params: &DefaultContextParams<'_>,
    current_query: bool,
    candidate_anchors: &[String],
    mut items: Vec<AssembledContextItem>,
) -> Result<Vec<AssembledContextItem>, MemoryError> {
    if params.query_opt.is_none() || current_query || params.query_flags.wants_timeline {
        return Ok(items);
    }
    let query = params.raw_query_opt.unwrap_or_default();
    let query_evidence = super::super::admission::build_query_evidence(
        Some(query),
        Vec::new(),
        &[],
        params.query_flags,
    );
    let selected_anchor_ids = items
        .iter()
        .map(|item| item.source_episode.clone())
        .collect::<HashSet<_>>();
    let mut anchors = items
        .iter()
        .filter(|item| {
            item.provenance
                .get("episode_fallback")
                .and_then(serde_json::Value::as_bool)
                != Some(true)
                || item
                    .provenance
                    .get("source_context")
                    .is_some_and(serde_json::Value::is_object)
        })
        .map(|item| item.source_episode.clone())
        .collect::<Vec<_>>();
    for episode_id in candidate_anchors {
        if !anchors.contains(episode_id) {
            anchors.push(episode_id.clone());
        }
    }
    let window_start = params
        .window_start
        .as_ref()
        .map(|date| crate::shared::temporal::normalize_dt(*date));
    let window_end = params
        .window_end
        .as_ref()
        .map(|date| crate::shared::temporal::normalize_dt(*date));
    let mut neighborhoods = super::super::filtering::filter_episodes_by_constraints(
        service
            .episode_context_store()
            .select_source_neighborhoods_for_episodes(
                &anchors,
                params.cutoff_iso,
                window_start.as_deref(),
                window_end.as_deref(),
            )
            .await?,
        params.access,
    );
    service
        .episode_context_store()
        .retain_recall_sources(&mut neighborhoods, params.access, None, |episode| {
            &episode.episode_id
        })
        .await?;
    let mut evidence = AnswerEvidence::default();
    for anchor_id in anchors {
        let Some(anchor) = neighborhoods
            .iter()
            .find(|episode| episode.episode_id == anchor_id)
        else {
            continue;
        };
        let Some(source_context) = &anchor.source_context else {
            continue;
        };
        let neighbors = neighborhoods
            .iter()
            .filter(|episode| {
                episode.source_context.as_ref().is_some_and(|context| {
                    context.group == source_context.group
                        && source_context.position.abs_diff(context.position)
                            <= crate::memory::episode_context_store::SOURCE_CONTEXT_RADIUS as u64
                })
            })
            .cloned()
            .collect::<Vec<_>>();

        let supplemental = related_turns(
            query,
            &query_evidence,
            anchor,
            source_context,
            &neighbors,
            &selected_anchor_ids,
            &mut evidence,
        );
        let mut source_fact_episode_seen = HashSet::new();
        let source_fact_episode_ids = supplemental
            .iter()
            .filter(|Supplement { episode, .. }| {
                !super::super::admission::source_episode_has_hard_query_conflict(
                    &query_evidence,
                    &episode.content,
                ) && episode
                    .within_legacy_observation_window(params.window_start, params.window_end)
                    && !items
                        .iter()
                        .any(|item| item.source_episode == episode.episode_id)
                    && source_fact_episode_seen.insert(episode.episode_id.clone())
            })
            .map(|Supplement { episode, .. }| episode.episode_id.clone())
            .collect::<Vec<_>>();
        let source_fact_groups = service
            .graph_store
            .select_active_facts_by_episodes(
                &source_fact_episode_ids,
                params.cutoff_iso,
                retrieval_candidate_limit(service, params.budget),
            )
            .await?;
        let source_facts_by_episode = source_fact_episode_ids
            .into_iter()
            .zip(source_fact_groups)
            .collect::<HashMap<_, _>>();

        for Supplement {
            episode,
            replaces_episode_id,
            question_key,
            relation,
            relevance_anchor_id,
        } in supplemental
        {
            let directly_answers_question =
                relation == SourceContextRelation::AdjacentQuestionAnswer;
            if super::super::admission::source_episode_has_hard_query_conflict(
                &query_evidence,
                &episode.content,
            ) {
                continue;
            }
            if !episode.within_legacy_observation_window(params.window_start, params.window_end) {
                continue;
            }
            if items
                .iter()
                .any(|item| item.source_episode == episode.episode_id)
            {
                if matches!(
                    relation,
                    SourceContextRelation::QueryRelatedAntecedent
                        | SourceContextRelation::QueryRelatedConversationTurn
                        | SourceContextRelation::AnaphoricFollowUpAnswer
                ) && let Some(item) = items
                    .iter_mut()
                    .find(|item| item.source_episode == episode.episode_id)
                {
                    annotate_source_context_admission(
                        item,
                        &question_key.1,
                        &source_context.group,
                        source_context.position,
                        episode
                            .source_context
                            .as_ref()
                            .map(|context| context.position),
                        relation,
                    );
                    evidence
                        .links
                        .entry(episode.episode_id.clone())
                        .or_default()
                        .insert(relevance_anchor_id.clone());
                }
                if directly_answers_question {
                    evidence
                        .answers
                        .insert((question_key.0.clone(), episode.episode_id.clone()));
                    evidence.questions.insert(question_key);
                }
                continue;
            }
            let answer_facts = source_facts_by_episode
                .get(&episode.episode_id)
                .cloned()
                .ok_or_else(|| {
                    MemoryError::Storage("batched source-answer fact group is missing".to_string())
                })?;
            let answer_facts =
                filter_facts_by_constraints(answer_facts, params.access, params.fact_types);
            let mut answer_items = answer_facts
                .into_iter()
                .map(|fact| source_answer_fact_item(fact, params.cutoff, service))
                .collect::<Vec<_>>();
            if answer_items.is_empty() {
                answer_items = super::super::views::build_episode_fallback_items(
                    super::super::views::EpisodeFallbackParams {
                        episodes: vec![episode.clone()],
                        query_opt: params.raw_query_opt,
                        semantic_available: service.embedding_provider.is_enabled(),
                        cutoff: params.cutoff,
                        window_start: params.window_start,
                        window_end: params.window_end,
                        timeline_mode: false,
                        budget: 1,
                        fallback_rationale_fn: source_answer_rationale,
                    },
                );
            }
            for mut answer_item in answer_items {
                if super::super::admission::source_episode_has_hard_query_conflict(
                    &query_evidence,
                    &answer_item.content,
                ) {
                    continue;
                }
                if items.iter().any(|item| item.fact_id == answer_item.fact_id) {
                    continue;
                }
                annotate_source_context_admission(
                    &mut answer_item,
                    &question_key.1,
                    &source_context.group,
                    source_context.position,
                    episode
                        .source_context
                        .as_ref()
                        .map(|context| context.position),
                    relation,
                );
                if let Some(question_episode_id) = replaces_episode_id.as_ref()
                    && let Some(index) = items.iter().position(|item| {
                        item.source_episode.as_str() == question_episode_id.as_str()
                    })
                {
                    items[index] = answer_item;
                    if directly_answers_question {
                        evidence
                            .answers
                            .insert((question_key.0.clone(), episode.episode_id.clone()));
                        evidence.questions.insert(question_key.clone());
                    }
                    continue;
                }
                if items.len() < params.budget.max(1) as usize
                    || service.embedding_provider.reranking_signature().is_some()
                {
                    items.push(answer_item);
                    if matches!(
                        relation,
                        SourceContextRelation::QueryRelatedAntecedent
                            | SourceContextRelation::QueryRelatedConversationTurn
                            | SourceContextRelation::AnaphoricFollowUpAnswer
                    ) {
                        evidence
                            .links
                            .entry(episode.episode_id.clone())
                            .or_default()
                            .insert(relevance_anchor_id.clone());
                    }
                    if directly_answers_question {
                        evidence
                            .answers
                            .insert((question_key.0.clone(), episode.episode_id.clone()));
                        evidence.questions.insert(question_key.clone());
                        if source_context.position.checked_add(2)
                            == episode
                                .source_context
                                .as_ref()
                                .map(|context| context.position)
                        {
                            evidence
                                .links
                                .entry(anchor.episode_id.clone())
                                .or_default()
                                .insert(episode.episode_id.clone());
                        }
                    }
                }
            }
        }
    }
    let multi_evidence_query = query_requests_multiple_evidence(query);
    if !evidence.questions.is_empty() {
        // A matched source question anchors its response and validated
        // same-speaker antecedents within that producer-declared group. Keep
        // other source groups only when the query asks for multiple values.
        let directly_answered_groups = evidence
            .questions
            .iter()
            .map(|(group, _)| group.clone())
            .collect::<HashSet<_>>();
        items.retain(|item| {
            let source_group = neighborhoods
                .iter()
                .find(|episode| episode.episode_id == item.source_episode)
                .and_then(|episode| episode.source_context.as_ref())
                .map(|context| context.group.clone())
                .or_else(|| {
                    item.provenance
                        .get("source_context")
                        .and_then(serde_json::Value::as_object)
                        .and_then(|context| context.get("group"))
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_string)
                });
            let Some(source_group) = source_group else {
                return true;
            };
            if !multi_evidence_query && !directly_answered_groups.contains(&source_group) {
                return false;
            }
            !directly_answered_groups.contains(&source_group)
                || evidence
                    .answers
                    .contains(&(source_group, item.source_episode.clone()))
                || evidence.links.contains_key(&item.source_episode)
        });
    }
    let items = append_source_episode_fact_candidates(service, params, items).await?;
    let filtered = super::super::reranking::filter_items(
        service,
        params.raw_query_opt.unwrap_or_default(),
        items,
        params.budget.max(1) as usize,
        params.resolved_view_mode == Some("timeline"),
    )
    .await?;
    if !multi_evidence_query && params.resolved_view_mode != Some("timeline") {
        let source_group_by_episode = neighborhoods
            .iter()
            .filter_map(|episode| {
                episode
                    .source_context
                    .as_ref()
                    .map(|context| (episode.episode_id.clone(), context.group.clone()))
            })
            .collect::<HashMap<_, _>>();
        return Ok(retain_best_source_group_items(
            filtered,
            &source_group_by_episode,
            &evidence.answers,
            &evidence.links,
        ));
    }
    Ok(filtered)
}

#[derive(Default)]
struct AnswerEvidence {
    questions: HashSet<(String, String)>,
    answers: HashSet<(String, String)>,
    links: HashMap<String, HashSet<String>>,
}

struct Supplement {
    episode: Episode,
    replaces_episode_id: Option<String>,
    question_key: (String, String),
    relation: SourceContextRelation,
    relevance_anchor_id: String,
}

fn related_turns(
    query: &str,
    query_evidence: &QueryEvidence,
    anchor: &Episode,
    source_context: &SourceContext,
    neighbors: &[Episode],
    selected_anchor_ids: &HashSet<String>,
    evidence: &mut AnswerEvidence,
) -> Vec<Supplement> {
    let subject_terms = &query_evidence.subject_terms;
    let mut supplemental = Vec::new();
    for related_episode in neighbors {
        if related_episode.source_context.is_none() {
            continue;
        }
        if related_episode.episode_id == anchor.episode_id
            || !super::super::admission::episode_candidate_matches_query_subject(
                query_evidence,
                &related_episode.content,
            )
        {
            continue;
        }
        let has_explicit_link = super::super::reranking::source_context_has_explicit_additive_link(
            query,
            &anchor.content,
            &related_episode.content,
        )
            || super::super::reranking::source_context_has_explicit_additive_link(
                query,
                &related_episode.content,
                &anchor.content,
            );
        let speakers_are_requested =
            episode_speaker_matches_subject(&anchor.content, subject_terms)
                && episode_speaker_matches_subject(&related_episode.content, subject_terms);
        let related_to_anchor = has_explicit_link
            && query_requests_multiple_evidence(query)
            && !same_turn_speaker(&anchor.content, &related_episode.content)
            && subject_terms.len() >= 2
            && speakers_are_requested;
        let related_typed_answer = query_requests_multiple_evidence(query)
            && super::super::reranking::typed_answer_slot_support(
                query,
                &related_episode.content,
                subject_terms,
            ) == Some(true)
            && same_turn_speaker(&anchor.content, &related_episode.content)
            && episode_speaker_matches_subject(&related_episode.content, subject_terms);
        if related_to_anchor || related_typed_answer {
            supplemental.push(Supplement {
                episode: related_episode.clone(),
                replaces_episode_id: None,
                question_key: (source_context.group.clone(), anchor.episode_id.clone()),
                relation: SourceContextRelation::QueryRelatedConversationTurn,
                relevance_anchor_id: anchor.episode_id.clone(),
            });
        } else if related_episode
            .source_context
            .as_ref()
            .is_some_and(|context| {
                context.group == source_context.group && context.position < source_context.position
            })
            && same_turn_speaker(&anchor.content, &related_episode.content)
            && super::super::reranking::source_context_supports_requested_transition(
                query,
                &anchor.content,
                &related_episode.content,
            )
        {
            supplemental.push(Supplement {
                episode: related_episode.clone(),
                replaces_episode_id: None,
                question_key: (source_context.group.clone(), anchor.episode_id.clone()),
                relation: SourceContextRelation::QueryRelatedAntecedent,
                relevance_anchor_id: anchor.episode_id.clone(),
            });
        }
    }
    for question in neighbors {
        let Some(question_context) = &question.source_context else {
            continue;
        };
        let query_matched_question =
            super::super::reranking::source_question_matches_query_via_context(
                &question.content,
                query,
                subject_terms,
                &anchor.content,
            );
        let context_only_follow_up =
            super::super::reranking::source_question_is_context_only_follow_up(
                &question.content,
                query,
                subject_terms,
            );
        let question_key = (question_context.group.clone(), question.episode_id.clone());
        let question_position = question_context.position;
        let response = question_position
            .checked_add(1)
            .and_then(|position| unique_source_episode_at(neighbors, position));
        let travel_event_follow_up = response.as_ref().is_some_and(|response| {
            same_turn_speaker(&anchor.content, &response.content)
                && episode_speaker_matches_subject(&response.content, subject_terms)
                && neighbors.iter().any(|antecedent| {
                    antecedent.source_context.as_ref().is_some_and(|context| {
                        context.group == question_key.0
                            && context.position < question_position
                            && question_position.abs_diff(context.position)
                                <= crate::memory::episode_context_store::SOURCE_CONTEXT_RADIUS
                                    as u64
                    }) && !antecedent.content.contains('?')
                        && same_turn_speaker(&antecedent.content, &response.content)
                        && super::super::reranking::source_context_is_travel_event_antecedent(
                            query,
                            &question.content,
                            &antecedent.content,
                        )
                })
        });
        let query_matched_question = query_matched_question || travel_event_follow_up;
        let anaphoric_follow_up = selected_anchor_ids.contains(&anchor.episode_id)
            && super::super::reranking::source_question_contains_anaphoric_reference(
                &question.content,
            )
            && super::super::reranking::source_question_is_supported_by_assertion(
                &question.content,
                query,
                &anchor.content,
                subject_terms,
            )
            && response.as_ref().is_some_and(|response| {
                same_turn_speaker(&anchor.content, &response.content)
                    && episode_speaker_matches_subject(&response.content, subject_terms)
                    && super::super::reranking::anaphoric_response_asserts_requested_acquisition(
                        query,
                        &question.content,
                        &response.content,
                    )
            });
        if !query_matched_question && !anaphoric_follow_up && !context_only_follow_up {
            continue;
        }
        if context_only_follow_up && !query_matched_question && !anaphoric_follow_up {
            if question_position.checked_add(1) == Some(source_context.position) {
                for antecedent in neighbors.iter().filter(|episode| {
                    episode.source_context.as_ref().is_some_and(|context| {
                        context.group == question_key.0
                            && context.position < question_position
                            && question_position.abs_diff(context.position)
                                <= crate::memory::episode_context_store::SOURCE_CONTEXT_RADIUS
                                    as u64
                    }) && !episode.content.contains('?')
                        && same_turn_speaker(&anchor.content, &episode.content)
                        && super::super::reranking::source_context_is_related_support(
                            query,
                            &anchor.content,
                            &episode.content,
                        )
                }) {
                    supplemental.push(Supplement {
                        episode: antecedent.clone(),
                        replaces_episode_id: None,
                        question_key: question_key.clone(),
                        relation: SourceContextRelation::QueryRelatedAntecedent,
                        relevance_anchor_id: anchor.episode_id.clone(),
                    });
                }
            }
            continue;
        }
        if anaphoric_follow_up && let Some(response) = response.as_ref() {
            supplemental.push(Supplement {
                episode: (**response).clone(),
                replaces_episode_id: None,
                question_key: question_key.clone(),
                relation: SourceContextRelation::AnaphoricFollowUpAnswer,
                relevance_anchor_id: anchor.episode_id.clone(),
            });
        }

        if question_position == source_context.position
            && let Some(response) = response
            && episode_speaker_matches_subject(&response.content, subject_terms)
        {
            supplemental.push(Supplement {
                episode: response.clone(),
                replaces_episode_id: Some(anchor.episode_id.clone()),
                question_key: question_key.clone(),
                relation: SourceContextRelation::AdjacentQuestionAnswer,
                relevance_anchor_id: response.episode_id.clone(),
            });
            for antecedent in neighbors.iter().filter(|episode| {
                episode.source_context.as_ref().is_some_and(|context| {
                    context.group == question_key.0
                        && context.position < question_position
                        && question_position.abs_diff(context.position)
                            <= crate::memory::episode_context_store::SOURCE_CONTEXT_RADIUS as u64
                }) && !episode.content.contains('?')
                    && same_turn_speaker(&episode.content, &response.content)
                    && (super::super::reranking::source_context_is_related_support(
                        query,
                        &response.content,
                        &episode.content,
                    ) || super::super::reranking::source_question_is_supported_by_assertion(
                        &question.content,
                        query,
                        &episode.content,
                        subject_terms,
                    ))
            }) {
                supplemental.push(Supplement {
                    episode: antecedent.clone(),
                    replaces_episode_id: None,
                    question_key: question_key.clone(),
                    relation: SourceContextRelation::QueryRelatedAntecedent,
                    relevance_anchor_id: response.episode_id.clone(),
                });
            }
        }

        if question_position.checked_sub(1) == Some(source_context.position)
            && let Some(response) = response
            && same_turn_speaker(&anchor.content, &response.content)
            && episode_speaker_matches_subject(&response.content, subject_terms)
        {
            supplemental.push(Supplement {
                episode: response.clone(),
                replaces_episode_id: None,
                question_key: question_key.clone(),
                relation: SourceContextRelation::AdjacentQuestionAnswer,
                relevance_anchor_id: response.episode_id.clone(),
            });
        }

        if question_position.checked_add(1) == Some(source_context.position) {
            // The anchor is already the unique response immediately after
            // a query-matching source question. Treat it as direct evidence
            // and keep the bundle within this producer-declared group;
            // an earlier same-speaker turn is not automatically relevant
            // just because it repeats one query word.
            evidence.questions.insert(question_key.clone());
            evidence
                .answers
                .insert((question_key.0.clone(), anchor.episode_id.clone()));
            for antecedent in neighbors.iter().filter(|episode| {
                episode.source_context.as_ref().is_some_and(|context| {
                    context.group == question_key.0
                        && context.position < question_position
                        && question_position.abs_diff(context.position)
                            <= crate::memory::episode_context_store::SOURCE_CONTEXT_RADIUS as u64
                }) && !episode.content.contains('?')
                    && same_turn_speaker(&episode.content, &anchor.content)
                    && (super::super::reranking::source_context_is_related_support(
                        query,
                        &anchor.content,
                        &episode.content,
                    ) || super::super::reranking::source_context_is_travel_event_antecedent(
                        query,
                        &question.content,
                        &episode.content,
                    ))
            }) {
                supplemental.push(Supplement {
                    episode: antecedent.clone(),
                    replaces_episode_id: None,
                    question_key: question_key.clone(),
                    relation: SourceContextRelation::QueryRelatedAntecedent,
                    relevance_anchor_id: anchor.episode_id.clone(),
                });
            }
        }
    }
    supplemental
}

fn query_requests_multiple_evidence(query: &str) -> bool {
    let lower_query = query.to_lowercase();
    let tokens = query
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(|token| {
            (
                token.to_lowercase(),
                token.chars().next().is_some_and(char::is_uppercase),
            )
        })
        .collect::<Vec<_>>();
    if tokens
        .iter()
        .any(|token| matches!(token.0.as_str(), "both" | "each" | "several" | "multiple"))
    {
        return true;
    }
    if ["which year", "what year"]
        .iter()
        .any(|phrase| lower_query.starts_with(phrase))
    {
        return false;
    }
    if ["types of", "kinds of", "sorts of"]
        .iter()
        .any(|phrase| lower_query.contains(phrase))
    {
        return true;
    }
    if ["type of", "kind of", "sort of"]
        .iter()
        .any(|phrase| lower_query.contains(phrase))
    {
        return false;
    }
    let invariant_or_singular_s = [
        "analysis", "business", "focus", "news", "physics", "politics", "series", "species",
        "status", "this",
    ];
    tokens.iter().any(|(token, proper_name)| {
        !proper_name
            && token.len() >= 4
            && !invariant_or_singular_s.contains(&token.as_str())
            && (token.ends_with("ies") || token.ends_with('s') && !token.ends_with("ss"))
    })
}

fn retain_best_source_group_items(
    items: Vec<AssembledContextItem>,
    source_group_by_episode: &HashMap<String, String>,
    directly_answered_evidence: &HashSet<(String, String)>,
    linked_source_evidence: &HashMap<String, HashSet<String>>,
) -> Vec<AssembledContextItem> {
    let directly_matched_groups = items
        .iter()
        .filter(|item| super::super::reranking::item_has_direct_lexical_evidence(item))
        .filter_map(|item| source_group_by_episode.get(&item.source_episode).cloned())
        .collect::<HashSet<_>>();
    let directly_answered_groups = directly_answered_evidence
        .iter()
        .map(|(group, _)| group.as_str())
        .collect::<HashSet<_>>();
    let mut retained_groups = HashSet::new();
    let mut retained_directly_matched_groups = HashSet::new();
    items
        .into_iter()
        .filter(|item| {
            let Some(group) = source_group_by_episode.get(&item.source_episode) else {
                return true;
            };
            if directly_answered_evidence.contains(&(group.clone(), item.source_episode.clone())) {
                return true;
            }
            if linked_source_evidence.contains_key(&item.source_episode) {
                return true;
            }
            if directly_answered_groups.contains(group.as_str()) {
                return false;
            }
            if directly_matched_groups.contains(group) {
                return super::super::reranking::item_has_direct_lexical_evidence(item)
                    && retained_directly_matched_groups.insert(group.clone());
            }
            retained_groups.insert(group.clone())
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceContextRelation {
    AdjacentQuestionAnswer,
    QueryRelatedAntecedent,
    QueryRelatedConversationTurn,
    AnaphoricFollowUpAnswer,
}

impl SourceContextRelation {
    fn as_str(self) -> &'static str {
        match self {
            Self::AdjacentQuestionAnswer => "adjacent_question_answer",
            Self::QueryRelatedAntecedent => "query_related_antecedent",
            Self::QueryRelatedConversationTurn => "query_related_conversation_turn",
            Self::AnaphoricFollowUpAnswer => "anaphoric_follow_up_answer",
        }
    }
}

fn episode_speaker_matches_subject(content: &str, subject_terms: &[String]) -> bool {
    if subject_terms.is_empty() {
        return true;
    }
    let Some((speaker, _)) = content.split_once(':') else {
        return false;
    };
    let speaker_terms = crate::shared::search::search_query_terms(speaker.trim());
    subject_terms
        .iter()
        .any(|term| speaker_terms.contains(term))
}

fn annotate_source_context_admission(
    item: &mut AssembledContextItem,
    related_episode_id: &str,
    group: &str,
    question_position: u64,
    answer_position: Option<u64>,
    relation: SourceContextRelation,
) {
    if !item.provenance.is_object() {
        item.provenance = serde_json::json!({});
    }
    item.provenance["retrieval_admission"] = serde_json::json!({
        "policy_version": "retrieval-admission-v1",
        "basis": "qualified_source_episode",
        "source_context_relation": relation.as_str(),
        "related_episode_id": related_episode_id,
        "source_context_group": group,
        "source_context_position": question_position,
    });
    if let Some(position) = answer_position {
        item.provenance["source_context"] = json!({"group": group, "position": position});
    }
}

fn source_answer_fact_item(
    fact: crate::models::Fact,
    cutoff: DateTime<Utc>,
    service: &RetrievalContext,
) -> AssembledContextItem {
    let mut provenance = fact.provenance.to_json_value();
    if !provenance.is_object() {
        provenance = json!({});
    }
    provenance["reference_time"] = json!(fact.t_valid.to_rfc3339());
    provenance["source_episode"] = json!(fact.source_episode);
    provenance["source_episode_id"] = json!(fact.source_episode);
    let confidence = super::super::fact_decayed_confidence(&fact, cutoff);
    AssembledContextItem {
        fact_id: fact.fact_id,
        content: fact.content,
        quote: fact.quote,
        source_episode: fact.source_episode,
        confidence,
        semantic_available: Some(service.embedding_provider.is_enabled()),
        provenance,
        rationale: "tier=source_expanded source-ordered answer to a matching question".into(),
        retrieval_tier: Some("source_expanded".into()),
        retrieval_evidence: Some(RetrievalEvidence {
            policy_version: "retrieval-admission-v1".into(),
            admission_basis: "qualified_source_episode".into(),
            semantic_similarity: None,
            graph_anchor_origin: None,
            hop_count: None,
        }),
        ..Default::default()
    }
}

async fn append_source_episode_fact_candidates(
    service: &RetrievalContext,
    params: &DefaultContextParams<'_>,
    mut items: Vec<AssembledContextItem>,
) -> Result<Vec<AssembledContextItem>, MemoryError> {
    if service.embedding_provider.reranking_signature().is_none() || items.is_empty() {
        return Ok(items);
    }

    let mut seen_episode_ids = HashSet::new();
    let episode_ids = items
        .iter()
        .filter(|item| {
            item.provenance
                .get("episode_fallback")
                .and_then(serde_json::Value::as_bool)
                != Some(true)
        })
        .map(|item| item.source_episode.clone())
        .filter(|episode_id| !episode_id.is_empty() && seen_episode_ids.insert(episode_id.clone()))
        .collect::<Vec<_>>();
    if episode_ids.is_empty() {
        return Ok(items);
    }

    let candidate_limit =
        super::super::reranking::candidate_pool_limit(params.budget.max(1) as usize, true);
    let candidate_slots = candidate_limit.saturating_sub(items.len());
    if candidate_slots == 0 {
        return Ok(items);
    }
    let per_episode_limit = (candidate_slots / episode_ids.len()).max(1);
    let mut seen_fact_ids = items
        .iter()
        .map(|item| item.fact_id.clone())
        .collect::<HashSet<_>>();
    let mut siblings = Vec::new();

    let fact_groups = service
        .graph_store
        .select_active_facts_by_episodes(
            &episode_ids,
            params.cutoff_iso,
            per_episode_limit.min(i32::MAX as usize) as i32,
        )
        .await?;
    for records in fact_groups {
        let facts = super::super::filtering::filter_facts_by_constraints(
            records,
            params.access,
            params.fact_types,
        )
        .into_iter()
        .filter(|fact| {
            params
                .window_start
                .is_none_or(|start| fact.t_valid >= start)
                && params.window_end.is_none_or(|end| fact.t_valid <= end)
        })
        .collect::<Vec<_>>();
        for fact in facts {
            if !seen_fact_ids.insert(fact.fact_id.clone()) {
                continue;
            }
            siblings.push(source_episode_fact_candidate_item(
                fact,
                params.cutoff,
                service,
            ));
        }
    }

    items.extend(siblings);
    Ok(items)
}

fn source_episode_fact_candidate_item(
    fact: crate::models::Fact,
    cutoff: DateTime<Utc>,
    service: &RetrievalContext,
) -> AssembledContextItem {
    let mut item = source_answer_fact_item(fact, cutoff, service);
    item.retrieval_evidence = None;
    item.rationale = "tier=source_expanded sibling fact from a selected source episode".into();
    item
}

fn unique_source_episode_at(
    episodes: &[crate::models::Episode],
    position: u64,
) -> Option<&crate::models::Episode> {
    let mut matches = episodes.iter().filter(|episode| {
        episode
            .source_context
            .as_ref()
            .is_some_and(|context| context.position == position)
    });
    let episode = matches.next()?;
    matches.next().is_none().then_some(episode)
}

fn same_turn_speaker(anchor: &str, answer: &str) -> bool {
    fn speaker(content: &str) -> Option<&str> {
        content
            .split_once(':')
            .map(|(name, _)| name.trim())
            .filter(|name| !name.is_empty() && name.len() <= 60 && !name.contains('\n'))
    }
    match (speaker(anchor), speaker(answer)) {
        (Some(left), Some(right)) => left.eq_ignore_ascii_case(right),
        _ => false,
    }
}

fn source_answer_rationale(_: Option<&str>, _: chrono::DateTime<Utc>) -> String {
    "source-ordered context for adjacent matching question".into()
}

#[cfg(test)]
mod tests;
