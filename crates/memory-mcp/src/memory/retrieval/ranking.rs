//! Ranking and MMR-based selection of context facts.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, hash_map::Entry};

use chrono::{DateTime, Utc};

use super::graph::GraphCandidate;
use super::lexical::{FactLexicalCache, FactLexicalFeatures};
use super::temporal::TemporalWindow;
use crate::models::{AssembledContextItem, Fact, FactType};
use crate::shared::search::normalize_text;
use crate::shared::search::{
    query_hard_anchor_terms, query_term_should_be_soft_anchor, search_query_terms,
    unique_query_terms,
};
use crate::shared::search_lexical::{
    fact_term_set, is_four_digit_year, matched_query_terms_for_fact,
};

// ---------------------------------------------------------------------------
// Scoring and ranking constants
// ---------------------------------------------------------------------------
const RECIPROCAL_RANK_FUSION_K: f64 = 60.0;
const MAX_ITEMS_PER_SOURCE_EPISODE: usize = 2;
const ACCESS_COUNT_NOVELTY_WEIGHT: f64 = 0.08;
const EXPERIENCE_TYPE_RELEVANCE_BOOST: f64 = 1.12;
const FIRST_PERSON_USER_MEMORY_BOOST: f64 = 1.50;
const FIRST_PERSON_ASSISTANT_MEMORY_PENALTY: f64 = 0.65;
const DIRECT_RECALL_HEAD_LIMIT: usize = 3;
const DIRECT_RECALL_HEAD_MIN_RELEVANCE_RATIO: f64 = 0.75;
const MMR_RELEVANCE_WEIGHT: f64 = 0.80;
const REDUNDANCY_INDEX_KEY_WEIGHT: f64 = 0.70;
const REDUNDANCY_TEMPORAL_WEIGHT: f64 = 0.30;
const TEMPORAL_SIMILARITY_WINDOW_DAYS: f64 = 14.0;
const TEMPORAL_ALIGNMENT_WINDOW_DAYS: f64 = 30.0;
const MIN_TEMPORAL_ALIGNMENT_TO_FILL_BUDGET: f64 = 0.50;
const MIN_RANKED_CONFIDENCE: f64 = 0.01;
const MIN_QUERY_GROUNDING_RATIO: f64 = 0.25;
const TWO_HOP_GRAPH_WEIGHT: f64 = 0.72;
const DEEP_GRAPH_WEIGHT: f64 = 0.55;

// Shared candidate types live in `types` so collectors depend on types, not on
// the ranker module (Card 7). Re-exported here for the ranking module's own use
// and for any caller that historically imported through `ranking`.
pub(crate) use super::types::{
    CandidateEvidence, RankedContextFact, RetrievalTier, SemanticCandidate,
};

fn merge_graph_trace(
    existing: &mut Option<crate::memory::retrieval::graph::GraphTrace>,
    incoming: Option<crate::memory::retrieval::graph::GraphTrace>,
) {
    let Some(incoming) = incoming else {
        return;
    };

    let should_replace = match existing.as_ref() {
        None => true,
        Some(current) => {
            incoming.hop_count < current.hop_count
                || (incoming.hop_count == current.hop_count
                    && incoming.anchor_entity_id < current.anchor_entity_id)
        }
    };

    if should_replace {
        *existing = Some(incoming);
    }
}

fn sync_graph_evidence_from_trace(candidate: &mut RankedContextFact) {
    if let Some(trace) = &candidate.graph_trace {
        candidate.evidence.graph_anchor_origin = Some(trace.anchor_origin.clone());
        candidate.evidence.hop_count = Some(trace.hop_count);
    }
}

fn protected_direct_recall_fact_ids(
    selected: &[RankedContextFact],
    query_terms: &[String],
    temporal_focus: Option<&TemporalWindow>,
) -> HashSet<String> {
    if selected.len() <= 1 || query_terms.len() < 4 {
        return HashSet::new();
    }

    let max_relevance = selected
        .iter()
        .map(|fact| focused_ranked_relevance_score(fact, temporal_focus))
        .fold(0.0, f64::max);
    let min_relevance = max_relevance * DIRECT_RECALL_HEAD_MIN_RELEVANCE_RATIO;
    let mut protected = HashSet::new();

    for fact in selected {
        if protected.len() >= DIRECT_RECALL_HEAD_LIMIT {
            break;
        }
        if !is_protected_lexical_recall_tier(fact.retrieval_tier) {
            continue;
        }
        if matched_query_terms_for_fact(&fact.fact, query_terms).len() < 4 {
            continue;
        }
        if focused_ranked_relevance_score(fact, temporal_focus) + 1e-9 < min_relevance {
            continue;
        }

        protected.insert(fact.fact.fact_id.clone());
    }

    protected
}

fn is_protected_lexical_recall_tier(retrieval_tier: RetrievalTier) -> bool {
    matches!(
        retrieval_tier,
        RetrievalTier::Direct | RetrievalTier::EpisodeFallback
    )
}

fn content_identity_key(fact: &Fact) -> String {
    format!(
        "{}\u{001f}{}",
        fact.source_episode,
        normalize_text(&fact.content)
    )
}

fn should_replace_canonical_fact(existing: &Fact, incoming: &Fact) -> bool {
    if existing.fact_type != FactType::Experience.as_str()
        && incoming.fact_type == FactType::Experience.as_str()
    {
        return true;
    }

    incoming.ft_score > existing.ft_score
        || (incoming.ft_score == existing.ft_score && incoming.t_valid > existing.t_valid)
}

fn merge_ranked_duplicate(existing: &mut RankedContextFact, incoming: RankedContextFact) {
    let same_fact_id = existing.fact.fact_id == incoming.fact.fact_id;
    let incoming_trace = incoming.graph_trace.clone();
    let incoming_terms = incoming.matched_query_terms.clone();
    let incoming_rationale = incoming.rationale.clone();
    let incoming_retrieval_tier = incoming.retrieval_tier;
    existing.fusion_score = existing.fusion_score.max(incoming.fusion_score);
    existing.source_priority = existing.source_priority.min(incoming.source_priority);
    existing.semantic_available = existing.semantic_available || incoming.semantic_available;
    if same_fact_id {
        existing.evidence.semantic_similarity = match (
            existing.evidence.semantic_similarity,
            incoming.evidence.semantic_similarity,
        ) {
            (Some(current), Some(incoming)) => Some(current.max(incoming)),
            (current, incoming) => current.or(incoming),
        };
    }
    existing.merge_scoring_fields(
        incoming.decayed_confidence,
        incoming.query_alignment_factor,
        incoming.grounding_score,
        &incoming_terms,
    );
    merge_graph_trace(&mut existing.graph_trace, incoming_trace);

    if incoming_retrieval_tier.precedence() > existing.retrieval_tier.precedence() {
        existing.retrieval_tier = incoming_retrieval_tier;
        existing.rationale = incoming_rationale;
    }

    if should_replace_canonical_fact(&existing.fact, &incoming.fact) {
        existing.fact = incoming.fact;
        if !same_fact_id {
            existing.evidence = incoming.evidence;
        }
    }
    sync_graph_evidence_from_trace(existing);
}

pub(crate) struct BuildRankedContextFactsRequest<'a> {
    pub(crate) lexical_facts: Vec<(Fact, RetrievalTier)>,
    pub(crate) graph_facts: Vec<GraphCandidate>,
    pub(crate) community_facts: Vec<super::types::CommunityFactCandidate>,
    pub(crate) semantic_facts: Vec<SemanticCandidate>,
    pub(crate) query_opt: Option<&'a str>,
    pub(crate) semantic_available: bool,
    pub(crate) reranking_available: bool,
    pub(crate) cutoff: DateTime<Utc>,
}

pub(crate) fn build_ranked_context_facts(
    request: BuildRankedContextFactsRequest<'_>,
    decayed_fn: impl Fn(&Fact, DateTime<Utc>) -> f64,
) -> Vec<RankedContextFact> {
    let BuildRankedContextFactsRequest {
        lexical_facts,
        graph_facts,
        community_facts,
        semantic_facts,
        query_opt,
        semantic_available,
        reranking_available,
        cutoff,
    } = request;

    let mut ranked_by_fact_id = BTreeMap::<String, RankedContextFact>::new();

    // Score the same question surface used to retrieve candidates. Raw text
    // still drives temporal/admission rules, first-person alignment and rationale.
    let lexical_query = query_opt.map(super::query_mode::lexical_search_surface);
    let lexical_query_opt = lexical_query.as_deref();
    let lexical_query_terms = lexical_query_opt
        .map(search_query_terms)
        .unwrap_or_default();
    // Borrow channel payloads only while building immutable features. Drop the
    // dictionary keys before consuming facts, without cloning long source text.
    let (lexical_features, graph_features, community_features, semantic_features) = {
        let mut cache = FactLexicalCache::new(&lexical_query_terms);
        (
            lexical_facts
                .iter()
                .map(|(fact, _)| cache.features(fact))
                .collect::<Vec<_>>(),
            graph_facts
                .iter()
                .map(|candidate| cache.features(&candidate.fact))
                .collect::<Vec<_>>(),
            community_facts
                .iter()
                .map(|candidate| cache.features(&candidate.fact))
                .collect::<Vec<_>>(),
            semantic_facts
                .iter()
                .map(|candidate| cache.features(&candidate.fact))
                .collect::<Vec<_>>(),
        )
    };

    for (rank, ((fact, retrieval_tier), features)) in
        lexical_facts.into_iter().zip(lexical_features).enumerate()
    {
        let fact_id = fact.fact_id.clone();
        let native_full_text_match = retrieval_tier == RetrievalTier::Direct
            && query_opt.is_some_and(|query| !query.trim().is_empty());
        let confidence = decayed_fn(&fact, cutoff);
        let lexical_score = reciprocal_rank(rank)
            * (1.0 + fact.ft_score.max(0.0).ln_1p() + features.score() as f64);
        let grounding_score = grounding_from_features(lexical_query_opt, &features);
        let query_alignment_factor = (0.85 + (0.30 * grounding_score))
            * first_person_memory_alignment_factor(query_opt, &fact.content);
        let matched_terms = matched_terms_from_features(lexical_query_opt, &features);
        ranked_by_fact_id
            .entry(fact_id)
            .and_modify(|candidate| {
                candidate.fusion_score += lexical_score;
                candidate.source_priority = 0;
                if native_full_text_match {
                    candidate.evidence.native_full_text_match = true;
                }
                candidate.merge_scoring_fields(
                    confidence,
                    query_alignment_factor,
                    grounding_score,
                    &matched_terms,
                );
                if retrieval_tier.precedence() > candidate.retrieval_tier.precedence() {
                    candidate.retrieval_tier = retrieval_tier;
                    candidate.rationale = build_rationale(
                        retrieval_tier,
                        &fact,
                        candidate.decayed_confidence,
                        candidate.query_alignment_factor,
                        candidate.grounding_score,
                        semantic_available,
                        default_direct_rationale(query_opt, cutoff),
                    );
                }
            })
            .or_insert_with(|| RankedContextFact {
                rationale: build_rationale(
                    retrieval_tier,
                    &fact,
                    confidence,
                    query_alignment_factor,
                    grounding_score,
                    semantic_available,
                    default_direct_rationale(query_opt, cutoff),
                ),
                fact,
                evidence: CandidateEvidence {
                    native_full_text_match,
                    ..CandidateEvidence::default()
                },
                retrieval_tier,
                fusion_score: lexical_score,
                source_priority: 0,
                decayed_confidence: confidence,
                query_alignment_factor,
                grounding_score,
                semantic_available,
                matched_query_terms: matched_terms,
                graph_trace: None,
            });
    }

    for (rank, (candidate, features)) in graph_facts.into_iter().zip(graph_features).enumerate() {
        let fact_id = candidate.fact.fact_id.clone();
        let confidence = decayed_fn(&candidate.fact, cutoff);
        let grounding_score = grounding_from_features(lexical_query_opt, &features);
        let query_alignment_factor = (0.85 + (0.30 * grounding_score))
            * first_person_memory_alignment_factor(query_opt, &candidate.fact.content);
        let matched_terms = matched_terms_from_features(lexical_query_opt, &features);
        let weighted_rank =
            graph_rank_weight(rank, candidate.trace.hop_count, candidate.origin_factor);
        if let Some(existing) = ranked_by_fact_id.get_mut(&fact_id) {
            existing.fusion_score += weighted_rank;
            existing.merge_scoring_fields(
                confidence,
                query_alignment_factor,
                grounding_score,
                &matched_terms,
            );
            merge_graph_trace(&mut existing.graph_trace, Some(candidate.trace));
            sync_graph_evidence_from_trace(existing);
            continue;
        }

        let rationale = build_rationale(
            RetrievalTier::GraphExpanded,
            &candidate.fact,
            confidence,
            query_alignment_factor,
            grounding_score,
            semantic_available,
            candidate.rationale,
        );

        ranked_by_fact_id.insert(
            fact_id,
            RankedContextFact {
                fact: candidate.fact,
                evidence: CandidateEvidence {
                    graph_anchor_origin: Some(candidate.trace.anchor_origin.clone()),
                    hop_count: Some(candidate.trace.hop_count),
                    ..CandidateEvidence::default()
                },
                rationale,
                retrieval_tier: RetrievalTier::GraphExpanded,
                fusion_score: weighted_rank,
                source_priority: 1,
                decayed_confidence: confidence,
                query_alignment_factor,
                grounding_score,
                semantic_available,
                matched_query_terms: matched_terms,
                graph_trace: Some(candidate.trace),
            },
        );
    }

    for (rank, (community_candidate, features)) in community_facts
        .into_iter()
        .zip(community_features)
        .enumerate()
    {
        let super::types::CommunityFactCandidate {
            fact,
            rationale,
            origin_factor,
            evidence,
        } = community_candidate;
        let fact_id = fact.fact_id.clone();
        let confidence = decayed_fn(&fact, cutoff);
        let grounding_score = grounding_from_features(lexical_query_opt, &features);
        let query_alignment_factor = (0.85 + (0.30 * grounding_score))
            * first_person_memory_alignment_factor(query_opt, &fact.content);
        let matched_terms = matched_terms_from_features(lexical_query_opt, &features);
        let weighted_rank = reciprocal_rank(rank) * origin_factor.clamp(0.0, 1.0);
        if let Some(candidate) = ranked_by_fact_id.get_mut(&fact_id) {
            candidate.fusion_score += weighted_rank;
            candidate.merge_scoring_fields(
                confidence,
                query_alignment_factor,
                grounding_score,
                &matched_terms,
            );
            candidate.evidence.community.get_or_insert(evidence);
            continue;
        }

        let rationale = build_rationale(
            RetrievalTier::GraphExpanded,
            &fact,
            confidence,
            query_alignment_factor,
            grounding_score,
            semantic_available,
            rationale,
        );

        ranked_by_fact_id.insert(
            fact_id,
            RankedContextFact {
                fact,
                evidence: CandidateEvidence {
                    community: Some(evidence),
                    ..CandidateEvidence::default()
                },
                rationale,
                retrieval_tier: RetrievalTier::GraphExpanded,
                fusion_score: weighted_rank,
                source_priority: 1,
                decayed_confidence: confidence,
                query_alignment_factor,
                grounding_score,
                semantic_available,
                matched_query_terms: matched_terms,
                graph_trace: None,
            },
        );
    }

    for (rank, (semantic_candidate, features)) in semantic_facts
        .into_iter()
        .zip(semantic_features)
        .enumerate()
    {
        let SemanticCandidate {
            fact,
            rationale,
            similarity,
        } = semantic_candidate;
        let fact_id = fact.fact_id.clone();
        let confidence = decayed_fn(&fact, cutoff);
        let grounding_score = grounding_from_features(lexical_query_opt, &features);
        let query_alignment_factor = (0.85 + (0.30 * grounding_score))
            * first_person_memory_alignment_factor(query_opt, &fact.content);
        let matched_terms = matched_terms_from_features(lexical_query_opt, &features);
        if let Some(candidate) = ranked_by_fact_id.get_mut(&fact_id) {
            candidate.fusion_score += reciprocal_rank(rank);
            candidate.evidence.semantic_similarity = Some(
                candidate
                    .evidence
                    .semantic_similarity
                    .map_or(similarity, |current| current.max(similarity)),
            );
            candidate.merge_scoring_fields(
                confidence,
                query_alignment_factor,
                grounding_score,
                &matched_terms,
            );
            continue;
        }

        let rationale = build_rationale(
            RetrievalTier::SemanticExpanded,
            &fact,
            confidence,
            query_alignment_factor,
            grounding_score,
            semantic_available,
            rationale,
        );

        ranked_by_fact_id.insert(
            fact_id,
            RankedContextFact {
                fact,
                evidence: CandidateEvidence {
                    semantic_similarity: Some(similarity),
                    ..CandidateEvidence::default()
                },
                rationale,
                retrieval_tier: RetrievalTier::SemanticExpanded,
                fusion_score: reciprocal_rank(rank),
                source_priority: 2,
                decayed_confidence: confidence,
                query_alignment_factor,
                grounding_score,
                semantic_available,
                matched_query_terms: matched_terms,
                graph_trace: None,
            },
        );
    }

    let mut ranked_by_content = HashMap::<String, RankedContextFact>::new();
    for ranked in ranked_by_fact_id.into_values() {
        let key = content_identity_key(&ranked.fact);
        match ranked_by_content.entry(key) {
            Entry::Occupied(mut existing) => {
                merge_ranked_duplicate(existing.get_mut(), ranked);
            }
            Entry::Vacant(slot) => {
                slot.insert(ranked);
            }
        }
    }

    // Admission preserves this order and caps the pool before final reranking.
    let mut ranked: Vec<_> = ranked_by_content.into_values().collect();
    let labels = super::query_mode::control_query_labels(lexical_query_opt.unwrap_or_default());
    if !reranking_available && !labels.is_empty() {
        let mut coverage_by_content = HashMap::new();
        for candidate in &mut ranked {
            candidate.evidence.control_label_coverage = *coverage_by_content
                .entry(candidate.fact.content.as_str())
                .or_insert_with(|| {
                    super::query_mode::control_label_coverage(&candidate.fact.content, &labels)
                });
        }
    }
    ranked.sort_by(|left, right| compare_ranked_context_facts_with_focus(left, right, None));
    ranked
}

fn compare_control_label_support(a: &RankedContextFact, b: &RankedContextFact) -> Ordering {
    b.evidence
        .control_label_coverage
        .total_cmp(&a.evidence.control_label_coverage)
}

fn reciprocal_rank(rank: usize) -> f64 {
    1.0 / (RECIPROCAL_RANK_FUSION_K + rank as f64 + 1.0)
}

fn graph_rank_weight(rank: usize, hop_count: usize, origin_factor: f64) -> f64 {
    let hop_weight = match hop_count {
        0 | 1 => 1.0,
        2 => TWO_HOP_GRAPH_WEIGHT,
        _ => DEEP_GRAPH_WEIGHT,
    };
    reciprocal_rank(rank) * hop_weight * origin_factor.clamp(0.0, 1.0)
}

pub(crate) fn default_direct_rationale(query_opt: Option<&str>, cutoff: DateTime<Utc>) -> String {
    query_opt.map_or_else(
        || format!("matched active memory at {}", cutoff.date_naive()),
        |query| {
            format!(
                "matched lexical query=\"{query}\" and active at {}",
                cutoff.date_naive()
            )
        },
    )
}

pub(crate) fn default_episode_fallback_rationale(
    query_opt: Option<&str>,
    cutoff: DateTime<Utc>,
) -> String {
    query_opt.map_or_else(
        || {
            format!(
                "matched episode content and active at {}",
                cutoff.date_naive()
            )
        },
        |query| {
            format!(
                "retrieved source episode for query=\"{query}\" and active at {}",
                cutoff.date_naive()
            )
        },
    )
}

fn build_rationale(
    retrieval_tier: RetrievalTier,
    fact: &Fact,
    confidence: f64,
    query_alignment_factor: f64,
    grounding_score: f64,
    semantic_available: bool,
    detail: String,
) -> String {
    format!(
        "tier={} fts={:.2} access_count={} confidence={:.2} relevance={:.2} grounding={:.2} alignment={:.2} semantic={} {detail}",
        retrieval_tier.as_str(),
        fact.ft_score.max(0.0),
        fact.access_count,
        confidence,
        confidence,
        grounding_score,
        query_alignment_factor,
        if semantic_available {
            "enabled"
        } else {
            "disabled"
        },
    )
}

fn matched_terms_from_features(
    query_opt: Option<&str>,
    features: &FactLexicalFeatures,
) -> Vec<String> {
    let Some(query) = query_opt else {
        return Vec::new();
    };

    let query_terms = unique_query_terms(&search_query_terms(query));
    query_terms
        .into_iter()
        .filter(|term| features.contains(term.as_str()))
        .collect()
}

fn novelty_factor(access_count: i64) -> f64 {
    let access_count = access_count.max(0) as f64;
    1.0 / (1.0 + access_count.ln_1p() * ACCESS_COUNT_NOVELTY_WEIGHT)
}

fn fact_type_relevance_factor(fact: &Fact) -> f64 {
    if fact.fact_type == FactType::Experience.as_str() {
        EXPERIENCE_TYPE_RELEVANCE_BOOST
    } else {
        1.0
    }
}

pub(crate) fn ranked_relevance_score(fact: &RankedContextFact) -> f64 {
    if let Some(score) = fact
        .evidence
        .reranking
        .as_ref()
        .and_then(|e| e.get("relevance_logit"))
        .and_then(serde_json::Value::as_f64)
        .filter(|score| score.is_finite())
    {
        let floor = fact
            .evidence
            .reranking
            .as_ref()
            .and_then(|evidence| evidence.get("admission_floor"))
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0);
        if floor.is_finite() && score >= floor {
            return 1.0 + score - floor;
        }
    }
    fact.fusion_score
        * fact.decayed_confidence.max(MIN_RANKED_CONFIDENCE)
        * novelty_factor(fact.fact.access_count)
        * fact_type_relevance_factor(&fact.fact)
        * fact.query_alignment_factor
}

pub(crate) fn normalized_relevance_score(fact: &RankedContextFact) -> f64 {
    let raw = ranked_relevance_score(fact).max(0.0);
    (raw / (1.0 + raw)).clamp(0.0, 1.0)
}

fn grounding_from_features(query_opt: Option<&str>, features: &FactLexicalFeatures) -> f64 {
    let Some(query) = query_opt else {
        return 1.0;
    };

    let query_terms = unique_query_terms(&search_query_terms(query));
    if query_terms.is_empty() {
        return 1.0;
    }

    let lexical_matches = query_terms
        .iter()
        .filter(|term| features.contains(term.as_str()))
        .count() as f64;
    let coverage = (lexical_matches / query_terms.len() as f64).clamp(0.0, 1.0);
    let lexical_score = features.grounding_score() as f64;
    let phrase_support =
        ((lexical_score - lexical_matches).max(0.0) / query_terms.len() as f64).clamp(0.0, 1.0);
    let anchor_terms = query_hard_anchor_terms(&query_terms);
    let anchor_hits = if anchor_terms.is_empty() {
        0.0
    } else {
        (anchor_terms
            .iter()
            .filter(|term| features.contains(term.as_str()))
            .count() as f64
            / anchor_terms.len() as f64)
            .clamp(0.0, 1.0)
    };

    (0.55 * coverage + 0.20 * phrase_support + 0.25 * anchor_hits).clamp(0.0, 1.0)
}

fn first_person_memory_alignment_factor(query_opt: Option<&str>, content: &str) -> f64 {
    let Some(query) = query_opt else {
        return 1.0;
    };
    if !query_is_first_person_memory(query) {
        return 1.0;
    }

    let trimmed = content.trim_start();
    if trimmed.starts_with("User:") {
        FIRST_PERSON_USER_MEMORY_BOOST
    } else if trimmed.starts_with("Assistant:") {
        FIRST_PERSON_ASSISTANT_MEMORY_PENALTY
    } else {
        1.0
    }
}

pub(crate) fn query_is_first_person_memory(query: &str) -> bool {
    let normalized = normalize_text(query);
    let terms = normalized
        .split(|character: char| !character.is_alphanumeric())
        .filter(|term| !term.trim().is_empty())
        .collect::<HashSet<_>>();

    terms.contains("i") || terms.contains("me") || terms.contains("my") || terms.contains("mine")
}

fn temporal_alignment_factor(fact_time: DateTime<Utc>, temporal_focus: &TemporalWindow) -> f64 {
    let distance_days = if fact_time < temporal_focus.start {
        (temporal_focus.start - fact_time).num_seconds().abs() as f64 / 86_400.0
    } else if fact_time > temporal_focus.end {
        (fact_time - temporal_focus.end).num_seconds().abs() as f64 / 86_400.0
    } else {
        0.0
    };

    if distance_days <= 0.0 {
        1.0
    } else {
        1.0 / (1.0 + distance_days / TEMPORAL_ALIGNMENT_WINDOW_DAYS)
    }
}

fn candidate_temporal_alignment(
    fact: &RankedContextFact,
    temporal_focus: Option<&TemporalWindow>,
) -> f64 {
    temporal_focus
        .map(|focus| temporal_alignment_factor(fact.fact.t_valid, focus))
        .unwrap_or(1.0)
}

fn fact_is_within_temporal_focus(
    fact: &RankedContextFact,
    temporal_focus: &TemporalWindow,
) -> bool {
    (fact.fact.t_valid >= temporal_focus.start && fact.fact.t_valid <= temporal_focus.end)
        || super::temporal::relative_event_date_matches(
            &fact.fact.content,
            fact.fact.t_valid,
            temporal_focus,
        )
}

fn temporal_query_terms(query_terms: &[String]) -> Vec<String> {
    query_terms
        .iter()
        .filter(|term| is_temporal_query_term(term))
        .cloned()
        .collect()
}

fn is_temporal_query_term(term: &str) -> bool {
    matches!(
        term,
        "january"
            | "february"
            | "march"
            | "april"
            | "may"
            | "june"
            | "july"
            | "august"
            | "september"
            | "october"
            | "november"
            | "december"
            | "monday"
            | "tuesday"
            | "wednesday"
            | "thursday"
            | "friday"
            | "saturday"
            | "sunday"
            | "today"
            | "yesterday"
            | "tomorrow"
            | "week"
            | "quarter"
            | "q1"
            | "q2"
            | "q3"
            | "q4"
    ) || is_four_digit_year(term)
}

fn fact_matches_all_query_terms(fact: &RankedContextFact, required_terms: &[String]) -> bool {
    if required_terms.is_empty() {
        return false;
    }

    let matched_terms = matched_query_terms_for_fact(&fact.fact, required_terms);
    required_terms
        .iter()
        .all(|term| matched_terms.contains(term.as_str()))
}

fn focused_ranked_relevance_score(
    fact: &RankedContextFact,
    temporal_focus: Option<&TemporalWindow>,
) -> f64 {
    let temporal_factor = candidate_temporal_alignment(fact, temporal_focus);
    ranked_relevance_score(fact) * temporal_factor
}

fn compare_ranked_context_facts_with_focus(
    a: &RankedContextFact,
    b: &RankedContextFact,
    temporal_focus: Option<&TemporalWindow>,
) -> Ordering {
    let score_a = focused_ranked_relevance_score(a, temporal_focus);
    let score_b = focused_ranked_relevance_score(b, temporal_focus);
    compare_control_label_support(a, b)
        .then_with(|| score_b.total_cmp(&score_a))
        .then_with(|| a.source_priority.cmp(&b.source_priority))
        .then_with(|| b.fact.ft_score.total_cmp(&a.fact.ft_score))
        .then_with(|| b.fact.t_valid.cmp(&a.fact.t_valid))
        .then_with(|| a.fact.fact_id.cmp(&b.fact.fact_id))
}

/// No-focus comparator for deterministic ranking assertions in tests.
///
/// Production uses [`compare_ranked_context_facts_with_focus`] directly.
/// This variant exists so tests can assert a stable, focus-free ordering
/// without constructing a `TemporalWindow`.
#[cfg(test)]
pub(crate) fn compare_ranked_context_facts(
    a: &RankedContextFact,
    b: &RankedContextFact,
) -> Ordering {
    compare_ranked_context_facts_with_focus(a, b, None)
}

fn source_episode_selection_cap(budget: usize) -> usize {
    MAX_ITEMS_PER_SOURCE_EPISODE.min(budget.max(1))
}

fn temporal_similarity(left: DateTime<Utc>, right: DateTime<Utc>) -> f64 {
    let diff_days = (left - right).num_seconds().abs() as f64 / 86_400.0;
    1.0 / (1.0 + diff_days / TEMPORAL_SIMILARITY_WINDOW_DAYS)
}

fn normalized_index_keys(keys: &[String]) -> HashSet<String> {
    keys.iter()
        .map(|key| normalize_text(key))
        .filter(|key| !key.is_empty())
        .collect()
}

// Query memberships are immutable across anchor discovery and MMR selection.
// Normalize each exact text/key-list once, then keep only requested memberships.
fn selection_query_matches(
    facts: &[RankedContextFact],
    query_terms: &[String],
) -> HashMap<String, HashSet<String>> {
    if query_terms.is_empty() {
        return HashMap::new();
    }
    let mut contents = HashMap::new();
    let mut indexes = HashMap::new();
    let mut index_tokens = crate::shared::search::IndexTokenVocabulary::default();
    facts
        .iter()
        .map(|candidate| {
            let fact = &candidate.fact;
            let content = contents
                .entry(fact.content.as_str())
                .or_insert_with_key(|text| crate::shared::search::search_query_term_set(text));
            let mut matched: HashSet<_> = query_terms
                .iter()
                .filter(|term| content.contains(term.as_str()))
                .cloned()
                .collect();
            if !query_terms
                .iter()
                .all(|term| matched.contains(term.as_str()))
            {
                let index = indexes
                    .entry(fact.index_keys.as_slice())
                    .or_insert_with_key(|keys| {
                        index_tokens.vocabulary(keys.iter().map(String::as_str))
                    });
                matched.extend(
                    query_terms
                        .iter()
                        .filter(|term| index.contains(term.as_str()))
                        .cloned(),
                );
            }
            (fact.fact_id.clone(), matched)
        })
        .collect()
}

/// One immutable dictionary for this selection. Fusion has already selected one
/// candidate per fact identity; removal/reordering cannot change these features.
struct SelectionScoring {
    features: HashMap<String, (f64, std::sync::Arc<HashSet<String>>)>,
}

impl SelectionScoring {
    fn new(
        facts: &[RankedContextFact],
        focus: Option<&TemporalWindow>,
        anchors: &HashSet<String>,
        memberships: &HashMap<String, HashSet<String>>,
    ) -> Self {
        let mut keys_cache = HashMap::new();
        Self {
            features: facts
                .iter()
                .map(|fact| {
                    (
                        fact.fact.fact_id.clone(),
                        (
                            {
                                let focused = focused_ranked_relevance_score(fact, focus);
                                if anchors.is_empty() {
                                    focused
                                } else {
                                    let hits = memberships
                                        .get(&fact.fact.fact_id)
                                        .map_or(0, |terms| terms.intersection(anchors).count());
                                    let support = if anchors.is_empty() {
                                        1.0
                                    } else if hits == 0 {
                                        0.75
                                    } else {
                                        1.0 + (hits as f64 / anchors.len() as f64)
                                    };
                                    focused * support
                                }
                            },
                            keys_cache
                                .entry(fact.fact.index_keys.as_slice())
                                .or_insert_with_key(|keys| {
                                    std::sync::Arc::new(normalized_index_keys(keys))
                                })
                                .clone(),
                        ),
                    )
                })
                .collect(),
        }
    }

    fn relevance(&self, fact: &RankedContextFact) -> f64 {
        self.features
            .get(&fact.fact.fact_id)
            .map_or(0.0, |features| features.0)
    }
}

fn derive_query_anchor_terms(
    facts: &[RankedContextFact],
    query_terms: &[String],
    memberships: &HashMap<String, HashSet<String>>,
) -> HashSet<String> {
    let unique_terms = unique_query_terms(query_terms);
    if unique_terms.is_empty() {
        return HashSet::new();
    }

    let mut anchor_terms = query_hard_anchor_terms(&unique_terms);
    let mut doc_freq = HashMap::<String, usize>::new();
    let total_docs = facts.len().max(1);

    for fact in facts {
        if let Some(matched_terms) = memberships.get(&fact.fact.fact_id) {
            for term in matched_terms {
                *doc_freq.entry(term.clone()).or_default() += 1;
            }
        }
    }

    for term in unique_terms {
        let term_doc_freq = doc_freq.get(term.as_str()).copied().unwrap_or(0);
        if !anchor_terms.contains(term.as_str())
            && query_term_should_be_soft_anchor(&term, term_doc_freq, total_docs)
        {
            anchor_terms.insert(term);
        }
    }

    anchor_terms
}

fn anchor_term_hits_for_fact(fact: &RankedContextFact, anchor_terms: &HashSet<String>) -> usize {
    if anchor_terms.is_empty() {
        return 0;
    }

    let fact_terms = fact_term_set(&fact.fact);
    anchor_terms
        .iter()
        .filter(|term| fact_terms.contains(term.as_str()))
        .count()
}

fn query_term_set_similarity(left: &HashSet<String>, right: &HashSet<String>) -> f64 {
    if left.is_empty() || right.is_empty() {
        return 0.0;
    }

    let intersection = left.intersection(right).count() as f64;
    let union = left.union(right).count() as f64;
    if union <= 0.0 {
        0.0
    } else {
        intersection / union
    }
}

pub(crate) fn prune_redundant_selected_facts(
    mut selected: Vec<RankedContextFact>,
    query_terms: &[String],
    temporal_focus: Option<&TemporalWindow>,
) -> Vec<RankedContextFact> {
    const REDUNDANT_SUPPORT_SIMILARITY: f64 = 0.40;
    if selected.len() <= 1 || query_terms.len() < 4 {
        return selected;
    }

    let protected_fact_ids =
        protected_direct_recall_fact_ids(&selected, query_terms, temporal_focus);

    loop {
        let matched_terms = selected
            .iter()
            .map(|fact| matched_query_terms_for_fact(&fact.fact, query_terms))
            .collect::<Vec<_>>();
        let mut term_frequency = HashMap::<String, usize>::new();
        for terms in &matched_terms {
            for term in terms {
                *term_frequency.entry(term.clone()).or_default() += 1;
            }
        }
        let informative_terms = matched_terms
            .iter()
            .map(|terms| {
                terms
                    .iter()
                    .filter(|term| {
                        term_frequency.get(term.as_str()).copied().unwrap_or(0) < selected.len()
                    })
                    .cloned()
                    .collect::<HashSet<_>>()
            })
            .collect::<Vec<_>>();

        let mut removal_idx = None;
        let mut removal_support_count = 0usize;
        let mut removal_score = f64::INFINITY;

        for idx in 0..selected.len() {
            if protected_fact_ids.contains(selected[idx].fact.fact_id.as_str()) {
                continue;
            }
            if informative_terms[idx].len() < 4 {
                continue;
            }

            let mut support_count = 0usize;
            let mut similarity_count = 0usize;

            for other_idx in 0..selected.len() {
                if idx == other_idx {
                    continue;
                }

                let similarity = query_term_set_similarity(
                    &informative_terms[idx],
                    &informative_terms[other_idx],
                );
                if similarity >= REDUNDANT_SUPPORT_SIMILARITY {
                    support_count += 1;
                }
                similarity_count += 1;
            }

            if support_count < 2 || similarity_count == 0 {
                continue;
            }

            let score = focused_ranked_relevance_score(&selected[idx], temporal_focus);
            let should_remove = removal_idx.is_none()
                || support_count > removal_support_count
                || (support_count == removal_support_count && score < removal_score);
            if should_remove {
                removal_idx = Some(idx);
                removal_support_count = support_count;
                removal_score = score;
            }
        }

        let Some(removal_idx) = removal_idx else {
            break;
        };
        selected.remove(removal_idx);
    }

    selected
}

fn candidate_redundancy(
    candidate: &RankedContextFact,
    selected: &RankedContextFact,
    scoring: &SelectionScoring,
) -> f64 {
    let index_key_similarity = scoring
        .features
        .get(&candidate.fact.fact_id)
        .zip(scoring.features.get(&selected.fact.fact_id))
        .map_or(0.0, |(left, right)| {
            query_term_set_similarity(&left.1, &right.1)
        });
    let temporal_overlap = temporal_similarity(candidate.fact.t_valid, selected.fact.t_valid);
    ((REDUNDANCY_INDEX_KEY_WEIGHT * index_key_similarity)
        + (REDUNDANCY_TEMPORAL_WEIGHT * temporal_overlap))
        .clamp(0.0, 1.0)
}

fn mmr_selection_score(
    candidate: &RankedContextFact,
    selected: &[RankedContextFact],
    max_relevance: f64,
    scoring: &SelectionScoring,
) -> f64 {
    let relevance =
        (scoring.relevance(candidate) / max_relevance.max(MIN_RANKED_CONFIDENCE)).clamp(0.0, 1.0);
    if selected.is_empty() {
        return relevance;
    }

    let redundancy = selected
        .iter()
        .map(|picked| candidate_redundancy(candidate, picked, scoring))
        .fold(0.0, f64::max);

    (MMR_RELEVANCE_WEIGHT * relevance) - ((1.0 - MMR_RELEVANCE_WEIGHT) * redundancy)
}

#[allow(clippy::too_many_arguments)]
fn seed_direct_recall_head(
    facts: &mut Vec<RankedContextFact>,
    selected: &mut Vec<RankedContextFact>,
    source_counts: &mut HashMap<String, usize>,
    budget: usize,
    per_source_episode_cap: usize,
    max_relevance: f64,
    query_terms: &[String],
    scoring: &SelectionScoring,
) {
    if query_terms.len() < 4
        || budget <= 1
        || facts
            .iter()
            .any(|f| f.evidence.control_label_coverage > 0.0)
    {
        // Literal control identity is selected by the common MMR ordering;
        // a relevance-only protected head must not consume its response slots.
        return;
    }

    let head_limit = DIRECT_RECALL_HEAD_LIMIT.min(budget);
    let min_relevance = max_relevance * DIRECT_RECALL_HEAD_MIN_RELEVANCE_RATIO;
    let mut selected_indices = Vec::new();

    for (idx, candidate) in facts.iter().enumerate() {
        if !is_protected_lexical_recall_tier(candidate.retrieval_tier) {
            continue;
        }

        let source_count = source_counts
            .get(candidate.fact.source_episode.as_str())
            .copied()
            .unwrap_or(0);
        if source_count >= per_source_episode_cap {
            continue;
        }

        let relevance = scoring.relevance(candidate);
        if relevance + 1e-9 < min_relevance {
            continue;
        }

        selected_indices.push(idx);
        if selected_indices.len() >= head_limit {
            break;
        }
    }

    let mut seeded = Vec::with_capacity(selected_indices.len());
    for idx in selected_indices.into_iter().rev() {
        seeded.push(facts.remove(idx));
    }
    seeded.reverse();

    for chosen in seeded {
        *source_counts
            .entry(chosen.fact.source_episode.clone())
            .or_default() += 1;
        selected.push(chosen);
    }
}

pub(crate) fn select_ranked_context_facts(
    mut facts: Vec<RankedContextFact>,
    budget: usize,
    temporal_focus: Option<TemporalWindow>,
    query_terms: Vec<String>,
) -> Vec<RankedContextFact> {
    if facts.is_empty() || budget == 0 {
        return Vec::new();
    }

    let temporal_focus_ref = temporal_focus.as_ref();
    let memberships = selection_query_matches(&facts, &query_terms);
    let anchor_terms = derive_query_anchor_terms(&facts, &query_terms, &memberships);

    if let Some(temporal_focus) = temporal_focus_ref {
        let required_temporal_terms = temporal_query_terms(&query_terms);

        let mut in_window: Vec<RankedContextFact> = Vec::new();
        let mut textual_fallback: Vec<RankedContextFact> = Vec::new();

        for candidate in facts {
            if fact_is_within_temporal_focus(&candidate, temporal_focus) {
                in_window.push(candidate);
            } else if !required_temporal_terms.is_empty()
                && fact_matches_all_query_terms(&candidate, &required_temporal_terms)
            {
                textual_fallback.push(candidate);
            }
        }

        if !in_window.is_empty() {
            facts = in_window;
        } else if !textual_fallback.is_empty() {
            facts = textual_fallback;
        } else {
            return Vec::new();
        }
    }

    let scoring = SelectionScoring::new(&facts, temporal_focus_ref, &anchor_terms, &memberships);
    facts.sort_by(|left, right| {
        compare_control_label_support(left, right)
            .then_with(|| scoring.relevance(right).total_cmp(&scoring.relevance(left)))
            .then_with(|| compare_ranked_context_facts_with_focus(left, right, temporal_focus_ref))
    });
    let max_relevance = facts
        .iter()
        .map(|fact| scoring.relevance(fact))
        .fold(0.0, f64::max)
        .max(MIN_RANKED_CONFIDENCE);
    let per_source_episode_cap = source_episode_selection_cap(budget);
    let mut source_counts = HashMap::<String, usize>::new();
    let mut selected = Vec::with_capacity(budget.min(facts.len()));

    seed_direct_recall_head(
        &mut facts,
        &mut selected,
        &mut source_counts,
        budget,
        per_source_episode_cap,
        max_relevance,
        &query_terms,
        &scoring,
    );

    while selected.len() < budget && !facts.is_empty() {
        let enforce_temporal_alignment = temporal_focus_ref.is_some()
            && facts.iter().any(|candidate| {
                candidate_temporal_alignment(candidate, temporal_focus_ref)
                    >= MIN_TEMPORAL_ALIGNMENT_TO_FILL_BUDGET
            });
        let enforce_cap = facts.iter().any(|candidate| {
            source_counts
                .get(candidate.fact.source_episode.as_str())
                .copied()
                .unwrap_or(0)
                < per_source_episode_cap
        });

        let mut best_idx = None;
        let mut best_score = f64::NEG_INFINITY;
        let mut best_alignment = 1.0;
        for (idx, candidate) in facts.iter().enumerate() {
            let source_count = source_counts
                .get(candidate.fact.source_episode.as_str())
                .copied()
                .unwrap_or(0);
            if enforce_cap && source_count >= per_source_episode_cap {
                continue;
            }

            let temporal_alignment = candidate_temporal_alignment(candidate, temporal_focus_ref);
            if enforce_temporal_alignment
                && temporal_alignment < MIN_TEMPORAL_ALIGNMENT_TO_FILL_BUDGET
            {
                continue;
            }

            let score = mmr_selection_score(candidate, &selected, max_relevance, &scoring);
            let is_better = match best_idx {
                None => true,
                Some(current)
                    if compare_control_label_support(candidate, &facts[current])
                        == Ordering::Less =>
                {
                    true
                }
                Some(current)
                    if compare_control_label_support(candidate, &facts[current])
                        == Ordering::Greater =>
                {
                    false
                }
                Some(_) if score > best_score + 1e-9 => true,
                Some(current_best_idx)
                    if (score - best_score).abs() <= 1e-9
                        && compare_ranked_context_facts_with_focus(
                            candidate,
                            &facts[current_best_idx],
                            temporal_focus_ref,
                        ) == Ordering::Less =>
                {
                    true
                }
                _ => false,
            };

            if is_better {
                best_idx = Some(idx);
                best_score = score;
                best_alignment = temporal_alignment;
            }
        }

        let Some(best_idx) = best_idx else {
            break;
        };
        if !selected.is_empty() && best_alignment < MIN_TEMPORAL_ALIGNMENT_TO_FILL_BUDGET {
            break;
        }
        let chosen = facts.remove(best_idx);
        *source_counts
            .entry(chosen.fact.source_episode.clone())
            .or_default() += 1;
        selected.push(chosen);
    }

    let selected = prune_redundant_selected_facts(selected, &query_terms, temporal_focus_ref);
    if !selected_results_meet_grounding_floor(&selected, &query_terms, &anchor_terms) {
        return Vec::new();
    }

    selected
}

fn selected_results_meet_grounding_floor(
    selected: &[RankedContextFact],
    query_terms: &[String],
    anchor_terms: &HashSet<String>,
) -> bool {
    if selected.is_empty() || query_terms.len() < 4 {
        return !selected.is_empty();
    }

    if selected.iter().any(|fact| {
        matches!(
            fact.evidence.admission_basis,
            Some(super::types::AdmissionBasis::Semantic)
        ) || matches!(
            fact.retrieval_tier,
            RetrievalTier::SourceExpanded
                | RetrievalTier::GraphExpanded
                | RetrievalTier::SemanticExpanded
        )
    }) {
        return true;
    }

    let first_person_query = query_terms
        .iter()
        .any(|term| matches!(term.as_str(), "i" | "me" | "my" | "mine"));
    if first_person_query
        && selected
            .iter()
            .any(|fact| fact.fact.fact_type == FactType::Experience.as_str())
    {
        return true;
    }

    let mut matched_terms = HashSet::new();
    for fact in selected {
        matched_terms.extend(matched_query_terms_for_fact(&fact.fact, query_terms));
    }

    let coverage = matched_terms.len() as f64 / query_terms.len() as f64;
    if !anchor_terms.is_empty()
        && selected
            .iter()
            .any(|fact| anchor_term_hits_for_fact(fact, anchor_terms) > 0)
    {
        return true;
    }

    let min_terms = if query_terms.len() >= 8 { 3 } else { 2 };
    matched_terms.len() >= min_terms && coverage >= MIN_QUERY_GROUNDING_RATIO
}

/// Sorts ranked facts using the no-focus comparator for test assertions.
///
/// Production sorting uses [`sort_ranked_context_facts_for_timeline`] or the
/// focus-aware selection path. This helper gives tests a deterministic,
/// focus-free sort without constructing a `TemporalWindow`.
#[cfg(test)]
pub(crate) fn sort_ranked_context_facts(facts: &mut [RankedContextFact]) {
    facts.sort_by(compare_ranked_context_facts);
}

pub(crate) fn sort_ranked_context_facts_for_timeline(facts: &mut [RankedContextFact]) {
    facts.sort_by(|a, b| {
        a.fact
            .t_valid
            .cmp(&b.fact.t_valid)
            .then_with(|| a.fact.fact_id.cmp(&b.fact.fact_id))
    });
}

pub(crate) fn apply_time_window(
    facts: &mut Vec<RankedContextFact>,
    window_start: Option<DateTime<Utc>>,
    window_end: Option<DateTime<Utc>>,
) {
    if window_start.is_none() && window_end.is_none() {
        return;
    }

    facts.retain(|ranked| {
        let after_start = window_start.is_none_or(|start| ranked.fact.t_valid >= start);
        let before_end = window_end.is_none_or(|end| ranked.fact.t_valid <= end);
        after_start && before_end
    });
}

/// The reordering input for [`demote_superseded`].
pub(crate) struct DemoteSupersededRequest<'a> {
    pub(crate) items: &'a [AssembledContextItem],
}

/// The fact that replaced `item`, when a relation names one that is present.
///
/// Only `Supersession` and `Correction` name a winner: a `Duplicate` is
/// redundancy rather than staleness, and demoting one can remove the only
/// surviving copy once decay retires its partner. A relation whose target is
/// absent from the pack, or names the item itself, resolves to `None` — the
/// caller then leaves the order alone.
fn supersession_target<'a>(
    item: &'a AssembledContextItem,
    present: &HashSet<&str>,
) -> Option<&'a str> {
    let metadata = item.reconciliation.as_ref()?;
    metadata.relations.iter().find_map(|relation| {
        if !relation.outcome.has_direction() {
            return None;
        }
        let target = relation.superseded_by_fact_id.as_deref()?;
        if target == item.fact_id.as_str() || !present.contains(target) {
            return None;
        }
        Some(target)
    })
}

/// Reorder so a superseded fact sits immediately after its successor, when
/// the successor is present in the same pack. Pure: no I/O, no clock.
///
/// This is a post-assembly reordering, not a scoring term — successor presence
/// is unknowable until candidates are selected, so the rule adds no constant
/// and no second candidate axis (ADR-0074). With no successor in the pack the
/// predecessor keeps its rank: demoted and alone it would be the least-stale
/// value a reader has, and dropping it further can push it out of the budget
/// entirely.
pub(crate) fn demote_superseded(request: DemoteSupersededRequest<'_>) -> Vec<AssembledContextItem> {
    let items = request.items;
    let present: HashSet<&str> = items.iter().map(|item| item.fact_id.as_str()).collect();

    // Successor fact id -> the predecessors to place under it, in pack order.
    let mut targets: Vec<Option<&str>> = Vec::with_capacity(items.len());
    let mut predecessors: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, item) in items.iter().enumerate() {
        let target = supersession_target(item, &present);
        if let Some(target) = target {
            predecessors.entry(target).or_default().push(index);
        }
        targets.push(target);
    }

    let demoted = |index: usize| targets[index].is_some();
    let mut emitted = vec![false; items.len()];
    let mut out: Vec<AssembledContextItem> = Vec::with_capacity(items.len());

    // Depth-first so a predecessor lands directly under its successor while
    // still collecting anything demoted below *it*. The `emitted` check is
    // what makes the walk terminate on a cycle without a pass bound.
    fn flush(
        index: usize,
        items: &[AssembledContextItem],
        predecessors: &HashMap<&str, Vec<usize>>,
        emitted: &mut [bool],
        out: &mut Vec<AssembledContextItem>,
    ) {
        if emitted[index] {
            return;
        }
        emitted[index] = true;
        out.push(items[index].clone());
        if let Some(indices) = predecessors.get(items[index].fact_id.as_str()) {
            for &next in indices {
                flush(next, items, predecessors, emitted, out);
            }
        }
    }

    for index in 0..items.len() {
        if emitted[index] || demoted(index) {
            // A demoted item is placed by its successor instead.
            continue;
        }
        flush(index, items, &predecessors, &mut emitted, &mut out);
    }

    // Anything still unplaced — only reachable through a cycle among
    // demotions — goes back in pack order rather than being dropped.
    for index in 0..items.len() {
        flush(index, items, &predecessors, &mut emitted, &mut out);
    }

    out
}

/// Collapse exact-content facts only when the relation reader supplied a
/// visible persisted Duplicate group. Response order selects the representative;
/// independent relation summaries are retained on it.
pub(crate) fn deduplicate_admitted_view(
    items: Vec<AssembledContextItem>,
    duplicate_groups: &[BTreeSet<String>],
) -> Vec<AssembledContextItem> {
    let mut parent = HashMap::<String, String>::new();
    for group in duplicate_groups.iter().filter(|group| group.len() > 1) {
        let mut ids = group.iter();
        let Some(first) = ids.next() else { continue };
        parent.entry(first.clone()).or_insert_with(|| first.clone());
        for id in ids {
            parent.entry(id.clone()).or_insert_with(|| id.clone());
            union_duplicate_roots(&mut parent, first, id);
        }
    }

    if parent.is_empty() {
        return items;
    }

    let mut selected = Vec::<AssembledContextItem>::with_capacity(items.len());
    let mut selected_by_identity = HashMap::<(String, String), usize>::new();
    for item in items {
        let Some(root) = duplicate_root(&parent, &item.fact_id) else {
            selected.push(item);
            continue;
        };
        let identity = (root, normalize_text(&item.content));
        if let Some(index) = selected_by_identity.get(&identity).copied() {
            merge_duplicate_reconciliation(&mut selected[index], item);
        } else {
            selected_by_identity.insert(identity, selected.len());
            selected.push(item);
        }
    }

    selected
}

fn duplicate_root(parent: &HashMap<String, String>, id: &str) -> Option<String> {
    let mut root = parent.get(id)?.clone();
    while let Some(next) = parent.get(&root) {
        if next == &root {
            break;
        }
        root = next.clone();
    }
    Some(root)
}

fn union_duplicate_roots(parent: &mut HashMap<String, String>, left: &str, right: &str) {
    let left_root = duplicate_root(parent, left).unwrap_or_else(|| left.to_string());
    let right_root = duplicate_root(parent, right).unwrap_or_else(|| right.to_string());
    if left_root == right_root {
        return;
    }

    let (root, child) = if left_root < right_root {
        (left_root, right_root)
    } else {
        (right_root, left_root)
    };
    parent.insert(child, root);
}

fn merge_duplicate_reconciliation(
    representative: &mut AssembledContextItem,
    duplicate: AssembledContextItem,
) {
    let Some(duplicate_metadata) = duplicate.reconciliation else {
        return;
    };
    let Some(representative_metadata) = representative.reconciliation.as_mut() else {
        representative.reconciliation = Some(duplicate_metadata);
        return;
    };

    for relation in duplicate_metadata.relations {
        if !representative_metadata
            .relations
            .iter()
            .any(|existing| existing.relation_id == relation.relation_id)
        {
            representative_metadata.relations.push(relation);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // -----------------------------------------------------------------------
    // demote_superseded — the ADR-0074 ordering policy.
    //
    // Three rules, one scenario each: demote when the successor is present,
    // leave the ranking alone when it is not, and never demote a duplicate.
    // They run on constructed items with no database because the policy is
    // pure; only the wiring in `retrieval.rs` needs a store.
    // -----------------------------------------------------------------------

    use crate::models::claim::ClaimRelationOutcome;
    use crate::models::{ClaimReconciliationMetadata, ClaimRelationSummary};

    fn item(fact_id: &str) -> AssembledContextItem {
        AssembledContextItem {
            fact_id: fact_id.to_string(),
            content: format!("content of {fact_id}"),
            ..Default::default()
        }
    }

    fn item_with_content(fact_id: &str, content: &str) -> AssembledContextItem {
        AssembledContextItem {
            fact_id: fact_id.to_string(),
            content: content.to_string(),
            source_episode: format!("episode:{fact_id}"),
            ..Default::default()
        }
    }

    /// An item carrying one relation of `outcome` naming `target` as the fact
    /// that replaced it.
    fn item_with_relation(
        fact_id: &str,
        outcome: ClaimRelationOutcome,
        target: Option<&str>,
    ) -> AssembledContextItem {
        let mut built = item(fact_id);
        built.reconciliation = Some(ClaimReconciliationMetadata {
            claim_ids: vec![format!("claim:{fact_id}")],
            relations: vec![ClaimRelationSummary {
                relation_id: format!("claim_relation:{fact_id}"),
                outcome,
                counterpart_source_episode_id: Some(format!("episode:{fact_id}")),
                superseded_by_fact_id: target.map(str::to_string),
                reason_code: outcome.to_string(),
                evaluator_version: "test".to_string(),
            }],
        });
        built
    }

    fn order(items: &[AssembledContextItem]) -> Vec<&str> {
        items.iter().map(|i| i.fact_id.as_str()).collect()
    }

    #[test]
    fn demotes_predecessor_below_successor() {
        let before = vec![
            item_with_relation(
                "fact:old",
                ClaimRelationOutcome::Supersession,
                Some("fact:new"),
            ),
            item("fact:new"),
            item("fact:other"),
        ];

        let after = demote_superseded(DemoteSupersededRequest { items: &before });

        assert_eq!(
            order(&after),
            vec!["fact:new", "fact:old", "fact:other"],
            "the superseded fact must sit immediately after its successor"
        );
        assert_eq!(
            after.len(),
            before.len(),
            "reordering must never add or drop an item"
        );
    }

    #[test]
    fn leaves_ranking_untouched_when_successor_is_absent() {
        let before = vec![
            item_with_relation(
                "fact:old",
                ClaimRelationOutcome::Supersession,
                Some("fact:not-in-pack"),
            ),
            item("fact:other"),
        ];

        let after = demote_superseded(DemoteSupersededRequest { items: &before });

        assert_eq!(
            order(&after),
            vec!["fact:old", "fact:other"],
            "with no successor present the predecessor keeps its rank — it is the least-stale value a reader has"
        );
        assert!(
            after.iter().any(|i| i.fact_id == "fact:old"),
            "the predecessor must survive the budget, not be pushed out"
        );
    }

    #[test]
    fn never_demotes_duplicate_outcome() {
        let before = vec![
            item_with_relation("fact:a", ClaimRelationOutcome::Duplicate, Some("fact:c")),
            item("fact:c"),
        ];

        let after = demote_superseded(DemoteSupersededRequest { items: &before });

        assert_eq!(
            order(&after),
            vec!["fact:a", "fact:c"],
            "a duplicate is redundancy, not staleness; demoting it can remove the only surviving copy"
        );
        assert_eq!(
            after.len(),
            2,
            "both facts must remain present after the reorder"
        );
    }

    #[test]
    fn deduplicates_normalized_identical_content_only_with_visible_duplicate_group() {
        let mut representative = item_with_content("fact:a", "ARR is legacy");
        representative.reconciliation = Some(ClaimReconciliationMetadata {
            claim_ids: vec!["claim:a".to_string()],
            relations: vec![ClaimRelationSummary {
                relation_id: "claim_relation:ab".to_string(),
                outcome: ClaimRelationOutcome::Duplicate,
                counterpart_source_episode_id: Some("episode:b".to_string()),
                superseded_by_fact_id: None,
                reason_code: "duplicate".to_string(),
                evaluator_version: "test".to_string(),
            }],
        });
        let mut duplicate = item_with_content("fact:b", " arr   IS legacy ");
        duplicate.reconciliation = Some(ClaimReconciliationMetadata {
            claim_ids: vec!["claim:b".to_string()],
            relations: vec![ClaimRelationSummary {
                relation_id: "claim_relation:ab".to_string(),
                outcome: ClaimRelationOutcome::Duplicate,
                counterpart_source_episode_id: Some("episode:a".to_string()),
                superseded_by_fact_id: None,
                reason_code: "duplicate".to_string(),
                evaluator_version: "test".to_string(),
            }],
        });

        let deduplicated = deduplicate_admitted_view(
            vec![representative, duplicate],
            &[BTreeSet::from(["fact:a".to_string(), "fact:b".to_string()])],
        );

        assert_eq!(order(&deduplicated), vec!["fact:a"]);
        assert_eq!(deduplicated[0].source_episode, "episode:fact:a");
        assert_eq!(
            deduplicated[0]
                .reconciliation
                .as_ref()
                .expect("representative retains relation metadata")
                .relations
                .len(),
            1,
            "the same persisted relation is represented once"
        );
    }

    #[test]
    fn keeps_identical_content_when_no_visible_duplicate_group_exists() {
        let items = vec![
            item_with_content("fact:a", "ARR is legacy"),
            item_with_content("fact:b", "ARR is legacy"),
        ];

        let deduplicated = deduplicate_admitted_view(items, &[]);

        assert_eq!(order(&deduplicated), vec!["fact:a", "fact:b"]);
    }

    #[test]
    fn keeps_different_content_even_when_facts_share_a_duplicate_group() {
        let items = vec![
            item_with_content("fact:a", "ARR is legacy"),
            item_with_content("fact:b", "ARR is current"),
        ];

        let deduplicated = deduplicate_admitted_view(
            items,
            &[BTreeSet::from(["fact:a".to_string(), "fact:b".to_string()])],
        );

        assert_eq!(order(&deduplicated), vec!["fact:a", "fact:b"]);
    }

    #[test]
    fn correction_demotes_the_same_way_supersession_does() {
        let before = vec![
            item_with_relation(
                "fact:wrong",
                ClaimRelationOutcome::Correction,
                Some("fact:right"),
            ),
            item("fact:right"),
        ];

        let after = demote_superseded(DemoteSupersededRequest { items: &before });

        assert_eq!(order(&after), vec!["fact:right", "fact:wrong"]);
    }

    #[test]
    fn a_relation_naming_no_target_leaves_the_order_alone() {
        // The successor's own entry deliberately names no replacement. If it
        // named itself, an item could be demoted below itself.
        let mut winning = item_with_relation(
            "fact:new",
            ClaimRelationOutcome::Supersession,
            Some("fact:new"),
        );
        // Re-read as the successor's view: target absent.
        winning
            .reconciliation
            .as_mut()
            .expect("relation present")
            .relations[0]
            .superseded_by_fact_id = None;
        let before = vec![item("fact:old"), winning];

        let after = demote_superseded(DemoteSupersededRequest { items: &before });

        assert_eq!(
            order(&after),
            vec!["fact:old", "fact:new"],
            "a None target must leave the order alone"
        );
    }

    #[test]
    fn demotion_is_idempotent() {
        let before = vec![
            item_with_relation(
                "fact:old",
                ClaimRelationOutcome::Supersession,
                Some("fact:new"),
            ),
            item("fact:new"),
        ];
        let once = demote_superseded(DemoteSupersededRequest { items: &before });
        let twice = demote_superseded(DemoteSupersededRequest { items: &once });

        assert_eq!(order(&once), order(&twice));
    }

    #[test]
    fn ranked_graph_candidate_carries_anchor_provenance_into_admission() {
        let cutoff = Utc::now();
        let mut fact = create_test_fact("fact:graph-related", cutoff);
        fact.content = "An unrelated note without lexical overlap.".to_string();
        fact.entity_links = vec!["entity:atlas".to_string()];
        let origin = super::super::types::GraphAnchorOrigin::QueryEntity {
            entity_id: "entity:alice".to_string(),
        };
        let trace = super::super::graph::GraphTrace {
            anchor_entity_id: "entity:alice".to_string(),
            anchor_origin: origin.clone(),
            anchor_canonical_name: "Alice".to_string(),
            hop_count: 2,
            path: vec![
                "entity:alice".to_string(),
                "entity:atlas".to_string(),
                "entity:related".to_string(),
            ],
        };
        let ranked = build_ranked_context_facts(
            BuildRankedContextFactsRequest {
                lexical_facts: Vec::new(),
                graph_facts: vec![GraphCandidate {
                    fact,
                    rationale: "relationship path".to_string(),
                    origin_factor: 1.0,
                    trace,
                }],
                community_facts: Vec::new(),
                semantic_facts: Vec::new(),
                query_opt: Some("What is the connection path between Alice and Atlas?"),
                semantic_available: false,
                reranking_available: false,
                cutoff,
            },
            |_, _| 0.8,
        );
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].evidence.graph_anchor_origin, Some(origin));
        assert_eq!(ranked[0].evidence.hop_count, Some(2));

        let query = super::super::admission::build_query_evidence(
            Some("What is the connection path between Alice and Atlas?"),
            Vec::new(),
            &[],
            &super::super::query_mode::QueryFlags {
                wants_graph_path: true,
                ..super::super::query_mode::QueryFlags::default()
            },
        );
        let access = crate::models::AccessPayload::default();
        let policy = super::super::admission::AdmissionPolicy::new(0.7, cutoff, &access);
        let admitted = super::super::admission::admit_ranked_candidates(
            &query,
            ranked,
            &policy,
            #[cfg(feature = "eval-support")]
            None,
        );
        assert_eq!(admitted.len(), 1);
        assert_eq!(
            admitted[0].evidence.admission_basis,
            Some(super::super::types::AdmissionBasis::GraphRelationship)
        );
    }

    #[test]
    fn canonical_fact_replacement_preserves_graph_anchor_evidence() {
        let cutoff = fixed_temporal_cutoff();
        let origin = super::super::types::GraphAnchorOrigin::AdmittedSeed {
            fact_id: "fact:seed".to_string(),
        };
        let mut graph_fact = create_test_fact("fact:old", cutoff);
        graph_fact.content = "same content".to_string();
        graph_fact.fact_type = "note".to_string();
        graph_fact.ft_score = 0.1;
        let mut semantic_fact = create_test_fact("fact:new", cutoff);
        semantic_fact.content = "same content".to_string();
        semantic_fact.fact_type = "experience".to_string();
        semantic_fact.ft_score = 0.8;
        let trace = super::super::graph::GraphTrace {
            anchor_entity_id: "entity:alice".to_string(),
            anchor_origin: origin.clone(),
            anchor_canonical_name: "Alice".to_string(),
            hop_count: 1,
            path: vec!["entity:alice".to_string(), "entity:bob".to_string()],
        };
        let ranked = build_ranked_context_facts(
            BuildRankedContextFactsRequest {
                lexical_facts: Vec::new(),
                graph_facts: vec![GraphCandidate {
                    fact: graph_fact,
                    rationale: "relationship path".to_string(),
                    origin_factor: 1.0,
                    trace,
                }],
                community_facts: Vec::new(),
                semantic_facts: vec![super::super::types::SemanticCandidate {
                    fact: semantic_fact,
                    rationale: "semantic retrieval".to_string(),
                    similarity: 0.82,
                }],
                query_opt: None,
                semantic_available: true,
                reranking_available: false,
                cutoff,
            },
            |_, _| 0.8,
        );

        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].fact.fact_id, "fact:new");
        assert_eq!(ranked[0].evidence.graph_anchor_origin, Some(origin));
        assert_eq!(ranked[0].evidence.hop_count, Some(1));
    }

    #[test]
    fn graph_rank_weight_penalizes_deeper_matches() {
        let one_hop = graph_rank_weight(0, 1, 1.0);
        let two_hop = graph_rank_weight(0, 2, 1.0);
        let weak_one_hop = graph_rank_weight(3, 1, 0.5);

        assert!(one_hop > two_hop);
        assert!(one_hop > weak_one_hop);
    }

    // -----------------------------------------------------------------------
    // Tests relocated from context.rs — build_ranked_context_facts,
    // ranked_relevance_score, select_ranked_context_facts, and
    // prune_redundant_selected_facts scenario coverage.
    // -----------------------------------------------------------------------

    use crate::memory::retrieval::temporal::infer_temporal_window;

    fn create_test_fact(fact_id: &str, t_valid: DateTime<Utc>) -> Fact {
        Fact {
            fact_id: fact_id.to_string(),
            fact_type: "note".to_string(),
            content: "Test content".to_string(),
            quote: "Test quote".to_string(),
            source_episode: "episode:123".to_string(),
            t_valid,
            t_ingested: t_valid,
            t_invalid: None,
            t_invalid_ingested: None,
            confidence: 1.0,
            index_keys: vec![],
            access_count: 0,
            last_accessed: None,
            entity_links: vec![],
            scope: "org".to_string(),
            policy_tags: vec![],
            provenance: crate::models::Provenance::manual(),
            ft_score: 0.0,
        }
    }

    fn create_ranked_test_fact(
        fact_id: &str,
        source_episode: &str,
        t_valid: DateTime<Utc>,
        fusion_score: f64,
        ft_score: f64,
        access_count: i64,
        index_keys: &[&str],
    ) -> RankedContextFact {
        let mut fact = create_test_fact(fact_id, t_valid);
        fact.source_episode = source_episode.to_string();
        fact.ft_score = ft_score;
        fact.access_count = access_count;
        fact.index_keys = index_keys.iter().map(|key| (*key).to_string()).collect();

        RankedContextFact {
            fact,
            evidence: CandidateEvidence::default(),
            rationale: "test rationale".to_string(),
            retrieval_tier: RetrievalTier::Direct,
            fusion_score,
            source_priority: 0,
            decayed_confidence: 1.0,
            query_alignment_factor: 1.0,
            grounding_score: 1.0,
            semantic_available: false,
            matched_query_terms: Vec::new(),
            graph_trace: None,
        }
    }

    fn fixed_temporal_cutoff() -> DateTime<Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-04-08T12:00:00Z")
            .expect("cutoff")
            .with_timezone(&Utc)
    }

    #[test]
    fn selection_preserves_semantic_admission_when_fusion_keeps_a_lexical_tier() {
        let mut candidate = create_ranked_test_fact(
            "fact:donation",
            "episode:donation",
            fixed_temporal_cutoff(),
            0.5,
            1.0,
            0,
            &[],
        );
        candidate.fact.content = "They gave it away yesterday.".into();
        candidate.evidence.semantic_similarity = Some(0.9);
        candidate.evidence.admission_basis = Some(super::super::types::AdmissionBasis::Semantic);
        let selected = select_ranked_context_facts(
            vec![candidate],
            1,
            None,
            vec![
                "morgan".into(),
                "vehicle".into(),
                "charity".into(),
                "family".into(),
                "local".into(),
            ],
        );
        assert_eq!(
            selected.len(),
            1,
            "a lexical tier does not cancel separately verified semantic admission"
        );
    }

    #[test]
    fn query_is_first_person_memory_recognizes_contractions() {
        assert!(query_is_first_person_memory(
            "I'm planning a weekend getaway and want something creatively fulfilling"
        ));
        assert!(query_is_first_person_memory(
            "I've decided to focus on original music projects"
        ));
        assert!(query_is_first_person_memory(
            "My reviews felt less authentic over time"
        ));
        assert!(!query_is_first_person_memory(
            "What activities feel creatively fulfilling for a music lover?"
        ));
    }

    #[test]
    fn build_ranked_context_facts_promotes_temporal_tier_over_direct() {
        let cutoff = Utc::now();
        let fact = create_test_fact("fact:temporal", cutoff - chrono::Duration::days(1));

        let ranked = build_ranked_context_facts(
            BuildRankedContextFactsRequest {
                lexical_facts: vec![
                    (fact.clone(), RetrievalTier::Direct),
                    (fact, RetrievalTier::TemporalExpanded),
                ],
                graph_facts: Vec::new(),
                community_facts: Vec::new(),
                semantic_facts: Vec::new(),
                query_opt: Some("march 2026 launch review"),
                semantic_available: false,
                reranking_available: false,
                cutoff,
            },
            crate::memory::retrieval::fact_decayed_confidence,
        );

        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].retrieval_tier, RetrievalTier::TemporalExpanded);
        assert!(ranked[0].rationale.contains("tier=temporal"));
    }

    #[test]
    fn fused_candidates_keep_lexical_rank_before_the_candidate_cap() {
        let cutoff = fixed_temporal_cutoff();
        let expected: Vec<_> = (0..32).map(|index| format!("fact:{index:02}")).collect();
        let lexical_facts = expected
            .iter()
            .map(|id| {
                let mut fact = create_test_fact(id, cutoff);
                fact.content = format!("Distinct {id}");
                (fact, RetrievalTier::Direct)
            })
            .collect();

        let ranked = build_ranked_context_facts(
            BuildRankedContextFactsRequest {
                lexical_facts,
                graph_facts: Vec::new(),
                community_facts: Vec::new(),
                semantic_facts: Vec::new(),
                query_opt: None,
                semantic_available: false,
                reranking_available: false,
                cutoff,
            },
            |_, _| 1.0,
        );

        let actual: Vec<_> = ranked
            .into_iter()
            .map(|candidate| candidate.fact.fact_id)
            .collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn raw_similarity_survives_fusion_with_a_lexical_candidate() {
        use crate::memory::retrieval::types::SemanticCandidate;

        let cutoff = fixed_temporal_cutoff();
        let fact = create_test_fact("fact:semantic-fusion", cutoff);
        let ranked = build_ranked_context_facts(
            BuildRankedContextFactsRequest {
                lexical_facts: vec![(fact.clone(), RetrievalTier::Direct)],
                graph_facts: Vec::new(),
                community_facts: Vec::new(),
                semantic_facts: vec![SemanticCandidate {
                    fact,
                    rationale: "semantic retrieval".into(),
                    similarity: 0.82,
                }],
                query_opt: Some("specific configuration question"),
                semantic_available: true,
                reranking_available: false,
                cutoff,
            },
            |_, _| 0.9,
        );

        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].evidence.semantic_similarity, Some(0.82));
    }

    #[test]
    fn semantic_evidence_stays_with_its_fact_id_when_content_deduplicates() {
        let cutoff = fixed_temporal_cutoff();
        let mut retained = create_test_fact("fact:retained", cutoff);
        let mut incoming = create_test_fact("fact:incoming", cutoff);
        retained.content = "same content".into();
        retained.ft_score = 4.0;
        incoming.content = "same content".into();
        incoming.ft_score = 2.0;
        let ranked = build_ranked_context_facts(
            BuildRankedContextFactsRequest {
                lexical_facts: vec![(retained, RetrievalTier::Direct)],
                graph_facts: Vec::new(),
                community_facts: Vec::new(),
                semantic_facts: vec![super::super::types::SemanticCandidate {
                    fact: incoming,
                    rationale: "semantic retrieval".to_string(),
                    similarity: 0.82,
                }],
                query_opt: None,
                semantic_available: true,
                reranking_available: false,
                cutoff,
            },
            |_, _| 0.8,
        );

        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].fact.fact_id, "fact:retained");
        assert_eq!(ranked[0].evidence.semantic_similarity, None);
    }

    #[test]
    fn semantic_evidence_moves_only_with_a_replaced_canonical_fact() {
        let cutoff = fixed_temporal_cutoff();
        let mut retained = create_test_fact("fact:retained", cutoff);
        let mut incoming = create_test_fact("fact:incoming", cutoff);
        retained.content = "same content".into();
        incoming.content = "same content".into();
        incoming.fact_type = "experience".to_string();
        let ranked = build_ranked_context_facts(
            BuildRankedContextFactsRequest {
                lexical_facts: vec![(retained, RetrievalTier::Direct)],
                graph_facts: Vec::new(),
                community_facts: Vec::new(),
                semantic_facts: vec![super::super::types::SemanticCandidate {
                    fact: incoming,
                    rationale: "semantic retrieval".to_string(),
                    similarity: 0.82,
                }],
                query_opt: None,
                semantic_available: true,
                reranking_available: false,
                cutoff,
            },
            |_, _| 0.8,
        );

        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].fact.fact_id, "fact:incoming");
        assert_eq!(ranked[0].evidence.semantic_similarity, Some(0.82));
    }

    #[test]
    fn build_ranked_context_facts_weights_graph_results_by_origin_factor() {
        let cutoff = Utc::now();

        let mut inferred = create_test_fact("fact:inferred", cutoff - chrono::Duration::days(1));
        inferred.content = "Inferred fact content from beta community".to_string();
        let mut extracted = create_test_fact("fact:extracted", cutoff - chrono::Duration::days(1));
        extracted.content = "Extracted fact content from alpha community".to_string();

        let mut ranked = build_ranked_context_facts(
            BuildRankedContextFactsRequest {
                lexical_facts: Vec::new(),
                graph_facts: Vec::new(),
                community_facts: vec![
                    super::super::types::CommunityFactCandidate {
                        fact: inferred,
                        rationale: "matched community summary via community:beta".to_string(),
                        origin_factor: 0.2,
                        evidence: super::super::types::CommunityAdmissionEvidence {
                            community_id: "community:beta".to_string(),
                            member_entity_id: "entity:beta".to_string(),
                            summary_terms: vec!["launch".to_string(), "workstream".to_string()],
                            matched_summary_terms: vec![
                                "launch".to_string(),
                                "workstream".to_string(),
                            ],
                        },
                    },
                    super::super::types::CommunityFactCandidate {
                        fact: extracted,
                        rationale: "matched community summary via community:alpha".to_string(),
                        origin_factor: 1.0,
                        evidence: super::super::types::CommunityAdmissionEvidence {
                            community_id: "community:alpha".to_string(),
                            member_entity_id: "entity:alpha".to_string(),
                            summary_terms: vec!["launch".to_string(), "workstream".to_string()],
                            matched_summary_terms: vec![
                                "launch".to_string(),
                                "workstream".to_string(),
                            ],
                        },
                    },
                ],
                semantic_facts: Vec::new(),
                query_opt: Some("launch workstream"),
                semantic_available: false,
                reranking_available: false,
                cutoff,
            },
            crate::memory::retrieval::fact_decayed_confidence,
        );
        sort_ranked_context_facts(&mut ranked);

        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].fact.fact_id, "fact:extracted");
        assert_eq!(ranked[1].fact.fact_id, "fact:inferred");
    }

    #[test]
    fn ranked_relevance_score_softly_penalizes_frequently_accessed_facts() {
        let cutoff = Utc::now();
        let cold = create_ranked_test_fact(
            "fact:cold",
            "episode:cold",
            cutoff,
            10.0,
            5.0,
            0,
            &["alpha"],
        );
        let hot =
            create_ranked_test_fact("fact:hot", "episode:hot", cutoff, 10.0, 5.0, 50, &["alpha"]);

        assert!(ranked_relevance_score(&cold) > ranked_relevance_score(&hot));
    }

    #[test]
    fn ranked_relevance_score_prefers_experience_facts_when_other_signals_tie() {
        let cutoff = Utc::now();
        let mut note = create_ranked_test_fact(
            "fact:note",
            "episode:shared",
            cutoff,
            10.0,
            5.0,
            0,
            &["hotel", "quiet"],
        );
        note.fact.fact_type = "note".to_string();

        let mut experience = create_ranked_test_fact(
            "fact:experience",
            "episode:shared",
            cutoff,
            10.0,
            5.0,
            0,
            &["hotel", "quiet"],
        );
        experience.fact.fact_type = "experience".to_string();

        assert!(
            ranked_relevance_score(&experience) > ranked_relevance_score(&note),
            "experience memories should beat otherwise identical generic notes"
        );
    }

    #[test]
    fn build_ranked_context_facts_prefers_user_memories_for_first_person_queries() {
        let cutoff = Utc::now();

        let mut user_fact = create_test_fact("fact:user", cutoff);
        user_fact.content =
            "User: I was thrilled to hear modern beats blended with Pacific sounds live."
                .to_string();
        user_fact.quote = user_fact.content.clone();
        user_fact.ft_score = 4.0;

        let mut assistant_fact = create_test_fact("fact:assistant", cutoff);
        assistant_fact.content =
            "Assistant: It sounds like live music gives you a strong sense of cultural connection."
                .to_string();
        assistant_fact.quote = assistant_fact.content.clone();
        assistant_fact.ft_score = 4.0;

        let mut ranked = build_ranked_context_facts(
            BuildRankedContextFactsRequest {
                lexical_facts: vec![
                    (assistant_fact, RetrievalTier::Direct),
                    (user_fact, RetrievalTier::Direct),
                ],
                graph_facts: Vec::new(),
                community_facts: Vec::new(),
                semantic_facts: Vec::new(),
                query_opt: Some(
                    "I recently attended an event where there was a unique blend of modern beats with Pacific sounds.",
                ),
                semantic_available: false,
                reranking_available: false,
                cutoff,
            },
            crate::memory::retrieval::fact_decayed_confidence,
        );
        sort_ranked_context_facts(&mut ranked);

        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].fact.fact_id, "fact:user");
        assert_eq!(ranked[1].fact.fact_id, "fact:assistant");
    }

    #[test]
    fn select_ranked_context_facts_filters_out_of_window_candidates_without_temporal_support() {
        let temporal_focus =
            infer_temporal_window("july 2025", fixed_temporal_cutoff()).expect("temporal focus");
        let query_terms =
            crate::shared::search::search_query_terms("platform planning notes july 2025");

        let july_candidate_time = chrono::DateTime::parse_from_rfc3339("2025-07-10T10:00:00Z")
            .expect("july candidate timestamp")
            .with_timezone(&Utc);
        let october_candidate_time = chrono::DateTime::parse_from_rfc3339("2025-10-13T10:00:00Z")
            .expect("october candidate timestamp")
            .with_timezone(&Utc);

        let july_candidate = RankedContextFact {
            fact: Fact {
                content: "Platform planning notes were finalized in July 2025.".to_string(),
                ..create_ranked_test_fact(
                    "fact:july",
                    "episode:july",
                    july_candidate_time,
                    2.0,
                    6.0,
                    0,
                    &[],
                )
                .fact
            },
            retrieval_tier: RetrievalTier::Direct,
            ..create_ranked_test_fact(
                "fact:july",
                "episode:july",
                july_candidate_time,
                2.0,
                6.0,
                0,
                &[],
            )
        };

        let october_semantic_candidate = RankedContextFact {
            fact: Fact {
                content: "October 2025 summary: Platform 2.3 patch release updates.".to_string(),
                ..create_ranked_test_fact(
                    "fact:october",
                    "episode:october",
                    october_candidate_time,
                    1.8,
                    5.0,
                    0,
                    &[],
                )
                .fact
            },
            retrieval_tier: RetrievalTier::SemanticExpanded,
            ..create_ranked_test_fact(
                "fact:october",
                "episode:october",
                october_candidate_time,
                1.8,
                5.0,
                0,
                &[],
            )
        };

        let selected = select_ranked_context_facts(
            vec![october_semantic_candidate, july_candidate],
            5,
            Some(temporal_focus),
            query_terms,
        );

        let fact_ids = selected
            .iter()
            .map(|fact| fact.fact.fact_id.as_str())
            .collect::<Vec<_>>();

        assert_eq!(fact_ids, vec!["fact:july"]);
    }

    #[test]
    fn select_ranked_context_facts_respects_model_reranking_order() {
        let cutoff = fixed_temporal_cutoff();
        let mut model_preferred = create_ranked_test_fact(
            "fact:model-preferred",
            "episode:model-preferred",
            cutoff,
            0.01,
            0.0,
            0,
            &[],
        );
        model_preferred.evidence.reranking = Some(serde_json::json!({
            "relevance_logit": 2.0
        }));

        let mut fusion_preferred = create_ranked_test_fact(
            "fact:fusion-preferred",
            "episode:fusion-preferred",
            cutoff,
            100.0,
            0.0,
            0,
            &[],
        );
        fusion_preferred.evidence.reranking = Some(serde_json::json!({
            "relevance_logit": 1.0
        }));

        let selected = select_ranked_context_facts(
            vec![fusion_preferred, model_preferred],
            1,
            None,
            Vec::new(),
        );

        assert_eq!(
            selected[0].fact.fact_id, "fact:model-preferred",
            "the cross-encoder result must survive final budget selection"
        );
    }

    #[test]
    fn select_ranked_context_facts_matches_relative_event_date_to_source_timestamp() {
        let temporal_focus = infer_temporal_window("March 16, 2022", fixed_temporal_cutoff())
            .expect("temporal focus");
        let source_time = chrono::DateTime::parse_from_rfc3339("2022-03-17T15:47:00Z")
            .expect("source timestamp")
            .with_timezone(&Utc);
        let mut candidate = create_ranked_test_fact(
            "fact:bowling-yesterday",
            "episode:conversation-47",
            source_time,
            1.0,
            0.0,
            0,
            &[],
        );
        candidate.fact.fact_type = FactType::Experience.as_str().to_string();
        candidate.fact.content =
            "James: By the way, yesterday I went bowling and got 2 strikes.".to_string();
        candidate.retrieval_tier = RetrievalTier::TemporalExpanded;

        let selected = select_ranked_context_facts(
            vec![candidate],
            5,
            Some(temporal_focus),
            crate::shared::search::search_query_terms(
                "Which recreational activity was James pursuing on March 16, 2022?",
            ),
        );

        assert_eq!(
            selected
                .iter()
                .map(|fact| fact.fact.fact_id.as_str())
                .collect::<Vec<_>>(),
            vec!["fact:bowling-yesterday"]
        );
    }

    #[test]
    fn select_ranked_context_facts_rejects_relative_event_outside_requested_day() {
        let temporal_focus = infer_temporal_window("March 16, 2022", fixed_temporal_cutoff())
            .expect("temporal focus");
        let source_time = chrono::DateTime::parse_from_rfc3339("2022-03-19T15:47:00Z")
            .expect("source timestamp")
            .with_timezone(&Utc);
        let mut candidate = create_ranked_test_fact(
            "fact:bowling-yesterday-later",
            "episode:conversation-later",
            source_time,
            1.0,
            0.0,
            0,
            &[],
        );
        candidate.fact.content =
            "James: By the way, yesterday I went bowling and got 2 strikes.".to_string();
        candidate.retrieval_tier = RetrievalTier::TemporalExpanded;

        let selected = select_ranked_context_facts(
            vec![candidate],
            5,
            Some(temporal_focus),
            crate::shared::search::search_query_terms(
                "Which recreational activity was James pursuing on March 16, 2022?",
            ),
        );

        assert!(selected.is_empty());
    }

    #[test]
    fn select_ranked_context_facts_caps_source_episode_before_budget_fill() {
        let cutoff = Utc::now();
        let selected = select_ranked_context_facts(
            vec![
                create_ranked_test_fact(
                    "fact:a1",
                    "episode:alpha",
                    cutoff,
                    12.0,
                    10.0,
                    0,
                    &["alpha", "shared"],
                ),
                create_ranked_test_fact(
                    "fact:a2",
                    "episode:alpha",
                    cutoff - chrono::Duration::days(1),
                    11.0,
                    9.0,
                    0,
                    &["alpha", "shared"],
                ),
                create_ranked_test_fact(
                    "fact:a3",
                    "episode:alpha",
                    cutoff - chrono::Duration::days(2),
                    10.5,
                    8.0,
                    0,
                    &["alpha", "shared"],
                ),
                create_ranked_test_fact(
                    "fact:b1",
                    "episode:beta",
                    cutoff - chrono::Duration::days(3),
                    9.5,
                    8.0,
                    0,
                    &["beta"],
                ),
                create_ranked_test_fact(
                    "fact:c1",
                    "episode:gamma",
                    cutoff - chrono::Duration::days(4),
                    9.0,
                    8.0,
                    0,
                    &["gamma"],
                ),
            ],
            4,
            None,
            vec![],
        );

        assert_eq!(selected.len(), 4);
        assert_eq!(
            selected
                .iter()
                .filter(|item| item.fact.source_episode == "episode:alpha")
                .count(),
            2
        );
        assert!(
            selected
                .iter()
                .any(|item| item.fact.source_episode == "episode:beta")
        );
        assert!(
            selected
                .iter()
                .any(|item| item.fact.source_episode == "episode:gamma")
        );
    }

    #[test]
    fn select_ranked_context_facts_prefers_novel_index_keys_when_scores_are_close() {
        let cutoff = Utc::now();
        let selected = select_ranked_context_facts(
            vec![
                create_ranked_test_fact(
                    "fact:anchor",
                    "episode:anchor",
                    cutoff,
                    10.0,
                    10.0,
                    0,
                    &["alpha", "beta"],
                ),
                create_ranked_test_fact(
                    "fact:redundant",
                    "episode:redundant",
                    cutoff - chrono::Duration::days(1),
                    9.9,
                    9.0,
                    0,
                    &["alpha", "beta"],
                ),
                create_ranked_test_fact(
                    "fact:diverse",
                    "episode:diverse",
                    cutoff - chrono::Duration::days(1),
                    9.7,
                    9.0,
                    0,
                    &["gamma", "delta"],
                ),
            ],
            2,
            None,
            vec![],
        );

        let fact_ids = selected
            .iter()
            .map(|item| item.fact.fact_id.as_str())
            .collect::<Vec<_>>();

        assert_eq!(fact_ids, vec!["fact:anchor", "fact:diverse"]);
    }

    #[test]
    fn select_ranked_context_facts_prefers_temporal_spread_for_tied_candidates() {
        let anchor_time = chrono::DateTime::parse_from_rfc3339("2026-01-01T12:00:00Z")
            .expect("anchor time")
            .with_timezone(&Utc);
        let selected = select_ranked_context_facts(
            vec![
                create_ranked_test_fact(
                    "fact:anchor",
                    "episode:anchor",
                    anchor_time,
                    10.0,
                    10.0,
                    0,
                    &[],
                ),
                create_ranked_test_fact(
                    "fact:nearby",
                    "episode:nearby",
                    anchor_time + chrono::Duration::days(1),
                    9.5,
                    9.0,
                    0,
                    &[],
                ),
                create_ranked_test_fact(
                    "fact:distant",
                    "episode:distant",
                    anchor_time + chrono::Duration::days(60),
                    9.5,
                    9.0,
                    0,
                    &[],
                ),
            ],
            2,
            None,
            vec![],
        );

        let fact_ids = selected
            .iter()
            .map(|item| item.fact.fact_id.as_str())
            .collect::<Vec<_>>();

        assert_eq!(fact_ids, vec!["fact:anchor", "fact:distant"]);
    }

    #[test]
    fn select_ranked_context_facts_prefers_in_window_items_over_stale_out_of_window_digests() {
        let anchor_time = chrono::DateTime::parse_from_rfc3339("2026-03-10T12:00:00Z")
            .expect("anchor time")
            .with_timezone(&Utc);
        let temporal_focus = infer_temporal_window(
            "march april 2026 alpha suite decisions",
            fixed_temporal_cutoff(),
        );

        let selected = select_ranked_context_facts(
            vec![
                create_ranked_test_fact(
                    "fact:stale-digest",
                    "episode:stale-digest",
                    chrono::DateTime::parse_from_rfc3339("2025-10-14T09:00:00Z")
                        .expect("stale time")
                        .with_timezone(&Utc),
                    12.0,
                    11.0,
                    0,
                    &["alpha", "suite", "decisions"],
                ),
                create_ranked_test_fact(
                    "fact:in-window",
                    "episode:in-window",
                    anchor_time,
                    10.5,
                    9.0,
                    0,
                    &["alpha", "suite", "decisions"],
                ),
            ],
            1,
            temporal_focus,
            vec![
                "march".to_string(),
                "april".to_string(),
                "2026".to_string(),
                "alpha".to_string(),
                "suite".to_string(),
                "decision".to_string(),
            ],
        );

        let fact_ids = selected
            .iter()
            .map(|item| item.fact.fact_id.as_str())
            .collect::<Vec<_>>();

        assert_eq!(fact_ids, vec!["fact:in-window"]);
    }

    #[test]
    fn select_ranked_context_facts_stops_before_budget_for_far_out_of_window_tail() {
        let temporal_focus = infer_temporal_window(
            "march april 2026 alpha suite delta control signal monitor orbit portal decisions",
            fixed_temporal_cutoff(),
        );
        let selected = select_ranked_context_facts(
            vec![
                create_ranked_test_fact(
                    "fact:alpha",
                    "episode:alpha",
                    chrono::DateTime::parse_from_rfc3339("2026-03-10T09:00:00Z")
                        .expect("alpha time")
                        .with_timezone(&Utc),
                    11.0,
                    10.0,
                    0,
                    &["alpha", "suite", "decisions"],
                ),
                create_ranked_test_fact(
                    "fact:delta",
                    "episode:delta",
                    chrono::DateTime::parse_from_rfc3339("2026-03-11T09:00:00Z")
                        .expect("delta time")
                        .with_timezone(&Utc),
                    10.5,
                    9.5,
                    0,
                    &["delta", "control", "decisions"],
                ),
                create_ranked_test_fact(
                    "fact:signal",
                    "episode:signal",
                    chrono::DateTime::parse_from_rfc3339("2026-04-02T09:00:00Z")
                        .expect("signal time")
                        .with_timezone(&Utc),
                    10.0,
                    9.0,
                    0,
                    &["signal", "monitor", "decisions"],
                ),
                create_ranked_test_fact(
                    "fact:orbit",
                    "episode:orbit",
                    chrono::DateTime::parse_from_rfc3339("2026-04-03T09:00:00Z")
                        .expect("orbit time")
                        .with_timezone(&Utc),
                    9.8,
                    9.0,
                    0,
                    &["orbit", "portal", "decisions"],
                ),
                create_ranked_test_fact(
                    "fact:stale-1",
                    "episode:stale-1",
                    chrono::DateTime::parse_from_rfc3339("2025-10-14T09:00:00Z")
                        .expect("stale 1 time")
                        .with_timezone(&Utc),
                    12.0,
                    11.0,
                    0,
                    &["alpha", "suite", "decisions"],
                ),
                create_ranked_test_fact(
                    "fact:stale-2",
                    "episode:stale-2",
                    chrono::DateTime::parse_from_rfc3339("2025-10-13T09:00:00Z")
                        .expect("stale 2 time")
                        .with_timezone(&Utc),
                    11.5,
                    10.5,
                    0,
                    &["orbit", "portal", "decisions"],
                ),
            ],
            6,
            temporal_focus,
            vec![
                "march".to_string(),
                "april".to_string(),
                "2026".to_string(),
                "alpha".to_string(),
                "suite".to_string(),
                "delta".to_string(),
                "control".to_string(),
                "signal".to_string(),
                "monitor".to_string(),
                "orbit".to_string(),
                "portal".to_string(),
                "decision".to_string(),
            ],
        );

        let fact_ids = selected
            .iter()
            .map(|item| item.fact.fact_id.as_str())
            .collect::<Vec<_>>();

        assert_eq!(
            fact_ids,
            vec!["fact:alpha", "fact:delta", "fact:signal", "fact:orbit"]
        );
    }

    #[test]
    fn prune_redundant_selected_facts_removes_broad_umbrella_summaries() {
        let selected = prune_redundant_selected_facts(
            vec![
                // Specific facts first — highest relevance, they fill the protected set.
                {
                    let mut fact = create_ranked_test_fact(
                        "fact:atlas",
                        "episode:atlas",
                        chrono::DateTime::parse_from_rfc3339("2026-03-15T09:00:00Z")
                            .expect("atlas time")
                            .with_timezone(&Utc),
                        10.0,
                        9.0,
                        0,
                        &[],
                    );
                    fact.fact.content = "March 2026 Atlas blocker: legal signoff is still missing for the reseller appendix.".to_string();
                    fact.fact.quote = fact.fact.content.clone();
                    fact
                },
                {
                    let mut fact = create_ranked_test_fact(
                        "fact:beacon",
                        "episode:beacon",
                        chrono::DateTime::parse_from_rfc3339("2026-03-16T09:00:00Z")
                            .expect("beacon time")
                            .with_timezone(&Utc),
                        9.9,
                        9.0,
                        0,
                        &[],
                    );
                    fact.fact.content =
                        "March 2026 Beacon blocker and decision: finance approved the revised launch budget after the blocker was resolved."
                            .to_string();
                    fact.fact.quote = fact.fact.content.clone();
                    fact
                },
                {
                    let mut fact = create_ranked_test_fact(
                        "fact:atlas-april",
                        "episode:atlas-april",
                        chrono::DateTime::parse_from_rfc3339("2026-04-05T09:00:00Z")
                            .expect("atlas april time")
                            .with_timezone(&Utc),
                        9.8,
                        9.0,
                        0,
                        &[],
                    );
                    fact.fact.content = "April 2026 Atlas decision: partner onboarding moved to the managed rollout path.".to_string();
                    fact.fact.quote = fact.fact.content.clone();
                    fact
                },
                {
                    let mut fact = create_ranked_test_fact(
                        "fact:beacon-april",
                        "episode:beacon-april",
                        chrono::DateTime::parse_from_rfc3339("2026-04-06T09:00:00Z")
                            .expect("beacon april time")
                            .with_timezone(&Utc),
                        9.7,
                        9.0,
                        0,
                        &[],
                    );
                    fact.fact.content = "April 2026 Beacon blocker: the migration depends on the final tax mapping table.".to_string();
                    fact.fact.quote = fact.fact.content.clone();
                    fact
                },
                // Broad umbrella summaries — lower scores, NOT protected.
                {
                    let mut fact = create_ranked_test_fact(
                        "fact:digest-a",
                        "episode:digest-a",
                        chrono::DateTime::parse_from_rfc3339("2026-04-07T09:00:00Z")
                            .expect("digest a time")
                            .with_timezone(&Utc),
                        8.5,
                        7.5,
                        0,
                        &[],
                    );
                    fact.fact.content = "Quarterly digest for Atlas and Beacon repeated blockers and decisions keywords across March and April 2026 without resolving any specific item.".to_string();
                    fact.fact.quote = fact.fact.content.clone();
                    fact
                },
                {
                    let mut fact = create_ranked_test_fact(
                        "fact:digest-b",
                        "episode:digest-b",
                        chrono::DateTime::parse_from_rfc3339("2026-04-07T10:00:00Z")
                            .expect("digest b time")
                            .with_timezone(&Utc),
                        8.3,
                        7.3,
                        0,
                        &[],
                    );
                    fact.fact.content = "Combined Atlas and Beacon digest covering March and April 2026: blocker updates, decision summaries, and launch progress across both workstreams.".to_string();
                    fact.fact.quote = fact.fact.content.clone();
                    fact
                },
            ],
            &[
                "march".to_string(),
                "april".to_string(),
                "2026".to_string(),
                "atlas".to_string(),
                "beacon".to_string(),
                "blocker".to_string(),
                "decision".to_string(),
            ],
            None,
        );

        let fact_ids = selected
            .iter()
            .map(|item| item.fact.fact_id.as_str())
            .collect::<Vec<_>>();

        assert_eq!(
            fact_ids,
            vec![
                "fact:atlas",
                "fact:beacon",
                "fact:atlas-april",
                "fact:beacon-april"
            ]
        );
    }
}
