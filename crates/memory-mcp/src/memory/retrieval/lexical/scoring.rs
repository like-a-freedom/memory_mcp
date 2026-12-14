use crate::models::Fact;
use crate::shared::search::{
    search_query_term_set, search_query_term_set_many, unique_query_terms,
};
use std::collections::{HashMap, HashSet};

/// Exact, fusion-local dictionaries. A fact ID never substitutes for content or
/// key equality; the cache dies with this immutable ranking call.
pub(crate) struct FactLexicalCache<'a> {
    query_terms: Vec<String>,
    grounding_terms: Vec<String>,
    contents: HashMap<&'a str, std::sync::Arc<FusionContentFeatures>>,
    indexes: HashMap<Vec<&'a str>, std::sync::Arc<HashSet<String>>>,
    index_tokens: crate::shared::search::IndexTokenVocabulary,
    content_tokens: crate::shared::search::OrderedSearchTokens,
}

struct FusionContentFeatures {
    vocabulary: HashSet<String>,
    score: usize,
    grounding_score: usize,
}

impl<'a> FactLexicalCache<'a> {
    pub(crate) fn new(query_terms: &[String]) -> Self {
        Self {
            query_terms: query_terms.to_vec(),
            grounding_terms: unique_query_terms(query_terms),
            contents: HashMap::new(),
            indexes: HashMap::new(),
            index_tokens: crate::shared::search::IndexTokenVocabulary::default(),
            content_tokens: Default::default(),
        }
    }
    pub(crate) fn features(&mut self, fact: &'a Fact) -> FactLexicalFeatures {
        let content_features = if let Some(features) = self.contents.get(fact.content.as_str()) {
            features.clone()
        } else {
            // Removing duplicate query terms can change the winning span. Score
            // both queries independently while normalizing each source span once.
            let [score, grounding_score] = best_content_scores(
                &fact.content,
                &self.query_terms,
                &self.grounding_terms,
                &mut self.content_tokens,
            );
            let features = std::sync::Arc::new(FusionContentFeatures {
                vocabulary: search_query_term_set(&fact.content),
                score,
                grounding_score,
            });
            self.contents.insert(&fact.content, features.clone());
            features
        };
        let keys = fact
            .index_keys
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let index_terms = self
            .indexes
            .entry(keys)
            .or_insert_with_key(|keys| {
                std::sync::Arc::new(self.index_tokens.vocabulary(keys.iter().copied()))
            })
            .clone();
        let index_score = |query: &[String]| {
            query
                .iter()
                .filter(|term| index_terms.contains(term.as_str()))
                .count()
        };
        FactLexicalFeatures {
            score: content_features.score + index_score(&self.query_terms),
            grounding_score: content_features.grounding_score + index_score(&self.grounding_terms),
            content_features,
            index_terms,
        }
    }
}

fn best_content_scores(
    text: &str,
    query: &[String],
    grounding_query: &[String],
    tokens: &mut crate::shared::search::OrderedSearchTokens,
) -> [usize; 2] {
    if query.is_empty() || !crate::shared::search::has_search_query_terms(text) {
        return [0, 0];
    }
    let scores = |terms: &[std::sync::Arc<str>]| {
        let score = score_content_terms(terms, query);
        [
            score,
            if query == grounding_query {
                score
            } else {
                score_content_terms(terms, grounding_query)
            },
        ]
    };
    let mut spans = local_content_segments(text)
        .map(|segment| tokens.tokens(segment))
        .filter(|terms| !terms.is_empty());
    let Some(first) = spans.next() else {
        return scores(&tokens.tokens(text));
    };
    spans.fold(scores(&first), |best, terms| {
        let candidate = scores(&terms);
        [best[0].max(candidate[0]), best[1].max(candidate[1])]
    })
}

/// Immutable features shared by fusion, grounding and matched-term decisions.
pub(crate) struct FactLexicalFeatures {
    content_features: std::sync::Arc<FusionContentFeatures>,
    index_terms: std::sync::Arc<HashSet<String>>,
    score: usize,
    grounding_score: usize,
}
impl FactLexicalFeatures {
    pub(crate) fn contains(&self, term: &str) -> bool {
        self.content_features.vocabulary.contains(term) || self.index_terms.contains(term)
    }
    pub(crate) fn score(&self) -> usize {
        self.score
    }
    pub(crate) fn grounding_score(&self) -> usize {
        self.grounding_score
    }
}

pub(crate) fn lexical_query_overlap_for_fact(fact: &Fact, query_terms: &[String]) -> usize {
    if query_terms.is_empty() {
        return 0;
    }
    let fact_terms = crate::shared::search_lexical::fact_term_set(fact);
    query_terms
        .iter()
        .filter(|term| fact_terms.contains(term.as_str()))
        .count()
}

pub(crate) struct TextLexicalScorer<'a> {
    query: &'a [String],
    tokens: crate::shared::search::OrderedSearchTokens,
}
impl<'a> TextLexicalScorer<'a> {
    pub(crate) fn new(query: &'a [String]) -> Self {
        Self {
            query,
            tokens: Default::default(),
        }
    }
    pub(crate) fn score(&mut self, text: &str) -> usize {
        let terms = best_matching_content_terms_with_tokens(text, self.query, &mut self.tokens);
        score_content_terms(&terms, self.query)
    }
}

pub(crate) fn lexical_query_score_for_text(text: &str, query_terms: &[String]) -> usize {
    TextLexicalScorer::new(query_terms).score(text)
}

/// Keep immutable text scores outside the stable comparator. A minimum of one
/// implements the historical query-match filter; zero preserves all admissions.
pub(in crate::memory::retrieval) fn rank_episodes_by_query(
    episodes: Vec<crate::models::Episode>,
    query_terms: &[String],
    minimum_score: usize,
) -> Vec<crate::models::Episode> {
    let mut scorer = TextLexicalScorer::new(query_terms);
    let mut scored = episodes
        .into_iter()
        .map(|episode| {
            let score = scorer.score(&episode.content);
            (episode, score)
        })
        .filter(|(_, score)| *score >= minimum_score)
        .collect::<Vec<_>>();
    scored.sort_by(|(left, left_score), (right, right_score)| {
        right_score
            .cmp(left_score)
            .then_with(|| right.t_ref.cmp(&left.t_ref))
            .then_with(|| left.episode_id.cmp(&right.episode_id))
    });
    scored.into_iter().map(|(episode, _)| episode).collect()
}

pub(crate) fn lexical_query_score_for_fact(fact: &Fact, query_terms: &[String]) -> usize {
    let content_terms = best_matching_content_terms(&fact.content, query_terms);
    score_content_terms(&content_terms, query_terms)
        + lexical_index_key_overlap_for_fact(fact, query_terms)
}

fn lexical_ngram_overlap_for_terms(
    content_terms: &[impl AsRef<str>],
    query_terms: &[String],
    width: usize,
) -> usize {
    if content_terms.len() < width {
        return 0;
    }

    // Only query windows can contribute. Keep their multiplicities in a small
    // dictionary, rather than hashing/storing every window of a long source.
    // Removing a matched window counts it once per query occurrence, regardless
    // of repeated source occurrences, exactly as membership in the old set did.
    let mut remaining = HashMap::new();
    for window in query_terms.windows(width) {
        let key: [&str; 3] = std::array::from_fn(|n| window.get(n).map_or_default(String::as_str));
        *remaining.entry(key).or_default() += 1;
    }
    let mut score = 0;
    for window in content_terms.windows(width) {
        let key: [&str; 3] = std::array::from_fn(|n| window.get(n).map_or_default(AsRef::as_ref));
        score += remaining.remove(&key).unwrap_or(0);
        if remaining.is_empty() {
            break;
        }
    }
    score
}

pub(super) fn best_matching_content_terms(
    text: &str,
    query_terms: &[String],
) -> Vec<std::sync::Arc<str>> {
    best_matching_content_terms_with_tokens(text, query_terms, &mut Default::default())
}

pub(super) fn best_matching_content_terms_with_tokens(
    text: &str,
    query_terms: &[String],
    tokens: &mut crate::shared::search::OrderedSearchTokens,
) -> Vec<std::sync::Arc<str>> {
    if query_terms.is_empty() {
        return tokens.tokens(text);
    }
    if !crate::shared::search::has_search_query_terms(text) {
        return Vec::new();
    }
    let mut best: Option<(usize, Vec<std::sync::Arc<str>>)> = None;
    for segment in local_content_segments(text) {
        let candidate = tokens.tokens(segment);
        if candidate.is_empty() {
            continue;
        }
        let score = score_content_terms(&candidate, query_terms);
        if best.as_ref().is_none_or(|(old_score, old)| {
            score > *old_score || (score == *old_score && candidate.len() < old.len())
        }) {
            best = Some((score, candidate));
        }
    }
    best.map_or_else(|| tokens.tokens(text), |(_, terms)| terms)
}

fn local_content_segments(text: &str) -> impl Iterator<Item = &str> {
    let mut seen = HashSet::new();
    text.trim()
        .split_inclusive(['.', '!', '?', ';', '\n'])
        .map(str::trim)
        .filter(|segment| !segment.is_empty())
        .filter(move |segment| seen.insert(*segment))
}

pub(super) fn score_content_terms(
    content_terms: &[impl AsRef<str>],
    query_terms: &[String],
) -> usize {
    content_term_scores(content_terms, query_terms).0
}

pub(super) fn content_term_scores(
    content_terms: &[impl AsRef<str>],
    query_terms: &[String],
) -> (usize, usize) {
    let unigram_overlap = query_term_overlap_for_terms(content_terms, query_terms);
    let bigram_overlap = lexical_ngram_overlap_for_terms(content_terms, query_terms, 2);
    let trigram_overlap = lexical_ngram_overlap_for_terms(content_terms, query_terms, 3);
    let phrase_overlap = bigram_overlap + trigram_overlap;
    (
        unigram_overlap + (phrase_overlap * 2) + trigram_overlap,
        phrase_overlap,
    )
}

fn query_term_overlap_for_terms(
    content_terms: &[impl AsRef<str>],
    query_terms: &[String],
) -> usize {
    if query_terms.is_empty() || content_terms.is_empty() {
        return 0;
    }

    let mut remaining = HashMap::<&str, usize>::new();
    for term in query_terms {
        *remaining.entry(term).or_default() += 1;
    }
    let mut score = 0;
    for term in content_terms {
        score += remaining.remove(term.as_ref()).unwrap_or(0);
        if remaining.is_empty() {
            break;
        }
    }
    score
}

fn lexical_index_key_overlap_for_fact(fact: &Fact, query_terms: &[String]) -> usize {
    let terms = search_query_term_set_many(fact.index_keys.iter().map(String::as_str));
    query_terms
        .iter()
        .filter(|term| terms.contains(term.as_str()))
        .count()
}
