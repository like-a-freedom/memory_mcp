//! Lexical/FTS retrieval for fact and episode records.

mod scoring;
pub(super) use scoring::rank_episodes_by_query;
pub(crate) use scoring::{
    FactLexicalCache, FactLexicalFeatures, TextLexicalScorer, lexical_query_overlap_for_fact,
    lexical_query_score_for_fact, lexical_query_score_for_text,
};
use scoring::{
    best_matching_content_terms, best_matching_content_terms_with_tokens, content_term_scores,
    score_content_terms,
};

use super::filtering::{fact_record_matches_type, raw_array, raw_object};
use crate::error::MemoryError;
use crate::memory::api::{
    ObservationSearch, ObservationSelection, ObservationVisibility, PolicyTagVisibility,
    RecalledObservation, SubjectMatch,
};
use crate::shared::search::{
    query_hard_anchor_terms, query_term_rarity_weight, query_term_should_be_soft_anchor,
    search_query_term_set, search_query_term_set_many, search_query_terms, unique_query_terms,
};
use crate::shared::search_lexical::{is_four_digit_year, record_query_overlap};
use crate::storage::ContextFactQuery;
use crate::storage::value_helpers::{json_f64, json_string};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub(in crate::memory) const WORD_HYPHENS: [char; 3] = ['-', '\u{2010}', '\u{2011}'];
pub(in crate::memory) const DOUBLE_QUOTES: [char; 5] = ['"', '«', '»', '“', '”'];

// The stored literal predicate and the caller's spelling use the same
// Unicode opening/closing punctuation, even across scripts.
const OPENING: &str = r#"\p{Ps}\p{Pi}"'\x60"#;
const CLOSING: &str = r#"\p{Pe}\p{Pf}"'\x60"#;
const TRAILING: &str = ".,:;!?";

/// Remove surrounding prose punctuation while retaining signs, units and
/// internal separators in identifiers. Use the same spelling for search
/// predicates, resolved names and excerpt selection.
pub(in crate::memory) fn trim_observation_term(text: &str) -> &str {
    use std::sync::LazyLock;
    type Delimiter = LazyLock<Result<regex::Regex, regex::Error>>;
    static PREFIX: Delimiter = LazyLock::new(|| regex::Regex::new(&format!("[{OPENING}]")));
    static SUFFIX: Delimiter = LazyLock::new(|| regex::Regex::new(&format!("[{CLOSING}]")));

    let wrapper = |c: char, pattern: &Delimiter| {
        !c.is_alphanumeric()
            && pattern
                .as_ref()
                .is_ok_and(|re| re.is_match(c.encode_utf8(&mut [0; char::MAX_LEN_UTF8])))
    };
    let text = text.trim();
    let bare = text
        .trim_start_matches(|c| wrapper(c, &PREFIX))
        .trim_end_matches(|c| TRAILING.contains(c) || wrapper(c, &SUFFIX));
    if bare.len() == text.len() || !has_ascii_digit(bare) {
        return bare;
    }

    // Keep delimiters paired with the inside of a code. In [TS-9(4)]
    // the final ')' belongs to the code, while the ']' wraps it. Straight
    // quotes are ambiguous (e.g. R-D'7) and never imply a missing bracket.
    let directed = |c: char| !matches!(c, '"' | '\'' | '\x60') && !c.is_alphanumeric();
    let mut needed_open = 0;
    let mut needed_close = 0;
    for c in bare.chars().filter(|&c| directed(c)) {
        if wrapper(c, &PREFIX) {
            needed_close += 1;
        } else if wrapper(c, &SUFFIX) {
            if needed_close == 0 {
                needed_open += 1;
            } else {
                needed_close -= 1;
            }
        }
    }
    if needed_open == 0 && needed_close == 0 {
        return bare;
    }
    let Some((before, after)) = text.split_once(bare) else {
        return bare;
    };
    let start = before
        .char_indices()
        .rev()
        .filter(|&(_, c)| directed(c))
        .take(needed_open)
        .last()
        .map_or(before.len(), |(i, _)| i);
    let extra = after
        .char_indices()
        .filter(|&(_, c)| directed(c) && !TRAILING.contains(c))
        .take(needed_close)
        .last()
        .map_or(0, |(i, c)| i + c.len_utf8());
    &text[start..before.len() + bare.len() + extra]
}

pub(in crate::memory) fn has_ascii_digit(word: &str) -> bool {
    word.bytes().any(|b| b.is_ascii_digit())
}

/// Match complete spellings in prose or in a field such as label:(X-7),next.
/// Only the spelling is captured. Its punctuation, signs and units stay intact.
pub(in crate::memory) fn observation_literal_pattern<'a>(
    spellings: impl IntoIterator<Item = &'a str>,
) -> String {
    let choices = spellings
        .into_iter()
        .map(regex::escape)
        .collect::<Vec<_>>()
        .join("|");
    format!(r"(?i)(?:^|[\s{OPENING}])({choices})[{TRAILING}]*(?:$|[\s{CLOSING}])")
}

/// Push trusted tags into storage before LIMIT, then independently check
/// each returned episode against the same source policy.
pub(in crate::memory) async fn select_visible_observations(
    search: &(impl ObservationSearch + ?Sized),
    visibility: &PolicyTagVisibility,
    query: &str,
    limit: usize,
) -> Result<ObservationSelection, MemoryError> {
    let tags = visibility.allowed_tags();
    let super::alias_expansion::ObservationQuery {
        effective,
        subject,
        literal,
    } = super::alias_expansion::observation_subject(search, tags, query).await?;
    let (binding, matched) = match &subject {
        SubjectMatch::Resolved { matched, bindings } => (bindings.first(), matched.as_str()),
        SubjectMatch::Unbound => (None, ""),
        SubjectMatch::Ambiguous(_) => {
            return Ok(ObservationSelection {
                items: Vec::new(),
                subject,
            });
        }
    };
    let mut candidates = search
        .search_observations(&effective, tags, binding, literal.as_deref(), limit)
        .await?;
    if candidates.is_empty()
        && binding.is_none()
        && let Some(statement) = super::query_mode::statement_on_miss(query, &effective)
    {
        candidates = search
            .search_observations(&statement, tags, None, None, limit)
            .await?;
        // Never stack another relaxation onto a grammatical rewrite.
        candidates.retain(|candidate| !candidate.partial_match);
        for candidate in &mut candidates {
            candidate.partial_match = true;
        }
    }
    let mut items = Vec::with_capacity(candidates.len());
    let mut seen = Vec::new();
    loop {
        let full = candidates.len() == limit;
        for candidate in candidates {
            if binding.is_some() {
                seen.push(candidate.episode.episode_id.clone());
            }
            if !visibility.may_read(&candidate.episode).await? {
                continue;
            }
            if let Some(binding) = binding
                && !super::admission::candidate_matches_entity_names(
                    &[&binding.name, matched],
                    &candidate.episode.content,
                    false,
                )
            {
                continue;
            }
            items.push(RecalledObservation::from_candidate(candidate));
            if items.len() == limit {
                break;
            }
        }
        let Some(binding) = binding.filter(|_| full && items.len() < limit) else {
            break;
        };
        // Full-text lookup can find words in different names. Keep the
        // original selection cap and fetch another bounded page. Fail
        // explicitly on an excessively broad search instead of claiming
        // there are no matches or accumulating unbounded exclusion lists.
        if seen.len() >= 1024 {
            return Err(MemoryError::Validation("identity_search_limit".into()));
        }
        candidates = search
            .refill_named_observations(&effective, tags, binding, literal.as_deref(), limit, &seen)
            .await?;
    }
    Ok(ObservationSelection { items, subject })
}

#[derive(Debug)]
pub(crate) struct LexicalQueryResult {
    pub(crate) records: Vec<Value>,
    pub(crate) native_fact_ids: HashSet<String>,
}

pub(crate) struct FactQueryParams<'a> {
    pub(crate) cutoff_iso: &'a str,
    pub(crate) query_opt: Option<&'a str>,
    pub(crate) limit: i32,
    pub(crate) fact_types: &'a [String],
    #[cfg(feature = "eval-support")]
    pub(crate) trace: super::diagnostics::EvidenceRecorder<'a>,
}

pub(crate) async fn select_fact_records_for_query(
    service: &crate::memory::retrieval::RetrievalContext,
    params: FactQueryParams<'_>,
) -> Result<LexicalQueryResult, MemoryError> {
    let query_terms = params.query_opt.map_or_default(search_query_terms);
    let candidate_limit = lexical_candidate_limit(params.limit);

    let initial = service
        .knowledge_store()
        .select_facts_filtered(ContextFactQuery {
            cutoff: params.cutoff_iso,
            query_contains: params.query_opt,
            limit: candidate_limit,
            fact_types: params.fact_types,
        })
        .await
        .map_err(|err| MemoryError::Storage(format!("SurrealDB query error: {err}")))?;
    #[cfg(feature = "eval-support")]
    super::diagnostics::record_candidates(params.trace, "facts.initial_fetched", &initial);
    let native_fact_ids = initial
        .iter()
        .filter_map(|record| {
            record
                .get("fact_id")
                .and_then(crate::storage::value_helpers::unwrap_record_string)
        })
        .collect::<HashSet<_>>();
    let initial = rank_lexical_candidates(
        initial,
        &query_terms,
        #[cfg(feature = "eval-support")]
        params.trace,
    );

    let Some(_query) = params.query_opt else {
        return Ok(LexicalQueryResult {
            records: initial.records,
            native_fact_ids,
        });
    };

    let fallback_terms = build_lexical_fallback_queries(&query_terms);

    let mut fallback_records = service
        .knowledge_store()
        .select_lexical_fact_candidates(
            params.cutoff_iso,
            &fallback_terms,
            candidate_limit,
            params.fact_types,
        )
        .await
        .map_err(|err| MemoryError::Storage(format!("SurrealDB query error: {err}")))?;

    #[cfg(feature = "eval-support")]
    super::diagnostics::record_candidates(
        params.trace,
        "facts.term_groups_fetched",
        &fallback_records,
    );
    let mut seen_fact_ids = HashSet::new();
    fallback_records.retain(|record| {
        let Some(fact_id) = record
            .get("fact_id")
            .and_then(crate::storage::value_helpers::unwrap_record_string)
        else {
            return true;
        };
        seen_fact_ids.insert(fact_id)
    });

    #[cfg(feature = "eval-support")]
    super::diagnostics::record_candidates(
        params.trace,
        "facts.term_groups_deduplicated",
        &fallback_records,
    );
    let fallback_records = rank_lexical_candidates(
        fallback_records,
        &query_terms,
        #[cfg(feature = "eval-support")]
        params.trace,
    );

    let initial_score = initial.top_query_score;
    let fallback_score = fallback_records.top_query_score;
    let best_score = initial_score.max(fallback_score);
    let best_phrase_overlap = initial
        .top_phrase_overlap
        .max(fallback_records.top_phrase_overlap);

    if query_terms.len() >= 3 && (best_score < query_terms.len().min(4) || best_phrase_overlap == 0)
    {
        let scanned_records =
            scan_fact_records_by_query_terms(service, &params, &query_terms).await?;
        let scanned_score = top_query_score(&scanned_records, &query_terms);
        if (query_terms.len() >= 3 && best_phrase_overlap == 0 && !scanned_records.is_empty())
            || scanned_score > best_score
        {
            return Ok(LexicalQueryResult {
                records: union_lexical_records(
                    scanned_records,
                    initial.records.into_iter().chain(fallback_records.records),
                ),
                native_fact_ids,
            });
        }
    }

    let records = if fallback_score > initial_score || initial.records.is_empty() {
        union_lexical_records(fallback_records.records, initial.records)
    } else {
        union_lexical_records(initial.records, fallback_records.records)
    };
    Ok(LexicalQueryResult {
        records,
        native_fact_ids,
    })
}

// Keep the winning pool's score/order while retaining individually useful rows
// from other bounded channels. Native evidence belongs only to actual initial
// FTS hits, never to every member of this union.
fn union_lexical_records(
    primary: Vec<Value>,
    secondary: impl IntoIterator<Item = Value>,
) -> Vec<Value> {
    let mut seen = HashSet::new();
    primary
        .into_iter()
        .chain(secondary)
        .filter(|record| {
            record
                .get("fact_id")
                .and_then(crate::storage::value_helpers::unwrap_record_string)
                .is_none_or(|id| seen.insert(id))
        })
        .collect()
}

pub(crate) fn lexical_candidate_limit(limit: i32) -> i32 {
    let base = limit.max(1);
    let cap = base.max(50);
    (base.saturating_mul(5)).clamp(base, cap)
}

#[derive(Debug, Default)]
struct LexicalAnchorProfile {
    hard_anchor_terms: HashSet<String>,
    soft_anchor_terms: HashSet<String>,
    term_weights: HashMap<String, f64>,
}

impl LexicalAnchorProfile {
    fn weight_for(&self, term: &str) -> f64 {
        self.term_weights.get(term).copied().unwrap_or(1.0)
    }

    fn is_hard_anchor(&self, term: &str) -> bool {
        self.hard_anchor_terms.contains(term)
    }

    fn is_soft_anchor(&self, term: &str) -> bool {
        self.soft_anchor_terms.contains(term)
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct LexicalRecordMetrics {
    base_score: usize,
    phrase_overlap: usize,
    weighted_overlap: f64,
    hard_anchor_hits: usize,
    hard_anchor_mass: f64,
    soft_anchor_mass: f64,
}

fn build_lexical_fallback_queries(query_terms: &[String]) -> Vec<String> {
    let mut queries = Vec::new();
    let standalone_temporal_terms = standalone_temporal_fallback_terms(query_terms);
    let hard_anchor_terms = query_hard_anchor_terms(query_terms)
        .into_iter()
        .filter(|term| !standalone_temporal_terms.contains(term.as_str()))
        .collect::<HashSet<_>>();
    let enforce_anchor_windows = !hard_anchor_terms.is_empty();

    for width in (2..=3).rev() {
        if query_terms.len() < width {
            continue;
        }
        for window in query_terms.windows(width) {
            if enforce_anchor_windows
                && !window
                    .iter()
                    .any(|term| hard_anchor_terms.contains(term.as_str()))
            {
                continue;
            }
            let query = window.join(" ");
            if !queries.contains(&query) {
                queries.push(query);
            }
        }
    }

    for term in query_terms {
        if standalone_temporal_terms.contains(term.as_str()) {
            continue;
        }
        if enforce_anchor_windows && !hard_anchor_terms.contains(term.as_str()) {
            continue;
        }
        if !queries.contains(term) {
            queries.push(term.clone());
        }
    }

    queries
}

fn standalone_temporal_fallback_terms(query_terms: &[String]) -> HashSet<&str> {
    let mut terms = HashSet::new();

    for window in query_terms.array_windows::<3>() {
        let date = window.join(" ");
        if ["%B %d %Y", "%d %B %Y", "%Y %m %d"]
            .iter()
            .any(|format| chrono::NaiveDate::parse_from_str(&date, format).is_ok())
        {
            terms.extend(window.iter().map(String::as_str));
        }
    }

    for window in query_terms.array_windows::<2>() {
        let [left, right] = window;

        if (is_calendar_month(left) && is_four_digit_year(right))
            || (is_four_digit_year(left) && is_calendar_month(right))
        {
            terms.insert(left.as_str());
            terms.insert(right.as_str());
        }
    }

    terms
}

fn is_calendar_month(term: &str) -> bool {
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
    )
}

async fn scan_fact_records_by_query_terms(
    service: &crate::memory::retrieval::RetrievalContext,
    params: &FactQueryParams<'_>,
    query_terms: &[String],
) -> Result<Vec<Value>, MemoryError> {
    let records = service
        .knowledge_store()
        .scan_facts_as_of(params.cutoff_iso)
        .await
        .map_err(|err| MemoryError::Storage(format!("SurrealDB query error: {err}")))?;

    #[cfg(feature = "eval-support")]
    super::diagnostics::record_candidates(params.trace, "facts.scan_fetched", &records);
    let filtered = records
        .into_iter()
        .filter(|record| fact_record_matches_type(record, params.fact_types))
        .filter(|record| record_query_overlap(record, query_terms) > 0)
        .map(|mut record| {
            let score = lexical_query_score(&record, query_terms) as f64;
            if let Some(object) = record.as_object_mut() {
                object.insert("ft_score".to_string(), json!(score));
            } else if let Some(object) = record.get_mut("Object").and_then(Value::as_object_mut) {
                object.insert("ft_score".to_string(), json!(score));
            }
            record
        })
        .collect::<Vec<_>>();

    let filtered = rank_lexical_records(filtered, query_terms);
    let limit = params.limit.max(1) as usize;
    let filtered = filtered.into_iter().take(limit).collect();
    Ok(filtered)
}

struct RankedLexicalCandidates {
    records: Vec<Value>,
    top_query_score: usize,
    top_phrase_overlap: usize,
}

pub(crate) fn rank_lexical_records(records: Vec<Value>, query_terms: &[String]) -> Vec<Value> {
    rank_lexical_candidates(
        records,
        query_terms,
        #[cfg(feature = "eval-support")]
        None,
    )
    .records
}

fn rank_lexical_candidates(
    records: Vec<Value>,
    query_terms: &[String],
    #[cfg(feature = "eval-support")] trace: super::diagnostics::EvidenceRecorder<'_>,
) -> RankedLexicalCandidates {
    if query_terms.is_empty() {
        return RankedLexicalCandidates {
            records,
            top_query_score: 0,
            top_phrase_overlap: 0,
        };
    }

    let features = lexical_candidate_features(
        &records,
        query_terms,
        #[cfg(feature = "eval-support")]
        trace,
    );
    let anchor_profile = build_lexical_anchor_profile(&features, query_terms);

    // Metrics depend on immutable text/index keys and this candidate pool, not
    // on the score written below. Compute once rather than tokenize every
    // source again for both sides of every sort comparison.
    let mut ranked = records
        .into_iter()
        .zip(features)
        .map(|(mut record, features)| {
            let metrics = lexical_record_metrics(&features, query_terms, &anchor_profile);
            let soft_anchor_bonus = if metrics.base_score <= 1 {
                metrics.soft_anchor_mass * 0.35
            } else {
                0.0
            };
            let combined_score = dampened_lexical_ft_score(&record)
                + metrics.base_score as f64
                + (metrics.hard_anchor_mass * 2.0)
                + soft_anchor_bonus;
            if let Some(object) = record.as_object_mut() {
                object.insert("ft_score".to_string(), json!(combined_score));
            } else if let Some(object) = record.get_mut("Object").and_then(Value::as_object_mut) {
                object.insert("ft_score".to_string(), json!(combined_score));
            }
            (record, metrics)
        })
        .collect::<Vec<_>>();

    ranked.sort_by(|(left, left_metrics), (right, right_metrics)| {
        right_metrics
            .hard_anchor_hits
            .cmp(&left_metrics.hard_anchor_hits)
            .then_with(|| {
                right_metrics
                    .hard_anchor_mass
                    .total_cmp(&left_metrics.hard_anchor_mass)
            })
            .then_with(|| right_metrics.base_score.cmp(&left_metrics.base_score))
            .then_with(|| {
                if right_metrics.base_score <= 1 && left_metrics.base_score <= 1 {
                    right_metrics
                        .weighted_overlap
                        .total_cmp(&left_metrics.weighted_overlap)
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .then_with(|| {
                dampened_lexical_ft_score(right).total_cmp(&dampened_lexical_ft_score(left))
            })
            .then_with(|| lexical_t_valid(right).cmp(&lexical_t_valid(left)))
            .then_with(|| {
                right_metrics
                    .weighted_overlap
                    .total_cmp(&left_metrics.weighted_overlap)
            })
            .then_with(|| lexical_fact_id(left).cmp(&lexical_fact_id(right)))
    });

    let top_query_score = ranked
        .iter()
        .map(|(_, metrics)| metrics.base_score)
        .max()
        .unwrap_or(0);
    let top_phrase_overlap = ranked
        .iter()
        .map(|(_, metrics)| metrics.phrase_overlap)
        .max()
        .unwrap_or(0);
    RankedLexicalCandidates {
        records: ranked.into_iter().map(|(record, _)| record).collect(),
        top_query_score,
        top_phrase_overlap,
    }
}

fn build_lexical_anchor_profile(
    records: &[LexicalCandidateFeatures],
    query_terms: &[String],
) -> LexicalAnchorProfile {
    let unique_terms = unique_query_terms(query_terms);
    if unique_terms.is_empty() {
        return LexicalAnchorProfile::default();
    }

    let total_records = records.len().max(1);
    let hard_anchor_terms = query_hard_anchor_terms(&unique_terms);
    let mut doc_freq = HashMap::<String, usize>::new();

    for record in records {
        for term in &unique_terms {
            if record.content.vocabulary.contains(term) || record.index_terms.contains(term) {
                *doc_freq.entry(term.clone()).or_default() += 1;
            }
        }
    }

    let mut soft_anchor_terms = HashSet::new();
    let mut term_weights = HashMap::new();

    for term in unique_terms {
        let doc_freq_for_term = doc_freq.get(term.as_str()).copied().unwrap_or(0);
        let rarity = query_term_rarity_weight(doc_freq_for_term, total_records);
        let hard_anchor_boost = if hard_anchor_terms.contains(term.as_str()) {
            2.5
        } else {
            1.0
        };
        term_weights.insert(term.clone(), (1.0 + rarity) * hard_anchor_boost);

        if !hard_anchor_terms.contains(term.as_str())
            && query_term_should_be_soft_anchor(&term, doc_freq_for_term, total_records)
        {
            soft_anchor_terms.insert(term);
        }
    }

    LexicalAnchorProfile {
        hard_anchor_terms,
        soft_anchor_terms,
        term_weights,
    }
}

struct ContentLexicalFeatures {
    vocabulary: HashSet<String>,
    best_terms: Vec<std::sync::Arc<str>>,
}

struct LexicalCandidateFeatures {
    content: std::sync::Arc<ContentLexicalFeatures>,
    index_terms: std::sync::Arc<HashSet<String>>,
}

fn lexical_candidate_features(
    records: &[Value],
    query_terms: &[String],
    #[cfg(feature = "eval-support")] trace: super::diagnostics::EvidenceRecorder<'_>,
) -> Vec<LexicalCandidateFeatures> {
    // Exact borrowed text keys: no source/ID equivalence assumption and no
    // digest-collision risk. Different index keys remain separate per record.
    let mut content_cache = HashMap::new();
    let mut index_cache = HashMap::new();
    let mut index_tokens = crate::shared::search::IndexTokenVocabulary::default();
    let mut content_tokens = crate::shared::search::OrderedSearchTokens::default();
    let features = records
        .iter()
        .map(|record| {
            let content = raw_object(record)
                .and_then(|map| map.get("content"))
                .and_then(json_string)
                .unwrap_or_default();
            let content = content_cache
                .entry(content)
                .or_insert_with(|| {
                    std::sync::Arc::new(ContentLexicalFeatures {
                        vocabulary: search_query_term_set(content),
                        best_terms: best_matching_content_terms_with_tokens(
                            content,
                            query_terms,
                            &mut content_tokens,
                        ),
                    })
                })
                .clone();
            let keys = raw_object(record)
                .and_then(|map| map.get("index_keys"))
                .and_then(raw_array)
                .into_iter()
                .flatten()
                .filter_map(json_string)
                .collect::<Vec<_>>();
            let index_terms = index_cache
                .entry(keys)
                .or_insert_with_key(|keys| {
                    std::sync::Arc::new(index_tokens.vocabulary(keys.iter().copied()))
                })
                .clone();
            LexicalCandidateFeatures {
                content,
                index_terms,
            }
        })
        .collect();
    #[cfg(feature = "eval-support")]
    super::diagnostics::record_work(
        trace,
        super::diagnostics::LexicalWork {
            stage: "lexical.pool",
            elapsed_ms: 0.0,
            records: records.len(),
            content_dictionaries: content_cache.len(),
            index_dictionaries: index_cache.len(),
        },
    );
    features
}

fn lexical_record_metrics(
    features: &LexicalCandidateFeatures,
    query_terms: &[String],
    anchor_profile: &LexicalAnchorProfile,
) -> LexicalRecordMetrics {
    let content_terms = &features.content.best_terms;
    let index_terms = &features.index_terms;
    let requested = query_terms
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let content_matches = content_terms
        .iter()
        .map(AsRef::as_ref)
        .filter(|term| requested.contains(term))
        .collect::<HashSet<_>>();
    let matched_terms = unique_query_terms(query_terms)
        .into_iter()
        .filter(|term| {
            index_terms.contains(term.as_str()) || content_matches.contains(term.as_str())
        })
        .collect::<Vec<_>>();
    let weighted_overlap = matched_terms
        .iter()
        .map(|term| anchor_profile.weight_for(term))
        .sum::<f64>();
    let hard_anchor_hits = matched_terms
        .iter()
        .filter(|term| anchor_profile.is_hard_anchor(term.as_str()))
        .count();
    let hard_anchor_mass = matched_terms
        .iter()
        .filter(|term| anchor_profile.is_hard_anchor(term.as_str()))
        .map(|term| anchor_profile.weight_for(term))
        .sum::<f64>();
    let soft_anchor_mass = matched_terms
        .iter()
        .filter(|term| anchor_profile.is_soft_anchor(term.as_str()))
        .map(|term| anchor_profile.weight_for(term))
        .sum::<f64>();

    let (content_score, phrase_overlap) = content_term_scores(content_terms, query_terms);
    LexicalRecordMetrics {
        base_score: content_score
            + query_terms
                .iter()
                .filter(|term| index_terms.contains(term.as_str()))
                .count(),
        phrase_overlap,
        weighted_overlap,
        hard_anchor_hits,
        hard_anchor_mass,
        soft_anchor_mass,
    }
}

fn top_query_score(records: &[Value], query_terms: &[String]) -> usize {
    records
        .iter()
        .map(|record| lexical_query_score(record, query_terms))
        .max()
        .unwrap_or(0)
}

fn lexical_query_score(record: &Value, query_terms: &[String]) -> usize {
    let content_terms = best_matching_content_terms(
        raw_object(record)
            .and_then(|map: &serde_json::Map<String, Value>| map.get("content"))
            .and_then(json_string)
            .unwrap_or_default(),
        query_terms,
    );
    score_content_terms(&content_terms, query_terms)
        + lexical_index_key_overlap(record, query_terms)
}

fn lexical_index_key_overlap(record: &Value, query_terms: &[String]) -> usize {
    let terms = search_query_term_set_many(
        raw_object(record)
            .and_then(|map| map.get("index_keys"))
            .and_then(raw_array)
            .into_iter()
            .flatten()
            .filter_map(json_string),
    );
    query_terms
        .iter()
        .filter(|term| terms.contains(term.as_str()))
        .count()
}

fn lexical_ft_score(record: &Value) -> f64 {
    raw_object(record)
        .and_then(|map: &serde_json::Map<String, Value>| map.get("ft_score"))
        .and_then(json_f64)
        .unwrap_or(0.0)
}

fn dampened_lexical_ft_score(record: &Value) -> f64 {
    lexical_ft_score(record).max(0.0).ln_1p()
}

fn lexical_t_valid(record: &Value) -> String {
    raw_object(record)
        .and_then(|map: &serde_json::Map<String, Value>| map.get("t_valid"))
        .and_then(json_string)
        .unwrap_or_default()
        .to_string()
}

fn lexical_fact_id(record: &Value) -> String {
    raw_object(record)
        .and_then(|map: &serde_json::Map<String, Value>| map.get("fact_id"))
        .and_then(crate::storage::value_helpers::unwrap_record_string)
        .unwrap_or_default()
        .to_string()
}

pub(crate) async fn select_episode_records_for_query(
    service: &crate::memory::retrieval::RetrievalContext,
    cutoff_iso: &str,
    query_opt: Option<&str>,
    limit: i32,
) -> Result<Vec<Value>, MemoryError> {
    let initial = service
        .episode_context_store()
        .select_episodes_by_content(cutoff_iso, query_opt, limit)
        .await
        .map_err(|err| MemoryError::Storage(format!("SurrealDB query error: {err}")))?;

    let Some(query) = query_opt else {
        return Ok(initial);
    };

    let query_terms = search_query_terms(query);
    let fallback_terms = build_lexical_fallback_queries(&query_terms);
    if fallback_terms.is_empty() {
        return Ok(initial);
    }

    let initial_ids = initial
        .iter()
        .filter_map(|row| row.get("episode_id").and_then(json_string))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let term_candidates = service
        .episode_context_store()
        .select_episode_candidates(cutoff_iso, &fallback_terms, limit, &initial_ids)
        .await
        .map_err(|err| MemoryError::Storage(format!("SurrealDB query error: {err}")))?;
    let mut records = initial;
    records.extend(term_candidates);

    let mut seen_episode_ids = HashSet::new();
    records.retain(|record| {
        let Some(episode_id) = record
            .get("episode_id")
            .and_then(json_string)
            .or_else(|| record.get("id").and_then(json_string))
        else {
            return true;
        };
        seen_episode_ids.insert(episode_id.to_string())
    });

    Ok(records)
}

#[cfg(test)]
mod tests;
