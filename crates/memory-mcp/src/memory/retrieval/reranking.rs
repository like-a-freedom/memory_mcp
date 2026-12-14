//! Optional independent query/passage relevance evidence, applied before budget
//! selection and again to synthesized/episode items before caching the result.

mod answer_slots;
mod questions;
use answer_slots::source_answer_mentions_query_slot;
pub(super) use answer_slots::typed_answer_slot_support;
pub(super) use questions::{
    anaphoric_response_asserts_requested_acquisition, source_context_has_explicit_additive_link,
    source_context_is_related_support, source_context_is_travel_event_antecedent,
    source_context_supports_requested_transition, source_question_contains_anaphoric_reference,
    source_question_is_context_only_follow_up, source_question_is_supported_by_assertion,
    source_question_matches_query, source_question_matches_query_via_context,
};
use questions::{question_focus_terms, question_topic_overlap, source_question_clauses};

use super::RetrievalContext;
use super::types::RankedContextFact;
use crate::error::MemoryError;
use crate::models::AssembledContextItem;
use std::collections::{HashMap, HashSet};

const SOURCE_CONTEXT_RERANK_RADIUS: u64 = 4;
const QUESTION_FUNCTION_TERMS: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "been", "but", "by", "can", "could", "did", "do",
    "does", "for", "from", "had", "has", "have", "how", "i", "in", "is", "it", "of", "on", "or",
    "the", "their", "them", "there", "these", "they", "this", "those", "to", "was", "were", "what",
    "when", "where", "which", "who", "whom", "whose", "why", "will", "with", "would", "you",
    "your",
];

pub(super) fn candidate_pool_limit(budget: usize, reranking_enabled: bool) -> usize {
    let scaled = budget.max(1).saturating_mul(4);
    if reranking_enabled {
        scaled.max(50)
    } else {
        scaled
    }
}

async fn scores(
    ctx: &RetrievalContext,
    query: &str,
    documents: &[String],
) -> Result<Option<Vec<f64>>, MemoryError> {
    if query.trim().is_empty() || documents.is_empty() {
        return Ok(None);
    }
    let provider = &ctx.embedding_provider;
    let scores = ctx.embedding_service.rerank(query, documents).await?;
    if let Some(ref values) = scores {
        if provider.reranking_signature().is_none()
            || !provider.reranking_admission_floor().is_finite()
            || values.len() != documents.len()
            || values.iter().any(|value| !value.is_finite())
        {
            return Err(MemoryError::Validation(
                "invalid reranking evidence identity, cardinality or finite score".into(),
            ));
        }
    } else if provider.reranking_signature().is_some() {
        return Err(MemoryError::Validation(
            "configured reranker returned no evidence".into(),
        ));
    }
    Ok(scores)
}

/// Keep the original query as the primary relevance signal, then add bounded
/// noun/list facets so one cross-encoder comparison cannot hide a second
/// independently requested part of a compound question.
fn query_facets(query: &str) -> Vec<String> {
    const MAX_FACETS: usize = 6;
    let primary = query.trim();
    if primary.is_empty() {
        return Vec::new();
    }

    let mut facets = vec![primary.to_owned()];
    let mut seen = HashSet::from([primary.to_lowercase()]);
    for clause in primary.split([',', ';']) {
        let clause = clause.trim();
        let clause = strip_machine_scope(clause);
        let clause = clause
            .strip_prefix("and ")
            .or_else(|| clause.strip_prefix("or "))
            .unwrap_or(clause)
            .trim();
        if !clause.is_empty() && seen.insert(clause.to_lowercase()) {
            facets.push(clause.to_owned());
        }
        if facets.len() >= MAX_FACETS {
            break;
        }

        if let Some((left, right)) = conjunctive_facets(clause) {
            for facet in [left, right] {
                if facets.len() >= MAX_FACETS {
                    break;
                }
                if seen.insert(facet.to_lowercase()) {
                    facets.push(facet);
                }
            }
        }
        if facets.len() >= MAX_FACETS {
            break;
        }
    }
    facets
}

fn conjunctive_facets(clause: &str) -> Option<(String, String)> {
    // ASCII-only folding keeps byte offsets valid for slices of the original
    // UTF-8 string while still recognizing uppercase ASCII conjunctions.
    let clause_lower = clause.to_ascii_lowercase();
    let connector = clause_lower.find(" and ")?;
    let left = clause[..connector].trim();
    let right = clause[connector + 5..].trim();
    let left_words = left.split_whitespace().collect::<Vec<_>>();
    let right_words = right.split_whitespace().collect::<Vec<_>>();
    let left_last = *left_words.last()?;
    let right_first = *right_words.first()?;

    // Coordinated subjects ("How do Jon and Gina ...") are one question,
    // unlike requested object lists ("Which body measurements and diagnostics").
    let preceding_word = left_words.iter().rev().nth(1).copied().unwrap_or_default();
    if matches!(
        preceding_word.to_ascii_lowercase().as_str(),
        "do" | "does" | "did" | "is" | "are" | "was" | "were" | "has" | "have" | "can" | "will"
    ) || right_words
        .get(1)
        .is_some_and(|word| word.eq_ignore_ascii_case("both"))
        || (starts_uppercase(left_last) && starts_uppercase(right_first))
    {
        return None;
    }

    let left_facet = left_words
        .iter()
        .rev()
        .take(2)
        .copied()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(" ");
    let right_head = right_words
        .iter()
        .take_while(|word| {
            !matches!(
                word.to_ascii_lowercase().as_str(),
                "do" | "does"
                    | "did"
                    | "is"
                    | "are"
                    | "was"
                    | "were"
                    | "has"
                    | "have"
                    | "can"
                    | "will"
            )
        })
        .take(2)
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    let scope_terms = right_words
        .iter()
        .skip_while(|word| {
            !matches!(
                word.to_ascii_lowercase().as_str(),
                "do" | "does"
                    | "did"
                    | "is"
                    | "are"
                    | "was"
                    | "were"
                    | "has"
                    | "have"
                    | "can"
                    | "will"
            )
        })
        .skip(1)
        .filter(|word| {
            !matches!(
                word.trim_matches(|character: char| !character.is_alphanumeric())
                    .to_ascii_lowercase()
                    .as_str(),
                "a" | "an"
                    | "the"
                    | "this"
                    | "that"
                    | "these"
                    | "those"
                    | "require"
                    | "requires"
                    | "need"
                    | "needs"
                    | "want"
                    | "wants"
            )
        })
        .take(4)
        .copied()
        .collect::<Vec<_>>();
    let right_facet = std::iter::once(right_head)
        .chain(scope_terms.iter().map(|term| term.to_string()))
        .filter(|term| !term.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if left_facet.is_empty() || right_facet.is_empty() {
        return None;
    }
    Some((left_facet, right_facet))
}

fn starts_uppercase(value: &str) -> bool {
    value.chars().next().is_some_and(char::is_uppercase)
}

fn strip_machine_scope(clause: &str) -> &str {
    let Some((facet, scope)) = clause.rsplit_once(" in ") else {
        return clause;
    };
    let scope = scope.trim().trim_matches(|character: char| {
        !character.is_alphanumeric() && !matches!(character, '_' | ':' | '/')
    });
    let is_machine_identifier = scope.contains(['_', ':', '/']);
    if is_machine_identifier && !facet.trim().is_empty() {
        facet.trim()
    } else {
        clause
    }
}

fn matched_secondary_query_facet(
    query: &str,
    content: &str,
    _index_keys: &[String],
) -> Option<String> {
    let facets = query_facets(query);
    if facets.len() < 2 {
        return None;
    }

    let content_terms = crate::shared::search::search_query_terms(content)
        .into_iter()
        .collect::<HashSet<_>>();
    facets
        .into_iter()
        .skip(1)
        .map(|facet| {
            let facet_terms = crate::shared::search::search_query_terms(&facet);
            let required_matches = (facet_terms.len() * 3)
                .div_ceil(5)
                .max(2)
                .min(facet_terms.len());
            let matched_terms = facet_terms
                .into_iter()
                .filter(|term| content_terms.contains(term))
                .collect::<HashSet<_>>();
            (facet, matched_terms.len(), required_matches)
        })
        .filter(|(_, matched_terms, required_matches)| {
            *required_matches > 0 && matched_terms >= required_matches
        })
        .max_by(
            |(left_facet, left_matches, _), (right_facet, right_matches, _)| {
                left_matches
                    .cmp(right_matches)
                    .then_with(|| right_facet.cmp(left_facet))
            },
        )
        .map(|(facet, _, _)| facet)
}

async fn scores_with_query_facets(
    ctx: &RetrievalContext,
    query: &str,
    documents: &[String],
) -> Result<Option<Vec<f64>>, MemoryError> {
    let Some(mut best_scores) = scores(ctx, query, documents).await? else {
        return Ok(None);
    };
    for facet in query_facets(query).into_iter().skip(1) {
        let Some(facet_scores) = scores(ctx, &facet, documents).await? else {
            return Ok(None);
        };
        for (best, facet_score) in best_scores.iter_mut().zip(facet_scores) {
            *best = best.max(facet_score);
        }
    }
    Ok(Some(best_scores))
}

fn evidence(ctx: &RetrievalContext, score: f64) -> serde_json::Value {
    serde_json::json!({"model_signature": ctx.embedding_provider.reranking_signature(),
        "relevance_logit": score,
        "admission_floor": ctx.embedding_provider.reranking_admission_floor()})
}

fn has_independent_admission_evidence(candidate: &RankedContextFact) -> bool {
    candidate.evidence.explicit_date_admitted
        || candidate.evidence.admission_basis == Some(super::types::AdmissionBasis::Reference)
        || candidate.evidence.admission_basis
            == Some(super::types::AdmissionBasis::CalendarAcquisition)
        || candidate.evidence.admission_basis == Some(super::types::AdmissionBasis::Lexical)
            && (!candidate.evidence.matched_content_terms.is_empty()
                || candidate.evidence.native_full_text_match)
        || candidate.retrieval_tier == super::types::RetrievalTier::Direct
            && !candidate.matched_query_terms.is_empty()
}

fn item_has_exact_reference_admission(item: &AssembledContextItem) -> bool {
    item.provenance
        .get("retrieval_admission")
        .and_then(|admission| admission.get("basis"))
        .and_then(serde_json::Value::as_str)
        == Some("reference")
}

fn item_has_calendar_acquisition_admission(item: &AssembledContextItem) -> bool {
    item.provenance
        .get("retrieval_admission")
        .and_then(|admission| admission.get("basis"))
        .and_then(serde_json::Value::as_str)
        == Some("calendar_acquisition")
}

fn item_has_qualified_source_episode_admission(item: &AssembledContextItem) -> bool {
    let Some(admission) = item.provenance.get("retrieval_admission") else {
        return false;
    };
    admission.get("basis").and_then(serde_json::Value::as_str) == Some("qualified_source_episode")
        && admission
            .get("source_context_relation")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|relation| {
                matches!(
                    relation,
                    "adjacent_question_answer"
                        | "anaphoric_follow_up_answer"
                        | "query_related_antecedent"
                        | "query_related_conversation_turn"
                )
            })
}

fn item_has_explicit_date_admission(item: &AssembledContextItem) -> bool {
    item.provenance
        .get("retrieval_admission")
        .and_then(|admission| admission.get("explicit_date_admitted"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

fn document(
    content: &str,
    date: Option<chrono::DateTime<chrono::Utc>>,
    source: Option<&str>,
    source_context: Option<&str>,
) -> String {
    let mut context = String::new();
    if let Some(date) = date {
        context.push_str(&format!(
            "Memory reference date: {} ({}).\n",
            date.format("%Y-%m-%d"),
            date.format("%d %B %Y")
        ));
    }
    if let Some(source) = source {
        context.push_str(&format!("Source identity: {source}\n"));
    }
    context.push_str(content);
    if let Some(source_context) = source_context {
        context.push_str("\nSource-ordered dialogue context:\n");
        context.push_str(source_context);
    }
    context
}

fn source_assertion_text(content: &str) -> &str {
    content
        .split_once("Upstream image metadata")
        .map_or(content, |(assertion, _)| assertion)
        .trim()
}

fn canonical_question_term(term: &str) -> String {
    if term.len() > 4 && term.ends_with("ed") {
        let stem = &term[..term.len() - 2];
        return if let Some(stem) = stem.strip_suffix('i') {
            format!("{stem}y")
        } else {
            stem.to_string()
        };
    }
    if term.len() > 3
        && term.ends_with('s')
        && !term.ends_with("ss")
        && !term.ends_with("us")
        && !term.ends_with("is")
    {
        term[..term.len() - 1].to_string()
    } else {
        term.to_string()
    }
}

async fn preceding_source_context(
    ctx: &RetrievalContext,
    params: &super::params::DefaultContextParams<'_>,
    candidates: &[RankedContextFact],
) -> Result<HashMap<String, String>, MemoryError> {
    let episode_ids = candidates
        .iter()
        .map(|candidate| candidate.fact.source_episode.clone())
        .collect::<Vec<_>>();
    let window_start = params
        .window_start
        .as_ref()
        .map(|date| crate::shared::temporal::normalize_dt(*date));
    let window_end = params
        .window_end
        .as_ref()
        .map(|date| crate::shared::temporal::normalize_dt(*date));
    let records = ctx
        .episode_context_store()
        .select_source_neighborhoods_for_episodes(
            &episode_ids,
            params.cutoff_iso,
            window_start.as_deref(),
            window_end.as_deref(),
        )
        .await?;
    let episodes = super::filtering::filter_episodes_by_constraints(records, params.access);
    let query = params.raw_query_opt.unwrap_or_default();
    let query_evidence =
        super::admission::build_query_evidence(Some(query), Vec::new(), &[], params.query_flags);
    let subject_terms = query_evidence.subject_terms;
    let query_terms = question_focus_terms(query, &subject_terms);
    let required_answer_overlap = query_terms.len().min(2);
    let mut contexts = HashMap::new();

    for candidate in candidates {
        let Some(anchor) = episodes
            .iter()
            .find(|episode| episode.episode_id == candidate.fact.source_episode)
        else {
            continue;
        };
        let Some(source_context) = &anchor.source_context else {
            continue;
        };
        let mut context = String::new();
        let mut nearby = episodes
            .iter()
            .filter(|episode| {
                episode.source_context.as_ref().is_some_and(|source| {
                    source.group == source_context.group
                        && source.position != source_context.position
                        && source.position.abs_diff(source_context.position)
                            <= SOURCE_CONTEXT_RERANK_RADIUS
                })
            })
            .collect::<Vec<_>>();
        nearby.sort_by_key(|episode| {
            episode
                .source_context
                .as_ref()
                .map(|source| source.position)
        });
        for turn in nearby {
            let assertion = source_assertion_text(&turn.content);
            let immediate_question_answer = turn.source_context.as_ref().is_some_and(|source| {
                source.position.checked_add(1) == Some(source_context.position)
                    && !source_question_clauses(assertion).is_empty()
                    && (source_question_matches_query(assertion, query, &subject_terms)
                        || source_answer_mentions_query_slot(&anchor.content, query)
                        || !query_terms.is_empty()
                            && question_topic_overlap(&anchor.content, query, &subject_terms)
                                >= required_answer_overlap)
            });
            if assertion.is_empty()
                || (!source_context_is_related_support(query, &anchor.content, assertion)
                    && !immediate_question_answer)
            {
                continue;
            }
            let direction = if turn
                .source_context
                .as_ref()
                .is_some_and(|source| source.position < source_context.position)
            {
                "earlier"
            } else {
                "later"
            };
            context.push_str("Nearby source turn for context only (");
            context.push_str(direction);
            context.push_str("): ");
            context.push_str(assertion);
            context.push('\n');
        }

        if context.is_empty() {
            continue;
        }
        contexts.insert(anchor.episode_id.clone(), context);
    }

    Ok(contexts)
}

pub(super) async fn filter_candidates(
    ctx: &RetrievalContext,
    params: &super::params::DefaultContextParams<'_>,
    candidates: Vec<RankedContextFact>,
) -> Result<Vec<RankedContextFact>, MemoryError> {
    let query = params.raw_query_opt.unwrap_or_default();
    let query_evidence =
        super::admission::build_query_evidence(Some(query), Vec::new(), &[], params.query_flags);
    let subject_terms = query_evidence.subject_terms.clone();
    let candidates = candidates
        .into_iter()
        .filter(|item| {
            let support = typed_answer_slot_support(query, &item.fact.content, &subject_terms);
            match support {
                Some(false) => false,
                Some(true) | None => true,
            }
        })
        .collect::<Vec<_>>();
    let source_context = if ctx.embedding_provider.reranking_signature().is_some() {
        preceding_source_context(ctx, params, &candidates).await?
    } else {
        HashMap::new()
    };
    let docs = candidates
        .iter()
        .map(|item| {
            document(
                &item.fact.content,
                Some(item.fact.t_valid),
                item.fact.provenance.source_id.as_deref().or(item
                    .fact
                    .provenance
                    .source_url
                    .as_deref()),
                source_context
                    .get(&item.fact.source_episode)
                    .map(String::as_str),
            )
        })
        .collect::<Vec<_>>();
    let Some(values) = scores_with_query_facets(ctx, query, &docs).await? else {
        return Ok(candidates);
    };
    let mut kept = candidates
        .into_iter()
        .zip(values)
        .filter_map(|(mut item, score)| {
            let floor = ctx.embedding_provider.reranking_admission_floor();
            let answer_slot_supported =
                typed_answer_slot_support(query, &item.fact.content, &subject_terms) == Some(true);
            let facet =
                matched_secondary_query_facet(query, &item.fact.content, &item.fact.index_keys);
            let facet_admitted = score < floor && facet.is_some();
            if score < floor
                && !has_independent_admission_evidence(&item)
                && !facet_admitted
                && !answer_slot_supported
            {
                return None;
            }
            let mut reranking = evidence(ctx, score);
            if answer_slot_supported {
                reranking["answer_slot_supported"] = serde_json::Value::Bool(true);
            }
            if facet_admitted && let Some(facet) = facet {
                reranking["facet_admitted"] = serde_json::Value::Bool(true);
                reranking["matched_query_facet"] = serde_json::Value::String(facet);
            }
            item.evidence.reranking = Some(reranking);
            Some((score, item))
        })
        .collect::<Vec<_>>();
    kept.sort_by(|(a, left), (b, right)| {
        b.total_cmp(a)
            .then_with(|| left.fact.fact_id.cmp(&right.fact.fact_id))
    });
    Ok(kept.into_iter().map(|(_, item)| item).collect())
}

pub(super) async fn filter_items(
    ctx: &RetrievalContext,
    query: &str,
    items: Vec<AssembledContextItem>,
    budget: usize,
    preserve_input_order: bool,
) -> Result<Vec<AssembledContextItem>, MemoryError> {
    let query_evidence =
        super::admission::build_query_evidence(Some(query), Vec::new(), &[], &Default::default());
    let subject_terms = query_evidence.subject_terms.clone();
    let items = items
        .into_iter()
        .filter(|item| {
            let qualified_source_answer = item_has_qualified_source_episode_admission(item);
            match typed_answer_slot_support(query, &item.content, &subject_terms) {
                Some(true) => true,
                Some(false) if qualified_source_answer => true,
                Some(false) => false,
                None => true,
            }
        })
        .collect::<Vec<_>>();
    if ctx.embedding_provider.reranking_signature().is_none() || query.trim().is_empty() {
        return Ok(items.into_iter().take(budget).collect());
    }
    let indexed = items.into_iter().enumerate().collect::<Vec<_>>();
    let (already, pending): (Vec<_>, Vec<_>) = indexed.into_iter().partition(|(_, item)| {
        item.provenance
            .get("reranking")
            .and_then(|e| e.get("model_signature"))
            .and_then(serde_json::Value::as_str)
            == ctx.embedding_provider.reranking_signature()
    });
    let mut scored = Vec::with_capacity(already.len() + pending.len());
    for (input_position, item) in already {
        let score = item
            .provenance
            .get("reranking")
            .and_then(|evidence| evidence.get("relevance_logit"))
            .and_then(serde_json::Value::as_f64)
            .filter(|score| score.is_finite())
            .ok_or_else(|| {
                MemoryError::Validation(
                    "cached reranking evidence has no finite relevance logit".into(),
                )
            })?;
        if score >= ctx.embedding_provider.reranking_admission_floor()
            || item_has_lexical_subject_support(&item, query)
            || item_has_exact_reference_admission(&item)
            || item_has_calendar_acquisition_admission(&item)
            || item_has_qualified_source_episode_admission(&item)
            || item_has_explicit_date_admission(&item)
            || item_has_secondary_facet_admission(&item)
        {
            scored.push((score, input_position, item));
        }
    }
    let docs = pending
        .iter()
        .map(|(_, item)| {
            document(
                &item.content,
                item.provenance
                    .get("reference_time")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
                    .map(|date| date.with_timezone(&chrono::Utc)),
                item.provenance
                    .get("source_id")
                    .and_then(serde_json::Value::as_str),
                None,
            )
        })
        .collect::<Vec<_>>();
    if let Some(values) = scores_with_query_facets(ctx, query, &docs).await? {
        for ((input_position, mut item), score) in pending.into_iter().zip(values) {
            let facet = matched_secondary_query_facet(query, &item.content, &[]);
            let facet_admitted =
                score < ctx.embedding_provider.reranking_admission_floor() && facet.is_some();
            if score < ctx.embedding_provider.reranking_admission_floor()
                && !item_has_lexical_subject_support(&item, query)
                && !item_has_exact_reference_admission(&item)
                && !item_has_calendar_acquisition_admission(&item)
                && !item_has_qualified_source_episode_admission(&item)
                && !item_has_explicit_date_admission(&item)
                && !item_has_secondary_facet_admission(&item)
                && !facet_admitted
            {
                continue;
            }
            if !item.provenance.is_object() {
                item.provenance = serde_json::json!({});
            }
            let mut reranking = evidence(ctx, score);
            if facet_admitted && let Some(facet) = facet {
                reranking["facet_admitted"] = serde_json::Value::Bool(true);
                reranking["matched_query_facet"] = serde_json::Value::String(facet);
            }
            item.provenance["reranking"] = reranking;
            scored.push((score, input_position, item));
        }
    }
    if preserve_input_order {
        scored.sort_by_key(|(_, input_position, _)| *input_position);
    } else {
        scored.sort_by(|(left_score, _, left_item), (right_score, _, right_item)| {
            right_score
                .total_cmp(left_score)
                .then_with(|| left_item.fact_id.cmp(&right_item.fact_id))
        });
    }
    Ok(scored
        .into_iter()
        .take(budget)
        .map(|(_, _, item)| item)
        .collect())
}

pub(super) fn item_has_direct_lexical_evidence(item: &AssembledContextItem) -> bool {
    item.retrieval_tier.as_deref() == Some("direct") && item_has_lexical_admission_evidence(item)
}

fn item_has_lexical_admission_evidence(item: &AssembledContextItem) -> bool {
    item.provenance
        .get("retrieval_admission")
        .and_then(|admission| admission.get("basis"))
        .and_then(serde_json::Value::as_str)
        == Some("lexical")
        && item
            .provenance
            .get("retrieval_admission")
            .and_then(|admission| admission.get("matched_content_terms"))
            .and_then(serde_json::Value::as_array)
            .is_some_and(|terms| !terms.is_empty())
}

fn item_has_lexical_subject_support(item: &AssembledContextItem, query: &str) -> bool {
    item_has_lexical_admission_evidence(item)
        && super::admission::candidate_has_explicit_subject_support(query, &item.content)
}

fn item_has_secondary_facet_admission(item: &AssembledContextItem) -> bool {
    item.provenance
        .get("reranking")
        .and_then(|evidence| evidence.get("facet_admitted"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
        && item
            .provenance
            .get("reranking")
            .and_then(|evidence| evidence.get("matched_query_facet"))
            .and_then(serde_json::Value::as_str)
            .is_some_and(|facet| !facet.trim().is_empty())
}
