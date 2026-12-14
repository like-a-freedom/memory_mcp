use super::super::alias_expansion::expand_query_with_aliases;
use super::super::community::{CollectCommunityFactsRequest, collect_community_facts};
use super::super::experience::{
    RecentExperienceRequest, collect_recent_experience_facts, expand_experience_query_terms,
};
use super::super::filtering::filter_facts_by_constraints;
use super::super::graph::{CollectGraphFactsRequest, collect_graph_facts};
use super::super::lexical::{FactQueryParams, select_fact_records_for_query};
use super::super::params::DefaultContextParams;
use super::super::ranking::{
    BuildRankedContextFactsRequest, RetrievalTier, build_ranked_context_facts,
};
use super::super::semantic::{CollectSemanticFactsRequest, collect_semantic_facts};
use super::super::temporal::{CollectTemporalFactsRequest, collect_temporal_facts};
use super::super::triple::collect_triple_facts;
use super::super::types::RankedContextFact;
use super::retrieval_candidate_limit;
use crate::error::MemoryError;
use crate::memory::retrieval::RetrievalContext;
use std::collections::HashSet;

/// The four fact channels produced by `retrieve_fact_channels`
/// (Task 14, step 1). The fields mirror the inputs
/// `build_ranked_context_facts` consumes; the
/// `direct_native_fact_ids` retains the actual native FTS identities so the
/// lexical/fallback union cannot manufacture native evidence.
pub(super) struct RetrievedFactChannels {
    pub(super) direct_facts: Vec<crate::models::Fact>,
    temporal_facts: Vec<crate::models::Fact>,
    expanded_facts: Vec<crate::models::Fact>,
    source_facts: Vec<crate::models::Fact>,
    graph_facts: Vec<crate::memory::retrieval::graph::GraphCandidate>,
    community_facts: Vec<super::super::types::CommunityFactCandidate>,
    semantic_facts: Vec<super::super::types::SemanticCandidate>,
    direct_native_fact_ids: HashSet<String>,
}

/// Phase 1: collect fact records from every retrieval channel.
/// The orchestrator's first half is preserved verbatim, just
/// hoisted into a function. The lexical, temporal, alias,
/// experience, triple, graph, community, and semantic
/// channels are populated here; semantic is excluded from
/// the direct-fact set so it does not double-count.
pub(super) async fn retrieve_fact_channels(
    service: &RetrievalContext,
    params: &DefaultContextParams<'_>,
    #[cfg(feature = "eval-support")] trace: super::super::diagnostics::EvidenceRecorder<'_>,
) -> Result<RetrievedFactChannels, MemoryError> {
    let candidate_limit = retrieval_candidate_limit(service, params.budget);
    let lexical_result = select_fact_records_for_query(
        service,
        FactQueryParams {
            cutoff_iso: params.cutoff_iso,
            query_opt: params.query_opt,
            limit: candidate_limit,
            fact_types: params.fact_types,
            #[cfg(feature = "eval-support")]
            trace,
        },
    )
    .await?;

    let direct_native_fact_ids = lexical_result.native_fact_ids;
    let mut direct_facts =
        filter_facts_by_constraints(lexical_result.records, params.access, params.fact_types);

    let mut expanded_facts = Vec::new();
    let mut source_facts = Vec::<crate::models::Fact>::new();
    let mut temporal_facts = Vec::new();
    let mut graph_facts = Vec::new();
    let mut community_facts = Vec::new();
    let mut semantic_facts = Vec::new();

    if let Some(query) = params.query_opt {
        temporal_facts = collect_temporal_facts(
            service,
            CollectTemporalFactsRequest {
                cutoff_iso: params.cutoff_iso,
                cutoff: params.cutoff,
                query,
                access: params.access,
                fact_types: params.fact_types,
                budget: candidate_limit,
            },
        )
        .await?;

        let expanded_queries = expand_query_with_aliases(service, query).await;
        let direct_fact_ids: HashSet<_> = direct_facts
            .iter()
            .chain(temporal_facts.iter())
            .map(|fact| fact.fact_id.clone())
            .collect();

        for expanded_query in &expanded_queries {
            if expanded_query == query {
                continue;
            }
            let extra_records = select_fact_records_for_query(
                service,
                FactQueryParams {
                    cutoff_iso: params.cutoff_iso,
                    query_opt: Some(expanded_query),
                    limit: candidate_limit,
                    fact_types: params.fact_types,
                    #[cfg(feature = "eval-support")]
                    trace,
                },
            )
            .await?;
            for fact in
                filter_facts_by_constraints(extra_records.records, params.access, params.fact_types)
            {
                if !direct_fact_ids.contains(&fact.fact_id) {
                    expanded_facts.push(fact);
                }
            }
        }
        let base_direct_ids: HashSet<_> = direct_facts
            .iter()
            .chain(temporal_facts.iter())
            .chain(expanded_facts.iter())
            .map(|fact| fact.fact_id.clone())
            .collect();

        let source_query_evidence = super::super::admission::build_query_evidence(
            Some(query),
            Vec::new(),
            &[],
            params.query_flags,
        );
        let mut source_episode_ids = Vec::new();
        let mut seen_source_episode_ids = HashSet::new();
        for fact in direct_facts
            .iter()
            .chain(temporal_facts.iter())
            .chain(expanded_facts.iter())
        {
            if super::super::admission::episode_candidate_is_admitted_at_reference_time(
                &source_query_evidence,
                &fact.content,
                Some(fact.t_valid),
            ) && seen_source_episode_ids.insert(fact.source_episode.clone())
            {
                source_episode_ids.push(fact.source_episode.clone());
            }
            if source_episode_ids.len() >= params.budget.max(1) as usize {
                break;
            }
        }
        for episode_id in source_episode_ids {
            let remaining = candidate_limit.saturating_sub(source_facts.len() as i32);
            if remaining <= 0 {
                break;
            }
            let sibling_records = service
                .graph_store
                .select_active_facts_by_episode(&episode_id, params.cutoff_iso, remaining)
                .await?;
            for sibling in
                filter_facts_by_constraints(sibling_records, params.access, params.fact_types)
            {
                if !base_direct_ids.contains(&sibling.fact_id)
                    && !source_facts
                        .iter()
                        .any(|fact| fact.fact_id == sibling.fact_id)
                {
                    source_facts.push(sibling);
                }
            }
        }

        let experience_query_terms =
            expand_experience_query_terms(params.query_terms, &direct_facts);
        let experience_topic_terms = experience_query_terms
            .iter()
            .filter(|term| !params.query_terms.contains(term))
            .cloned()
            .collect::<Vec<_>>();
        let mut experience_facts = collect_recent_experience_facts(
            service,
            RecentExperienceRequest {
                cutoff: params.cutoff,
                access: params.access,
                budget: candidate_limit,
                fact_types: params.fact_types,
            },
            &experience_query_terms,
            &experience_topic_terms,
            &base_direct_ids,
        )
        .await?;

        if !experience_topic_terms.is_empty() {
            let topical_floor = direct_facts
                .first()
                .map(|fact| fact.ft_score)
                .unwrap_or(0.0);
            for fact in &mut experience_facts {
                fact.ft_score = fact.ft_score.max(topical_floor + 1.0);
            }
        }

        // Triple-expanded facts: facts linked via matching triples.
        let triple_facts =
            collect_triple_facts(service, params.cutoff_iso, query, candidate_limit).await?;
        for fact in triple_facts {
            if !base_direct_ids.contains(&fact.fact_id) {
                expanded_facts.push(fact);
            }
        }

        direct_facts.extend(experience_facts);
        direct_facts.sort_by(|left, right| {
            right
                .ft_score
                .total_cmp(&left.ft_score)
                .then_with(|| right.t_valid.cmp(&left.t_valid))
                .then_with(|| left.fact_id.cmp(&right.fact_id))
        });

        let direct_fact_ids: HashSet<_> = direct_facts
            .iter()
            .chain(temporal_facts.iter())
            .chain(expanded_facts.iter())
            .chain(source_facts.iter())
            .map(|fact| fact.fact_id.clone())
            .collect();

        let graph_query_evidence = super::super::admission::build_query_evidence(
            Some(query),
            Vec::new(),
            &[],
            params.query_flags,
        );
        let admitted_graph_seeds =
            super::super::graph::admitted_graph_seed_facts(&graph_query_evidence, &direct_facts);

        graph_facts = collect_graph_facts(
            service,
            CollectGraphFactsRequest {
                cutoff_iso: params.cutoff_iso,
                raw_query: query,
                access: params.access,
                fact_types: params.fact_types,
                direct_fact_ids: &direct_fact_ids,
                lexical_facts: &admitted_graph_seeds,
                max_hops: params.query_flags.max_graph_hops(),
                budget: candidate_limit,
            },
        )
        .await?;

        // A lexical query can return a fact from one matching word even
        // though it does not independently pass admission. Keep those IDs
        // eligible for a stronger, separately evidenced community-summary
        // path. Ranking fuses the duplicate by fact ID and carries its typed
        // community evidence onto the same candidate.
        let independently_grounded_ids = direct_facts
            .iter()
            .chain(temporal_facts.iter())
            .chain(expanded_facts.iter())
            .chain(source_facts.iter())
            .chain(graph_facts.iter().map(|candidate| &candidate.fact))
            .filter(|fact| {
                super::super::admission::episode_candidate_is_admitted_at_reference_time(
                    &graph_query_evidence,
                    &fact.content,
                    Some(fact.t_valid),
                )
            })
            .map(|fact| fact.fact_id.clone())
            .collect::<HashSet<_>>();

        community_facts = collect_community_facts(
            service,
            CollectCommunityFactsRequest {
                cutoff_iso: params.cutoff_iso,
                query,
                access: params.access,
                fact_types: params.fact_types,
                direct_fact_ids: &independently_grounded_ids,
                budget: candidate_limit,
            },
        )
        .await?;

        semantic_facts = collect_semantic_facts(
            service,
            CollectSemanticFactsRequest {
                cutoff: params.cutoff,
                query: params.raw_query_opt.unwrap_or(query),
                access: params.access,
                fact_types: params.fact_types,
                // Fusion needs the ANN score even for facts discovered by
                // lexical, graph or community channels. Deduplication belongs
                // to ranking, after the independent evidence is combined.
                excluded_fact_ids: &HashSet::new(),
                budget: candidate_limit,
            },
        )
        .await?;
    }

    Ok(RetrievedFactChannels {
        direct_facts,
        temporal_facts,
        expanded_facts,
        source_facts,
        graph_facts,
        community_facts,
        semantic_facts,
        direct_native_fact_ids,
    })
}

/// Phase 2: build the ranked list from the channels. The
/// `BuildRankedContextFactsRequest` constructor is
/// shape-preserving; the query branch and the no-query
/// branch return the same ranked list through different
/// channel combinations. When the query is absent, the
/// graph/community/semantic channels are empty and the
/// `build_ranked_context_facts` call only sees the direct
/// channel.
pub(super) async fn rank_fact_channels(
    service: &RetrievalContext,
    params: &DefaultContextParams<'_>,
    mut channels: RetrievedFactChannels,
) -> Result<Vec<RankedContextFact>, MemoryError> {
    // Knowledge owns immutable fact candidates; Memory overlays its mutable
    // heat once, after channel policy checks and before the first ranking.
    let candidates = channels
        .direct_facts
        .iter_mut()
        .chain(channels.temporal_facts.iter_mut())
        .chain(channels.expanded_facts.iter_mut())
        .chain(channels.source_facts.iter_mut())
        .chain(
            channels
                .graph_facts
                .iter_mut()
                .map(|candidate| &mut candidate.fact),
        )
        .chain(
            channels
                .community_facts
                .iter_mut()
                .map(|candidate| &mut candidate.fact),
        )
        .chain(
            channels
                .semantic_facts
                .iter_mut()
                .map(|candidate| &mut candidate.fact),
        )
        .collect::<Vec<_>>();
    let ids = candidates
        .iter()
        .map(|fact| fact.fact_id.clone())
        .collect::<Vec<_>>();
    let heat = service.fact_access_store.read_fact_accesses(&ids).await?;
    for fact in candidates {
        let stats = heat.get(&fact.fact_id);
        fact.access_count = stats.map_or(0, |stats| stats.access_count);
        fact.last_accessed = stats
            .map(|stats| stats.parsed_last_accessed())
            .transpose()?
            .flatten();
    }
    let RetrievedFactChannels {
        direct_facts,
        temporal_facts,
        expanded_facts,
        source_facts,
        graph_facts,
        community_facts,
        semantic_facts,
        direct_native_fact_ids,
    } = channels;

    if params.query_opt.is_some() {
        let mut lexical_facts = direct_facts
            .into_iter()
            .map(|fact| {
                let tier = if direct_native_fact_ids.contains(&fact.fact_id) {
                    RetrievalTier::Direct
                } else {
                    RetrievalTier::EpisodeFallback
                };
                (fact, tier)
            })
            .collect::<Vec<_>>();
        lexical_facts.extend(
            temporal_facts
                .into_iter()
                .map(|fact| (fact, RetrievalTier::TemporalExpanded)),
        );
        lexical_facts.extend(
            expanded_facts
                .into_iter()
                .map(|fact| (fact, RetrievalTier::AliasExpanded)),
        );
        lexical_facts.extend(
            source_facts
                .into_iter()
                .map(|fact| (fact, RetrievalTier::SourceExpanded)),
        );

        Ok(build_ranked_context_facts(
            BuildRankedContextFactsRequest {
                lexical_facts,
                graph_facts,
                community_facts,
                semantic_facts,
                query_opt: params.raw_query_opt,
                semantic_available: service.embedding_provider.is_enabled(),
                reranking_available: service.embedding_provider.reranking_signature().is_some(),
                cutoff: params.cutoff,
            },
            super::super::fact_decayed_confidence,
        ))
    } else {
        Ok(build_ranked_context_facts(
            BuildRankedContextFactsRequest {
                lexical_facts: direct_facts
                    .into_iter()
                    .map(|fact| (fact, RetrievalTier::Direct))
                    .collect(),
                graph_facts: Vec::new(),
                community_facts: Vec::new(),
                semantic_facts: Vec::new(),
                query_opt: params.raw_query_opt,
                semantic_available: service.embedding_provider.is_enabled(),
                reranking_available: service.embedding_provider.reranking_signature().is_some(),
                cutoff: params.cutoff,
            },
            super::super::fact_decayed_confidence,
        ))
    }
}
