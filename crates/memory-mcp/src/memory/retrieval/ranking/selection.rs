use super::super::temporal::TemporalWindow;
use super::{
    MIN_RANKED_CONFIDENCE, candidate_temporal_alignment, compare_control_label_support,
    compare_ranked_context_facts_with_focus, fact_is_within_temporal_focus,
    fact_matches_all_query_terms, focused_ranked_relevance_score, is_protected_lexical_recall_tier,
    protected_direct_recall_fact_ids, temporal_query_terms,
};
use super::{RankedContextFact, RetrievalTier};
use crate::models::FactType;
use crate::shared::search::{
    normalize_text, query_hard_anchor_terms, query_term_should_be_soft_anchor, unique_query_terms,
};
use crate::shared::search_lexical::{fact_term_set, matched_query_terms_for_fact};
use chrono::{DateTime, Utc};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

const MAX_ITEMS_PER_SOURCE_EPISODE: usize = 2;
pub(super) const DIRECT_RECALL_HEAD_LIMIT: usize = 3;
pub(super) const DIRECT_RECALL_HEAD_MIN_RELEVANCE_RATIO: f64 = 0.75;
const MMR_RELEVANCE_WEIGHT: f64 = 0.80;
const REDUNDANCY_INDEX_KEY_WEIGHT: f64 = 0.70;
const REDUNDANCY_TEMPORAL_WEIGHT: f64 = 0.30;
const TEMPORAL_SIMILARITY_WINDOW_DAYS: f64 = 14.0;
const MIN_TEMPORAL_ALIGNMENT_TO_FILL_BUDGET: f64 = 0.50;
const MIN_QUERY_GROUNDING_RATIO: f64 = 0.25;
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

pub(super) fn prune_redundant_selected_facts(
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
            Some(super::super::types::AdmissionBasis::Semantic)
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
