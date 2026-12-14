mod channels;
mod historical;
mod source_answers;

use channels::{rank_fact_channels, retrieve_fact_channels};
pub(super) use historical::assemble_revision_bounded_context;
use source_answers::append_source_answers;

use super::budget::{collect_episode_fallback_items, should_prefer_episode_content};
use super::params::DefaultContextParams;
use super::query_mode;
use super::ranking::{
    apply_time_window, select_ranked_context_facts, sort_ranked_context_facts_for_timeline,
};
use super::rescue::{
    build_episode_rescue_log_result, maybe_append_first_person_episode_item,
    maybe_append_first_person_ranked_fact_item,
};
use super::scoring::{ranked_fact_to_item, selected_fact_matched_terms};
use super::temporal::infer_temporal_window;
use super::types::RankedContextFact;
use crate::error::MemoryError;
use crate::logging::LogLevel;
use crate::memory::retrieval::RetrievalContext;
use crate::models::{AccessPayload, AssembleContextRequest, AssembledContextItem};
use crate::platform::context_cache::{CacheGeneration, CacheInsertOutcome, ContextCacheLookup};
use crate::platform::context_cache_key::{CacheCutoff, CacheKey, CacheView};
use crate::platform::log_event::log_event;
use chrono::{DateTime, Utc};
use serde_json::json;
use std::collections::HashSet;

const DIRECT_RETRIEVAL_CANDIDATE_FLOOR: i32 = 5;

fn retrieval_candidate_limit(service: &RetrievalContext, response_budget: i32) -> i32 {
    super::reranking::candidate_pool_limit(
        response_budget.max(1) as usize,
        service.embedding_provider.reranking_signature().is_some(),
    )
    .max(DIRECT_RETRIEVAL_CANDIDATE_FLOOR as usize)
    .min(i32::MAX as usize) as i32
}

// ─── Parameter preparation and cache operations ──────────────────────────

/// Prepared parameters for context assembly, extracted from the request
/// and access payload. Avoids re-parsing in the main orchestrator.
pub(super) struct PreparedContextParams {
    pub access: AccessPayload,
    pub namespace: String,
    pub cutoff: DateTime<Utc>,
    pub cutoff_iso: String,
    pub cleaned_query: String,
    pub fact_types: Vec<String>,
    pub query_terms: Vec<String>,
    pub resolved_view_mode_opt: Option<String>,
    pub query_flags: super::query_mode::QueryFlags,
    pub cache_key: CacheKey,
}

/// Parses the request and prepares all parameters needed for context assembly.
pub(super) async fn prepare_context_params(
    service: &RetrievalContext,
    request: &AssembleContextRequest,
    access_opt: Option<AccessPayload>,
) -> Result<PreparedContextParams, MemoryError> {
    let cutoff = request.as_of.unwrap_or_else(crate::shared::temporal::now);
    let cache_cutoff = match request.as_of {
        Some(cutoff) => CacheCutoff::HistoricalExact(cutoff),
        None => CacheCutoff::CurrentBucket(cutoff),
    };
    let access = access_opt.unwrap_or(AccessPayload {
        allowed_tags: None,
        caller_id: None,
        session_vars: None,
        transport: None,
        content_type: None,
    });

    let namespace = service.active_namespace.clone();
    let cutoff_iso = crate::shared::temporal::normalize_dt(cutoff);
    let search_surface = super::query_mode::lexical_search_surface(&request.query);
    let cleaned_query = crate::shared::search::preprocess_search_query(&search_surface);

    let requested_view_mode = request
        .view_mode
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let fact_types = request
        .fact_types
        .iter()
        .filter_map(|fact_type| {
            let trimmed = fact_type.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        })
        .collect::<Vec<_>>();
    let query_terms = if cleaned_query.is_empty() {
        Vec::new()
    } else {
        crate::shared::search::search_query_terms(&cleaned_query)
    };
    let raw_query_opt = if request.query.trim().is_empty() {
        None
    } else {
        Some(request.query.as_str())
    };
    let (resolved_view_mode, query_flags) = query_mode::resolve_view_mode(
        requested_view_mode.as_deref(),
        raw_query_opt,
        &query_terms,
        cutoff,
    );
    let resolved_view_mode_opt = resolved_view_mode.as_option_str().map(str::to_string);
    let mut cache_key = CacheKey::new(
        &request.query,
        cache_cutoff,
        request.budget,
        &request.fact_types,
        CacheView::new_with_cutoff(
            resolved_view_mode.as_option_str(),
            request.window_start,
            request.window_end,
            cache_cutoff,
        ),
        access.allowed_tags.clone(),
    );

    // A withdrawal can commit through a different process or adapter.
    cache_key.knowledge_revision = service.knowledge_store().latest_revision().await?;
    Ok(PreparedContextParams {
        access,
        namespace,
        cutoff,
        cutoff_iso,
        cleaned_query,
        fact_types,
        query_terms,
        resolved_view_mode_opt,
        query_flags,
        cache_key,
    })
}

/// Checks the context cache for a hit. Returns cached items if found.
pub(super) async fn check_cache(
    service: &RetrievalContext,
    cache_key: &CacheKey,
) -> ContextCacheLookup {
    let mut cache = service.context_cache.write().await;
    cache.lookup(cache_key)
}

/// Stores results in the context cache.
pub(super) async fn store_cache(
    service: &RetrievalContext,
    generation: CacheGeneration,
    cache_key: CacheKey,
    results: &[AssembledContextItem],
) -> CacheInsertOutcome {
    let mut cache = service.context_cache.write().await;
    cache.insert(generation, cache_key, results)
}

/// Logs the start of context assembly.
pub(super) fn log_context_start(
    service: &RetrievalContext,
    request: &AssembleContextRequest,
    access: Option<&AccessPayload>,
) {
    service.logger.log(
        log_event(
            "assemble_context.start",
            json!({
                "query_chars": request.query.chars().count(),
                "budget": request.budget
            }),
            json!({}),
            access,
            None,
            None,
        ),
        LogLevel::Info,
    );
}

/// Executes the full multi-tier retrieval pipeline for the default (non-view-mode) path.
///
/// Tiers: lexical BM25 → temporal → alias expansion → experience → community → semantic ANN.
/// Falls back to episode search if no facts match.
/// The tier-fallback outcome for the default context pipeline.
///
/// When the episode-content rescue tier and the ranked-fact tiers compete for
/// the response, this records which side wins. `assemble_default_context`
/// returns episode items on [`FallbackDecision::UseEpisodes`] and otherwise
/// builds the response from the ranked facts (with episodes appended only when
/// they earn a slot via the first-person heuristics).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FallbackDecision {
    /// Episode content replaces the ranked-fact tiers.
    UseEpisodes,
    /// Ranked facts win; episode content may still be appended opportunistically.
    UseRanked,
}

/// Strategy object for the episode-rescue tier fallback.
///
/// Encapsulates the decision `assemble_default_context` makes when the
/// episode-content tier should replace the ranked-fact tiers. The episode pack
/// must preserve every query term represented by the selected fact pack;
/// comparable same-model reranker evidence or stronger lexical coverage then
/// decides the winner (see [`super::budget::should_prefer_episode_content`]).
/// The companion decision — ranking produced nothing for a query — is guarded
/// in the pipeline before selection; both branches of the fallback are covered
/// by this strategy's unit tests.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct EpisodeFallbackStrategy;

impl EpisodeFallbackStrategy {
    /// Decides whether episode content should replace the ranked facts.
    pub(super) fn decide(
        &self,
        selected_ranked: &[RankedContextFact],
        episode_fallback_items: &[AssembledContextItem],
        query_terms: &[String],
    ) -> FallbackDecision {
        if should_prefer_episode_content(selected_ranked, episode_fallback_items, query_terms) {
            FallbackDecision::UseEpisodes
        } else {
            FallbackDecision::UseRanked
        }
    }
}

pub(super) async fn assemble_default_context(
    service: &RetrievalContext,
    params: DefaultContextParams<'_>,
    #[cfg(feature = "eval-support")] trace: super::diagnostics::EvidenceRecorder<'_>,
) -> Result<Vec<AssembledContextItem>, MemoryError> {
    let channels = retrieve_fact_channels(
        service,
        &params,
        #[cfg(feature = "eval-support")]
        trace,
    )
    .await?;
    #[cfg(feature = "eval-support")]
    super::diagnostics::record_phase(trace, "channels.completed");
    let subjects = super::alias_expansion::resolve_entity_subject(
        service,
        params.raw_query_opt.unwrap_or_default(),
    )
    .await?;
    #[cfg(feature = "eval-support")]
    super::diagnostics::record_phase(trace, "subject.resolved");
    let mut query_evidence = super::admission::build_query_evidence(
        params.raw_query_opt,
        subjects.bare_entity_ids.clone(),
        &subjects.mentioned_names,
        params.query_flags,
    );
    if !query_evidence.resolved_entity_ids.is_empty()
        && query_evidence.intent == super::admission::AdmissionIntent::Content
    {
        query_evidence.intent = super::admission::AdmissionIntent::Entity;
    }
    if query_evidence.intent == super::admission::AdmissionIntent::Content {
        // A mentioned person's name identifies the subject, but does not
        // supply evidence for the attribute asked about that person.
        let subject_terms = subjects
            .mentioned_names
            .iter()
            .flat_map(|name| crate::shared::search::search_query_terms(name))
            .collect::<HashSet<_>>();
        query_evidence
            .content_terms
            .retain(|term| !subject_terms.contains(term));
    }
    query_evidence.repeated_topics = super::experience::repeated_topic_evidence_for_query(
        &query_evidence,
        &channels.direct_facts,
    );
    #[cfg(feature = "eval-support")]
    super::diagnostics::record_phase(trace, "topics.completed");
    let mut ranked = rank_fact_channels(service, &params, channels).await?;
    service
        .episode_context_store()
        .retain_recall_sources(&mut ranked, params.access, None, |candidate| {
            &candidate.fact.source_episode
        })
        .await?;
    #[cfg(feature = "eval-support")]
    super::diagnostics::record_phase(trace, "fusion.completed");
    #[cfg(feature = "eval-support")]
    super::diagnostics::record_ranked(trace, "ranked_fact_candidates", &ranked, params.cutoff);
    let explicit_subject_scoped_query = !query_evidence.subject_terms.is_empty()
        && query_evidence
            .content_terms
            .iter()
            .any(|term| !query_evidence.subject_terms.contains(term));
    let ranked = match (params.raw_query_opt, explicit_subject_scoped_query) {
        (Some(query), true) => ranked
            .into_iter()
            .filter(|candidate| {
                let relationship_neighbor = query_evidence.intent
                    == super::admission::AdmissionIntent::Relationship
                    && candidate.graph_trace.is_some();
                relationship_neighbor
                    || super::admission::candidate_matches_explicit_query_subject(
                        query,
                        &candidate.fact.content,
                    )
            })
            .collect(),
        _ => ranked,
    };
    let admission_policy = super::admission::AdmissionPolicy::new(
        service.embedding_service.embedding_similarity_threshold(),
        params.cutoff,
        params.access,
    );
    #[cfg(feature = "eval-support")]
    super::diagnostics::record_ranked(
        trace,
        "subject_scoped_fact_candidates",
        &ranked,
        params.cutoff,
    );
    let ranked = super::admission::admit_ranked_candidates(
        &query_evidence,
        ranked,
        &admission_policy,
        #[cfg(feature = "eval-support")]
        trace,
    );
    #[cfg(feature = "eval-support")]
    super::diagnostics::record_ranked(trace, "admitted_fact_candidates", &ranked, params.cutoff);
    let ranked: Vec<RankedContextFact> = ranked
        .into_iter()
        .take(retrieval_candidate_limit(service, params.budget) as usize)
        .collect();
    #[cfg(feature = "eval-support")]
    super::diagnostics::record_phase(trace, "admission.completed");
    #[cfg(feature = "eval-support")]
    super::diagnostics::record_ranked(trace, "bounded_fact_candidates", &ranked, params.cutoff);
    // A source episode can be a useful discourse anchor even when its
    // standalone text is a weak answer to the query. Preserve anchors after
    // evidence admission but before the cross-encoder prunes candidates; the
    // source-question resolver still requires a matching question, a unique
    // adjacent turn, access/time eligibility, and a matching speaker.
    let source_question_candidates = ranked
        .iter()
        .map(|candidate| candidate.fact.source_episode.clone())
        .collect::<Vec<_>>();
    let ranked = super::reranking::filter_candidates(service, &params, ranked).await?;
    let current_query = query_evidence.intent == super::admission::AdmissionIntent::Current;
    let ranked = project_current_candidates(service, &params, &query_evidence, ranked).await?;
    let selection = select_context_facts(
        service,
        &params,
        ranked,
        current_query,
        &subjects,
        #[cfg(feature = "eval-support")]
        trace,
    )
    .await?;
    #[cfg(feature = "eval-support")]
    super::diagnostics::record_phase(trace, "selection.completed");
    let mut source_question_candidates = source_question_candidates;
    for episode_id in &selection.episode_fallback_source_anchors {
        if !source_question_candidates.contains(episode_id) {
            source_question_candidates.push(episode_id.clone());
        }
    }
    let selected = finalize_with_first_person_appenders(&params, selection).await?;
    append_source_answers(
        service,
        &params,
        current_query,
        &source_question_candidates,
        selected,
    )
    .await
}

async fn project_current_candidates(
    service: &RetrievalContext,
    params: &DefaultContextParams<'_>,
    query: &super::admission::QueryEvidence,
    ranked: Vec<RankedContextFact>,
) -> Result<Vec<RankedContextFact>, MemoryError> {
    if query.intent != super::admission::AdmissionIntent::Current || ranked.is_empty() {
        return Ok(ranked);
    }

    let fact_ids = ranked
        .iter()
        .map(|candidate| crate::models::FactId::from(candidate.fact.fact_id.as_str()))
        .collect::<Vec<_>>();
    let relations = crate::knowledge::api::temporal_relations(
        &*service.relation_read,
        crate::knowledge::api::TemporalRelationsQuery {
            fact_ids: fact_ids.clone(),
            known_revision: None,
            cutoff: params.cutoff,
            policy_tags: params.access.allowed_tags.clone(),
            counterpart_limit: crate::knowledge::api::TEMPORAL_RELATION_MAX_COUNTERPARTS,
            max_relation_depth: crate::knowledge::api::TEMPORAL_RELATION_MAX_DEPTH,
        },
    )
    .await?;
    let projection = super::currency::project_current_candidates(query, &fact_ids, &relations);
    let current_ids = projection
        .fact_ids
        .iter()
        .map(ToString::to_string)
        .collect::<HashSet<_>>();
    let retained = ranked
        .into_iter()
        .filter(|candidate| current_ids.contains(&candidate.fact.fact_id))
        .collect::<Vec<_>>();

    if projection.currency_unknown {
        service.logger.log(
            log_event(
                "assemble_context.current_projection",
                json!({"namespace": params.namespace}),
                json!({
                    "currency": "unknown",
                    "retained_candidates": retained.len(),
                    "truncated": relations.truncated,
                }),
                Some(params.access),
                None,
                None,
            ),
            LogLevel::Debug,
        );
    }

    Ok(retained)
}

/// The ranked + selected output of the selection phase
/// (Task 14, step 1). `selected` is the budgeted list that
/// survives timeline/relevance selection;
/// `episode_fallback_items` is the empty-fact rescue list
/// that the orchestrator appends or substitutes. The clone
/// of the pre-selection ranked list lives in
/// `ranked_candidates` so the first-person appender can
/// reference facts that did not survive selection.
struct SelectedContext {
    selected: Vec<RankedContextFact>,
    ranked_candidates: Vec<RankedContextFact>,
    episode_fallback_items: Vec<AssembledContextItem>,
    episode_fallback_source_anchors: Vec<String>,
    prefer_episode_content: bool,
}

/// Phase 3: timeline/relevance selection, episode-fallback
/// decision, and the rescue log. Returns the
/// pre-selection clone alongside the selected list so
/// the first-person appender can reference dropped facts.
async fn select_context_facts(
    service: &RetrievalContext,
    params: &DefaultContextParams<'_>,
    mut ranked_facts: Vec<RankedContextFact>,
    current_query: bool,
    subjects: &super::alias_expansion::ResolvedQuerySubjects,
    #[cfg(feature = "eval-support")] trace: super::diagnostics::EvidenceRecorder<'_>,
) -> Result<SelectedContext, MemoryError> {
    let timeline_mode = params.resolved_view_mode == Some("timeline")
        || (params.resolved_view_mode.is_none() && params.query_flags.wants_timeline);
    // Episodic fallback has no fact-level reconciliation identity. It cannot
    // prove that a statement remains current, so it must not bypass the
    // relation projection for a current-intent query.
    let (episode_fallback_items, episode_fallback_source_anchors) = if current_query {
        (Vec::new(), Vec::new())
    } else if let Some(query) = params.query_opt {
        let items = collect_episode_fallback_items(
            service,
            params,
            query,
            subjects,
            #[cfg(feature = "eval-support")]
            trace,
        )
        .await?;
        #[cfg(feature = "eval-support")]
        super::diagnostics::record(trace, "episode_candidates", &items);
        let mut seen_source_anchors = HashSet::new();
        let source_anchors = items
            .iter()
            .filter(|item| {
                item.provenance
                    .get("source_context")
                    .is_some_and(serde_json::Value::is_object)
            })
            .map(|item| item.source_episode.clone())
            .filter(|episode_id| {
                !episode_id.is_empty() && seen_source_anchors.insert(episode_id.clone())
            })
            .collect::<Vec<_>>();
        let filtered = super::reranking::filter_items(
            service,
            params.raw_query_opt.unwrap_or(query),
            items,
            params.budget.max(1) as usize,
            timeline_mode,
        )
        .await?;
        (filtered, source_anchors)
    } else {
        (Vec::new(), Vec::new())
    };

    if ranked_facts.is_empty() {
        if params.query_opt.is_some() {
            return Ok(SelectedContext {
                selected: Vec::new(),
                ranked_candidates: Vec::new(),
                episode_fallback_items,
                episode_fallback_source_anchors,
                prefer_episode_content: false,
            });
        }
        return Ok(SelectedContext {
            selected: Vec::new(),
            ranked_candidates: Vec::new(),
            episode_fallback_items: Vec::new(),
            episode_fallback_source_anchors: Vec::new(),
            prefer_episode_content: false,
        });
    }

    apply_time_window(&mut ranked_facts, params.window_start, params.window_end);
    let ranked_candidates = ranked_facts.clone();
    let selected_ranked = if timeline_mode {
        sort_ranked_context_facts_for_timeline(&mut ranked_facts);
        ranked_facts
            .into_iter()
            .take(params.budget.max(1) as usize)
            .collect::<Vec<_>>()
    } else {
        let temporal_focus = params
            .query_opt
            .and_then(|query| infer_temporal_window(query, params.cutoff));
        select_ranked_context_facts(
            ranked_facts,
            params.budget.max(1) as usize,
            temporal_focus,
            params.query_terms.to_vec(),
        )
    };

    let strategy = EpisodeFallbackStrategy;
    let prefer_episode_content = strategy.decide(
        &selected_ranked,
        &episode_fallback_items,
        params.query_terms,
    ) == FallbackDecision::UseEpisodes;

    if params.query_opt.is_some() {
        use crate::logging::LogLevel;
        use serde_json::json;

        service.logger.log(
            log_event(
                "assemble_context.episode_rescue",
                json!({
                    "namespace": params.namespace,
                    "query_chars": params.query_opt.map(|query| query.chars().count())
                }),
                build_episode_rescue_log_result(
                    episode_fallback_items.len(),
                    selected_ranked.len(),
                    prefer_episode_content,
                ),
                Some(params.access),
                None,
                None,
            ),
            LogLevel::Debug,
        );
    }

    // When the fallback decision is to use episodes, the
    // selection phase still records what would have been
    // selected so the orchestrator can decide what to
    // return. The pre-selection clone is what the
    // first-person appender references, regardless of the
    // fallback decision.
    Ok(SelectedContext {
        selected: selected_ranked,
        ranked_candidates,
        episode_fallback_items,
        episode_fallback_source_anchors,
        prefer_episode_content,
    })
}

/// Phase 4: finalize. The orchestrator's second half is
/// preserved verbatim: serialize the selected ranked facts
/// into items, run the first-person appenders, and return
/// the result. The `prefer_episode_content` decision was
/// already logged in `select_context_facts`; the orchestrator
/// re-evaluates it here because the decision affects which
/// stream is returned.
async fn finalize_with_first_person_appenders(
    params: &DefaultContextParams<'_>,
    selection: SelectedContext,
) -> Result<Vec<AssembledContextItem>, MemoryError> {
    // The service handle is held for symmetry with the
    // other phase functions; future phases may need to
    // log through the same logger. The current phase does
    // not use it because the rescue log was emitted in
    // `select_context_facts`.
    let SelectedContext {
        selected: selected_ranked,
        ranked_candidates,
        episode_fallback_items,
        episode_fallback_source_anchors: _,
        prefer_episode_content,
    } = selection;

    if selected_ranked.is_empty() && !episode_fallback_items.is_empty() {
        // The ranked list was empty and the episode fallback
        // produced items; this is the "empty-fact episode
        // fallback" path. The selection phase already
        // captured the empty ranked list and the fallback
        // items; here we return the fallback list.
        return Ok(episode_fallback_items);
    }

    if selected_ranked.is_empty() {
        return Ok(Vec::new());
    }

    if prefer_episode_content {
        return Ok(episode_fallback_items);
    }

    let selected_terms = selected_fact_matched_terms(&selected_ranked, params.query_terms);
    let mut results = selected_ranked
        .into_iter()
        .map(|ranked| ranked_fact_to_item(ranked, params.cutoff, super::fact_decayed_confidence))
        .collect::<Vec<_>>();

    maybe_append_first_person_episode_item(
        &mut results,
        &episode_fallback_items,
        &selected_terms,
        params.raw_query_opt,
        params.query_terms,
        params.budget.max(1) as usize,
    );

    maybe_append_first_person_ranked_fact_item(
        &mut results,
        &ranked_candidates,
        params.raw_query_opt,
        params.query_terms,
        params.budget.max(1) as usize,
        params.cutoff,
    );

    Ok(results)
}

#[cfg(test)]
mod tests;
