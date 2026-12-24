//! View builders and episode fallback helpers.

use serde_json::json;
use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};

use crate::error::MemoryError;
use crate::logging::LogLevel;
use crate::memory::api::{
    ObservationExcerpt, ObservationSelection, RecallDetail, RecalledObservation, SourceLimitation,
    SourceRead, SourceView, SubjectMatch,
};
use crate::models::{AccessPayload, AssembledContextItem, Episode};
use crate::platform::log_event::log_event;
use crate::storage::value_helpers::json_string;

use super::filtering::{
    episode_record_allowed, fact_is_active_at, filter_facts_by_constraints, raw_object,
};
use super::types::RetrievalTier;

impl SourceRead<ObservationSelection> {
    pub fn render(&self, detail: RecallDetail) -> SourceView<'_> {
        self.render_sources(
            detail,
            Some(&self.selection.subject),
            self.selection.items.iter().map(Some),
        )
    }
}
impl SourceRead<Vec<Option<RecalledObservation>>> {
    pub fn render(&self, detail: RecallDetail) -> SourceView<'_> {
        self.render_sources(detail, None, self.selection.iter().map(Option::as_ref))
    }
}
impl<T> SourceRead<T> {
    fn render_sources<'a>(
        &'a self,
        detail: RecallDetail,
        subject: Option<&'a SubjectMatch>,
        sources: impl Iterator<Item = Option<&'a RecalledObservation>>,
    ) -> SourceView<'a> {
        let items = sources
            .map(|s| s.map(|source| excerpt(source, detail)))
            .collect::<Vec<_>>();
        let mut limitations = self.limitations.clone();
        if items
            .iter()
            .flatten()
            .any(|item| item.next_offset.is_some())
            && !limitations.contains(&SourceLimitation::Truncated)
        {
            limitations.push(SourceLimitation::Truncated);
        }
        SourceView {
            items,
            subject,
            conflicts: &self.conflicts,
            snapshot: &self.snapshot,
            effective_window: self.effective_window,
            limitations,
        }
    }
}

fn excerpt(source: &RecalledObservation, detail: RecallDetail) -> ObservationExcerpt<'_> {
    let (content, count) = super::budget::citation_prefix(&source.content, detail.scalar_limit());
    ObservationExcerpt {
        source_id: &source.source_id,
        content,
        attribution: &source.attribution,
        observed_at: source.observed_at,
        recorded_at: source.recorded_at,
        next_offset: (content.len() < source.content.len()).then_some(count),
    }
}

/// Parameters for building context items from episode fallback records.
pub(crate) struct EpisodeFallbackParams<'a, F> {
    pub(crate) episodes: Vec<Episode>,
    pub(crate) query_opt: Option<&'a str>,
    pub(crate) semantic_available: bool,
    pub(crate) cutoff: DateTime<Utc>,
    pub(crate) window_start: Option<DateTime<Utc>>,
    pub(crate) window_end: Option<DateTime<Utc>>,
    pub(crate) timeline_mode: bool,
    pub(crate) budget: i32,
    pub(crate) fallback_rationale_fn: F,
}

pub(crate) fn build_episode_fallback_items<F>(
    params: EpisodeFallbackParams<'_, F>,
) -> Vec<AssembledContextItem>
where
    F: for<'query> FnOnce(Option<&'query str>, DateTime<Utc>) -> String,
{
    let mut episodes = params.episodes;
    apply_episode_time_window(&mut episodes, params.window_start, params.window_end);

    if params.timeline_mode {
        episodes.sort_by(|left, right| {
            left.t_ref
                .cmp(&right.t_ref)
                .then_with(|| left.episode_id.cmp(&right.episode_id))
        });
    } else if params.query_opt.is_none() {
        episodes.sort_by(|left, right| {
            right
                .t_ref
                .cmp(&left.t_ref)
                .then_with(|| left.episode_id.cmp(&right.episode_id))
        });
    }

    episodes = dedupe_episode_fallbacks(episodes);

    let rationale_detail = (params.fallback_rationale_fn)(params.query_opt, params.cutoff);
    let query_terms = params
        .query_opt
        .map_or_default(crate::shared::search::search_query_terms);

    episodes
        .into_iter()
        .take(params.budget.max(1) as usize)
        .map(|episode| {
            let lexical_score = fallback_lexical_score(&episode.content, &query_terms);
            let confidence = episode_fallback_confidence(
                &episode, &query_terms, params.cutoff, lexical_score,
            );
            let grounding = episode_fallback_grounding(lexical_score, &query_terms);
            let mut provenance = json!({
                "source_episode": episode.episode_id,
                "source_type": episode.source_type,
                "source_id": episode.source_id,
                "episode_fallback": true,
            });
            if let Some(time) = episode.t_ref {
                provenance["reference_time"] = json!(time);
            }
            if let Some(source_context) = &episode.source_context {
                provenance["source_context"] = json!({
                    "group": source_context.group,
                    "position": source_context.position,
                });
            }

            AssembledContextItem {
                fact_id: format!("episode_fallback:{}", episode.episode_id),
                content: episode.content.clone(),
                quote: episode.content.clone(),
                source_episode: episode.episode_id.clone(),
                confidence,
                relevance: grounding,
                grounding,
                semantic_available: Some(params.semantic_available),
                provenance,
                rationale: format!(
                    "tier={} fts={:.2} access_count=0 confidence={:.2} grounding={:.2} semantic={} {}",
                    RetrievalTier::EpisodeFallback.as_str(),
                    lexical_score,
                    confidence,
                    grounding.unwrap_or(0.0),
                    if params.semantic_available {
                        "enabled"
                    } else {
                        "disabled"
                    },
                    rationale_detail
                ),
                retrieval_tier: Some(RetrievalTier::EpisodeFallback.as_str().to_string()),
                reconciliation: None,
                evidence_status: None,
                retrieval_evidence: None,
            }
        })
        .collect()
}

fn dedupe_episode_fallbacks(episodes: Vec<Episode>) -> Vec<Episode> {
    let mut seen = HashSet::new();
    let mut deduped = Vec::with_capacity(episodes.len());

    for episode in episodes {
        let keys = episode_fallback_identity_keys(&episode);
        if keys.iter().any(|key| seen.contains(key)) {
            continue;
        }
        for key in keys {
            seen.insert(key);
        }
        deduped.push(episode);
    }

    deduped
}

fn episode_fallback_identity_keys(episode: &Episode) -> Vec<String> {
    let mut keys = Vec::new();

    let normalized_source_id = crate::shared::search::normalize_text(&episode.source_id);
    if !normalized_source_id.is_empty() {
        keys.push(format!("source_id:{normalized_source_id}"));
    }

    let normalized_content = crate::shared::search::normalize_text(&episode.content);
    if !normalized_content.is_empty() {
        keys.push(format!("content:{normalized_content}"));
    }

    if keys.is_empty() {
        keys.push(format!("episode:{}", episode.episode_id));
    }

    keys
}

fn fallback_lexical_score(content: &str, query_terms: &[String]) -> f64 {
    if query_terms.is_empty() {
        0.0
    } else {
        super::lexical::lexical_query_score_for_text(content, query_terms) as f64
    }
}

fn episode_fallback_grounding(lexical_score: f64, query_terms: &[String]) -> Option<f64> {
    if query_terms.is_empty() {
        None
    } else {
        Some((lexical_score / query_terms.len() as f64).clamp(0.0, 1.0))
    }
}

fn episode_fallback_confidence(
    episode: &Episode,
    query_terms: &[String],
    cutoff: DateTime<Utc>,
    lexical_score: f64,
) -> f64 {
    let lexical_coverage = if query_terms.is_empty() {
        0.0
    } else {
        (lexical_score / query_terms.len() as f64).clamp(0.0, 1.0)
    };

    let recency_factor = episode.t_ref.map_or(0.0, |time| {
        let age_days = (cutoff - time).num_seconds().abs() as f64 / 86_400.0;
        (1.0 / (1.0 + age_days / 180.0)).clamp(0.0, 1.0)
    });

    let confidence = if query_terms.is_empty() {
        0.25 + (0.25 * recency_factor)
    } else {
        0.15 + (0.50 * lexical_coverage) + (0.20 * recency_factor)
    };

    confidence.clamp(0.15, 0.85)
}

fn apply_episode_time_window(
    episodes: &mut Vec<Episode>,
    window_start: Option<DateTime<Utc>>,
    window_end: Option<DateTime<Utc>>,
) {
    if window_start.is_none() && window_end.is_none() {
        return;
    }

    episodes.retain(|episode| episode.within_legacy_observation_window(window_start, window_end));
}

pub(crate) async fn build_facets_view(
    service: &crate::memory::retrieval::RetrievalContext,
    cutoff: DateTime<Utc>,
    budget: i32,
    access: &AccessPayload,
) -> Result<Vec<AssembledContextItem>, MemoryError> {
    let mut records = service
        .episode_context_store()
        .select_facet_inputs()
        .await
        .map_err(|err| MemoryError::Storage(format!("SurrealDB query error: {err}")))?;

    service
        .episode_context_store()
        .retain_recall_sources(&mut records, access, None, |row| {
            row["episode_id"].as_str().unwrap_or_default()
        })
        .await?;
    let mut buckets = HashMap::<String, (usize, DateTime<Utc>)>::new();

    for record in records {
        let Some(map) = raw_object(&record) else {
            continue;
        };
        let Some(episode) = crate::memory::record_parsing::episode_from_record(map) else {
            continue;
        };
        if episode.t_ref.is_none_or(|time| time > cutoff)
            || episode.t_ingested > cutoff
            || !episode_record_allowed(&record, access)
        {
            continue;
        }

        let label = map
            .get("project")
            .and_then(json_string)
            .filter(|value| !value.trim().is_empty())
            .map(ToString::to_string)
            .or_else(|| episode.policy_tags.first().cloned())
            .unwrap_or_else(|| "uncategorized".to_string());

        buckets
            .entry(label)
            .and_modify(|(count, latest)| {
                *count += 1;
                *latest = (*latest).max(episode.t_ingested);
            })
            .or_insert((1, episode.t_ingested));
    }

    let mut buckets = buckets.into_iter().collect::<Vec<_>>();
    buckets.sort_by(
        |(left_label, (_, left_latest)), (right_label, (_, right_latest))| {
            right_latest
                .cmp(left_latest)
                .then_with(|| left_label.cmp(right_label))
        },
    );

    let items = buckets
        .into_iter()
        .take(budget.max(1) as usize)
        .map(|(label, (count, latest))| AssembledContextItem {
            fact_id: format!("facet:{label}"),
            content: label.clone(),
            quote: format!("{count} episodes"),
            source_episode: format!("facet:{label}"),
            confidence: 1.0,
            ..AssembledContextItem {
                provenance: json!({
                    "facet": label,
                    "count": count,
                    "max_t_ingested": crate::shared::temporal::normalize_dt(latest),
                }),
                rationale: "view_mode=facets grouped episodes by policy tags".to_string(),
                retrieval_tier: None,
                ..Default::default()
            }
        })
        .collect::<Vec<_>>();

    service.logger.log(
        log_event(
            "assemble_context.facets_view",
            json!({}),
            json!({"count": items.len()}),
            Some(access),
            None,
            None,
        ),
        LogLevel::Debug,
    );

    Ok(items)
}

pub(crate) struct FactFilterParams<'a> {
    pub(crate) cutoff: DateTime<Utc>,
    pub(crate) fact_types: &'a [String],
    pub(crate) access: &'a AccessPayload,
}

pub(crate) async fn build_wake_up_view(
    service: &crate::memory::retrieval::RetrievalContext,
    params: FactFilterParams<'_>,
    budget: i32,
    decayed_fn: impl Fn(&crate::models::Fact, DateTime<Utc>) -> f64,
    normalize_dt_fn: impl Fn(DateTime<Utc>) -> String,
) -> Result<Vec<AssembledContextItem>, MemoryError> {
    let records = service
        .knowledge_store()
        .scan_facts()
        .await
        .map_err(|err| MemoryError::Storage(format!("SurrealDB query error: {err}")))?;

    let mut facts = filter_facts_by_constraints(records, params.access, params.fact_types)
        .into_iter()
        .filter(|fact| fact_is_active_at(fact, params.cutoff))
        .collect::<Vec<_>>();

    service
        .episode_context_store()
        .retain_recall_sources(&mut facts, params.access, None, |fact| &fact.source_episode)
        .await?;

    // `remember` and the write hooks persist observations as source episodes
    // without synchronously deriving facts. Wake-up recall must therefore
    // include recent visible observations alongside extracted facts; otherwise
    // a SessionStart hook cannot recall what the previous session captured.
    let fact_source_episodes = facts
        .iter()
        .map(|fact| fact.source_episode.clone())
        .collect::<HashSet<_>>();
    let episodes = if params.fact_types.is_empty() {
        let episode_records = service
            .episode_context_store()
            .scan_episodes()
            .await
            .map_err(|err| MemoryError::Storage(format!("SurrealDB query error: {err}")))?;
        let mut episodes = episode_records
            .into_iter()
            .filter(|record| episode_record_allowed(record, params.access))
            .filter_map(|record| {
                raw_object(&record).and_then(crate::memory::record_parsing::episode_from_record)
            })
            .filter(|episode| {
                episode.t_ref.is_none_or(|time| time <= params.cutoff)
                    && episode.t_ingested <= params.cutoff
                    && !fact_source_episodes.contains(&episode.episode_id)
            })
            .collect::<Vec<_>>();

        service
            .episode_context_store()
            .retain_recall_sources(&mut episodes, params.access, None, |episode| {
                &episode.episode_id
            })
            .await?;
        dedupe_episode_fallbacks(episodes)
    } else {
        Vec::new()
    };

    enum WakeUpCandidate {
        Fact(Box<crate::models::Fact>),
        Episode(Box<Episode>),
    }

    impl WakeUpCandidate {
        fn is_persona(&self) -> bool {
            match self {
                Self::Fact(fact) => fact.policy_tags.iter().any(|tag| tag == "persona"),
                Self::Episode(episode) => episode.policy_tags.iter().any(|tag| tag == "persona"),
            }
        }

        fn t_ingested(&self) -> DateTime<Utc> {
            match self {
                Self::Fact(fact) => fact.t_ingested,
                Self::Episode(episode) => episode.t_ingested,
            }
        }

        fn t_valid(&self) -> DateTime<Utc> {
            match self {
                Self::Fact(fact) => fact.t_valid,
                Self::Episode(episode) => episode.t_ref.unwrap_or(episode.t_ingested),
            }
        }

        fn stable_id(&self) -> &str {
            match self {
                Self::Fact(fact) => &fact.fact_id,
                Self::Episode(episode) => &episode.episode_id,
            }
        }
    }

    let mut candidates = facts
        .into_iter()
        .map(|fact| WakeUpCandidate::Fact(Box::new(fact)))
        .chain(
            episodes
                .into_iter()
                .map(|episode| WakeUpCandidate::Episode(Box::new(episode))),
        )
        .collect::<Vec<_>>();
    let persona_count = candidates
        .iter()
        .filter(|candidate| candidate.is_persona())
        .count();
    let episode_count = candidates
        .iter()
        .filter(|candidate| matches!(candidate, WakeUpCandidate::Episode(_)))
        .count();
    candidates.sort_by(|left, right| {
        right
            .is_persona()
            .cmp(&left.is_persona())
            .then_with(|| right.t_ingested().cmp(&left.t_ingested()))
            .then_with(|| right.t_valid().cmp(&left.t_valid()))
            .then_with(|| left.stable_id().cmp(right.stable_id()))
    });

    let items = candidates
        .into_iter()
        .take(budget.max(1) as usize)
        .map(|candidate| match candidate {
            WakeUpCandidate::Fact(fact) => {
                let persona = fact.policy_tags.iter().any(|tag| tag == "persona");
                let confidence = if persona {
                    fact.confidence.max(decayed_fn(&fact, params.cutoff))
                } else {
                    decayed_fn(&fact, params.cutoff)
                };
                AssembledContextItem {
                    fact_id: fact.fact_id,
                    content: fact.content,
                    quote: fact.quote,
                    source_episode: fact.source_episode,
                    confidence,
                    ..AssembledContextItem {
                        provenance: fact.provenance.to_json_value(),
                        rationale: format!(
                            "view_mode=wake_up persona={} recent_t_ingested={}",
                            persona,
                            normalize_dt_fn(fact.t_ingested)
                        ),
                        retrieval_tier: None,
                        ..Default::default()
                    }
                }
            }
            WakeUpCandidate::Episode(episode) => {
                let confidence = episode_fallback_confidence(&episode, &[], params.cutoff, 0.0);
                let Episode {
                    episode_id,
                    source_type,
                    source_id,
                    content,
                    source_context,
                    t_ref,
                    t_ingested,
                    ..
                } = *episode;
                let mut provenance = json!({
                    "source_episode": &episode_id,
                    "source_type": &source_type,
                    "source_id": &source_id,
                    "wake_up_source": true,
                });
                if let Some(time) = t_ref {
                    provenance["reference_time"] = json!(time);
                }
                if let Some(source_context) = &source_context {
                    provenance["source_context"] = json!({
                        "group": source_context.group,
                        "position": source_context.position,
                    });
                }
                AssembledContextItem {
                    fact_id: format!("episode_fallback:{episode_id}"),
                    quote: content.clone(),
                    content,
                    source_episode: episode_id,
                    confidence,
                    provenance,
                    rationale: format!(
                        "view_mode=wake_up source_episode recent_t_ingested={}",
                        normalize_dt_fn(t_ingested)
                    ),
                    retrieval_tier: Some(RetrievalTier::EpisodeFallback.as_str().to_string()),
                    ..Default::default()
                }
            }
        })
        .collect::<Vec<_>>();

    service.logger.log(
        log_event(
            "assemble_context.wake_up_view",
            json!({"fact_type_count": params.fact_types.len()}),
            json!({
                "count": items.len(),
                "persona_count": persona_count,
                "episode_count": episode_count
            }),
            Some(params.access),
            None,
            None,
        ),
        LogLevel::Debug,
    );

    Ok(items)
}

pub(crate) async fn build_map_view(
    service: &crate::memory::retrieval::RetrievalContext,
    cutoff: DateTime<Utc>,
    budget: i32,
    normalize_dt_fn: impl Fn(DateTime<Utc>) -> String,
) -> Result<Vec<AssembledContextItem>, MemoryError> {
    let hub_entities = super::graph_reads::find_hub_entities(
        service,
        cutoff,
        budget,
        super::graph_reads::MAP_VIEW_BUDGET,
    )
    .await?;
    let communities = super::graph_reads::list_communities(service, cutoff, budget).await?;

    service.logger.log(
        log_event(
            "assemble_context.map_view",
            json!({"budget": budget}),
            json!({"hub_entities": hub_entities.len(), "communities": communities.len()}),
            None,
            None,
            None,
        ),
        LogLevel::Debug,
    );

    let mut items = Vec::with_capacity(hub_entities.len() + communities.len());

    for hub in hub_entities {
        items.push(AssembledContextItem {
            fact_id: format!("map:hub:{}", hub.entity_id),
            content: hub.canonical_name.clone(),
            quote: format!("{} connections", hub.degree),
            source_episode: hub.entity_id.clone(),
            confidence: 1.0,
            ..AssembledContextItem {
                provenance: json!({
                    "kind": "hub_entity",
                    "entity_id": hub.entity_id,
                    "canonical_name": hub.canonical_name,
                    "degree": hub.degree,
                }),
                rationale: "view_mode=map ranked hub entities by active graph degree".to_string(),
                retrieval_tier: None,
                ..Default::default()
            }
        });
    }

    for community in communities {
        let member_count = community.member_entities.len();
        items.push(AssembledContextItem {
            fact_id: format!("map:community:{}", community.community_id),
            content: community.summary.clone(),
            quote: format!("{member_count} members"),
            source_episode: community.community_id.clone(),
            confidence: 1.0,
            ..AssembledContextItem {
                provenance: json!({
                    "kind": "community",
                    "community_id": community.community_id,
                    "member_entities": community.member_entities,
                    "member_count": member_count,
                    "updated_at": community.updated_at.map(&normalize_dt_fn),
                }),
                rationale: "view_mode=map listed active communities from the graph index"
                    .to_string(),
                retrieval_tier: None,
                ..Default::default()
            }
        });
    }

    items.truncate(budget.max(1) as usize);
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn fallback_rationale(_query_opt: Option<&str>, _cutoff: DateTime<Utc>) -> String {
        "fallback".to_string()
    }

    fn undated_source(cutoff: DateTime<Utc>) -> Episode {
        Episode {
            episode_id: "episode:undated".into(),
            source_type: "observation".into(),
            source_id: "undated".into(),
            content: "An observation without a declared date".into(),
            t_ref: None,
            t_ingested: cutoff,
            scope: String::new(),
            visibility_scope: String::new(),
            policy_tags: Vec::new(),
            source_lineage: None,
            source_context: None,
        }
    }

    #[test]
    fn undated_source_is_included_in_unbounded_fallback_without_a_reference_time() {
        let cutoff = Utc.with_ymd_and_hms(2026, 4, 13, 12, 0, 0).unwrap();
        let items = build_episode_fallback_items(EpisodeFallbackParams {
            episodes: vec![undated_source(cutoff)],
            query_opt: Some("observation"),
            semantic_available: false,
            cutoff,
            window_start: None,
            window_end: None,
            timeline_mode: false,
            budget: 5,
            fallback_rationale_fn: fallback_rationale,
        });
        assert_eq!(items.len(), 1);
        assert!(items[0].provenance.get("reference_time").is_none());
    }

    #[test]
    fn undated_source_is_not_presented_as_matching_a_bounded_window() {
        let cutoff = Utc.with_ymd_and_hms(2026, 4, 13, 12, 0, 0).unwrap();
        let items = build_episode_fallback_items(EpisodeFallbackParams {
            episodes: vec![undated_source(cutoff)],
            query_opt: Some("observation"),
            semantic_available: false,
            cutoff,
            window_start: Some(cutoff),
            window_end: None,
            timeline_mode: false,
            budget: 5,
            fallback_rationale_fn: fallback_rationale,
        });
        assert!(items.is_empty());
    }

    #[test]
    fn build_episode_fallback_items_preserves_input_order_for_query_mode() {
        let cutoff = Utc.with_ymd_and_hms(2026, 4, 13, 12, 0, 0).unwrap();
        let items = build_episode_fallback_items(EpisodeFallbackParams {
            episodes: vec![
                Episode {
                    source_context: None,
                    episode_id: "episode:exact".to_string(),
                    source_type: "meeting".to_string(),
                    source_id: "fallback-exact".to_string(),
                    content: "Platform planning notes July 2025: release scope, integrations, and response workflow updates.".to_string(),
                    t_ref: Some(Utc.with_ymd_and_hms(2025, 7, 14, 10, 0, 0).unwrap()),
                    t_ingested: cutoff,
                    scope: "org".to_string(),
                    visibility_scope: String::new(),
                    policy_tags: Vec::new(),
                source_lineage: None,
                },
                Episode {
                    source_context: None,
                    episode_id: "episode:generic".to_string(),
                    source_type: "meeting".to_string(),
                    source_id: "fallback-generic".to_string(),
                    content: "Platform notes July 2025 with rollout reminders.".to_string(),
                    t_ref: Some(Utc.with_ymd_and_hms(2025, 7, 15, 10, 0, 0).unwrap()),
                    t_ingested: cutoff,
                    scope: "org".to_string(),
                    visibility_scope: String::new(),
                    policy_tags: Vec::new(),
                source_lineage: None,
                },
            ],
            query_opt: Some("platform planning notes july 2025"),
            semantic_available: false,
            cutoff,
            window_start: None,
            window_end: None,
            timeline_mode: false,
            budget: 5,
            fallback_rationale_fn: fallback_rationale,
        });

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].source_episode, "episode:exact");
        assert_eq!(items[1].source_episode, "episode:generic");
    }

    #[test]
    fn build_episode_fallback_items_deduplicates_by_source_id_and_content() {
        let cutoff = Utc.with_ymd_and_hms(2026, 4, 13, 12, 0, 0).unwrap();
        let items = build_episode_fallback_items(EpisodeFallbackParams {
            episodes: vec![
                Episode {
                    source_context: None,
                    episode_id: "episode:source-first".to_string(),
                    source_type: "meeting".to_string(),
                    source_id: "duplicate-source".to_string(),
                    content: "Release checklist summary with archive review notes.".to_string(),
                    t_ref: Some(Utc.with_ymd_and_hms(2025, 7, 14, 10, 0, 0).unwrap()),
                    t_ingested: cutoff,
                    scope: "org".to_string(),
                    visibility_scope: String::new(),
                    policy_tags: Vec::new(),
                    source_lineage: None,
                },
                Episode {
                    source_context: None,
                    episode_id: "episode:source-second".to_string(),
                    source_type: "meeting".to_string(),
                    source_id: "duplicate-source".to_string(),
                    content: "Release checklist summary with revised archive review notes."
                        .to_string(),
                    t_ref: Some(Utc.with_ymd_and_hms(2025, 7, 14, 11, 0, 0).unwrap()),
                    t_ingested: cutoff,
                    scope: "org".to_string(),
                    visibility_scope: String::new(),
                    policy_tags: Vec::new(),
                    source_lineage: None,
                },
                Episode {
                    source_context: None,
                    episode_id: "episode:content-first".to_string(),
                    source_type: "meeting".to_string(),
                    source_id: "content-a".to_string(),
                    content: "Shared duplicate summary body for archive review.".to_string(),
                    t_ref: Some(Utc.with_ymd_and_hms(2025, 7, 15, 10, 0, 0).unwrap()),
                    t_ingested: cutoff,
                    scope: "org".to_string(),
                    visibility_scope: String::new(),
                    policy_tags: Vec::new(),
                    source_lineage: None,
                },
                Episode {
                    source_context: None,
                    episode_id: "episode:content-second".to_string(),
                    source_type: "meeting".to_string(),
                    source_id: "content-b".to_string(),
                    content: "Shared duplicate summary body for archive review.".to_string(),
                    t_ref: Some(Utc.with_ymd_and_hms(2025, 7, 15, 11, 0, 0).unwrap()),
                    t_ingested: cutoff,
                    scope: "org".to_string(),
                    visibility_scope: String::new(),
                    policy_tags: Vec::new(),
                    source_lineage: None,
                },
            ],
            query_opt: Some("release checklist archive review"),
            semantic_available: false,
            cutoff,
            window_start: None,
            window_end: None,
            timeline_mode: false,
            budget: 10,
            fallback_rationale_fn: fallback_rationale,
        });

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].source_episode, "episode:source-first");
        assert_eq!(items[1].source_episode, "episode:content-first");
    }

    #[test]
    fn build_episode_fallback_items_assigns_bounded_confidence_from_query_overlap() {
        let cutoff = Utc.with_ymd_and_hms(2026, 4, 13, 12, 0, 0).unwrap();
        let items = build_episode_fallback_items(EpisodeFallbackParams {
            episodes: vec![
                Episode {
                    source_context: None,
                    episode_id: "episode:strong".to_string(),
                    source_type: "meeting".to_string(),
                    source_id: "strong-match".to_string(),
                    content: "Release checklist and archive review planning notes.".to_string(),
                    t_ref: Some(Utc.with_ymd_and_hms(2025, 7, 14, 10, 0, 0).unwrap()),
                    t_ingested: cutoff,
                    scope: "org".to_string(),
                    visibility_scope: String::new(),
                    policy_tags: Vec::new(),
                    source_lineage: None,
                },
                Episode {
                    source_context: None,
                    episode_id: "episode:weak".to_string(),
                    source_type: "meeting".to_string(),
                    source_id: "weak-match".to_string(),
                    content: "Planning notes with one checklist mention.".to_string(),
                    t_ref: Some(Utc.with_ymd_and_hms(2025, 7, 10, 10, 0, 0).unwrap()),
                    t_ingested: cutoff,
                    scope: "org".to_string(),
                    visibility_scope: String::new(),
                    policy_tags: Vec::new(),
                    source_lineage: None,
                },
            ],
            query_opt: Some("release checklist archive review"),
            semantic_available: false,
            cutoff,
            window_start: None,
            window_end: None,
            timeline_mode: false,
            budget: 10,
            fallback_rationale_fn: fallback_rationale,
        });

        assert_eq!(items.len(), 2);
        assert!(items[0].confidence > items[1].confidence);
        assert!(items.iter().all(|item| item.confidence > 0.0));
        assert!(items.iter().all(|item| item.confidence < 1.0));
        assert!(items[0].rationale.contains("tier=fallback"));
        assert!(
            items[0]
                .rationale
                .contains(&format!("confidence={:.2}", items[0].confidence)),
            "expected rationale to reflect fallback confidence, got {}",
            items[0].rationale
        );
    }
}
