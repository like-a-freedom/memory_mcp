//! Context assembly operations — thin orchestrator.
//!
//! The heavy lifting lives in [`pipeline`]: parameter preparation,
//! cache operations, and the multi-tier default retrieval pipeline.
//! View-mode-specific builders are in [`views`].

use std::time::Instant;

use serde_json::json;

use crate::logging::LogLevel;
use crate::models::{AccessPayload, AssembleContextRequest, AssembledContextItem};

use crate::memory::retrieval_deps::AssembleContextDeps;

/// The retrieval pipeline's dependency set. Named here so the
/// retrieval helper modules read as depending on a retrieval seam
/// rather than on a shared container.
pub(crate) type RetrievalContext = AssembleContextDeps;

/// Confidence decay for one fact, delegating to [`crate::models::Fact`] as
/// the single source of truth rather than the `service::query` wrapper.
pub(crate) fn fact_decayed_confidence(
    fact: &crate::models::Fact,
    now: chrono::DateTime<chrono::Utc>,
) -> f64 {
    fact.decayed_confidence(now)
}
use crate::error::MemoryError;
use crate::platform::log_event::log_event;
use crate::shared::temporal::normalize_dt;

mod admission;
pub(super) use admission::observation_period_hint;
mod alias_expansion;
pub(super) use alias_expansion::observation_subject;
mod budget;
pub(super) use budget::{bounded_prefix, citation_prefix};
mod community;
mod currency;
#[cfg(feature = "eval-support")]
pub(crate) mod diagnostics;
mod experience;
pub(crate) mod filtering;
pub(crate) mod graph;
pub(crate) mod graph_reads;
pub(crate) mod graph_surprising;
mod lexical;
pub(super) use lexical::{
    DOUBLE_QUOTES, WORD_HYPHENS, has_ascii_digit, observation_literal_pattern,
    select_visible_observations, trim_observation_term,
};
mod logging;
mod params;
mod pipeline;
mod preview;
pub(super) use preview::PreviewTerms;
mod query_mode;
mod ranking;
mod reranking;
mod rescue;
mod scoring;
mod semantic;
mod temporal;
pub use temporal::{EvidenceWindow, WindowAxis};
mod triple;
mod types;
mod views;

use experience::{RecentExperienceRequest, append_recent_experience_items};
use logging::{summarize_retrieval_tiers, supplemental_experience_count};
use params::DefaultContextParams;
use pipeline::assemble_default_context;
use views::{build_facets_view, build_map_view, build_wake_up_view};

/// Whether an assembled item's id names a real fact record that
/// can carry access heat.
///
/// Several view modes synthesise items under a non-fact id
/// (`episode_fallback:`, `facet:`, `map:`). Those have no fact
/// record to update, and the fact-scoped access writer refuses
/// them, so attempting one is a validation refusal rather than a
/// failure. This predicate is the single place that decision is
/// made, so it is named and tested rather than inlined in the loop.
pub(crate) fn is_fact_access_trackable(fact_id: &str) -> bool {
    fact_id.starts_with("fact:")
}

/// Records fact access for each item, logging errors without failing the operation.
async fn track_fact_accesses(
    ctx: &RetrievalContext,
    items: &[AssembledContextItem],
    access: &AccessPayload,
) {
    let record = async |item: Option<&AssembledContextItem>| {
        if let Some(item) = item
            && is_fact_access_trackable(&item.fact_id)
            && let Err(err) = ctx.record_fact_access(&item.fact_id, 1).await
        {
            ctx.logger.log(
                log_event(
                    "assemble_context.access_track_error",
                    json!({}),
                    json!({"error_code": err.code()}),
                    Some(access),
                    None,
                    None,
                ),
                err.log_level(),
            );
        }
    };
    // Each wave is owned and awaited by this read: no detached telemetry or
    // unbounded fan-out. Repeated identities retain their sequential ordering.
    for wave in items.chunks(4) {
        let repeated = wave.iter().enumerate().any(|(index, item)| {
            wave[..index]
                .iter()
                .any(|previous| previous.fact_id == item.fact_id)
        });
        if repeated {
            for item in wave {
                record(Some(item)).await;
            }
        } else {
            tokio::join!(
                record(wave.first()),
                record(wave.get(1)),
                record(wave.get(2)),
                record(wave.get(3))
            );
        }
    }
}

/// Enters the retrieval seam for one context assembly.
pub async fn assemble_context(
    ctx: &AssembleContextDeps,
    request: AssembleContextRequest,
) -> Result<Vec<AssembledContextItem>, MemoryError> {
    let access = AccessPayload::from_payload(request.access.clone());
    let command = crate::memory::api::RecallCommand {
        query: request.query.clone(),
        budget: request.budget,
        caller_id: access.and_then(|payload| payload.caller_id),
    };
    crate::memory::api::recall_context(
        &RetrievalPort {
            ctx,
            request,
            #[cfg(feature = "eval-support")]
            trace: None,
        },
        &crate::memory::retrieval_deps::RateLimitDeps {
            rate_limiter: &ctx.rate_limiter,
        },
        &command,
    )
    .await
}

/// Enters the conservative revision-bounded read path. This path intentionally
/// reports partial completeness because selectors without revisioned state are
/// withheld rather than mixed into a historical snapshot.
pub async fn assemble_context_temporal(
    ctx: &AssembleContextDeps,
    request: AssembleContextRequest,
    temporal: crate::models::TemporalContextQuery,
) -> Result<crate::models::ContextAssemblyResult, crate::error::MemoryError> {
    let command = crate::memory::api::TemporalRecallCommand { request, temporal };
    crate::memory::api::recall_temporal_context(
        &TemporalRetrievalPort { ctx },
        &crate::memory::retrieval_deps::RateLimitDeps {
            rate_limiter: &ctx.rate_limiter,
        },
        &command,
    )
    .await
}

/// Adapts the multi-tier retrieval pipeline to the memory-owned
/// recall port.
///
/// The port is the seam: the entry point above only charges the
/// access policy, and everything below runs against the
/// already-narrowed retrieval dependencies.
struct RetrievalPort<'a> {
    ctx: &'a AssembleContextDeps,
    request: AssembleContextRequest,
    #[cfg(feature = "eval-support")]
    trace: diagnostics::EvidenceRecorder<'a>,
}

#[async_trait::async_trait]
impl crate::memory::api::ContextRetrievalPort for RetrievalPort<'_> {
    async fn retrieve(
        &self,
        _command: &crate::memory::api::RecallCommand,
    ) -> Result<Vec<AssembledContextItem>, MemoryError> {
        let mut items = assemble_context_inner(
            self.ctx,
            self.request.clone(),
            #[cfg(feature = "eval-support")]
            self.trace,
        )
        .await?;
        #[cfg(feature = "eval-support")]
        diagnostics::record(self.trace, "selected_pre_packaging", &items);
        budget::bound_context_evidence(&mut items, &self.request);
        #[cfg(feature = "eval-support")]
        diagnostics::record(self.trace, "packed_context", &items);
        Ok(items)
    }
}

#[cfg(feature = "eval-support")]
pub(crate) async fn assemble_context_recording_evidence(
    ctx: &AssembleContextDeps,
    request: AssembleContextRequest,
    capture: &diagnostics::ContextEvidenceCapture,
) -> Result<diagnostics::ContextEvidence, MemoryError> {
    let trace = &capture.recorder;
    let source_episode = capture.begin()?;
    let access = AccessPayload::from_payload(request.access.clone());
    let source_rows = ctx
        .episode_context_store()
        .select_episode_by_id(&source_episode)
        .await?;
    let formation = source_rows
        .into_iter()
        .filter(|row| {
            access
                .as_ref()
                .is_none_or(|access| filtering::episode_record_allowed(row, access))
        })
        .filter_map(|row| {
            let content = row.get("content")?.as_str()?;
            serde_json::from_value::<AssembledContextItem>(json!({
            "fact_id": "", "content": content, "quote": content,
            "source_episode": source_episode, "confidence": 1.0,
            "provenance": {"diagnostic_boundary":"persisted_source_episode"},
            "rationale": "Persisted source carrier; atomic extraction completeness is unobserved"
        })).ok()
        })
        .collect::<Vec<_>>();
    diagnostics::record(Some(trace), "formation", &formation);
    let command = crate::memory::api::RecallCommand {
        query: request.query.clone(),
        budget: request.budget,
        caller_id: access.and_then(|payload| payload.caller_id),
    };
    let items = crate::memory::api::recall_context(
        &RetrievalPort {
            ctx,
            request,
            trace: Some(trace),
        },
        &crate::memory::retrieval_deps::RateLimitDeps {
            rate_limiter: &ctx.rate_limiter,
        },
        &command,
    )
    .await?;
    Ok(diagnostics::ContextEvidence {
        stages: capture.stages()?,
        items,
    })
}

struct TemporalRetrievalPort<'a> {
    ctx: &'a AssembleContextDeps,
}

#[async_trait::async_trait]
impl crate::memory::api::TemporalContextRetrievalPort for TemporalRetrievalPort<'_> {
    async fn retrieve_temporal(
        &self,
        request: &AssembleContextRequest,
        temporal: crate::models::TemporalContextQuery,
    ) -> Result<crate::models::ContextAssemblyResult, crate::error::MemoryError> {
        let mut result =
            pipeline::assemble_revision_bounded_context(self.ctx, request, temporal).await?;
        budget::bound_context_evidence(&mut result.items, request);
        Ok(result)
    }
}

/// Assembles context after the outer service adapter has entered the
/// retrieval seam.
///
/// Orchestrates: parameter preparation → cache check → view-mode dispatch
/// (facets / wake_up / map / default multi-tier) → experience append →
/// cache store → query log. All logic is delegated to `pipeline` and `views`.
async fn assemble_context_inner(
    ctx: &RetrievalContext,
    request: AssembleContextRequest,
    #[cfg(feature = "eval-support")] trace: diagnostics::EvidenceRecorder<'_>,
) -> Result<Vec<AssembledContextItem>, MemoryError> {
    let started_at = Instant::now();
    let access = AccessPayload::from_payload(request.access.clone());

    pipeline::log_context_start(ctx, &request, access.as_ref());
    let params = pipeline::prepare_context_params(ctx, &request, access).await?;

    let query_log_diagnostics = logging::QueryLogDiagnostics {
        resolved_view_mode: params.resolved_view_mode_opt.as_deref(),
        query_flags: &params.query_flags.as_labels(),
    };

    // --- Cache check ---
    let cache_generation = match pipeline::check_cache(ctx, &params.cache_key).await {
        crate::platform::context_cache::ContextCacheLookup::Hit(mut cached) => {
            ctx.episode_context_store()
                .retain_recall_sources(&mut cached, &params.access, None, |item| {
                    &item.source_episode
                })
                .await?;
            #[cfg(feature = "eval-support")]
            diagnostics::record_phase(trace, "access_heat.started");
            track_fact_accesses(ctx, &cached, &params.access).await;
            #[cfg(feature = "eval-support")]
            diagnostics::record_phase(trace, "access_heat.settled");

            ctx.logger.log(
                log_event(
                    "assemble_context.cache_hit",
                    json!({
                        "namespace": params.namespace,
                        "query_chars": request.query.chars().count()
                    }),
                    json!({"count": cached.len()}),
                    Some(&params.access),
                    None,
                    None,
                ),
                LogLevel::Debug,
            );

            let latency_ms = started_at.elapsed().as_secs_f64() * 1000.0;
            logging::maybe_record_query_log(
                ctx,
                &request,
                &cached,
                true,
                latency_ms,
                &params.access,
                &query_log_diagnostics,
            )
            .await;
            return Ok(cached);
        }
        crate::platform::context_cache::ContextCacheLookup::Miss(generation) => generation,
    };

    ctx.logger.log(
        log_event(
            "assemble_context.cache_miss",
            json!({
                "namespace": params.namespace,
                "query_chars": request.query.chars().count(),
                "budget": request.budget
            }),
            json!({"status": "computing"}),
            Some(&params.access),
            None,
            None,
        ),
        LogLevel::Trace,
    );

    ctx.logger.log(
        log_event(
            "assemble_context.features",
            json!({
                "namespace": params.namespace,
                "query_chars": request.query.chars().count(),
                "budget": request.budget,
                "resolved_view_mode": params.resolved_view_mode_opt,
                "fact_type_count": params.fact_types.len(),
                "window_start": request.window_start.map(normalize_dt),
                "window_end": request.window_end.map(normalize_dt),
                "query_logging_enabled": ctx.is_query_logging_enabled(),
            }),
            json!({}),
            Some(&params.access),
            None,
            None,
        ),
        LogLevel::Debug,
    );

    // --- View-mode dispatch ---
    let mut results: Vec<AssembledContextItem> = match params.resolved_view_mode_opt.as_deref() {
        Some("facets") => {
            build_facets_view(ctx, params.cutoff, request.budget, &params.access).await?
        }
        Some("wake_up") => {
            build_wake_up_view(
                ctx,
                views::FactFilterParams {
                    cutoff: params.cutoff,
                    fact_types: &params.fact_types,
                    access: &params.access,
                },
                request.budget,
                crate::memory::retrieval::fact_decayed_confidence,
                normalize_dt,
            )
            .await?
        }
        Some("map") => build_map_view(ctx, params.cutoff, request.budget, normalize_dt).await?,
        _ => {
            let query_opt = if params.cleaned_query.is_empty() {
                None
            } else {
                Some(params.cleaned_query.as_str())
            };
            let raw_query_opt = if request.query.trim().is_empty() {
                None
            } else {
                Some(request.query.as_str())
            };
            assemble_default_context(
                ctx,
                DefaultContextParams {
                    namespace: &params.namespace,
                    cutoff_iso: &params.cutoff_iso,
                    cutoff: params.cutoff,
                    raw_query_opt,
                    query_opt,
                    query_terms: &params.query_terms,
                    fact_types: &params.fact_types,
                    budget: request.budget,
                    window_start: request.window_start,
                    window_end: request.window_end,
                    resolved_view_mode: params.resolved_view_mode_opt.as_deref(),
                    query_flags: &params.query_flags,
                    access: &params.access,
                },
                #[cfg(feature = "eval-support")]
                trace,
            )
            .await?
        }
    };

    // --- Append recent experience for browse-like queries ---
    if params.resolved_view_mode_opt.as_deref() != Some("facets")
        && params.resolved_view_mode_opt.as_deref() != Some("wake_up")
        && params.resolved_view_mode_opt.as_deref() != Some("map")
        && request.query.trim().is_empty()
    {
        let appended = append_recent_experience_items(
            &mut results,
            ctx,
            RecentExperienceRequest {
                cutoff: params.cutoff,
                access: &params.access,
                budget: request.budget,
                fact_types: &params.fact_types,
            },
        )
        .await?;

        if appended > 0 {
            ctx.logger.log(
                log_event(
                    "assemble_context.experience_appended",
                    json!({
                        "namespace": params.namespace,
                        "query_chars": request.query.chars().count()
                    }),
                    json!({"count": appended}),
                    Some(&params.access),
                    None,
                    None,
                ),
                LogLevel::Trace,
            );
        }
    }

    ctx.episode_context_store()
        .retain_recall_sources(&mut results, &params.access, None, |item| {
            &item.source_episode
        })
        .await?;
    let timeline_mode = params.resolved_view_mode_opt.as_deref() == Some("timeline")
        || (params.resolved_view_mode_opt.is_none() && params.query_flags.wants_timeline);
    results = reranking::filter_items(
        ctx,
        &request.query,
        results,
        request.budget.max(1) as usize,
        timeline_mode,
    )
    .await?;
    let duplicate_groups = attach_reconciliation(
        ctx,
        &mut results,
        params.cutoff,
        params.access.allowed_tags.clone(),
    )
    .await?;
    results = ranking::deduplicate_admitted_view(results, &duplicate_groups);
    if !timeline_mode {
        // Post-assembly, before the cache: a cached list must carry the reorder
        // already, because a cache hit returns before any post-processing.
        results = ranking::demote_superseded(ranking::DemoteSupersededRequest { items: &results });
    }

    // --- Results logging, access tracking, cache store ---
    ctx.logger.log(
        log_event(
            "assemble_context.results",
            json!({
                "namespace": params.namespace,
                "query_chars": request.query.chars().count(),
                "view_mode": params.resolved_view_mode_opt,
            }),
            json!({
                "count": results.len(),
                "retrieval_tiers": summarize_retrieval_tiers(&results),
                "supplemental_experience": supplemental_experience_count(&results),
            }),
            Some(&params.access),
            None,
            None,
        ),
        LogLevel::Trace,
    );

    #[cfg(feature = "eval-support")]
    diagnostics::record_phase(trace, "access_heat.started");
    track_fact_accesses(ctx, &results, &params.access).await;
    #[cfg(feature = "eval-support")]
    diagnostics::record_phase(trace, "access_heat.settled");
    let cache_insert =
        pipeline::store_cache(ctx, cache_generation, params.cache_key.clone(), &results).await;
    let cache_status = match cache_insert {
        crate::platform::context_cache::CacheInsertOutcome::Stored => "stored",
        crate::platform::context_cache::CacheInsertOutcome::Oversized => "oversized",
        crate::platform::context_cache::CacheInsertOutcome::StaleGeneration => "stale_generation",
    };

    ctx.logger.log(
        log_event(
            "assemble_context.cache_set",
            json!({
                "namespace": params.namespace,
                "query_chars": request.query.chars().count(),
                "budget": request.budget
            }),
            json!({"count": results.len(), "status": cache_status}),
            Some(&params.access),
            None,
            None,
        ),
        LogLevel::Trace,
    );

    let latency_ms = started_at.elapsed().as_secs_f64() * 1000.0;
    logging::maybe_record_query_log(
        ctx,
        &request,
        &results,
        false,
        latency_ms,
        &params.access,
        &query_log_diagnostics,
    )
    .await;

    Ok(results)
}

/// Attach the claim relations of each assembled fact to its item.
///
/// One read for the whole pack — a per-item call would be N queries on the hot
/// path — and it runs *before* `pipeline::store_cache`, because the cache
/// stores `Vec<AssembledContextItem>`: items cached without relations would be
/// served with `reconciliation: None` forever.
///
/// Facts with no relations are left untouched rather than set to `Some(empty)`,
/// so `None` keeps meaning "this fact participates in nothing".
///
/// **A failed read fails the assembly.** This is deliberately asymmetric with
/// the steps beside it: `track_fact_accesses` and `store_cache` are best-effort
/// because losing them costs telemetry or a cache entry. Losing this read would
/// silently downgrade a disclosed pack to an undisclosed one, and at the
/// `evidence` stage the caller believes disclosure was served. Failing loudly
/// is the smaller error.
async fn attach_reconciliation(
    ctx: &RetrievalContext,
    items: &mut [AssembledContextItem],
    cutoff: chrono::DateTime<chrono::Utc>,
    policy_tags: Option<Vec<String>>,
) -> Result<Vec<std::collections::BTreeSet<String>>, MemoryError> {
    // Dedup on the borrow, not on a fresh `FactId` per item: this runs on
    // every cache miss, and allocating one String per element to discover an
    // id is already in the set is pure waste. One allocation per *distinct*
    // fact is the floor.
    let mut seen = std::collections::HashSet::new();
    let fact_ids: Vec<crate::models::FactId> = items
        .iter()
        .map(|item| item.fact_id.as_str())
        .filter(|id| seen.insert(*id))
        .map(crate::models::FactId::from)
        .collect();

    if fact_ids.is_empty() {
        return Ok(Vec::new());
    }

    let temporal = crate::knowledge::api::temporal_relations(
        &*ctx.relation_read,
        crate::knowledge::api::TemporalRelationsQuery {
            fact_ids: fact_ids.clone(),
            known_revision: None,
            cutoff,
            policy_tags,
            counterpart_limit: crate::knowledge::api::TEMPORAL_RELATION_MAX_COUNTERPARTS,
            max_relation_depth: 1,
        },
    )
    .await?;
    let read = crate::knowledge::api::visible_temporal_relations_for_facts(&temporal, &fact_ids);
    let duplicate_groups = crate::knowledge::api::duplicate_fact_groups(&read);
    if read.relations.is_empty() {
        return Ok(duplicate_groups);
    }

    let by_fact = crate::knowledge::api::reconciliation_metadata_by_fact(&read);
    if by_fact.is_empty() {
        return Ok(duplicate_groups);
    }

    for item in items.iter_mut() {
        if let Some(metadata) = by_fact.get(&item.fact_id) {
            item.reconciliation = Some(metadata.clone());
        }
    }

    Ok(duplicate_groups)
}

#[cfg(test)]
mod source_profile_tests;

#[cfg(test)]
mod tests;
