//! Ranking and MMR-based selection of context facts.

use std::collections::hash_map::Entry;
mod selection;
mod supersession;
pub(crate) use selection::select_ranked_context_facts;
use selection::{DIRECT_RECALL_HEAD_LIMIT, DIRECT_RECALL_HEAD_MIN_RELEVANCE_RATIO};
pub(crate) use supersession::{
    DemoteSupersededRequest, deduplicate_admitted_view, demote_superseded,
};

use super::graph::GraphCandidate;
use super::lexical::{FactLexicalCache, FactLexicalFeatures};
use super::temporal::TemporalWindow;
use crate::models::{Fact, FactType};
use crate::shared::search::{
    normalize_text, query_hard_anchor_terms, search_query_terms, unique_query_terms,
};
use crate::shared::search_lexical::{is_four_digit_year, matched_query_terms_for_fact};
use chrono::{DateTime, Utc};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

const RECIPROCAL_RANK_FUSION_K: f64 = 60.0;
const ACCESS_COUNT_NOVELTY_WEIGHT: f64 = 0.08;
const EXPERIENCE_TYPE_RELEVANCE_BOOST: f64 = 1.12;
const FIRST_PERSON_USER_MEMORY_BOOST: f64 = 1.50;
const FIRST_PERSON_ASSISTANT_MEMORY_PENALTY: f64 = 0.65;
const TEMPORAL_ALIGNMENT_WINDOW_DAYS: f64 = 30.0;
const MIN_RANKED_CONFIDENCE: f64 = 0.01;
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
    let lexical_query_terms = lexical_query_opt.map_or_default(search_query_terms);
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

#[cfg(test)]
mod tests;
