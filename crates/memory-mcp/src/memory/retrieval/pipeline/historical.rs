use crate::error::MemoryError;
use crate::logging::LogLevel;
use crate::memory::retrieval::RetrievalContext;
use crate::models::{AssembleContextRequest, AssembledContextItem, RetrievalEvidence};
use crate::platform::log_event::log_event;
use chrono::{DateTime, Utc};
use serde_json::json;
use std::collections::HashSet;

/// Revision-safe context selection over canonical facts. Historical requests
/// intentionally avoid selectors whose state is not revisioned yet.
pub(in crate::memory::retrieval) async fn assemble_revision_bounded_context(
    service: &RetrievalContext,
    request: &AssembleContextRequest,
    temporal: crate::models::TemporalContextQuery,
) -> Result<crate::models::ContextAssemblyResult, MemoryError> {
    if request.view_mode.as_deref().is_some_and(|mode| {
        let mode = mode.trim();
        !mode.is_empty() && !mode.eq_ignore_ascii_case("current")
    }) {
        return Err(MemoryError::Validation(
            "revision-bounded context currently supports only the current view".into(),
        ));
    }

    let crate::models::ContextSnapshot {
        valid_at,
        known_at,
        known_revision,
    } = crate::memory::api::resolve_snapshot(service.knowledge_store(), temporal).await?;

    let normalized_fact_types = request
        .fact_types
        .iter()
        .map(|fact_type| fact_type.trim())
        .filter(|fact_type| !fact_type.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let search_surface = super::super::query_mode::lexical_search_surface(&request.query);
    let cleaned_query = crate::shared::search::preprocess_search_query(&search_surface);
    let query_opt = (!cleaned_query.is_empty()).then_some(cleaned_query.as_str());
    let query_terms = query_opt.map_or_default(crate::shared::search::search_query_terms);
    let budget = request.budget.clamp(1, 250);
    let access = request.access.clone().unwrap_or_default();
    let (mut records, mut scan_truncated) = service
        .knowledge_store()
        .select_facts_at_revision(
            valid_at,
            known_revision,
            query_opt,
            &normalized_fact_types,
            super::super::lexical::lexical_candidate_limit(budget),
            access.allowed_tags.as_deref(),
        )
        .await?;
    // Full-question FTS can miss a visible fact when question framing words
    // are absent from its content. Add a bounded, immutable revision-visible
    // pool; keep direct hits even when they fall outside this scan.
    if query_opt.is_some() {
        let (scanned, truncated) = service
            .knowledge_store()
            .select_facts_at_revision(
                valid_at,
                known_revision,
                None,
                &normalized_fact_types,
                250,
                access.allowed_tags.as_deref(),
            )
            .await?;
        records.extend(scanned);
        scan_truncated |= truncated;
    }
    let admit = |records| {
        let ranked = super::super::lexical::rank_lexical_records(records, &query_terms);
        let mut facts = super::super::filtering::filter_facts_by_constraints(
            ranked,
            &access,
            &normalized_fact_types,
        );
        let mut seen_fact_ids = HashSet::new();
        facts.retain(|fact| {
            seen_fact_ids.insert(fact.fact_id.clone())
                && super::super::admission::candidate_matches_explicit_query_subject(
                    &request.query,
                    &fact.content,
                )
                && request
                    .window_start
                    .is_none_or(|start| fact.t_valid >= start)
                && request.window_end.is_none_or(|end| fact.t_valid <= end)
                && (query_terms.is_empty()
                    || super::super::lexical::lexical_query_overlap_for_fact(fact, &query_terms)
                        > 0)
        });
        facts
    };
    let mut facts = admit(records);
    if facts.is_empty()
        && scan_truncated
        && let Some(subject) = super::super::admission::explicit_query_subject(&request.query)
    {
        let subject_query = crate::shared::search::preprocess_search_query(&subject);
        let subject_terms = crate::shared::search::search_query_terms(&subject);
        let topic_terms = query_terms
            .iter()
            .filter(|term| !subject_terms.contains(term))
            .cloned()
            .collect::<Vec<_>>();
        if !subject_query.is_empty()
            && query_opt != Some(subject_query.as_str())
            && !topic_terms.is_empty()
        {
            let (subject_records, truncated) = service
                .knowledge_store()
                .select_facts_at_revision(
                    valid_at,
                    known_revision,
                    Some(&subject_query),
                    &normalized_fact_types,
                    super::super::lexical::lexical_candidate_limit(budget),
                    access.allowed_tags.as_deref(),
                )
                .await?;
            scan_truncated |= truncated;
            facts = admit(subject_records);
            facts.retain(|fact| {
                super::super::lexical::lexical_query_overlap_for_fact(fact, &topic_terms) > 0
                    && crate::knowledge::claims_policy::structural::explicit_schema_fields(
                        &fact.content,
                    )
                    .contains_key("subject")
            });
        }
    }
    service
        .episode_context_store()
        .retain_recall_sources(&mut facts, &access, Some(known_revision), |fact| {
            &fact.source_episode
        })
        .await?;
    facts.truncate(budget as usize);

    let valid_at_iso = crate::shared::temporal::normalize_dt(valid_at);
    let mut items = facts
        .into_iter()
        .map(|fact| {
            let overlap =
                super::super::lexical::lexical_query_overlap_for_fact(&fact, &query_terms);
            let confidence = fact.decayed_confidence(valid_at);
            let relevance = if query_terms.is_empty() {
                1.0
            } else {
                overlap as f64 / query_terms.len() as f64
            };
            let mut provenance = fact.provenance.to_json_value();
            if !provenance.is_object() {
                provenance = json!({});
            }
            if let Some(object) = provenance.as_object_mut() {
                object.insert("known_revision".into(), json!(known_revision));
                object.insert("valid_at".into(), json!(valid_at_iso));
            }
            AssembledContextItem {
                fact_id: fact.fact_id,
                content: fact.content,
                quote: fact.quote,
                source_episode: fact.source_episode,
                confidence,
                relevance: Some(relevance.clamp(0.0, 1.0)),
                grounding: Some(relevance.clamp(0.0, 1.0)),
                semantic_available: Some(false),
                provenance,
                rationale: format!(
                    "historical revision-safe fact selection; lexical_overlap={overlap}"
                ),
                retrieval_tier: Some("historical_direct".into()),
                reconciliation: None,
                evidence_status: None,
                retrieval_evidence: Some(RetrievalEvidence {
                    policy_version: "revision-safe-facts-v1".into(),
                    admission_basis: "revision_visible_fact".into(),
                    semantic_similarity: None,
                    graph_anchor_origin: None,
                    hop_count: None,
                }),
            }
        })
        .collect::<Vec<_>>();
    if items.is_empty() {
        let (episode_items, episode_scan_truncated) = historical_episode_fallback(
            service,
            request,
            valid_at,
            known_revision,
            query_opt,
            budget,
        )
        .await?;
        scan_truncated |= episode_scan_truncated;
        items = episode_items;
    }
    let relation_fact_ids = items
        .iter()
        .filter(|item| item.fact_id.starts_with("fact:"))
        .map(|item| crate::models::FactId::from(item.fact_id.as_str()))
        .collect::<Vec<_>>();
    let relation_batch = if relation_fact_ids.is_empty() {
        crate::knowledge::api::TemporalRelationsBatch::default()
    } else {
        crate::knowledge::api::temporal_relations(
            &*service.relation_read,
            crate::knowledge::api::TemporalRelationsQuery {
                fact_ids: relation_fact_ids.clone(),
                known_revision: Some(crate::knowledge::api::ReadRevision::exact(known_revision)),
                cutoff: valid_at,
                policy_tags: request
                    .access
                    .as_ref()
                    .and_then(|access| access.allowed_tags.clone()),
                counterpart_limit: crate::knowledge::api::TEMPORAL_RELATION_MAX_COUNTERPARTS,
                max_relation_depth: crate::knowledge::api::TEMPORAL_RELATION_MAX_DEPTH,
            },
        )
        .await?
    };
    let visible_relations = crate::knowledge::api::visible_temporal_relations_for_facts(
        &relation_batch,
        &relation_fact_ids,
    );
    let reconciliation_by_fact =
        crate::knowledge::api::reconciliation_metadata_by_fact(&visible_relations);
    let evidence_status_by_fact = crate::knowledge::api::temporal_evidence_status_by_fact(
        &relation_batch,
        &relation_fact_ids,
    );
    for item in &mut items {
        if let Some(reconciliation) = reconciliation_by_fact.get(&item.fact_id) {
            item.reconciliation = Some(reconciliation.clone());
        }
        item.evidence_status = Some(
            evidence_status_by_fact
                .get(&item.fact_id)
                .copied()
                .unwrap_or(crate::models::SnapshotEvidenceStatus::Unknown),
        );
    }
    scan_truncated |= relation_batch.truncated;

    let mut omissions = vec![
        "alias expansion",
        "experience, source episode siblings and source context neighborhoods",
        "triples, graph edges and community summaries",
        "semantic ANN and mutable embeddings",
        "mutable fact access heat",
        "legacy facts and episodes without committed revision provenance",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    if relation_fact_ids.is_empty() && !items.is_empty() {
        omissions.push("claim relations cannot be attached to episode-only evidence".into());
    } else if !relation_batch.evidence_available && !relation_fact_ids.is_empty() {
        omissions.push(
            "claim relations and conflict projection are not enabled for this rollout".into(),
        );
    } else if relation_batch.truncated {
        omissions.push("claim relation traversal was truncated".into());
    }
    service.logger.log(
        log_event(
            "assemble_context.historical_partial",
            json!({
                "known_revision": known_revision,
                "valid_at": valid_at_iso,
                "candidate_scan_truncated": scan_truncated,
            }),
            json!({ "count": items.len() }),
            request.access.as_ref(),
            None,
            None,
        ),
        LogLevel::Info,
    );

    Ok(crate::models::ContextAssemblyResult {
        items,
        metadata: Some(crate::models::ContextAssemblyMetadata {
            snapshot: crate::models::ContextSnapshot {
                valid_at,
                known_at,
                known_revision,
            },
            completeness: crate::models::ContextCompleteness::Partial,
            candidate_scan_truncated: scan_truncated,
            omitted_channels: omissions,
        }),
    })
}

async fn historical_episode_fallback(
    service: &RetrievalContext,
    request: &AssembleContextRequest,
    valid_at: DateTime<Utc>,
    known_revision: i64,
    query: Option<&str>,
    budget: i32,
) -> Result<(Vec<AssembledContextItem>, bool), MemoryError> {
    const HISTORICAL_EPISODE_SCAN_LIMIT: i32 = 250;

    let valid_at_iso = crate::shared::temporal::normalize_dt(valid_at);
    let access = request.access.clone().unwrap_or_default();
    let (records, scan_truncated) = service
        .episode_context_store()
        .select_episodes_at_revision(
            &valid_at_iso,
            known_revision,
            None,
            HISTORICAL_EPISODE_SCAN_LIMIT,
            access.allowed_tags.as_deref(),
        )
        .await?;
    let mut episodes = super::super::filtering::filter_episodes_by_constraints(records, &access);
    service
        .episode_context_store()
        .retain_recall_sources(&mut episodes, &access, Some(known_revision), |episode| {
            &episode.episode_id
        })
        .await?;
    let query_terms = query.map_or_default(crate::shared::search::search_query_terms);
    episodes.retain(|episode| {
        super::super::admission::candidate_matches_explicit_query_subject(
            &request.query,
            &episode.content,
        ) && episode.within_legacy_observation_window(request.window_start, request.window_end)
    });
    let episodes = super::super::lexical::rank_episodes_by_query(
        episodes,
        &query_terms,
        usize::from(!query_terms.is_empty()),
    );
    let mut items = super::super::views::build_episode_fallback_items(
        super::super::views::EpisodeFallbackParams {
            episodes,
            query_opt: query,
            semantic_available: false,
            cutoff: valid_at,
            window_start: request.window_start,
            window_end: request.window_end,
            timeline_mode: false,
            budget,
            fallback_rationale_fn: super::super::ranking::default_episode_fallback_rationale,
        },
    );
    for item in &mut items {
        if let Some(provenance) = item.provenance.as_object_mut() {
            provenance.insert("known_revision".into(), json!(known_revision));
            provenance.insert("valid_at".into(), json!(valid_at_iso));
        }
    }
    Ok((items, scan_truncated))
}
