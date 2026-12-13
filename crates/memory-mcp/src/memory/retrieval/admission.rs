use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use chrono::{DateTime, Datelike, Utc};
use rust_stemmers::{Algorithm, Stemmer};

use crate::models::AccessPayload;
use crate::shared::search::{search_query_term_set, search_query_terms};

use super::filtering::{fact_allowed_by_access, fact_is_active_at};
use super::query_mode::{QueryFlags, query_clauses};
use super::types::{AdmissionBasis, RankedContextFact};

const ACQUISITION_INTENT_TERMS: &[&str] = &[
    "acquire",
    "acquired",
    "acquiring",
    "buy",
    "bought",
    "buying",
    "get",
    "gets",
    "got",
    "obtain",
    "obtained",
    "obtaining",
    "purchase",
    "purchased",
    "purchasing",
];
const ACQUISITION_EVIDENCE_TERMS: &[&str] = &[
    "acquire",
    "acquired",
    "acquiring",
    "buy",
    "bought",
    "buying",
    "obtain",
    "obtained",
    "obtaining",
    "purchase",
    "purchased",
    "purchasing",
];
const SALE_TERMS: &[&str] = &["sale", "sell", "selling", "sells", "sold"];
const POSITIVE_PREFERENCE_TERMS: &[&str] = &[
    "enjoy",
    "enjoys",
    "enjoyed",
    "like",
    "likes",
    "liked",
    "love",
    "loves",
    "loved",
    "prefer",
    "prefers",
    "preferred",
    "favorite",
    "favourite",
];
const NEGATIVE_PREFERENCE_TERMS: &[&str] = &[
    "dislike", "dislikes", "disliked", "hate", "hates", "hated", "detest", "detests", "detested",
    "despise", "despises", "despised",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AdmissionIntent {
    Browse,
    Content,
    Count,
    Entity,
    Personalization,
    Relationship,
    Current,
    Timeline,
    EventTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PreferencePolarity {
    Positive,
    Negative,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct QueryEvidence {
    pub(super) content_terms: Vec<String>,
    pub(super) subject_terms: Vec<String>,
    pub(super) requests_acquisition: bool,
    pub(super) requires_self_reported_relief: bool,
    pub(super) requested_preference_polarity: Option<PreferencePolarity>,
    pub(super) explicit_calendar_date: Option<chrono::NaiveDate>,
    pub(super) calendar_period: Option<CalendarPeriod>,
    pub(super) qualified_references: Vec<String>,
    pub(super) resolved_entity_ids: Vec<String>,
    pub(super) repeated_topics: Vec<super::types::RepeatedTopicEvidence>,
    pub(super) mandatory_reference_alternatives: Vec<String>,
    pub(super) scope_reference: Option<String>,
    pub(super) intent: AdmissionIntent,
    pub(super) empty_query: bool,
    /// A polar question requests evidence about one exact named reference,
    /// including evidence that disproves the predicate in the question.
    pub(super) verifies_named_reference: bool,
    pub(super) measurement_subject: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CalendarPeriod {
    start: chrono::NaiveDate,
    end_exclusive: chrono::NaiveDate,
}

impl CalendarPeriod {
    fn contains(self, date: chrono::NaiveDate) -> bool {
        self.start <= date && date < self.end_exclusive
    }

    fn contains_period(self, other: Self) -> bool {
        self.start <= other.start && other.end_exclusive <= self.end_exclusive
    }

    fn is_single_day(self) -> bool {
        self.end_exclusive == self.start + chrono::Duration::days(1)
    }
}

pub(super) struct AdmissionPolicy<'a> {
    pub(super) version: &'static str,
    pub(super) semantic_threshold: f64,
    pub(super) cutoff: DateTime<Utc>,
    pub(super) access: &'a AccessPayload,
}

impl<'a> AdmissionPolicy<'a> {
    pub(super) fn new(
        semantic_threshold: f64,
        cutoff: DateTime<Utc>,
        access: &'a AccessPayload,
    ) -> Self {
        Self {
            version: "retrieval-admission-v1",
            semantic_threshold,
            cutoff,
            access,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RejectReason {
    AccessOrTime,
    ReferenceConflict,
    InsufficientEvidence,
    NonFiniteScore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AdmissionDecision {
    Admit(AdmissionBasis),
    Reject(RejectReason),
}

pub(super) fn build_query_evidence(
    raw_query: Option<&str>,
    resolved_entity_ids: Vec<String>,
    mentioned_names: &[String],
    flags: &QueryFlags,
) -> QueryEvidence {
    let semantic_query = super::query_mode::evidence_query_surface(raw_query.unwrap_or_default());
    let raw = semantic_query.as_ref();
    let without_urls = strip_url_tokens(raw);
    let (cleaned_query, scope_reference) = strip_project_scope(&without_urls);
    let mut qualified_references = extract_qualified_references(&cleaned_query);
    qualified_references.extend(extract_url_references(raw));
    let qualified_references = unique_terms(qualified_references);
    let reference_terms = reference_component_terms(&cleaned_query);
    let explicit_calendar_date = parse_explicit_calendar_date(&cleaned_query);
    let calendar_period = parse_calendar_period(&cleaned_query);
    let intent = classify_intent(raw, flags, !resolved_entity_ids.is_empty());
    let empty_query = raw.trim().is_empty();
    let verifies_named_reference =
        matches!(intent, AdmissionIntent::Content | AdmissionIntent::Entity)
            && qualified_references.len() == 1
            && query_clauses(raw).len() == 1
            && explicit_query_subject(raw).is_some()
            && raw.split_whitespace().next().is_some_and(|word| {
                matches!(
                    word.to_ascii_lowercase().as_str(),
                    "do" | "does"
                        | "did"
                        | "is"
                        | "are"
                        | "was"
                        | "were"
                        | "has"
                        | "have"
                        | "had"
                        | "can"
                        | "could"
                        | "will"
                        | "would"
                        | "should"
                )
            });
    let subject_terms = unique_terms(
        mentioned_names
            .iter()
            .flat_map(|name| search_query_terms(name))
            .chain(inferred_subject_terms(raw))
            .collect(),
    );
    let content_terms = if empty_query {
        Vec::new()
    } else {
        unique_terms(
            search_query_terms(&cleaned_query)
                .into_iter()
                .filter(|term| {
                    !reference_terms.contains(term)
                        && !calendar_period
                            .is_some_and(|period| is_calendar_period_component(term, period))
                        && !(intent == AdmissionIntent::Timeline && is_timeline_intent_cue(term))
                        && !(intent == AdmissionIntent::Current && is_current_intent_cue(term))
                        && !(intent == AdmissionIntent::Personalization
                            && is_personal_planning_cue(term))
                        && !(calendar_period.is_some() && is_calendar_browse_scope_term(term))
                })
                .collect(),
        )
    };
    QueryEvidence {
        content_terms,
        requires_self_reported_relief: query_requests_shared_personal_relief(raw, &subject_terms),
        requested_preference_polarity: preference_polarity(raw),
        subject_terms,
        requests_acquisition: query_text_requests_acquisition(&cleaned_query),
        explicit_calendar_date,
        calendar_period,
        mandatory_reference_alternatives: qualified_references.clone(),
        qualified_references,
        resolved_entity_ids,
        repeated_topics: Vec::new(),
        scope_reference,
        intent,
        empty_query,
        verifies_named_reference,
        measurement_subject: measurement_question_subject(raw),
    }
}

/// Identity binding supplies the subject only. Attribute support must come
/// independently from the episode text under the existing admission policy.
pub(super) fn bind_episode_query_subject(
    query: &mut QueryEvidence,
    binding: &super::alias_expansion::SubjectBinding,
) {
    let subject_terms = search_query_terms(&binding.matched_name);
    let mut subject_references = extract_qualified_references(&binding.matched_name);
    // Stored aliases are normalized to lowercase, while the raw query may
    // identify the same numbered name through a capitalized prefix.
    subject_references.push(collapse_identifier(&binding.matched_name));
    query
        .content_terms
        .retain(|term| !subject_terms.contains(term));
    query
        .qualified_references
        .retain(|reference| !subject_references.contains(reference));
    query
        .mandatory_reference_alternatives
        .retain(|reference| !subject_references.contains(reference));
    query.subject_terms = unique_terms(
        subject_terms
            .into_iter()
            .chain(search_query_terms(&binding.canonical_name))
            .collect(),
    );
}

fn query_requests_shared_personal_relief(query: &str, subject_terms: &[String]) -> bool {
    if subject_terms.len() < 2 {
        return false;
    }
    let terms = query
        .split(|character: char| !character.is_alphabetic())
        .filter(|term| !term.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<HashSet<_>>();
    let asks_about_shared_preference = terms.contains("both") || terms.contains("each");
    let asks_about_preference = [
        "like",
        "likes",
        "love",
        "loves",
        "enjoy",
        "enjoys",
        "prefer",
        "prefers",
        "favorite",
        "favourite",
    ]
    .iter()
    .any(|term| terms.contains(*term));
    let asks_about_relief = ["destress", "relax", "relief", "stress", "unwind"]
        .iter()
        .any(|term| terms.contains(*term));

    asks_about_shared_preference && asks_about_preference && asks_about_relief
}

fn inferred_subject_terms(query: &str) -> Vec<String> {
    inferred_subject_terms_with_case(query, false)
}

fn is_uppercase_subject_word(token: &str) -> bool {
    token.chars().filter(|c| c.is_alphabetic()).count() >= 2
        && token
            .chars()
            .filter(|c| c.is_alphabetic())
            .all(char::is_uppercase)
}

fn is_subject_word(token: &str, allow_uppercase: bool) -> bool {
    token.chars().next().is_some_and(char::is_uppercase)
        && (token.chars().skip(1).any(char::is_lowercase)
            || (allow_uppercase && is_uppercase_subject_word(token)))
}

fn inferred_subject_terms_with_case(query: &str, allow_uppercase: bool) -> Vec<String> {
    let query = super::query_mode::evidence_query_surface(query);
    unique_terms(
        query_clauses(&query)
            .into_iter()
            .flat_map(|clause| inferred_subject_terms_in_clause(clause, allow_uppercase))
            .collect(),
    )
}

fn inferred_subject_terms_in_clause(query: &str, allow_uppercase: bool) -> Vec<String> {
    const SUBJECT_QUERY_FRAME_TERMS: &[&str] = &[
        "what",
        "which",
        "who",
        "whom",
        "whose",
        "where",
        "when",
        "why",
        "how",
        "did",
        "does",
        "do",
        "is",
        "are",
        "was",
        "were",
        "has",
        "have",
        "had",
        "can",
        "could",
        "will",
        "would",
        "should",
        "tell",
        "show",
        "find",
        "list",
        "describe",
        "explain",
        "summarize",
        "recall",
        "remember",
    ];
    const NON_PERSON_PROPER_NOUNS: &[&str] = &[
        "april",
        "august",
        "december",
        "february",
        "friday",
        "january",
        "july",
        "june",
        "march",
        "may",
        "monday",
        "november",
        "october",
        "saturday",
        "september",
        "sunday",
        "thursday",
        "tuesday",
        "wednesday",
    ];

    let tokens = query
        .split(|character: char| !character.is_alphabetic())
        .filter(|token| !token.is_empty())
        .collect::<Vec<_>>();

    unique_terms(
        tokens
            .iter()
            .enumerate()
            .filter(|(index, token)| {
                *index > 0
                    && tokens[..*index].iter().any(|preceding| {
                        SUBJECT_QUERY_FRAME_TERMS
                            .iter()
                            .any(|cue| preceding.eq_ignore_ascii_case(cue))
                    })
                    && is_subject_word(token, allow_uppercase)
                    && !NON_PERSON_PROPER_NOUNS
                        .iter()
                        .any(|excluded| token.eq_ignore_ascii_case(excluded))
            })
            .flat_map(|(_, token)| search_query_terms(token))
            .collect(),
    )
}

/// A single explicit subject, using the same admission rule as historical reads.
pub(super) fn explicit_query_subject(query: &str) -> Option<String> {
    let query = super::query_mode::evidence_query_surface(query);
    let mut subjects = Vec::new();
    let mut ambiguous_clause = false;

    for clause in query_clauses(&query) {
        let tokens = clause
            .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        // A run of uppercase words can be a named subject in a mixed-case
        // question. Keep standalone acronyms and all-caps queries ambiguous.
        let allow_uppercase = clause.chars().any(char::is_lowercase)
            && tokens
                .array_windows::<2>()
                .any(|pair| pair.iter().all(|token| is_uppercase_subject_word(token)));
        let inferred = inferred_subject_terms_in_clause(clause, allow_uppercase);
        let proper = |token: &str| is_subject_word(token, allow_uppercase);
        let numeric = |token: &str| token.chars().all(|c| c.is_ascii_digit());
        let direct = inferred.is_empty()
            && tokens.iter().any(|s| proper(s))
            && tokens.iter().all(|s| proper(s) || numeric(s));
        let mut spans = Vec::new();
        let mut span = Vec::new();
        for token in tokens {
            let named = proper(token)
                && (direct
                    || search_query_terms(token)
                        .iter()
                        .any(|t| inferred.contains(t)));
            if named || (!span.is_empty() && numeric(token)) {
                span.push(token);
            } else if !span.is_empty() {
                spans.push(std::mem::take(&mut span));
            }
        }
        if !span.is_empty() {
            spans.push(span);
        }
        match spans.as_slice() {
            [subject] => subjects.push(subject.join(" ")),
            [] => {}
            _ => ambiguous_clause = true,
        }
    }

    if ambiguous_clause || subjects.is_empty() {
        return None;
    }
    let first = subjects.first()?;
    subjects
        .iter()
        .all(|subject| subject.eq_ignore_ascii_case(first))
        .then(|| first.clone())
}

/// A lexical match on a predicate alone cannot establish a named subject.
pub(super) fn candidate_matches_explicit_query_subject(query: &str, content: &str) -> bool {
    let Some(subject) = explicit_query_subject(query) else {
        return true;
    };
    candidate_matches_entity_names(&[&subject], content, false)
}

/// A stored binding supplies identity without capitalization-based inference.
pub(super) fn candidate_matches_bound_query_subject(
    binding: &super::alias_expansion::SubjectBinding,
    content: &str,
    linked: bool,
) -> bool {
    candidate_matches_entity_names(
        &[&binding.canonical_name, &binding.matched_name],
        content,
        linked,
    )
}

/// Keep a named subject's assertions and neutral continuations together. An
/// explicitly named competing assertion starts a different source passage.
/// Shared assertions remain source evidence for each mentioned subject.
pub(super) fn episode_subject_evidence(
    content: &str,
    binding: &super::alias_expansion::SubjectBinding,
    competing_ids: &[String],
    entities: &HashMap<String, (String, Vec<String>)>,
) -> String {
    let target_names = [&binding.canonical_name, &binding.matched_name]
        .map(|name| crate::knowledge::entity_resolution::normalize_entity_name(name));
    let mut belongs_to_subject = true;
    let mut clauses = Vec::new();
    for clause in super::query_mode::query_clauses(content) {
        let normalized = crate::knowledge::entity_resolution::normalize_entity_name(
            clause.trim_start_matches(|c: char| !c.is_alphanumeric()),
        );
        let competing_rest = competing_ids
            .iter()
            .filter_map(|id| entities.get(id))
            .flat_map(|(canonical, aliases)| std::iter::once(canonical).chain(aliases))
            .filter(|name| !crate::knowledge::entity_extraction::is_personal_pronoun(name))
            .find_map(|name| {
                let name = crate::knowledge::entity_resolution::normalize_entity_name(name);
                normalized
                    .strip_prefix(&name)
                    .filter(|rest| rest.chars().next().is_none_or(|c| !c.is_alphanumeric()))
            });
        let starts_with_target = |text: &str| {
            target_names.iter().any(|name| {
                text.strip_prefix(name)
                    .is_some_and(|rest| rest.chars().next().is_none_or(|c| !c.is_alphanumeric()))
            })
        };
        if let Some(rest) = competing_rest {
            // A joint named subject precedes the predicate. A target mentioned
            // later as an object does not establish a shared assertion.
            let joint_subject = rest
                .trim_start()
                .strip_prefix("and ")
                .or_else(|| rest.trim_start().strip_prefix("& "));
            belongs_to_subject = joint_subject.is_some_and(starts_with_target);
        } else if starts_with_target(&normalized) {
            belongs_to_subject = true;
        }
        if belongs_to_subject {
            clauses.push(clause);
        }
    }
    clauses.join(". ")
}

pub(super) fn candidate_matches_entity_names(names: &[&str], content: &str, linked: bool) -> bool {
    let fields = crate::knowledge::claims_policy::structural::explicit_schema_fields(content);
    if let Some(declared) = fields.get("subject") {
        let declared = crate::knowledge::entity_resolution::normalize_entity_name(declared);
        return names.iter().any(|name| {
            crate::knowledge::entity_resolution::normalize_entity_name(name) == declared
        });
    }
    if linked {
        return true;
    }
    let words = |s: &str| {
        s.split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let normalized = crate::knowledge::entity_resolution::normalize_entity_name(content);
    let available = words(&normalized);
    names.iter().any(|name| {
        let subject = crate::knowledge::entity_resolution::normalize_entity_name(name);
        let wanted = words(&subject);
        !wanted.is_empty()
            && available
                .windows(wanted.len())
                .any(|window| window == wanted)
    })
}

pub(super) fn candidate_matches_declared_query_subject(query: &str, content: &str) -> bool {
    let fields = crate::knowledge::claims_policy::structural::explicit_schema_fields(content);
    fields
        .get("subject")
        .is_none_or(|_| candidate_matches_explicit_query_subject(query, content))
}

pub(super) fn candidate_has_explicit_subject_support(query: &str, content: &str) -> bool {
    let subject_terms = inferred_subject_terms(query);
    if subject_terms.is_empty() {
        return false;
    }

    let content_units = content
        .split_whitespace()
        .flat_map(|token| {
            token.split(|character: char| !character.is_alphanumeric() && character != '-')
        })
        .filter(|token| !token.is_empty())
        .map(search_query_terms)
        .filter(|terms| !terms.is_empty())
        .collect::<Vec<_>>();

    content_units.iter().enumerate().any(|(start, _)| {
        let mut candidate_terms = Vec::new();
        for unit in &content_units[start..] {
            candidate_terms.extend(unit.iter().cloned());
            if candidate_terms == subject_terms {
                return true;
            }
            if !subject_terms.starts_with(&candidate_terms) {
                break;
            }
        }
        false
    })
}

pub(super) fn source_question_conflicts_with_query_preference(
    query: &str,
    subject_terms: &[String],
    source_question: &str,
) -> bool {
    preference_relation_conflicts(
        preference_polarity(query),
        &search_query_terms(query),
        subject_terms,
        source_question,
    )
}

pub(super) fn source_question_predicates_compatible(query: &str, source: &str) -> bool {
    if query == source {
        return true;
    }

    matches!(
        (preference_polarity(query), preference_polarity(source)),
        (Some(query), Some(source)) if query == source
    )
}

fn candidate_conflicts_with_query_preference(query: &QueryEvidence, content: &str) -> bool {
    preference_relation_conflicts(
        query.requested_preference_polarity,
        &query.content_terms,
        &query.subject_terms,
        content,
    )
}

fn preference_relation_conflicts(
    requested: Option<PreferencePolarity>,
    query_terms: &[String],
    subject_terms: &[String],
    content: &str,
) -> bool {
    let Some(requested) = requested else {
        return false;
    };
    if preference_polarity(content) != Some(opposite_preference_polarity(requested)) {
        return false;
    }

    let content_terms = search_query_terms(content);
    query_terms.iter().any(|term| {
        !subject_terms.contains(term) && !is_preference_term(term) && content_terms.contains(term)
    })
}

fn preference_polarity(text: &str) -> Option<PreferencePolarity> {
    let words = text
        .split(|character: char| !character.is_alphabetic())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>();
    let mut found = None;
    for (index, word) in words.iter().enumerate() {
        let polarity = if POSITIVE_PREFERENCE_TERMS.contains(&word.as_str()) {
            Some(PreferencePolarity::Positive)
        } else if NEGATIVE_PREFERENCE_TERMS.contains(&word.as_str()) {
            Some(PreferencePolarity::Negative)
        } else {
            None
        };
        let Some(polarity) = polarity else {
            continue;
        };
        let negated = index > 0 && matches!(words[index - 1].as_str(), "not" | "never")
            || index > 1
                && words[index - 1] == "t"
                && matches!(words[index - 2].as_str(), "don" | "doesn" | "didn");
        if negated {
            continue;
        }
        if found.is_some_and(|existing| existing != polarity) {
            return None;
        }
        found = Some(polarity);
    }
    found
}

fn opposite_preference_polarity(polarity: PreferencePolarity) -> PreferencePolarity {
    match polarity {
        PreferencePolarity::Positive => PreferencePolarity::Negative,
        PreferencePolarity::Negative => PreferencePolarity::Positive,
    }
}

fn is_preference_term(term: &str) -> bool {
    POSITIVE_PREFERENCE_TERMS.contains(&term) || NEGATIVE_PREFERENCE_TERMS.contains(&term)
}

fn is_current_intent_cue(term: &str) -> bool {
    matches!(term, "current" | "currently" | "latest" | "newest")
}

fn is_calendar_browse_scope_term(term: &str) -> bool {
    matches!(
        term,
        "about"
            | "all"
            | "display"
            | "fact"
            | "find"
            | "item"
            | "list"
            | "memory"
            | "record"
            | "show"
    )
}

fn is_timeline_intent_cue(term: &str) -> bool {
    matches!(term, "timeline" | "history" | "chronology" | "sequence")
}

fn is_personal_planning_cue(term: &str) -> bool {
    search_query_terms("planning want recommend suggest something options ideas")
        .iter()
        .any(|cue| cue == term)
}

fn evaluate_candidate_with_topics(
    query: &QueryEvidence,
    candidate: &RankedContextFact,
    policy: &AdmissionPolicy<'_>,
    topics: &CandidateTopicMatches,
) -> AdmissionDecision {
    debug_assert_eq!(policy.version, "retrieval-admission-v1");

    if !fact_is_active_at(&candidate.fact, policy.cutoff)
        || !fact_allowed_by_access(&candidate.fact, policy.access)
    {
        return AdmissionDecision::Reject(RejectReason::AccessOrTime);
    }

    if candidate
        .evidence
        .semantic_similarity
        .is_some_and(|score| !score.is_finite() || !(-1.0..=1.0).contains(&score))
        || (candidate.evidence.native_full_text_match && !candidate.fact.ft_score.is_finite())
    {
        return AdmissionDecision::Reject(RejectReason::NonFiniteScore);
    }

    if query.empty_query || query.intent == AdmissionIntent::Browse {
        return AdmissionDecision::Admit(AdmissionBasis::Browse);
    }

    if candidate_conflicts_with_query_reference(query, &candidate.fact.content) {
        return AdmissionDecision::Reject(RejectReason::ReferenceConflict);
    }

    if candidate_conflicts_with_query_preference(query, &candidate.fact.content) {
        return AdmissionDecision::Reject(RejectReason::InsufficientEvidence);
    }

    if speaker_conflicts_with_requested_subject(query, &candidate.fact.content) {
        return AdmissionDecision::Reject(RejectReason::InsufficientEvidence);
    }

    if query.requires_self_reported_relief
        && !content_asserts_self_reported_relief(&candidate.fact.content)
    {
        return AdmissionDecision::Reject(RejectReason::InsufficientEvidence);
    }

    if query.intent == AdmissionIntent::EventTime
        && !has_topically_grounded_event_time(
            query,
            &candidate.fact.content,
            Some(candidate.fact.t_valid),
            candidate.evidence.semantic_similarity,
            policy.semantic_threshold,
        )
    {
        return AdmissionDecision::Reject(RejectReason::InsufficientEvidence);
    }

    if !query.mandatory_reference_alternatives.is_empty() {
        let candidate_references = &topics.references;
        if query
            .mandatory_reference_alternatives
            .iter()
            .any(|reference| candidate_references.contains(reference))
        {
            let has_url_reference = query
                .mandatory_reference_alternatives
                .iter()
                .any(|reference| reference.starts_with("url:"));
            if (query.content_terms.is_empty() && !has_url_reference)
                || is_literal_reference_recall_request(query)
                || has_minimum_candidate_topic_hits(query, topics)
                || has_native_single_term_support(query, candidate)
            {
                return AdmissionDecision::Admit(AdmissionBasis::Reference);
            }
            if query
                .resolved_entity_ids
                .iter()
                .any(|entity_id| candidate.fact.entity_links.contains(entity_id))
            {
                return AdmissionDecision::Admit(AdmissionBasis::Reference);
            }
            return AdmissionDecision::Reject(RejectReason::InsufficientEvidence);
        }

        if query
            .mandatory_reference_alternatives
            .iter()
            .any(|expected| {
                candidate_references
                    .iter()
                    .any(|actual| reference_family(expected) == reference_family(actual))
            })
        {
            return AdmissionDecision::Reject(RejectReason::ReferenceConflict);
        }

        // Source-expanded facts are loaded only from an episode whose direct
        // fact already passed this query's qualified-reference check. They may
        // inherit that episode-level qualification, but still need independent
        // topical support and may not contradict the requested reference.
        if candidate.retrieval_tier == super::types::RetrievalTier::SourceExpanded
            && has_minimum_candidate_topic_hits(query, topics)
        {
            return AdmissionDecision::Admit(AdmissionBasis::QualifiedSourceEpisode);
        }

        return AdmissionDecision::Reject(RejectReason::InsufficientEvidence);
    }

    if has_calendar_acquisition_support(query, candidate) {
        return AdmissionDecision::Admit(AdmissionBasis::CalendarAcquisition);
    }

    if query.intent != AdmissionIntent::EventTime
        && query.calendar_period.is_some()
        && !has_calendar_period_and_topic_support(
            query,
            &candidate.fact.content,
            Some(candidate.fact.t_valid),
            candidate.evidence.semantic_similarity,
            policy.semantic_threshold,
        )
    {
        return AdmissionDecision::Reject(RejectReason::InsufficientEvidence);
    }

    if query.content_terms.is_empty() && query.calendar_period.is_some() {
        return AdmissionDecision::Admit(AdmissionBasis::CalendarPeriod);
    }

    if query.intent == AdmissionIntent::Timeline
        && query.calendar_period.is_some()
        && has_timeline_topic_support(query, candidate)
    {
        return AdmissionDecision::Admit(AdmissionBasis::Timeline);
    }

    if matches!(
        query.intent,
        AdmissionIntent::Entity | AdmissionIntent::Relationship
    ) && query
        .resolved_entity_ids
        .iter()
        .any(|entity_id| candidate.fact.entity_links.contains(entity_id))
    {
        return AdmissionDecision::Admit(AdmissionBasis::Entity);
    }

    if query.intent == AdmissionIntent::Relationship
        && candidate.evidence.graph_anchor_origin.is_some()
        && candidate.evidence.hop_count.is_some_and(|hops| hops <= 2)
    {
        return AdmissionDecision::Admit(AdmissionBasis::GraphRelationship);
    }

    if query.intent == AdmissionIntent::Entity
        && candidate.evidence.hop_count.is_some_and(|hops| hops <= 1)
        && candidate
            .evidence
            .graph_anchor_origin
            .as_ref()
            .is_some_and(|origin| {
                matches!(origin, super::types::GraphAnchorOrigin::QueryEntity { entity_id }
                if query.resolved_entity_ids.contains(entity_id))
            })
    {
        return AdmissionDecision::Admit(AdmissionBasis::GraphRelationship);
    }

    if !query.content_terms.is_empty() {
        if query.intent == AdmissionIntent::Personalization {
            let content = candidate.fact.content.trim_start().to_lowercase();
            let explicit_self_profile = content.starts_with("current user persona:")
                || content.starts_with("current user profile:");
            if explicit_self_profile {
                let terms = search_query_terms(&content);
                if query.content_terms.iter().any(|term| terms.contains(term)) {
                    return AdmissionDecision::Admit(AdmissionBasis::Lexical);
                }
            }
        }
        if has_sufficient_candidate_support(query, topics)
            || has_native_single_term_support(query, candidate)
        {
            return AdmissionDecision::Admit(AdmissionBasis::Lexical);
        }
        if candidate
            .evidence
            .semantic_similarity
            .is_some_and(|score| score >= policy.semantic_threshold)
        {
            return AdmissionDecision::Admit(AdmissionBasis::Semantic);
        }
    }

    if matches!(
        query.intent,
        AdmissionIntent::Content | AdmissionIntent::Entity
    ) && candidate
        .evidence
        .community
        .as_ref()
        .is_some_and(|evidence| {
            candidate
                .fact
                .entity_links
                .contains(&evidence.member_entity_id)
                && has_sufficient_term_support(query, &evidence.summary_terms)
        })
    {
        return AdmissionDecision::Admit(AdmissionBasis::CommunitySummary);
    }

    if query.intent == AdmissionIntent::Content && topics.repeated_topic.is_some() {
        return AdmissionDecision::Admit(AdmissionBasis::RepeatedTopic);
    }

    AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
}

#[derive(Clone, Default)]
struct CandidateTopicMatches {
    references: Vec<String>,
    content: Vec<String>,
    index: Vec<String>,
    repeated_topic: Option<super::types::RepeatedTopicAdmissionEvidence>,
}

impl CandidateTopicMatches {
    fn combined(&self, query: &QueryEvidence) -> Vec<String> {
        query
            .content_terms
            .iter()
            .filter(|term| self.content.contains(term) || self.index.contains(term))
            .cloned()
            .collect()
    }
}

fn content_topic_matches(query: &QueryEvidence, content: &str) -> Vec<String> {
    if query.content_terms.is_empty() {
        return Vec::new();
    }
    let terms = search_query_term_set(&strip_url_tokens(content));
    let english_stems = terms
        .iter()
        .filter_map(|term| english_topic_stem(term))
        .collect::<HashSet<_>>();
    let has_exact_topic = query
        .content_terms
        .iter()
        .any(|term| !query.subject_terms.contains(term) && terms.contains(term));
    query
        .content_terms
        .iter()
        .filter(|term| {
            terms.contains(*term)
                || has_exact_topic
                    && english_topic_stem(term).is_some_and(|stem| english_stems.contains(&stem))
        })
        .cloned()
        .collect()
}

fn english_topic_stem(term: &str) -> Option<String> {
    static STEMMER: LazyLock<Stemmer> = LazyLock::new(|| Stemmer::create(Algorithm::English));
    (term.len() >= 4 && term.bytes().all(|byte| byte.is_ascii_alphabetic()))
        .then(|| STEMMER.stem(term).into_owned())
}

#[derive(Clone, Default)]
struct IndexTopicFeatures {
    references: Vec<String>,
    matches: Vec<String>,
    // None defers the separate raw view. Some(None) caches absent evidence.
    repeated_topic: Option<Option<super::types::RepeatedTopicAdmissionEvidence>>,
    #[cfg(feature = "eval-support")]
    dictionary_builds: usize,
}

impl IndexTopicFeatures {
    fn repeated_topic_for(
        &mut self,
        query: &QueryEvidence,
        fact: &crate::models::Fact,
        tokens: &mut crate::shared::search::IndexTokenVocabulary,
    ) -> Option<super::types::RepeatedTopicAdmissionEvidence> {
        if fact.fact_type != crate::models::FactType::Experience.as_str()
            || query.repeated_topics.is_empty()
        {
            return None;
        }
        self.repeated_topic
            .get_or_insert_with(|| {
                let raw_terms = tokens.vocabulary(fact.index_keys.iter().map(String::as_str));
                #[cfg(feature = "eval-support")]
                {
                    self.dictionary_builds += 1;
                }
                repeated_topic_admission_evidence(query, &raw_terms)
            })
            .clone()
    }
}

fn index_topic_features(
    query: &QueryEvidence,
    keys: &[String],
    tokens: &mut crate::shared::search::IndexTokenVocabulary,
) -> IndexTopicFeatures {
    let references = if query.qualified_references.is_empty()
        && query.mandatory_reference_alternatives.is_empty()
    {
        Vec::new()
    } else {
        unique_terms(
            keys.iter()
                .flat_map(|key| extract_qualified_references(key))
                .collect(),
        )
    };
    if query.content_terms.is_empty() {
        return IndexTopicFeatures {
            references,
            repeated_topic: Some(None),
            ..IndexTopicFeatures::default()
        };
    }
    let contains_urls = keys.iter().any(|key| key.contains("://"));
    // Topic admission excludes URLs; repeated-topic evidence historically uses
    // the complete key vocabulary. Share the dictionary only when they agree.
    let topic_terms = if contains_urls {
        index_vocabulary_without_urls(keys, tokens)
    } else {
        tokens.vocabulary(keys.iter().map(String::as_str))
    };
    IndexTopicFeatures {
        references,
        matches: query
            .content_terms
            .iter()
            .filter(|term| topic_terms.contains(*term))
            .cloned()
            .collect(),
        repeated_topic: if contains_urls {
            None
        } else {
            Some(repeated_topic_admission_evidence(query, &topic_terms))
        },
        #[cfg(feature = "eval-support")]
        dictionary_builds: 1,
    }
}

#[cfg(test)]
fn evaluate_candidate(
    query: &QueryEvidence,
    candidate: &RankedContextFact,
    policy: &AdmissionPolicy<'_>,
) -> AdmissionDecision {
    let mut tokens = crate::shared::search::IndexTokenVocabulary::default();
    let mut index = index_topic_features(query, &candidate.fact.index_keys, &mut tokens);
    let repeated_topic = index.repeated_topic_for(query, &candidate.fact, &mut tokens);
    let topics = CandidateTopicMatches {
        references: candidate_references(&candidate.fact),
        content: content_topic_matches(query, &candidate.fact.content),
        index: index.matches,
        repeated_topic,
    };
    evaluate_candidate_with_topics(query, candidate, policy, &topics)
}

fn has_sufficient_candidate_support(query: &QueryEvidence, topics: &CandidateTopicMatches) -> bool {
    has_sufficient_term_support(query, &topics.combined(query))
}

fn has_minimum_candidate_topic_hits(query: &QueryEvidence, topics: &CandidateTopicMatches) -> bool {
    if query.content_terms.is_empty() {
        return false;
    }
    let minimum_hits = if query.content_terms.len() == 1 { 1 } else { 2 };
    topics.combined(query).len() >= minimum_hits
}

fn speaker_conflicts_with_requested_subject(query: &QueryEvidence, content: &str) -> bool {
    if query.subject_terms.is_empty() {
        return false;
    }

    let Some((speaker, assertion)) = content.split_once(':') else {
        return false;
    };
    let speaker = speaker.trim();
    if speaker.is_empty()
        || speaker.len() > 60
        || speaker.split_whitespace().count() > 3
        || speaker.split_whitespace().any(|word| {
            !word.chars().all(char::is_alphabetic)
                || !word.chars().next().is_some_and(char::is_uppercase)
                || !word.chars().skip(1).any(char::is_lowercase)
        })
    {
        return false;
    }

    let speaker_terms = search_query_terms(speaker);
    if assertion_explicitly_attributes_a_fact_to_subject(assertion, &query.subject_terms) {
        return false;
    }
    !query
        .subject_terms
        .iter()
        .any(|term| speaker_terms.contains(term))
}

pub(super) fn episode_candidate_matches_query_subject(
    query: &QueryEvidence,
    content: &str,
) -> bool {
    !speaker_conflicts_with_requested_subject(query, content)
        && query.measurement_subject.as_deref().is_none_or(|subject| {
            let content_words = search_query_terms(content);
            let subject_words = search_query_terms(subject);
            !subject_words.is_empty()
                && content_words
                    .windows(subject_words.len())
                    .any(|words| words == subject_words)
        })
        && (!query.requires_self_reported_relief || content_asserts_self_reported_relief(content))
}

pub(super) fn source_episode_has_hard_query_conflict(query: &QueryEvidence, content: &str) -> bool {
    candidate_conflicts_with_query_reference(query, content)
        || candidate_conflicts_with_query_preference(query, content)
        || speaker_conflicts_with_requested_subject(query, content)
}

fn content_asserts_self_reported_relief(content: &str) -> bool {
    content
        .split_once("Upstream image metadata")
        .map_or(content, |(assertion, _)| assertion)
        .split(['.', '!', '?', '\n'])
        .filter(|sentence| !sentence.trim().is_empty())
        .any(|sentence| {
            let words = sentence
                .split(|character: char| !character.is_alphabetic())
                .filter(|word| !word.is_empty())
                .map(str::to_ascii_lowercase)
                .collect::<HashSet<_>>();
            let uses_first_person = ["i", "me", "my", "mine", "we", "us", "our", "ours"]
                .iter()
                .any(|term| words.contains(*term));
            let states_relief_or_escape = [
                "destress", "escape", "relax", "relaxed", "relaxing", "relief", "stress", "unwind",
            ]
            .iter()
            .any(|term| words.contains(*term));

            uses_first_person && states_relief_or_escape
        })
}

fn has_timeline_topic_support(query: &QueryEvidence, candidate: &RankedContextFact) -> bool {
    has_timeline_topic_support_for_text(query, &candidate.fact.content)
        || candidate
            .fact
            .index_keys
            .iter()
            .any(|key| has_timeline_topic_support_for_text(query, key))
}

fn has_timeline_topic_support_for_text(query: &QueryEvidence, content: &str) -> bool {
    let content_terms = search_query_term_set(&strip_url_tokens(content));

    query.content_terms.iter().any(|term| {
        !is_timeline_narration_term(term)
            && !query
                .calendar_period
                .is_some_and(|period| is_calendar_period_component(term, period))
            && content_terms.contains(term)
    })
}

fn is_timeline_narration_term(term: &str) -> bool {
    matches!(
        term,
        "timeline"
            | "timelines"
            | "history"
            | "chronology"
            | "chronological"
            | "sequence"
            | "sequences"
            | "change"
            | "changes"
            | "changed"
            | "changing"
            | "update"
            | "updates"
            | "updated"
            | "updating"
            | "event"
            | "events"
            | "occur"
            | "occurred"
            | "happen"
            | "happened"
            | "after"
            | "before"
            | "by"
            | "during"
            | "from"
            | "over"
            | "since"
            | "through"
            | "until"
            | "within"
    )
}

fn has_calendar_period_and_topic_support(
    query: &QueryEvidence,
    content: &str,
    reference_time: Option<DateTime<Utc>>,
    semantic_similarity: Option<f64>,
    semantic_threshold: f64,
) -> bool {
    let Some(period) = query.calendar_period else {
        return true;
    };
    if query.content_terms.is_empty() {
        return candidate_matches_calendar_period(period, content, reference_time);
    }

    let sentences = content
        .split(['.', '!', '?', '\n'])
        .filter(|sentence| !sentence.trim().is_empty())
        .collect::<Vec<_>>();
    let has_explicit_calendar_period = sentences
        .iter()
        .any(|sentence| parse_calendar_period(sentence).is_some());
    let source_speaker_matches_query = content
        .split_once(':')
        .map(|(speaker, _)| search_query_terms(speaker))
        .is_some_and(|speaker_terms| {
            speaker_terms.len() == 1
                && (query.content_terms.contains(&speaker_terms[0])
                    || query.subject_terms.contains(&speaker_terms[0]))
        });

    sentences.into_iter().any(|sentence| {
        if query.intent == AdmissionIntent::Timeline {
            return sentence_refers_to_calendar_period(sentence, period, reference_time)
                && has_timeline_topic_support_for_text(query, sentence);
        }

        if let Some(content_period) = parse_calendar_period(sentence) {
            return period.contains_period(content_period)
                && (has_sufficient_content_support_for_text(query, sentence)
                    || has_semantic_calendar_topic_support(
                        query,
                        sentence,
                        source_speaker_matches_query,
                        semantic_similarity,
                        semantic_threshold,
                    ));
        }

        if has_explicit_calendar_period {
            return false;
        }

        sentence_refers_to_calendar_period(sentence, period, reference_time)
            && (has_sufficient_content_support_for_text(query, sentence)
                || has_semantic_calendar_topic_support(
                    query,
                    sentence,
                    source_speaker_matches_query,
                    semantic_similarity,
                    semantic_threshold,
                ))
    })
}

fn has_calendar_acquisition_support(query: &QueryEvidence, candidate: &RankedContextFact) -> bool {
    let Some(period) = query.calendar_period else {
        return false;
    };
    if !query_requests_acquisition(query)
        || !candidate_matches_calendar_period(
            period,
            &candidate.fact.content,
            Some(candidate.fact.t_valid),
        )
    {
        return false;
    }

    let source_matches_requested_subject = query.subject_terms.is_empty()
        || candidate
            .fact
            .content
            .split_once(':')
            .map(|(speaker, _)| search_query_terms(speaker))
            .is_some_and(|speaker_terms| {
                query
                    .subject_terms
                    .iter()
                    .any(|subject| speaker_terms.contains(subject))
            });

    source_matches_requested_subject
        && content_asserts_requested_calendar_acquisition(query, &candidate.fact.content)
}

fn content_asserts_requested_calendar_acquisition(query: &QueryEvidence, content: &str) -> bool {
    let content = content
        .split_once("Upstream image metadata")
        .map_or(content, |(assertion, _)| assertion);
    let requested_object_terms = query
        .content_terms
        .iter()
        .filter(|term| {
            !query.subject_terms.contains(term)
                && !ACQUISITION_INTENT_TERMS.contains(&term.as_str())
                && !term.chars().all(|character| character.is_ascii_digit())
                && super::temporal::month_number(term).is_none()
                && !matches!(
                    term.as_str(),
                    "new"
                        | "item"
                        | "items"
                        | "thing"
                        | "things"
                        | "object"
                        | "objects"
                        | "product"
                        | "products"
                        | "stuff"
                        | "which"
                        | "what"
                        | "did"
                        | "does"
                        | "do"
                        | "the"
                        | "in"
                        | "on"
                        | "during"
                        | "for"
                )
        })
        .collect::<Vec<_>>();

    content
        .split(['.', '!', '?', '\n'])
        .filter(|sentence| !sentence.trim().is_empty())
        .any(|sentence| {
            if !content_asserts_calendar_acquisition(sentence) {
                return false;
            }
            let sentence_terms = search_query_terms(&strip_url_tokens(sentence));
            requested_object_terms
                .iter()
                .all(|term| sentence_terms.contains(*term))
        })
}

fn assertion_explicitly_attributes_a_fact_to_subject(
    assertion: &str,
    subject_terms: &[String],
) -> bool {
    const FINITE_PREDICATES: &[&str] = &[
        "am", "are", "became", "becomes", "bought", "builds", "built", "does", "enjoys", "feels",
        "got", "had", "has", "have", "is", "likes", "lives", "loves", "made", "owns", "plays",
        "prefers", "uses", "was", "were", "will", "works", "worked", "wants",
    ];
    let assertion = assertion
        .split_once("Upstream image metadata")
        .map_or(assertion, |(text, _)| text);
    let body = assertion
        .split_once(':')
        .map_or(assertion, |(_, body)| body);
    body.split(['.', '!', '?', ';', '\n']).any(|sentence| {
        let words = sentence
            .split(|character: char| !character.is_alphabetic())
            .filter(|word| !word.is_empty())
            .map(str::to_ascii_lowercase)
            .collect::<Vec<_>>();
        words.iter().enumerate().any(|(index, word)| {
            let word_terms = search_query_terms(word);
            if !subject_terms
                .iter()
                .any(|subject| word_terms.contains(subject))
            {
                return false;
            }

            let next_words = words.iter().skip(index + 1).take(4).collect::<Vec<_>>();
            let predicate_position = next_words
                .iter()
                .position(|next| FINITE_PREDICATES.contains(&next.as_str()))
                .or_else(|| {
                    (next_words.first().is_some_and(|next| next.as_str() == "s"))
                        .then(|| {
                            next_words
                                .iter()
                                .skip(1)
                                .position(|next| FINITE_PREDICATES.contains(&next.as_str()))
                                .map(|position| position + 1)
                        })
                        .flatten()
                });
            predicate_position.is_some_and(|position| {
                !next_words
                    .iter()
                    .take(position)
                    .any(|word| matches!(word.as_str(), "he" | "i" | "she" | "they" | "we" | "you"))
            })
        })
    })
}

pub(super) fn query_requests_acquisition(query: &QueryEvidence) -> bool {
    query.requests_acquisition
        || query
            .content_terms
            .iter()
            .any(|term| ACQUISITION_INTENT_TERMS.contains(&term.as_str()))
}

fn query_text_requests_acquisition(query: &str) -> bool {
    query
        .split(|character: char| !character.is_alphabetic())
        .filter(|term| !term.is_empty())
        .any(|term| ACQUISITION_INTENT_TERMS.contains(&term.to_ascii_lowercase().as_str()))
}

fn content_asserts_calendar_acquisition(content: &str) -> bool {
    let content = content
        .split_once("Upstream image metadata")
        .map_or(content, |(assertion, _)| assertion);

    content
        .split(['.', '!', '?', '\n'])
        .filter(|sentence| !sentence.trim().is_empty())
        .any(|sentence| {
            let sentence_terms = search_query_terms(&strip_url_tokens(sentence));
            sentence_terms
                .iter()
                .any(|term| ACQUISITION_EVIDENCE_TERMS.contains(&term.as_str()))
                || has_newly_obtained_object_assertion(sentence)
                || has_newly_owned_property_assertion(sentence, &sentence_terms)
        })
}

fn has_newly_obtained_object_assertion(sentence: &str) -> bool {
    let terms = sentence
        .split(|character: char| !character.is_alphabetic())
        .filter(|term| !term.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>();
    terms.iter().enumerate().any(|(index, term)| {
        if !matches!(term.as_str(), "get" | "gets" | "got") {
            return false;
        }

        let mut next = index + 1;
        if terms.get(next).is_some_and(|term| {
            matches!(
                term.as_str(),
                "myself" | "yourself" | "himself" | "herself" | "ourselves" | "themselves"
            )
        }) {
            next += 1;
        }
        if terms.get(next).is_some_and(|term| {
            matches!(
                term.as_str(),
                "a" | "an"
                    | "the"
                    | "my"
                    | "your"
                    | "his"
                    | "her"
                    | "our"
                    | "their"
                    | "this"
                    | "that"
                    | "these"
                    | "those"
                    | "some"
                    | "another"
            )
        }) {
            next += 1;
        }

        terms.get(next).is_some_and(|term| term == "new")
            && terms
                .get(next + 1)
                .is_some_and(|term| !matches!(term.as_str(), "to" | "of" | "for"))
    })
}

pub(super) fn content_asserts_acquisition(content: &str) -> bool {
    let content = content
        .split_once("Upstream image metadata")
        .map_or(content, |(assertion, _)| assertion);

    content
        .split(['.', '!', '?', '\n'])
        .filter(|sentence| !sentence.trim().is_empty())
        .any(|sentence| {
            let sentence_terms = search_query_terms(&strip_url_tokens(sentence));
            let raw_terms = sentence
                .split(|character: char| !character.is_alphabetic())
                .filter(|term| !term.is_empty())
                .map(str::to_ascii_lowercase)
                .collect::<Vec<_>>();
            sentence_terms
                .iter()
                .any(|term| ACQUISITION_EVIDENCE_TERMS.contains(&term.as_str()))
                || has_newly_owned_property_assertion(sentence, &sentence_terms)
                || raw_terms.array_windows::<2>().any(|pair| {
                    matches!(pair[0].as_str(), "get" | "gets" | "got")
                        && matches!(
                            pair[1].as_str(),
                            "a" | "an"
                                | "the"
                                | "my"
                                | "your"
                                | "his"
                                | "her"
                                | "our"
                                | "their"
                                | "this"
                                | "that"
                                | "these"
                                | "those"
                                | "some"
                                | "new"
                                | "another"
                        )
                })
                || raw_terms.array_windows::<3>().any(|triple| {
                    matches!(triple[0].as_str(), "get" | "gets" | "got")
                        && matches!(
                            triple[1].as_str(),
                            "myself"
                                | "yourself"
                                | "himself"
                                | "herself"
                                | "ourselves"
                                | "themselves"
                        )
                        && matches!(
                            triple[2].as_str(),
                            "a" | "an"
                                | "the"
                                | "this"
                                | "that"
                                | "these"
                                | "those"
                                | "some"
                                | "new"
                        )
                })
        })
}

fn has_semantic_calendar_topic_support(
    query: &QueryEvidence,
    sentence: &str,
    source_speaker_matches_query: bool,
    semantic_similarity: Option<f64>,
    semantic_threshold: f64,
) -> bool {
    if !semantic_similarity.is_some_and(|score| score >= semantic_threshold) {
        return false;
    }

    let sentence_terms = search_query_terms(&strip_url_tokens(sentence));
    let has_lexical_topic_anchor = source_speaker_matches_query
        || query
            .content_terms
            .iter()
            .any(|term| sentence_terms.contains(term));
    let sentence_mentions_acquisition = content_asserts_calendar_acquisition(sentence);
    let query_mentions_acquisition = query_requests_acquisition(query);
    let query_mentions_sale = query
        .content_terms
        .iter()
        .any(|term| SALE_TERMS.contains(&term.as_str()));
    let sentence_mentions_sale = sentence_terms
        .iter()
        .any(|term| SALE_TERMS.contains(&term.as_str()));

    if query_mentions_acquisition {
        return sentence_mentions_acquisition
            && content_asserts_requested_calendar_acquisition(query, sentence);
    }
    if query_mentions_sale {
        return sentence_mentions_sale;
    }

    has_lexical_topic_anchor && has_explicit_event_time(sentence)
}

fn has_newly_owned_property_assertion(sentence: &str, sentence_terms: &[String]) -> bool {
    const POSSESSIVE_NEW_CONSTRUCTIONS: &[&str] = &[
        " my new ",
        " our new ",
        " his new ",
        " her new ",
        " their new ",
    ];
    const PROPERTY_TERMS: &[&str] = &[
        "apartment",
        "condo",
        "estate",
        "flat",
        "home",
        "house",
        "mansion",
        "property",
        "townhouse",
    ];

    let normalized = format!(" {} ", sentence.to_ascii_lowercase());
    POSSESSIVE_NEW_CONSTRUCTIONS
        .iter()
        .any(|construction| normalized.contains(construction))
        && sentence_terms
            .iter()
            .any(|term| PROPERTY_TERMS.contains(&term.as_str()))
}

fn has_native_single_term_support(query: &QueryEvidence, candidate: &RankedContextFact) -> bool {
    query.content_terms.len() == 1 && candidate.evidence.native_full_text_match
}

#[cfg(test)]
fn candidate_references(fact: &crate::models::Fact) -> Vec<String> {
    let mut references = extract_qualified_references(&fact.content);
    references.extend(extract_qualified_references(&fact.source_episode));
    for index_key in &fact.index_keys {
        references.extend(extract_qualified_references(index_key));
    }
    unique_terms(references)
}

fn is_literal_reference_recall_request(query: &QueryEvidence) -> bool {
    if !query
        .mandatory_reference_alternatives
        .iter()
        .any(|reference| reference.starts_with("url:"))
    {
        return false;
    }

    let terms = query
        .content_terms
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let asks_for_reference = ["reference", "source", "url", "link", "path", "file"]
        .iter()
        .any(|term| terms.contains(term));
    let asks_to_recall = [
        "exact", "remember", "recall", "provide", "provided", "give", "gave", "tell", "told",
        "share", "shared", "send", "sent", "agent",
    ]
    .iter()
    .any(|term| terms.contains(term));
    let framing_terms = [
        "exact",
        "reference",
        "source",
        "url",
        "link",
        "path",
        "file",
        "what",
        "which",
        "who",
        "did",
        "do",
        "is",
        "are",
        "was",
        "were",
        "has",
        "have",
        "had",
        "can",
        "could",
        "will",
        "would",
        "should",
        "i",
        "you",
        "me",
        "my",
        "the",
        "to",
        "as",
        "for",
        "from",
        "remember",
        "recall",
        "provide",
        "provided",
        "give",
        "gave",
        "tell",
        "told",
        "share",
        "shared",
        "send",
        "sent",
        "agent",
    ];

    asks_for_reference && asks_to_recall && terms.iter().all(|term| framing_terms.contains(term))
}

fn has_sufficient_content_support_for_text(query: &QueryEvidence, content: &str) -> bool {
    let matched_terms = content_topic_matches(query, content);
    has_sufficient_term_support(query, &matched_terms)
}

fn has_sufficient_term_support(query: &QueryEvidence, matched_terms: &[String]) -> bool {
    if query.content_terms.is_empty() {
        return false;
    }

    let matched_terms = matched_terms.iter().collect::<HashSet<_>>();
    let matched_terms = query
        .content_terms
        .iter()
        .filter(|term| matched_terms.contains(term))
        .count();
    let coverage = matched_terms as f64 / query.content_terms.len() as f64;
    let minimum_hits = if query.content_terms.len() == 1 { 1 } else { 2 };
    matched_terms >= minimum_hits && coverage >= 0.25
}

fn repeated_topic_admission_evidence(
    query: &QueryEvidence,
    index_terms: &HashSet<String>,
) -> Option<super::types::RepeatedTopicAdmissionEvidence> {
    if query.repeated_topics.is_empty() {
        return None;
    }
    let matched_query_index_terms = query
        .content_terms
        .iter()
        .filter(|term| index_terms.contains(*term))
        .cloned()
        .collect::<Vec<_>>();
    if matched_query_index_terms.is_empty() {
        return None;
    }

    let matched_topics = query
        .repeated_topics
        .iter()
        .filter(|topic| topic.supporting_fact_ids.len() >= 2 && index_terms.contains(&topic.term))
        .collect::<Vec<_>>();
    if matched_topics.is_empty() {
        return None;
    }

    let matched_repeated_topics = matched_topics
        .iter()
        .map(|topic| topic.term.clone())
        .collect::<Vec<_>>();
    let mut supporting_fact_ids = matched_topics
        .into_iter()
        .flat_map(|topic| topic.supporting_fact_ids.iter().cloned())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    supporting_fact_ids.sort_unstable();
    if supporting_fact_ids.len() < 2 {
        return None;
    }

    Some(super::types::RepeatedTopicAdmissionEvidence {
        matched_query_index_terms,
        matched_repeated_topics,
        supporting_fact_ids,
    })
}

pub(super) fn episode_candidate_is_admitted(query: &QueryEvidence, content: &str) -> bool {
    episode_candidate_is_admitted_at_reference_time(query, content, None)
}

pub(super) fn episode_candidate_is_admitted_at_reference_time(
    query: &QueryEvidence,
    content: &str,
    reference_time: Option<DateTime<Utc>>,
) -> bool {
    if query.empty_query || query.intent == AdmissionIntent::Browse {
        return true;
    }

    if candidate_conflicts_with_query_reference(query, content)
        || candidate_conflicts_with_query_preference(query, content)
        || !episode_candidate_matches_query_subject(query, content)
    {
        return false;
    }

    if !episode_candidate_passes_temporal_constraints(query, content, reference_time) {
        return false;
    }

    if !query.mandatory_reference_alternatives.is_empty() {
        if candidate_conflicts_with_query_reference(query, content) {
            return false;
        }
        let candidate_references = extract_qualified_references(content);
        let exact_reference_matches = query
            .mandatory_reference_alternatives
            .iter()
            .any(|reference| candidate_references.contains(reference));
        // Retrieval supplies evidence for verification; it must not require
        // the source to repeat (or agree with) the question's predicate.
        // The exact reference, source/access and temporal checks above remain
        // mandatory. This does not declare the questioned claim true.
        return exact_reference_matches
            && (query.verifies_named_reference
                || query.content_terms.is_empty()
                || has_sufficient_content_support_for_text(query, content));
    }

    has_sufficient_content_support_for_text(query, content)
}

pub(super) fn episode_candidate_is_rerankable_at_reference_time(
    query: &QueryEvidence,
    content: &str,
    reference_time: Option<DateTime<Utc>>,
) -> bool {
    if query.empty_query || query.intent == AdmissionIntent::Browse {
        return true;
    }

    if candidate_conflicts_with_query_reference(query, content)
        || candidate_conflicts_with_query_preference(query, content)
        || !episode_candidate_matches_query_subject(query, content)
    {
        return false;
    }

    if !episode_candidate_passes_temporal_constraints(query, content, reference_time) {
        return false;
    }

    if !query.mandatory_reference_alternatives.is_empty() {
        return episode_candidate_is_admitted_at_reference_time(query, content, reference_time);
    }

    let candidate_terms = search_query_term_set(&strip_url_tokens(content));
    query
        .content_terms
        .iter()
        .any(|term| candidate_terms.contains(term))
}

fn episode_candidate_passes_temporal_constraints(
    query: &QueryEvidence,
    content: &str,
    reference_time: Option<DateTime<Utc>>,
) -> bool {
    if query.intent == AdmissionIntent::EventTime
        && !has_topically_grounded_event_time(query, content, reference_time, None, 0.0)
    {
        return false;
    }

    if query.intent != AdmissionIntent::EventTime
        && query.calendar_period.is_some()
        && !has_calendar_period_and_topic_support(query, content, reference_time, None, 0.0)
    {
        return false;
    }

    true
}

pub(super) fn admit_ranked_candidates(
    query: &QueryEvidence,
    candidates: Vec<RankedContextFact>,
    policy: &AdmissionPolicy<'_>,
    #[cfg(feature = "eval-support")] trace: super::diagnostics::EvidenceRecorder<'_>,
) -> Vec<RankedContextFact> {
    // Borrow exact raw inputs only while candidates are immutable. Keep the
    // short query matches, not cloned source text/keys or a cross-read cache.
    let mut contents = HashMap::new();
    let mut content_references = HashMap::new();
    let mut indexes = HashMap::new();
    let mut index_tokens = crate::shared::search::IndexTokenVocabulary::default();
    let topics = candidates
        .iter()
        .map(|candidate| {
            if !fact_is_active_at(&candidate.fact, policy.cutoff)
                || !fact_allowed_by_access(&candidate.fact, policy.access)
            {
                return CandidateTopicMatches::default();
            }
            let index = indexes
                .entry(candidate.fact.index_keys.as_slice())
                .or_insert_with_key(|keys| index_topic_features(query, keys, &mut index_tokens));
            CandidateTopicMatches {
                references: if query.qualified_references.is_empty()
                    && query.mandatory_reference_alternatives.is_empty()
                {
                    Vec::new()
                } else {
                    let mut references = content_references
                        .entry(candidate.fact.content.as_str())
                        .or_insert_with_key(|text| extract_qualified_references(text))
                        .clone();
                    references.extend(extract_qualified_references(&candidate.fact.source_episode));
                    references.extend(index.references.iter().cloned());
                    unique_terms(references)
                },
                content: contents
                    .entry(candidate.fact.content.as_str())
                    .or_insert_with_key(|content| content_topic_matches(query, content))
                    .clone(),
                index: index.matches.clone(),
                repeated_topic: index.repeated_topic_for(query, &candidate.fact, &mut index_tokens),
            }
        })
        .collect::<Vec<_>>();
    #[cfg(feature = "eval-support")]
    super::diagnostics::record_work(
        trace,
        super::diagnostics::LexicalWork {
            stage: "admission.topics",
            elapsed_ms: 0.0,
            records: candidates.len(),
            content_dictionaries: if query.content_terms.is_empty() {
                0
            } else {
                contents.len()
            },
            index_dictionaries: if query.content_terms.is_empty() {
                0
            } else {
                indexes
                    .values()
                    .map(|features| features.dictionary_builds)
                    .sum()
            },
        },
    );
    drop(contents);
    drop(content_references);
    drop(indexes);
    candidates
        .into_iter()
        .zip(topics)
        .filter_map(|(mut candidate, topics)| {
            if let AdmissionDecision::Admit(basis) =
                evaluate_candidate_with_topics(query, &candidate, policy, &topics)
            {
                populate_candidate_evidence(query, &mut candidate, topics);
                candidate.evidence.admission_basis = Some(basis);
                candidate.evidence.explicit_date_admitted = query.intent != AdmissionIntent::Browse
                    && query.explicit_calendar_date.is_some();
                Some(candidate)
            } else {
                None
            }
        })
        .collect()
}

fn index_vocabulary_without_urls(
    keys: &[String],
    tokens: &mut crate::shared::search::IndexTokenVocabulary,
) -> HashSet<String> {
    use std::borrow::Cow;
    let prepared = keys
        .iter()
        .map(|key| {
            if key.contains("://") {
                Cow::Owned(strip_url_tokens(key))
            } else {
                Cow::Borrowed(key.as_str())
            }
        })
        .collect::<Vec<_>>();
    tokens.vocabulary(prepared.iter().map(|key| key.as_ref()))
}

fn populate_candidate_evidence(
    query: &QueryEvidence,
    candidate: &mut RankedContextFact,
    topics: CandidateTopicMatches,
) {
    candidate.evidence.matched_content_terms = topics.content;
    let fact_references = topics.references;
    candidate.evidence.matched_references = query
        .qualified_references
        .iter()
        .filter(|reference| fact_references.contains(reference))
        .cloned()
        .collect();

    candidate.evidence.matched_index_key_terms = topics.index;

    let fact_entities = candidate.fact.entity_links.iter().collect::<HashSet<_>>();
    candidate.evidence.resolved_entity_ids = query
        .resolved_entity_ids
        .iter()
        .filter(|entity_id| fact_entities.contains(entity_id))
        .cloned()
        .collect();

    if let Some(community) = &mut candidate.evidence.community {
        let summary_terms = community.summary_terms.iter().collect::<HashSet<_>>();
        community.matched_summary_terms = query
            .content_terms
            .iter()
            .filter(|term| summary_terms.contains(term))
            .cloned()
            .collect();
    }

    candidate.evidence.repeated_topic = topics.repeated_topic;
}

fn candidate_conflicts_with_query_reference(query: &QueryEvidence, content: &str) -> bool {
    if !query.mandatory_reference_alternatives.is_empty() {
        let denied_references = content
            .split(['.', '!', '?', '\n', ';', ','])
            .map(str::trim)
            .filter_map(|clause| {
                let lower = clause.to_ascii_lowercase();
                let denied = ["not ", "never ", "except ", "excluding "]
                    .iter()
                    .any(|prefix| lower.starts_with(prefix));
                (denied && !lower.starts_with("not only "))
                    .then(|| extract_qualified_references(clause))
            })
            .flatten()
            .collect::<HashSet<_>>();
        let candidate_references = extract_qualified_references(content);
        let has_supported_requested_reference =
            query
                .mandatory_reference_alternatives
                .iter()
                .any(|reference| {
                    candidate_references.contains(reference)
                        && !denied_references.contains(reference)
                });
        let denies_requested_reference = query
            .mandatory_reference_alternatives
            .iter()
            .any(|reference| denied_references.contains(reference));
        if denies_requested_reference && !has_supported_requested_reference {
            return true;
        }

        let has_exact_reference = candidate_references
            .iter()
            .any(|reference| query.mandatory_reference_alternatives.contains(reference));
        if !has_exact_reference
            && query
                .mandatory_reference_alternatives
                .iter()
                .any(|expected| {
                    candidate_references
                        .iter()
                        .any(|actual| reference_family(expected) == reference_family(actual))
                })
        {
            return true;
        }
    }

    let scope_terms = query
        .scope_reference
        .as_deref()
        .map_or_default(search_query_terms)
        .into_iter()
        .filter(|term| !matches!(term.as_str(), "project" | "projects"))
        .collect::<Vec<_>>();
    content
        .split(['.', '!', '?', '\n'])
        .filter(|sentence| !sentence.trim().is_empty())
        .any(|sentence| {
            let lower = sentence.to_lowercase();
            if !scope_terms.is_empty()
                && has_sufficient_term_support(query, &content_topic_matches(query, sentence))
            {
                let declared_owner = lower
                    .split_once("belongs to ")
                    .or_else(|| lower.split_once("part of "));
                if let Some((_, owner)) = declared_owner {
                    let owner = owner.split(',').next().unwrap_or(owner).trim();
                    if is_lowercase_namespace_name(owner) {
                        let owner_terms = search_query_terms(owner);
                        if !scope_terms.iter().all(|term| owner_terms.contains(term)) {
                            return true;
                        }
                    }
                }
            }
            let Some((membership, excluded)) = lower.split_once(", not ") else {
                return false;
            };
            if !membership.contains("belongs to ") && !membership.contains("part of ") {
                return false;
            }
            let excluded_terms = search_query_terms(excluded);
            if !scope_terms.is_empty()
                && scope_terms.iter().all(|term| excluded_terms.contains(term))
            {
                return true;
            }
            query
                .content_terms
                .iter()
                .filter(|term| excluded_terms.contains(term))
                .count()
                >= 2
        })
}

fn classify_intent(raw_query: &str, flags: &QueryFlags, has_entities: bool) -> AdmissionIntent {
    let normalized = raw_query.to_lowercase();
    let words = normalized.split_whitespace().collect::<Vec<_>>();

    if raw_query.trim().is_empty() {
        AdmissionIntent::Browse
    } else if asks_for_event_time(&normalized) {
        AdmissionIntent::EventTime
    } else if flags.wants_timeline {
        AdmissionIntent::Timeline
    } else if words.iter().any(|word| {
        matches!(
            word.trim_matches(|c: char| !c.is_alphanumeric()),
            "current" | "currently" | "latest" | "newest"
        )
    }) || normalized.contains("as of")
    {
        AdmissionIntent::Current
    } else if normalized.contains("how many")
        || normalized.contains("how much")
        || normalized.contains("count")
        || normalized.contains("number of")
        || normalized.contains("total number")
    {
        AdmissionIntent::Count
    } else if flags.wants_graph_path {
        AdmissionIntent::Relationship
    } else if flags.is_first_person_memory
        && words.iter().any(|word| {
            matches!(
                word.trim_matches(|c: char| !c.is_alphanumeric()),
                "planning" | "want" | "recommend" | "suggest"
            )
        })
    {
        AdmissionIntent::Personalization
    } else if has_entities
        && (search_query_terms(raw_query).len() <= 2
            || normalized.contains("what do you know about")
            || normalized.contains("tell me about")
            || normalized.contains("profile of")
            || normalized.contains("everything about"))
    {
        AdmissionIntent::Entity
    } else {
        AdmissionIntent::Content
    }
}

fn asks_for_event_time(normalized_query: &str) -> bool {
    let normalized_query =
        normalized_query.trim_start_matches(|character: char| !character.is_alphanumeric());
    // "When X, which options ...?" describes a condition, not a request
    // for the date of X. Keep genuine date questions in the main clause.
    let when_auxiliary = normalized_query
        .strip_prefix("when ")
        .and_then(|clause| clause.split_whitespace().next())
        .is_some_and(|word| {
            matches!(
                word,
                "did"
                    | "does"
                    | "do"
                    | "was"
                    | "were"
                    | "is"
                    | "are"
                    | "has"
                    | "have"
                    | "had"
                    | "will"
                    | "would"
                    | "can"
                    | "could"
                    | "should"
            )
        });
    if normalized_query.starts_with("when ")
        && !when_auxiliary
        && let Some((_, question)) = normalized_query.split_once(',')
        && ["what ", "which ", "where ", "who ", "how "]
            .iter()
            .any(|starter| question.trim_start().starts_with(starter))
    {
        return asks_for_event_time(question.trim_start());
    }
    normalized_query.starts_with("when ")
        || normalized_query.starts_with("what year ")
        || normalized_query.starts_with("what date ")
        || normalized_query.starts_with("what month ")
        || normalized_query.starts_with("which year ")
        || normalized_query.starts_with("which date ")
        || normalized_query.starts_with("how long ")
        || normalized_query.starts_with("on what date ")
        || ["years", "months", "weeks", "days", "hours", "minutes"]
            .iter()
            .any(|unit| normalized_query.starts_with(&format!("how many {unit} ")))
}

fn parse_explicit_calendar_date(raw: &str) -> Option<chrono::NaiveDate> {
    let tokens = raw
        .split(|character: char| !character.is_alphanumeric() && character != '-')
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>();

    for (index, token) in tokens.iter().enumerate() {
        if let Ok(date) = chrono::NaiveDate::parse_from_str(token, "%Y-%m-%d") {
            return Some(date);
        }
        let Some(month) = super::temporal::month_number(token) else {
            continue;
        };
        let day_after_month = tokens
            .get(index + 1)
            .and_then(|day| day.parse::<u32>().ok())
            .zip(
                tokens
                    .get(index + 2)
                    .and_then(|year| year.parse::<i32>().ok()),
            );
        let day_before_month = index
            .checked_sub(1)
            .and_then(|day_index| tokens.get(day_index))
            .and_then(|day| day.parse::<u32>().ok())
            .zip(
                tokens
                    .get(index + 1)
                    .and_then(|year| year.parse::<i32>().ok()),
            );
        let (day, year) = day_after_month.or(day_before_month)?;
        if (1900..=2200).contains(&year) {
            return chrono::NaiveDate::from_ymd_opt(year, month, day);
        }
    }
    None
}

fn parse_calendar_period(raw: &str) -> Option<CalendarPeriod> {
    use chrono::NaiveDate;

    if let Some(date) = parse_explicit_calendar_date(raw) {
        return Some(CalendarPeriod {
            start: date,
            end_exclusive: date.checked_add_days(chrono::Days::new(1))?,
        });
    }

    let tokens = raw
        .split(|character: char| !character.is_alphanumeric() && character != '-')
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .filter(|token| token != "and")
        .collect::<Vec<_>>();
    for window in tokens.array_windows::<3>() {
        let (Some(first_month), Some(second_month), Ok(year)) = (
            super::temporal::month_number(&window[0]),
            super::temporal::month_number(&window[1]),
            window[2].parse::<i32>(),
        ) else {
            continue;
        };
        if second_month != first_month + 1 || !(1900..=2200).contains(&year) {
            continue;
        }
        let (end_year, end_month) = if second_month == 12 {
            (year.checked_add(1)?, 1)
        } else {
            (year, second_month + 1)
        };
        return Some(CalendarPeriod {
            start: NaiveDate::from_ymd_opt(year, first_month, 1)?,
            end_exclusive: NaiveDate::from_ymd_opt(end_year, end_month, 1)?,
        });
    }
    for (index, token) in tokens.iter().enumerate() {
        if let Some(quarter) = quarter_number(token)
            && let Some(year) = tokens
                .get(index + 1)
                .and_then(|value| value.parse::<i32>().ok())
                .or_else(|| {
                    index
                        .checked_sub(1)
                        .and_then(|prior| tokens.get(prior))
                        .and_then(|value| value.parse::<i32>().ok())
                })
            && (1900..=2200).contains(&year)
        {
            let start_month = (quarter - 1) * 3 + 1;
            let start = NaiveDate::from_ymd_opt(year, start_month, 1)?;
            let end_month = start_month + 3;
            let (end_year, end_month) = if end_month > 12 {
                (year.checked_add(1)?, end_month - 12)
            } else {
                (year, end_month)
            };
            return Some(CalendarPeriod {
                start,
                end_exclusive: NaiveDate::from_ymd_opt(end_year, end_month, 1)?,
            });
        }

        if let Some(month) = super::temporal::month_number(token)
            && let Some(year) = tokens
                .get(index + 1)
                .and_then(|value| value.parse::<i32>().ok())
            && (1900..=2200).contains(&year)
        {
            let start = NaiveDate::from_ymd_opt(year, month, 1)?;
            let (end_year, end_month) = if month == 12 {
                (year.checked_add(1)?, 1)
            } else {
                (year, month + 1)
            };
            return Some(CalendarPeriod {
                start,
                end_exclusive: NaiveDate::from_ymd_opt(end_year, end_month, 1)?,
            });
        }
    }

    tokens.iter().find_map(|token| {
        let year = token.parse::<i32>().ok()?;
        if token.len() != 4 || !(1900..=2200).contains(&year) {
            return None;
        }
        Some(CalendarPeriod {
            start: NaiveDate::from_ymd_opt(year, 1, 1)?,
            end_exclusive: NaiveDate::from_ymd_opt(year.checked_add(1)?, 1, 1)?,
        })
    })
}

fn quarter_number(token: &str) -> Option<u32> {
    let normalized = token.to_ascii_lowercase();
    let quarter = normalized.strip_prefix('q')?.parse::<u32>().ok()?;
    (1..=4).contains(&quarter).then_some(quarter)
}

fn has_explicit_event_time(content: &str) -> bool {
    let tokens = content
        .split(|character: char| !character.is_alphanumeric() && character != '-')
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>();

    if tokens.iter().any(|token| {
        matches!(
            token.as_str(),
            "yesterday" | "today" | "tomorrow" | "recently" | "ago" | "earlier" | "previously"
        ) || super::temporal::month_number(token).is_some()
            || matches!(
                token.as_str(),
                "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "sunday"
            )
            || chrono::NaiveDate::parse_from_str(token, "%Y-%m-%d").is_ok()
            || (token.len() == 4
                && token
                    .parse::<i32>()
                    .is_ok_and(|year| (1900..=2200).contains(&year)))
    }) {
        return true;
    }

    for (index, token) in tokens.iter().enumerate() {
        let next = tokens.get(index + 1).map(String::as_str);
        let after_next = tokens.get(index + 2).map(String::as_str);
        if matches!(token.as_str(), "last" | "next" | "this")
            && next.is_some_and(|next| {
                matches!(
                    next,
                    "day"
                        | "week"
                        | "month"
                        | "year"
                        | "morning"
                        | "afternoon"
                        | "evening"
                        | "monday"
                        | "tuesday"
                        | "wednesday"
                        | "thursday"
                        | "friday"
                        | "saturday"
                        | "sunday"
                )
            })
        {
            return true;
        }
        if matches!(token.as_str(), "for" | "during" | "within")
            && next.is_some_and(|next| {
                matches!(
                    next,
                    "a" | "an"
                        | "one"
                        | "two"
                        | "three"
                        | "four"
                        | "five"
                        | "six"
                        | "seven"
                        | "eight"
                        | "nine"
                        | "ten"
                        | "several"
                        | "few"
                ) || next.chars().any(|character| character.is_ascii_digit())
            })
            && after_next.is_some_and(|unit| {
                matches!(
                    unit,
                    "day"
                        | "days"
                        | "week"
                        | "weeks"
                        | "month"
                        | "months"
                        | "year"
                        | "years"
                        | "hour"
                        | "hours"
                        | "minute"
                        | "minutes"
                )
            })
        {
            return true;
        }
        if token == "at" && next.is_some_and(|next| next == "age") && after_next.is_some() {
            return true;
        }
    }

    false
}

fn has_topically_grounded_event_time(
    query: &QueryEvidence,
    content: &str,
    reference_time: Option<DateTime<Utc>>,
    semantic_similarity: Option<f64>,
    semantic_threshold: f64,
) -> bool {
    content.split(['.', '!', '?', '\n']).any(|sentence| {
        let matches_requested_date = query.calendar_period.is_some_and(|period| {
            sentence_refers_to_calendar_period(sentence, period, reference_time)
        });
        let speaker_terms = sentence
            .split_once(':')
            .map(|(speaker, _)| search_query_terms(speaker))
            .filter(|terms| {
                terms.len() == 1
                    && (query.content_terms.contains(&terms[0])
                        || query.subject_terms.contains(&terms[0]))
            })
            .unwrap_or_default();
        if (query.calendar_period.is_some() && !matches_requested_date)
            || (query.calendar_period.is_none() && !has_explicit_event_time(sentence))
        {
            return false;
        }
        let topic_terms = query
            .content_terms
            .iter()
            .filter(|term| {
                !speaker_terms.contains(term)
                    && !is_event_time_query_cue(term)
                    && !query
                        .calendar_period
                        .is_some_and(|period| is_calendar_period_component(term, period))
            })
            .collect::<Vec<_>>();
        if topic_terms.is_empty() {
            return false;
        }

        let sentence_terms = search_query_terms(sentence)
            .into_iter()
            .collect::<HashSet<_>>();
        let matched_terms = topic_terms
            .iter()
            .filter(|term| sentence_terms.contains(term.as_str()))
            .count();
        if matches_requested_date
            && semantic_similarity.is_some_and(|score| score >= semantic_threshold)
            && matched_terms > 0
        {
            return true;
        }
        let minimum_hits = if topic_terms.len() == 1 { 1 } else { 2 };
        let coverage = matched_terms as f64 / topic_terms.len() as f64;
        if matched_terms >= minimum_hits && coverage >= 0.25 {
            return true;
        }

        !speaker_terms.is_empty()
            && has_anaphoric_event_reference(sentence)
            && topic_terms.iter().any(|query_term| {
                sentence_terms
                    .iter()
                    .any(|sentence_term| event_time_terms_match(query_term, sentence_term))
            })
    })
}

fn sentence_refers_to_calendar_period(
    sentence: &str,
    period: CalendarPeriod,
    reference_time: Option<DateTime<Utc>>,
) -> bool {
    if let Some(content_period) = parse_calendar_period(sentence) {
        return period.contains_period(content_period);
    }
    let tokens = sentence
        .split(|character: char| !character.is_alphanumeric())
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    let Some(reference_date) = reference_time.map(|time| time.date_naive()) else {
        return false;
    };
    let relative_days = tokens
        .iter()
        .filter_map(|token| match token.as_str() {
            "yesterday" => Some(-1),
            "today" => Some(0),
            "tomorrow" => Some(1),
            _ => None,
        })
        .map(|offset| reference_date + chrono::Duration::days(offset))
        .collect::<HashSet<_>>();
    if relative_days.len() > 1 {
        return false;
    }
    let relative_week = relative_week_period(&tokens, reference_date);
    let has_unresolved_relative_period = tokens.array_windows::<2>().any(|pair| {
        matches!(pair[0].as_str(), "last" | "next" | "this")
            && matches!(
                pair[1].as_str(),
                "day"
                    | "week"
                    | "weekend"
                    | "month"
                    | "year"
                    | "monday"
                    | "tuesday"
                    | "wednesday"
                    | "thursday"
                    | "friday"
                    | "saturday"
                    | "sunday"
            )
            && pair[1] != "week"
    });
    if has_unresolved_relative_period
        || (relative_week.is_none()
            && tokens.array_windows::<2>().any(|pair| {
                matches!(pair[0].as_str(), "last" | "next" | "this") && pair[1] == "week"
            }))
    {
        return false;
    }

    match (relative_days.iter().next(), relative_week) {
        (Some(day), Some(week)) => week.contains(*day) && period.contains(*day),
        (Some(day), None) => period.contains(*day),
        (None, Some(week)) => period.contains_period(week),
        (None, None) => period.contains(reference_date),
    }
}

fn candidate_matches_calendar_period(
    period: CalendarPeriod,
    content: &str,
    reference_time: Option<DateTime<Utc>>,
) -> bool {
    content
        .split(['.', '!', '?', '\n'])
        .filter(|sentence| !sentence.trim().is_empty())
        .any(|sentence| sentence_refers_to_calendar_period(sentence, period, reference_time))
}

fn relative_week_period(
    tokens: &[String],
    reference_date: chrono::NaiveDate,
) -> Option<CalendarPeriod> {
    use chrono::Duration;

    let qualifiers = tokens
        .array_windows::<2>()
        .filter(|pair| matches!(pair[0].as_str(), "last" | "this" | "next") && pair[1] == "week")
        .map(|pair| pair[0].as_str())
        .collect::<Vec<_>>();
    let first_qualifier = *qualifiers.first()?;
    let current_week_start =
        reference_date - Duration::days(i64::from(reference_date.weekday().num_days_from_monday()));
    let period_for = |qualifier| {
        let offset = match qualifier {
            "last" => -7,
            "this" => 0,
            "next" => 7,
            _ => return None,
        };
        let start = current_week_start.checked_add_signed(Duration::days(offset))?;
        let end_exclusive = start.checked_add_signed(Duration::days(7))?;
        Some(CalendarPeriod {
            start,
            end_exclusive,
        })
    };
    let first_period = period_for(first_qualifier)?;
    qualifiers
        .iter()
        .all(|qualifier| period_for(qualifier) == Some(first_period))
        .then_some(first_period)
}

fn has_anaphoric_event_reference(sentence: &str) -> bool {
    sentence
        .split(|character: char| !character.is_alphanumeric())
        .any(|token| {
            matches!(
                token.to_lowercase().as_str(),
                "it" | "this" | "that" | "one"
            )
        })
}

fn is_event_time_query_cue(term: &str) -> bool {
    matches!(
        term,
        "first" | "last" | "year" | "date" | "month" | "week" | "day" | "hour" | "minute" | "long"
    )
}

fn is_calendar_period_component(term: &str, period: CalendarPeriod) -> bool {
    term == period.start.year().to_string()
        || super::temporal::month_number(term).is_some_and(|month| {
            [period.start.year(), period.start.year() + 1]
                .into_iter()
                .filter_map(|year| {
                    let first_day = chrono::NaiveDate::from_ymd_opt(year, month, 1)?;
                    let (next_year, next_month) = if month == 12 {
                        (year + 1, 1)
                    } else {
                        (year, month + 1)
                    };
                    let next_month = chrono::NaiveDate::from_ymd_opt(next_year, next_month, 1)?;
                    Some((first_day, next_month))
                })
                .any(|(first_day, next_month)| {
                    first_day < period.end_exclusive && next_month > period.start
                })
        })
        || quarter_number(term)
            .is_some_and(|quarter| ((period.start.month() - 1) / 3) + 1 == quarter)
        || (period.is_single_day() && term == period.start.day().to_string())
}

fn event_time_terms_match(query_term: &str, sentence_term: &str) -> bool {
    if query_term == sentence_term {
        return true;
    }

    let sentence_stem = sentence_term
        .strip_suffix("ed")
        .or_else(|| sentence_term.strip_suffix("ing"))
        .unwrap_or(sentence_term);
    sentence_stem == query_term || query_term.strip_suffix('e') == Some(sentence_stem)
}

fn strip_url_tokens(raw: &str) -> String {
    raw.split_whitespace()
        .filter(|token| {
            let trimmed = token.trim_matches(|character: char| {
                matches!(
                    character,
                    '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>'
                )
            });
            !trimmed
                .get(..8)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("https://"))
                && !trimmed
                    .get(..7)
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case("http://"))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_lowercase_namespace_name(name: &str) -> bool {
    name.contains('_')
        && name.split('_').all(|part| {
            !part.is_empty() && part.chars().all(|character| character.is_ascii_lowercase())
        })
}

fn strip_project_scope(raw: &str) -> (String, Option<String>) {
    let words = raw.split_whitespace().collect::<Vec<_>>();
    // A terminal locative namespace is scope, not an exact content target.
    // Keep technical values/artifacts, numeric IDs and uppercase symbols exact.
    if words.len() >= 3 {
        let marker = words.len() - 2;
        let name = words[marker + 1]
            .trim_matches(|character: char| !character.is_alphanumeric() && character != '_');
        let has_explicit_value_target = words[..marker]
            .iter()
            .filter_map(|word| clean_word(word))
            .any(|word| {
                matches!(
                    word.as_str(),
                    "value"
                        | "values"
                        | "artifact"
                        | "artifacts"
                        | "file"
                        | "files"
                        | "field"
                        | "fields"
                        | "key"
                        | "keys"
                        | "function"
                        | "functions"
                        | "variable"
                        | "variables"
                        | "table"
                        | "tables"
                        | "constant"
                        | "constants"
                        | "symbol"
                        | "symbols"
                        | "parameter"
                        | "parameters"
                        | "setting"
                        | "settings"
                        | "option"
                        | "options"
                )
            });
        if clean_word(words[marker]).is_some_and(|word| word == "in" || word == "within")
            && is_lowercase_namespace_name(name)
            && !has_explicit_value_target
        {
            return (words[..marker].join(" "), Some(name.to_owned()));
        }
    }
    let Some(project_index) = words.iter().position(|word| {
        clean_word(word).is_some_and(|cleaned| cleaned == "project" || cleaned == "projects")
    }) else {
        return (raw.to_string(), None);
    };

    let start = project_index.saturating_sub(8);
    let marker = (start..project_index).rev().find(|index| {
        clean_word(words[*index]).is_some_and(|word| word == "in" || word == "within")
    });
    let Some(marker_index) = marker else {
        return (raw.to_string(), None);
    };

    let scope_words = words[marker_index + 1..=project_index]
        .iter()
        .filter_map(|word| clean_word(word))
        .collect::<Vec<_>>();
    let mut kept_words = words;
    kept_words.drain(marker_index..=project_index);
    (kept_words.join(" "), Some(scope_words.join(" ")))
}

fn clean_word(raw: &str) -> Option<String> {
    let cleaned = raw
        .trim_matches(|character: char| !character.is_alphanumeric() && character != '_')
        .to_lowercase();
    (!cleaned.is_empty()).then_some(cleaned)
}

fn extract_qualified_references(raw: &str) -> Vec<String> {
    let words = raw
        .split_whitespace()
        .filter_map(|word| {
            let cleaned = word
                .chars()
                .filter(|character| character.is_alphanumeric() || matches!(character, '_' | '-'))
                .collect::<String>();
            (!cleaned.is_empty()).then_some(cleaned)
        })
        .collect::<Vec<_>>();
    let mut references = Vec::new();

    for (index, word) in words.iter().enumerate() {
        if let Some(reference) = canonical_reference(word) {
            references.push(reference);
        }
        if looks_like_reference_prefix(word) && spaced_reference_number(&words, index).is_some() {
            references.push(format!("{}{}", collapse_identifier(word), words[index + 1]));
        }
    }

    references.extend(extract_url_references(raw));
    unique_terms(references)
}

fn extract_url_references(raw: &str) -> Vec<String> {
    raw.split_whitespace()
        .filter_map(|word| {
            let url = word.trim_matches(|character: char| {
                matches!(
                    character,
                    '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>'
                )
            });
            let normalized = url.to_ascii_lowercase();
            (normalized.starts_with("http://") || normalized.starts_with("https://"))
                .then(|| format!("url:{url}"))
        })
        .collect()
}

fn canonical_reference(raw: &str) -> Option<String> {
    if chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d").is_ok() {
        return None;
    }
    let has_separator = raw.chars().any(|character| matches!(character, '_' | '-'));
    let has_digit = raw.chars().any(|character| character.is_ascii_digit());
    let has_alpha = raw.chars().any(char::is_alphabetic);
    if !(has_separator && (has_digit || raw.contains('_')) || has_digit && has_alpha) {
        return None;
    }
    let collapsed = collapse_identifier(raw);
    (collapsed.len() >= 3).then_some(collapsed)
}

fn collapse_identifier(raw: &str) -> String {
    raw.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn reference_component_terms(raw: &str) -> HashSet<String> {
    let mut terms = HashSet::new();
    let words = raw.split_whitespace().collect::<Vec<_>>();
    for (index, word) in words.iter().enumerate() {
        let cleaned = word
            .chars()
            .filter(|character| character.is_alphanumeric() || matches!(character, '_' | '-'))
            .collect::<String>();
        if canonical_reference(&cleaned).is_some() {
            for part in cleaned.split(['_', '-']) {
                if !part.is_empty() {
                    terms.insert(part.to_lowercase());
                }
            }
        }
        if looks_like_reference_prefix(&cleaned) && spaced_reference_number(&words, index).is_some()
        {
            terms.insert(cleaned.to_lowercase());
            terms.insert(words[index + 1].to_string());
        }
    }
    terms
}

fn reference_family(reference: &str) -> String {
    if reference.starts_with("url:") {
        return reference.to_string();
    }
    reference
        .chars()
        .take_while(|character| !character.is_ascii_digit())
        .collect()
}

/// A separated number followed by an SI unit is a proposed measurement,
/// not part of a qualified identity. Keep the number in content terms so its
/// value remains available for ranking and comparison. Both reference paths
/// share this boundary; unit symbols and prefixes are case-sensitive.
fn spaced_reference_number<S: AsRef<str>>(words: &[S], index: usize) -> Option<&str> {
    let number = words.get(index + 1)?.as_ref();
    if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let followed_by_unit = words
        .get(index + 2)
        .is_some_and(|word| is_si_unit_symbol(word.as_ref()));
    (!followed_by_unit).then_some(number)
}

fn is_si_unit_symbol(word: &str) -> bool {
    let symbol = word.trim_matches(|c: char| !c.is_alphanumeric() && c != 'µ');
    ["mol", "cd", "m", "s", "g", "A", "K"].iter().any(|base| {
        symbol.strip_suffix(base).is_some_and(|prefix| {
            matches!(
                prefix,
                "" | "q"
                    | "r"
                    | "y"
                    | "z"
                    | "a"
                    | "f"
                    | "p"
                    | "n"
                    | "µ"
                    | "u"
                    | "m"
                    | "c"
                    | "d"
                    | "da"
                    | "h"
                    | "k"
                    | "M"
                    | "G"
                    | "T"
                    | "P"
                    | "E"
                    | "Z"
                    | "Y"
                    | "R"
                    | "Q"
            )
        })
    })
}

/// Bounded German verb-first measurement question: verb + article + nominal
/// subject + value + SI symbol. German capitalizes ordinary nouns too; the
/// nominal subject anchors the requested object, without creating an entity or
/// treating the proposed value as an identity. No noun/verb/name list is used.
fn measurement_question_subject(raw: &str) -> Option<String> {
    let words = raw.split_whitespace().collect::<Vec<_>>();
    if !raw.trim_end().ends_with('?')
        || words.len() < 5
        || !matches!(
            words[1].to_lowercase().as_str(),
            "der" | "die" | "das" | "ein" | "eine"
        )
        || !is_si_unit_symbol(words.last()?)
    {
        return None;
    }
    let value_index = words.len() - 2;
    if !words[value_index].parse::<f64>().ok()?.is_finite()
        || !words[value_index - 1].starts_with(char::is_uppercase)
        || !words[2..value_index]
            .iter()
            .all(|word| word.chars().all(char::is_alphabetic))
    {
        return None;
    }
    Some(words[1..value_index].join(" "))
}

fn looks_like_reference_prefix(word: &str) -> bool {
    if !word.chars().all(char::is_alphabetic) {
        return false;
    }
    let normalized = word.to_lowercase();
    if super::temporal::month_number(&normalized).is_some() {
        return false;
    }
    matches!(
        normalized.as_str(),
        "task" | "issue" | "ticket" | "req" | "requirement" | "wi" | "bug" | "case" | "pr"
    ) || word.chars().next().is_some_and(char::is_uppercase)
}

fn unique_terms(terms: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    terms
        .into_iter()
        .filter(|term| seen.insert(term.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::retrieval::query_mode::QueryFlags;
    use crate::memory::retrieval::types::{CandidateEvidence, RetrievalTier};
    use crate::models::{Fact, Provenance};

    fn candidate(content: &str, similarity: Option<f64>) -> RankedContextFact {
        let t_valid = Utc::now() - chrono::Duration::minutes(1);
        RankedContextFact {
            fact: Fact {
                fact_id: "fact:component".to_string(),
                fact_type: "note".to_string(),
                content: content.to_string(),
                quote: content.to_string(),
                source_episode: "episode:component".to_string(),
                t_valid,
                t_ingested: t_valid,
                t_invalid: None,
                t_invalid_ingested: None,
                confidence: 0.9,
                index_keys: Vec::new(),
                access_count: 0,
                last_accessed: None,
                entity_links: Vec::new(),
                scope: String::new(),
                policy_tags: Vec::new(),
                provenance: Provenance::manual(),
                ft_score: 0.0,
            },
            evidence: CandidateEvidence {
                semantic_similarity: similarity,
                ..CandidateEvidence::default()
            },
            rationale: String::new(),
            retrieval_tier: if similarity.is_some() {
                RetrievalTier::SemanticExpanded
            } else {
                RetrievalTier::Direct
            },
            fusion_score: 0.5,
            source_priority: 0,
            decayed_confidence: 0.9,
            query_alignment_factor: 0.9,
            grounding_score: 0.0,
            semantic_available: true,
            matched_query_terms: Vec::new(),
            graph_trace: None,
        }
    }

    fn query(raw: &str) -> QueryEvidence {
        build_query_evidence(Some(raw), Vec::new(), &[], &QueryFlags::default())
    }

    fn query_with_mentioned_subject(raw: &str, subject: &str) -> QueryEvidence {
        build_query_evidence(
            Some(raw),
            Vec::new(),
            &[subject.to_string()],
            &QueryFlags::default(),
        )
    }

    fn timeline_query(raw: &str) -> QueryEvidence {
        let flags = QueryFlags {
            wants_timeline: true,
            ..QueryFlags::default()
        };
        build_query_evidence(Some(raw), Vec::new(), &[], &flags)
    }

    #[test]
    fn calendar_month_and_day_are_not_mandatory_identifiers() {
        assert!(
            query("Which activity was James pursuing on March 16, 2022?")
                .mandatory_reference_alternatives
                .is_empty()
        );
    }

    #[test]
    fn exact_calendar_date_admits_semantic_topic_paraphrase_with_subject_anchor() {
        let query = query("Which recreational activity was James pursuing on March 16, 2022?");
        let mut fact = candidate(
            "James: By the way, yesterday I went bowling and got 2 strikes. I love bowling!",
            Some(0.8),
        );
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2022-03-17T15:47:00Z")
            .expect("valid source timestamp")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(
            0.7,
            chrono::DateTime::parse_from_rfc3339("2022-03-18T00:00:00Z")
                .expect("valid cutoff")
                .with_timezone(&Utc),
            &access,
        );

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(AdmissionBasis::Semantic)
        );
    }

    #[test]
    fn exact_calendar_date_semantic_match_does_not_cross_subjects() {
        let query = query("Which recreational activity was James pursuing on March 16, 2022?");
        let mut fact = candidate(
            "Bob: By the way, yesterday I went bowling and got 2 strikes. I love bowling!",
            Some(0.99),
        );
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2022-03-17T15:47:00Z")
            .expect("valid source timestamp")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(
            0.7,
            chrono::DateTime::parse_from_rfc3339("2022-03-18T00:00:00Z")
                .expect("valid cutoff")
                .with_timezone(&Utc),
            &access,
        );

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn named_subject_query_rejects_a_similar_fact_spoken_by_another_person() {
        let query = query_with_mentioned_subject(
            "What programming languages has James worked with?",
            "James",
        );
        let fact = candidate(
            "John: I've worked with Python and C++ on programming projects.",
            None,
        );
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn named_subject_query_keeps_a_fact_spoken_by_the_requested_person() {
        let query = query_with_mentioned_subject(
            "What programming languages has James worked with?",
            "James",
        );
        let fact = candidate(
            "James: I've worked with Python and C++ on programming projects.",
            None,
        );
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(AdmissionBasis::Lexical)
        );
    }

    #[test]
    fn query_infers_a_named_speaker_subject_from_the_question_text() {
        let query = query("What programming languages has James worked with?");

        assert_eq!(query.subject_terms, vec!["jame"]);
    }

    #[test]
    fn title_case_search_phrase_does_not_infer_a_named_speaker_subject() {
        let query = query("Delta Enrollment");

        assert!(query.subject_terms.is_empty());
    }

    #[test]
    fn explicit_subject_does_not_absorb_a_proper_noun_from_a_later_sentence() {
        let raw = "Which conflicting clearance measurements are recorded for Slate Basin Spillway 58? No source identifies an explicit correction.";

        assert_eq!(
            explicit_query_subject(raw).as_deref(),
            Some("Slate Basin Spillway 58")
        );
        assert_eq!(query(raw).subject_terms, vec!["slate", "basin", "spillway"]);
    }

    #[test]
    fn explicit_subject_remains_ambiguous_when_separate_clauses_name_different_entities() {
        assert_eq!(
            explicit_query_subject("Which records mention Redwood Lock? Does Slate Basin differ?"),
            None
        );
    }

    #[test]
    fn natural_language_subject_rejects_a_matching_topic_from_another_speaker() {
        let query = query("What pets does Jolene have?");
        let fact = candidate("Deborah: Cool, Jolene! Pets bring so much happiness.", None);
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn exact_calendar_date_semantics_do_not_substitute_for_the_requested_action() {
        let query = query("What did Calvin buy on March 21, 2023?");
        let mut fact = candidate(
            "Calvin: On March 21, 2023, the music festival was my favorite.",
            Some(0.99),
        );
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-21T12:00:00Z")
            .expect("valid source timestamp")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(
            0.7,
            chrono::DateTime::parse_from_rfc3339("2023-03-22T00:00:00Z")
                .expect("valid cutoff")
                .with_timezone(&Utc),
            &access,
        );

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn calendar_purchase_query_rejects_get_to_experience_as_an_acquisition() {
        let query = query("What items did Calvin buy in March 2023?");
        let mut fact = candidate(
            "Calvin: Yeah, it's always a dream to see your favorites doing their thing! So glad you got to experience that.",
            Some(0.99),
        );
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-14T12:00:00Z")
            .expect("valid source timestamp")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(
            0.7,
            chrono::DateTime::parse_from_rfc3339("2023-04-01T00:00:00Z")
                .expect("valid cutoff")
                .with_timezone(&Utc),
            &access,
        );

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn calendar_purchase_query_accepts_direct_get_object_evidence() {
        let query = query("What items did Calvin buy in March 2023?");
        let mut fact = candidate("Calvin: I got a new car in March!", Some(0.99));
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-14T12:00:00Z")
            .expect("valid source timestamp")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(
            0.7,
            chrono::DateTime::parse_from_rfc3339("2023-04-01T00:00:00Z")
                .expect("valid cutoff")
                .with_timezone(&Utc),
            &access,
        );

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(AdmissionBasis::CalendarAcquisition)
        );
    }

    #[test]
    fn calendar_purchase_query_accepts_a_newly_owned_property() {
        let query = query("What items did Calvin buy in March 2023?");
        let mut fact = candidate(
            "Calvin: Something really exciting happened to me - I just had a big life change! Here's my new mansion - pretty cool huh?",
            Some(0.8),
        );
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-23T11:53:00Z")
            .expect("valid source timestamp")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(
            0.7,
            chrono::DateTime::parse_from_rfc3339("2023-04-01T00:00:00Z")
                .expect("valid cutoff")
                .with_timezone(&Utc),
            &access,
        );

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(AdmissionBasis::CalendarAcquisition)
        );
    }

    #[test]
    fn calendar_purchase_query_uses_direct_new_property_evidence_without_embedding_score() {
        let query = query("What items did Calvin buy in March 2023?");
        let mut fact = candidate(
            "Calvin: I just had a big life change! Here's my new mansion.",
            None,
        );
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-23T11:53:00Z")
            .expect("valid source timestamp")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(
            0.7,
            chrono::DateTime::parse_from_rfc3339("2023-04-01T00:00:00Z")
                .expect("valid cutoff")
                .with_timezone(&Utc),
            &access,
        );

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(AdmissionBasis::CalendarAcquisition)
        );
    }

    #[test]
    fn calendar_purchase_query_does_not_treat_getting_a_chance_as_an_acquisition() {
        let query = query("What items did Calvin buy in March 2023?");
        let mut fact = candidate(
            "Calvin: I got a chance to learn about Japanese culture in March.",
            None,
        );
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-23T11:53:00Z")
            .expect("valid source timestamp")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(
            0.7,
            chrono::DateTime::parse_from_rfc3339("2023-04-01T00:00:00Z")
                .expect("valid cutoff")
                .with_timezone(&Utc),
            &access,
        );

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn calendar_purchase_query_does_not_treat_a_new_job_as_property() {
        let query = query("What items did Calvin buy in March 2023?");
        let mut fact = candidate(
            "Calvin: I am excited about my new job and the opportunities ahead.",
            Some(0.99),
        );
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-23T11:53:00Z")
            .expect("valid source timestamp")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(
            0.7,
            chrono::DateTime::parse_from_rfc3339("2023-04-01T00:00:00Z")
                .expect("valid cutoff")
                .with_timezone(&Utc),
            &access,
        );

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn calendar_month_and_year_are_not_mandatory_identifiers() {
        assert!(
            query("What items did Calvin buy in March 2023?")
                .mandatory_reference_alternatives
                .is_empty()
        );
    }

    #[test]
    fn quarter_period_is_not_mistaken_for_an_identifier() {
        let query = query("Q1 2026");

        assert!(query.mandatory_reference_alternatives.is_empty());
        assert_eq!(
            query.calendar_period,
            Some(CalendarPeriod {
                start: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).expect("valid start"),
                end_exclusive: chrono::NaiveDate::from_ymd_opt(2026, 4, 1).expect("valid end"),
            })
        );
    }

    #[test]
    fn fourth_quarter_period_ends_at_the_next_year_boundary() {
        let query = query("Q4 2026");

        assert_eq!(
            query.calendar_period,
            Some(CalendarPeriod {
                start: chrono::NaiveDate::from_ymd_opt(2026, 10, 1).expect("valid start"),
                end_exclusive: chrono::NaiveDate::from_ymd_opt(2027, 1, 1).expect("valid end"),
            })
        );
    }

    #[test]
    fn quarter_period_accepts_the_year_before_the_quarter() {
        let query = query("2026 Q2");

        assert_eq!(
            query.calendar_period,
            Some(CalendarPeriod {
                start: chrono::NaiveDate::from_ymd_opt(2026, 4, 1).expect("valid start"),
                end_exclusive: chrono::NaiveDate::from_ymd_opt(2026, 7, 1).expect("valid end"),
            })
        );
    }

    #[test]
    fn quarter_period_accepts_the_year_before_the_quarter_with_trailing_topic_terms() {
        let query = query("timeline of 2026 Q2 Atlas changes");

        assert_eq!(
            query.calendar_period,
            Some(CalendarPeriod {
                start: chrono::NaiveDate::from_ymd_opt(2026, 4, 1).expect("valid start"),
                end_exclusive: chrono::NaiveDate::from_ymd_opt(2026, 7, 1).expect("valid end"),
            })
        );
    }

    #[test]
    fn timeline_admits_a_topically_supported_fact_inside_the_requested_quarter() {
        let query = timeline_query("timeline of Atlas changes in Q1 2026");
        let mut fact = candidate("Atlas planning started.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-01-05T09:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert!(query.mandatory_reference_alternatives.is_empty());
        std::assert_matches!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(_)
        );
    }

    #[test]
    fn timeline_rejects_a_topically_supported_fact_outside_the_requested_quarter() {
        let query = timeline_query("timeline of Atlas changes in Q1 2026");
        let mut fact = candidate("Atlas planning started.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-04-01T09:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn timeline_rejects_an_unrelated_fact_inside_the_requested_quarter() {
        let query = timeline_query("timeline of Atlas changes in Q1 2026");
        let mut fact = candidate("Northwind planning started.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-01-05T09:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn timeline_rejects_an_unrelated_project_sharing_only_the_generic_change_term() {
        let query = timeline_query("timeline of Atlas changes in Q1 2026");
        let mut fact = candidate("Trackly changes were approved.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-01-05T09:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn timeline_rejects_a_cross_project_release_note_with_shared_temporal_language() {
        let query = timeline_query("Show the timeline of Atlas changes during Q1 2026.");
        let mut fact = candidate(
            "Trackly route editor release note, 31 March 2026: During Q1 2026, the import queue moved from an in-memory list to IndexedDB. The change shipped on 24 March.",
            Some(0.85),
        );
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-03-31T16:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn timeline_rejects_a_conflicting_quarter_even_when_the_content_ends_with_punctuation() {
        let query = timeline_query("timeline of Atlas changes in Q1 2026");
        let mut fact = candidate("Atlas release completed in Q2 2026.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-01-05T09:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn calendar_month_rejects_a_relative_event_outside_the_requested_month() {
        let query = query("What bicycle did Mara buy in April 2023?");
        let mut fact = candidate("Mara just bought a bicycle yesterday.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-04-01T12:00:00Z")
            .expect("valid fact reference time")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid, &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn calendar_month_admits_a_relative_event_inside_the_requested_month() {
        let query = query("What bicycle did Mara buy in March 2023?");
        let mut fact = candidate("Mara just bought a bicycle yesterday.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-04-01T12:00:00Z")
            .expect("valid fact reference time")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid, &access);

        std::assert_matches!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(_)
        );
    }

    #[test]
    fn calendar_month_rejects_an_event_described_as_last_week_outside_the_requested_month() {
        let query = query("What bicycle did Mara buy in April 2023?");
        let mut fact = candidate("Mara just bought a bicycle last week.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-04-01T12:00:00Z")
            .expect("valid fact reference time")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid, &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn calendar_month_admits_an_event_described_as_last_week_inside_the_requested_month() {
        let query = query("What bicycle did Mara buy in March 2023?");
        let mut fact = candidate("Mara just bought a bicycle last week.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-04-01T12:00:00Z")
            .expect("valid fact reference time")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid, &access);

        std::assert_matches!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(_)
        );
    }

    #[test]
    fn calendar_month_rejects_conflicting_relative_days() {
        let query = query("What bicycle did Mara buy in April 2023?");
        let mut fact = candidate("Mara bought a bicycle yesterday and today.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-04-01T12:00:00Z")
            .expect("valid fact reference time")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, fact.fact.t_valid, &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn iso_date_is_not_a_mandatory_identifier() {
        assert!(
            query("Which activity was James pursuing on 2022-03-16?")
                .mandatory_reference_alternatives
                .is_empty()
        );
    }

    fn evaluate(raw: &str, content: &str, similarity: Option<f64>) -> AdmissionDecision {
        let fact = candidate(content, similarity);
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);
        evaluate_candidate(&query(raw), &fact, &policy)
    }

    #[test]
    fn russian_filler_words_do_not_admit_unrelated_fact() {
        assert_eq!(
            evaluate("Ну вот объект?", "Ну вот и отпуск.", None),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn zero_grounding_paraphrase_is_admitted_by_semantic_evidence() {
        assert_eq!(
            evaluate(
                "How does the service find conceptually related recollections?",
                "HNSW vectors retrieve stored facts by cosine similarity.",
                Some(0.9),
            ),
            AdmissionDecision::Admit(AdmissionBasis::Semantic)
        );
    }

    #[test]
    fn task_reference_conflict_beats_high_semantic_similarity() {
        assert_eq!(
            evaluate(
                "Task 16 licenses",
                "Task 17 tracks sixteen active licenses.",
                Some(0.99),
            ),
            AdmissionDecision::Reject(RejectReason::ReferenceConflict)
        );
    }

    #[test]
    fn explicit_negative_project_membership_beats_a_matching_task_number() {
        assert_eq!(
            evaluate(
                "HTTP bounded memory Task 16 diagnostics",
                "Task 16 validates touch gestures. It belongs to Trackly, not Memory MCP HTTP.",
                Some(0.99)
            ),
            AdmissionDecision::Reject(RejectReason::ReferenceConflict)
        );
    }

    #[test]
    fn explicit_negative_project_membership_excludes_unqualified_content_queries() {
        assert_eq!(
            evaluate(
                "Which body measurements and diagnostics does the HTTP bounded memory plan require?",
                "Task 16 checks KML point import and touch gestures. It belongs to Trackly, not Memory MCP HTTP.",
                Some(0.99)
            ),
            AdmissionDecision::Reject(RejectReason::ReferenceConflict)
        );
    }

    #[test]
    fn a_qualified_identifier_needs_topical_support_when_query_has_topic_terms() {
        assert_eq!(
            evaluate(
                "Task 16 in the Trackly mobile route editor plan",
                "Memory MCP HTTP bounded memory Task 16 checks body preflight diagnostics and refusal metrics.",
                Some(0.99)
            ),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn event_time_question_rejects_a_topically_related_fact_without_event_time() {
        assert_eq!(
            evaluate(
                "When did Caroline go to the LGBTQ support group?",
                "Caroline chose an adoption agency because it helps LGBTQ+ people. Its inclusivity and support spoke to her.",
                Some(0.99)
            ),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn event_time_question_rejects_a_different_topically_related_event_with_a_date() {
        assert_eq!(
            evaluate(
                "When did Caroline go to the LGBTQ support group?",
                "Melanie: Hey Caroline, since we last chatted, I ran a charity race for mental health last Saturday.",
                Some(0.99)
            ),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn event_time_must_share_a_sentence_with_topical_evidence() {
        assert_eq!(
            evaluate(
                "When did Caroline go to the LGBTQ support group?",
                "Caroline went to an LGBTQ support group. She ran a charity race last Saturday.",
                Some(0.99)
            ),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn event_time_rejects_a_different_event_even_when_the_queried_person_said_it() {
        assert_eq!(
            evaluate(
                "When did Caroline go to the LGBTQ support group?",
                "Caroline: I ran a charity race for mental health last Saturday.",
                Some(0.99)
            ),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn calendar_period_qualifier_does_not_change_a_content_question_to_event_time() {
        let query = query("What items did Calvin buy in March 2023?");
        assert_eq!(query.intent, AdmissionIntent::Content);
        assert!(query.content_terms.iter().any(|term| term == "buy"));
        assert!(!query.content_terms.iter().any(|term| term == "2023"));
    }

    #[test]
    fn adjacent_month_calendar_browse_covers_both_months_without_a_topic_filter() {
        let query = query("Show records from March and April 2026");

        assert_eq!(
            query.calendar_period,
            Some(CalendarPeriod {
                start: chrono::NaiveDate::from_ymd_opt(2026, 3, 1).expect("valid start"),
                end_exclusive: chrono::NaiveDate::from_ymd_opt(2026, 5, 1).expect("valid end"),
            })
        );
        assert!(query.content_terms.is_empty());
    }

    #[test]
    fn calendar_browse_keeps_a_specific_requested_topic() {
        let query = query("Show records about dogs from March and April 2026");

        assert_eq!(query.content_terms, vec!["dogs"]);
    }

    #[test]
    fn month_year_content_query_admits_a_paraphrased_acquisition_in_that_period() {
        let query = query("What items did Calvin buy in March 2023?");
        let mut fact = candidate("Calvin: I just got a new car.", Some(0.99));
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-26T12:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(AdmissionBasis::CalendarAcquisition)
        );
    }

    #[test]
    fn calendar_period_only_query_admits_facts_whose_valid_time_is_in_period() {
        let query = query("March 2026");
        let mut fact = candidate("Quarterly launch review finalized.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-03-15T09:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(AdmissionBasis::CalendarPeriod)
        );
    }

    #[test]
    fn calendar_period_only_query_rejects_facts_outside_the_period() {
        let query = query("March 2026");
        let mut fact = candidate("Quarterly launch review finalized.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-04-15T09:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn calendar_period_and_topical_support_must_come_from_the_same_sentence() {
        let query = query("Atlas release in March 2026");
        let mut fact = candidate(
            "Atlas release happened in April 2026. Trackly release happened in March 2026.",
            None,
        );
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-04-15T09:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn episode_fallback_rejects_a_matching_topic_with_an_explicit_conflicting_period() {
        let query = query("Atlas cache updates in March 2026");
        let recorded_in_march = chrono::DateTime::parse_from_rfc3339("2026-03-15T09:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);

        assert!(!episode_candidate_is_admitted_at_reference_time(
            &query,
            "Atlas cache updates completed in April 2026.",
            Some(recorded_in_march),
        ));
    }

    #[test]
    fn episode_fallback_keeps_an_explicit_matching_event_date_after_later_ingestion() {
        let query = query("Atlas cache updates in March 2026");
        let recorded_in_april = chrono::DateTime::parse_from_rfc3339("2026-04-15T09:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);

        assert!(episode_candidate_is_admitted_at_reference_time(
            &query,
            "Atlas cache updates completed in March 2026.",
            Some(recorded_in_april),
        ));
    }

    #[test]
    fn relative_week_is_resolved_inside_a_month_year_query() {
        let query = query("What engineering project did Jolene finish in January 2023?");
        let mut fact = candidate(
            "Jolene: I finished an electrical engineering project last week.",
            Some(0.99),
        );
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-01-23T12:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(AdmissionBasis::Lexical)
        );
    }

    #[test]
    fn a_relative_week_does_not_establish_an_exact_calendar_date() {
        let query = query("What engineering project did Jolene finish on January 20, 2023?");
        let mut fact = candidate(
            "Jolene: I finished an electrical engineering project last week.",
            Some(0.99),
        );
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-01-23T12:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn explicit_date_and_matching_speaker_do_not_admit_an_unrelated_event() {
        let query = query("What did Calvin buy on March 21, 2023?");
        let mut fact = candidate("Calvin: The music festival was my favorite.", Some(0.99));
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-21T12:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn explicit_date_and_matching_subject_do_not_admit_the_opposite_transaction() {
        let query = query("What did Mara sell on March 31, 2023?");
        let mut fact = candidate("Mara: I bought a bicycle yesterday.", Some(0.99));
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-04-01T12:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn event_time_admits_an_elliptical_answer_with_a_matching_speaker_and_action() {
        assert_eq!(
            evaluate(
                "When did Morgan donate the family vehicle to a local charity?",
                "Morgan: I donated it yesterday.",
                Some(0.99)
            ),
            AdmissionDecision::Admit(AdmissionBasis::Semantic)
        );
    }

    #[test]
    fn event_time_question_admits_a_fact_with_an_explicit_event_time() {
        assert_eq!(
            evaluate(
                "When did Caroline go to the LGBTQ support group?",
                "Caroline went to an LGBTQ support group yesterday.",
                Some(0.99)
            ),
            AdmissionDecision::Admit(AdmissionBasis::Lexical)
        );
    }

    #[test]
    fn explicit_calendar_date_question_admits_relative_event_time_at_the_matching_reference_date() {
        let query = query("When did James go bowling on March 16, 2022?");
        assert_eq!(query.intent, AdmissionIntent::EventTime);
        let mut fact = candidate("James: Yesterday I went bowling.", Some(0.99));
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2022-03-17T12:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(AdmissionBasis::Lexical)
        );
    }

    #[test]
    fn explicit_calendar_date_question_rejects_relative_event_resolved_to_another_day() {
        let query = query("When did James go bowling on March 16, 2022?");
        let mut fact = candidate("James: Yesterday I went bowling.", Some(0.99));
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2022-03-18T12:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn event_time_episode_fallback_rejects_a_different_dated_event() {
        let evidence = query("When did Joanna first watch Eternal Sunshine of the Spotless Mind?");
        assert!(!episode_candidate_is_admitted(
            &evidence,
            "Joanna: Woo! I finally finished my first full screenplay and printed it last Tuesday."
        ));
    }

    #[test]
    fn event_time_episode_fallback_admits_the_directly_supported_event() {
        let evidence = query("When did Joanna first watch Eternal Sunshine of the Spotless Mind?");
        assert!(episode_candidate_is_admitted(
            &evidence,
            "Joanna: I first watched Eternal Sunshine of the Spotless Mind last Tuesday."
        ));
    }

    #[test]
    fn negative_project_membership_does_not_exclude_the_positive_project() {
        assert_eq!(
            evaluate(
                "Trackly Task 16 touch gestures",
                "Task 16 validates touch gestures. It belongs to Trackly, not Memory MCP HTTP.",
                Some(0.99)
            ),
            AdmissionDecision::Admit(AdmissionBasis::Reference)
        );
    }

    #[test]
    fn negative_logging_rule_is_not_negative_project_membership() {
        assert_eq!(
            evaluate(
                "HTTP bounded memory Task 16 diagnostics",
                "Task 16 HTTP memory diagnostics must not log raw request content.",
                Some(0.99)
            ),
            AdmissionDecision::Admit(AdmissionBasis::Reference)
        );
    }

    #[test]
    fn missing_specific_reference_is_not_admitted() {
        assert_eq!(
            evaluate(
                "Task 99999999 licenses",
                "The memory service manages customer licenses.",
                Some(0.99),
            ),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn exact_technical_identifier_survives() {
        assert_eq!(
            evaluate(
                "memory_mcp",
                "The memory_mcp binary starts the service.",
                None
            ),
            AdmissionDecision::Admit(AdmissionBasis::Reference)
        );
    }

    #[test]
    fn exact_task_reference_alone_does_not_supply_topical_support() {
        assert_eq!(
            evaluate("Task 16 licensing", "Task 16 is important.", None),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
        assert_eq!(
            evaluate("Task 16 licenses", "Task 16 grants licenses.", None),
            AdmissionDecision::Admit(AdmissionBasis::Reference)
        );
    }

    #[test]
    fn exact_reference_uses_topical_hits_without_dilution_from_long_query_filler() {
        let query = query(
            "Current approved implementation plan HTTP bounded memory progress Task 16 preflight metrics, warnings, worktree status and rulings",
        );
        let fact = candidate(
            "Task 16: HTTP preflight diagnostics record refused requests and observed body size.",
            None,
        );
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(AdmissionBasis::Reference)
        );
    }

    #[test]
    fn source_expanded_fact_inherits_reference_from_its_admitted_episode() {
        let query = query(
            "Current approved implementation plan HTTP bounded memory progress Task 16 preflight metrics, warnings, worktree status and rulings",
        );
        let mut sibling = candidate(
            "HTTP preflight refused events log the request id and observed body length.",
            None,
        );
        sibling.fact.source_episode = "episode:task-16".to_string();
        sibling.retrieval_tier = RetrievalTier::SourceExpanded;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query, &sibling, &policy),
            AdmissionDecision::Admit(AdmissionBasis::QualifiedSourceEpisode)
        );
    }

    #[test]
    fn direct_fact_cannot_inherit_a_qualified_episode_reference() {
        let query = query("Task 16 HTTP access log fields");
        let fact = candidate(
            "HTTP access logs should include request_id and duration_ms.",
            None,
        );
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn source_expansion_does_not_admit_an_unrelated_sibling() {
        let query = query("Task 16 HTTP access log fields");
        let mut sibling = candidate("The support team scheduled a customer interview.", None);
        sibling.retrieval_tier = RetrievalTier::SourceExpanded;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query, &sibling, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn url_scheme_alone_is_not_content_evidence() {
        assert_eq!(
            evaluate(
                "https://docs.example.com/guide",
                "https://docs.example.com/guide",
                None
            ),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn short_exact_query_is_admitted_without_global_bypass() {
        assert_eq!(
            evaluate("tracing", "Tracing records stage durations.", None),
            AdmissionDecision::Admit(AdmissionBasis::Lexical)
        );
        assert_eq!(
            evaluate("tracing", "The team uses a memory server.", None),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn native_full_text_match_admits_a_single_stemmed_term() {
        let mut gazprom = candidate("Иван работает в Газпроме.", None);
        gazprom.evidence.native_full_text_match = true;
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query("Газпром"), &gazprom, &policy),
            AdmissionDecision::Admit(AdmissionBasis::Lexical)
        );
    }

    #[test]
    fn exact_index_key_terms_are_lexical_admission_evidence() {
        let mut person = candidate("Quarterly launch review finalized.", None);
        person.fact.index_keys = vec!["Alice Smith".to_string()];
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query("Alice Smith"), &person, &policy),
            AdmissionDecision::Admit(AdmissionBasis::Lexical)
        );
    }

    #[test]
    fn exact_source_episode_reference_matches_candidate_identity() {
        let mut episode_fact = candidate(
            "Checklist entry: cert rotation scheduled, token refresh in progress, ports 5223 and 443 open",
            None,
        );
        episode_fact.fact.source_episode = "episode:fts_test_2".to_string();
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(
                &query("mobile certs tokens ports episode:fts_test_2"),
                &episode_fact,
                &policy,
            ),
            AdmissionDecision::Admit(AdmissionBasis::Reference)
        );
    }

    #[test]
    fn multi_term_lexical_admission_requires_at_least_two_content_hits() {
        assert_eq!(
            evaluate(
                "tracing database recovery policy",
                "Tracing records spans.",
                None,
            ),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
        assert_eq!(
            evaluate(
                "tracing database recovery policy",
                "Tracing recovery emits spans.",
                None,
            ),
            AdmissionDecision::Admit(AdmissionBasis::Lexical)
        );
    }

    #[test]
    fn bare_count_number_is_not_promoted_to_a_task_reference() {
        let evidence = query("How many 16 licenses are active?");
        assert_eq!(evidence.intent, AdmissionIntent::Count);
        assert!(evidence.mandatory_reference_alternatives.is_empty());
    }

    #[test]
    fn project_alias_is_not_used_as_content_support() {
        assert_eq!(
            evaluate(
                "In the Memory MCP project, why does tracing fail?",
                "Tracing fails when the HNSW index is unavailable.",
                None,
            ),
            AdmissionDecision::Admit(AdmissionBasis::Lexical)
        );
        assert_eq!(
            evaluate(
                "In the Memory MCP project, why does tracing fail?",
                "The Memory MCP project maintains glossary records.",
                None,
            ),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn empty_query_preserves_browse_behavior() {
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);
        assert_eq!(
            evaluate_candidate(&query("  "), &candidate("Any stored fact.", None), &policy),
            AdmissionDecision::Admit(AdmissionBasis::Browse)
        );
    }

    #[test]
    fn unicode_qualified_reference_requires_an_exact_target() {
        assert_eq!(
            evaluate("Задача-42 доступ", "Задача-42: доступ включён.", None),
            AdmissionDecision::Admit(AdmissionBasis::Reference)
        );
        assert_eq!(
            evaluate("Задача-42 доступ", "Задача-43: доступ включён.", Some(0.99)),
            AdmissionDecision::Reject(RejectReason::ReferenceConflict)
        );
    }

    #[test]
    fn stale_and_denied_candidates_are_rejected_before_relevance() {
        let mut stale = candidate("tracing records stage durations", Some(0.99));
        stale.fact.t_valid = Utc::now() + chrono::Duration::days(1);
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);
        assert_eq!(
            evaluate_candidate(&query("tracing"), &stale, &policy),
            AdmissionDecision::Reject(RejectReason::AccessOrTime)
        );

        let mut denied = candidate("tracing records stage durations", Some(0.99));
        denied.fact.policy_tags = vec!["secret".to_string()];
        let restricted = AccessPayload {
            allowed_tags: Some(vec!["public".to_string()]),
            ..AccessPayload::default()
        };
        let restricted_policy = AdmissionPolicy::new(0.7, Utc::now(), &restricted);
        assert_eq!(
            evaluate_candidate(&query("tracing"), &denied, &restricted_policy),
            AdmissionDecision::Reject(RejectReason::AccessOrTime)
        );
    }

    #[test]
    fn graph_expansion_alone_is_not_admission_evidence() {
        let mut fact = candidate("An unrelated stored note.", None);
        fact.retrieval_tier = RetrievalTier::GraphExpanded;
        fact.graph_trace = Some(crate::memory::retrieval::graph::GraphTrace {
            anchor_entity_id: "entity:tracing".to_string(),
            anchor_origin: crate::memory::retrieval::types::GraphAnchorOrigin::QueryEntity {
                entity_id: "entity:tracing".to_string(),
            },
            anchor_canonical_name: "Tracing".to_string(),
            hop_count: 1,
            path: vec!["entity:tracing".to_string(), "entity:other".to_string()],
        });
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);
        assert_eq!(
            evaluate_candidate(&query("tracing reliability"), &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn non_finite_semantic_scores_are_never_admitted() {
        assert_eq!(
            evaluate(
                "tracing reliability",
                "A relevant tracing note.",
                Some(f64::NAN)
            ),
            AdmissionDecision::Reject(RejectReason::NonFiniteScore)
        );
    }

    #[test]
    fn entity_match_does_not_admit_an_unrelated_attribute_question() {
        let mut fact = candidate("Mara is a product manager for the launch.", None);
        fact.fact.entity_links = vec!["entity:mara".into()];
        let evidence = build_query_evidence(
            Some("What is Mara's favourite cuisine?"),
            vec!["entity:mara".into()],
            &[],
            &QueryFlags::default(),
        );
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);
        assert_eq!(
            evaluate_candidate(&evidence, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn resolved_entity_link_is_retained_as_candidate_evidence() {
        let mut linked = candidate("A product manager owns the launch plan.", None);
        linked.fact.entity_links = vec!["entity:ana".to_string()];
        let query = build_query_evidence(
            Some("Ana"),
            vec!["entity:ana".to_string()],
            &[],
            &QueryFlags::default(),
        );
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);
        assert_eq!(
            evaluate_candidate(&query, &linked, &policy),
            AdmissionDecision::Admit(AdmissionBasis::Entity)
        );

        let admitted = admit_ranked_candidates(
            &query,
            vec![linked],
            &policy,
            #[cfg(feature = "eval-support")]
            None,
        );
        assert_eq!(admitted.len(), 1);
        assert_eq!(admitted[0].evidence.resolved_entity_ids, vec!["entity:ana"]);
        assert_eq!(
            admitted[0].evidence.admission_basis,
            Some(AdmissionBasis::Entity)
        );
    }

    #[test]
    fn relationship_intent_accepts_graph_evidence_with_known_anchor_origin() {
        let query = build_query_evidence(
            Some("What is the connection path between Alice and Atlas?"),
            Vec::new(),
            &[],
            &QueryFlags {
                wants_graph_path: true,
                ..QueryFlags::default()
            },
        );
        assert_eq!(query.intent, AdmissionIntent::Relationship);

        let mut graph_candidate = candidate("An unrelated stored note.", None);
        graph_candidate.evidence.graph_anchor_origin = Some(
            crate::memory::retrieval::types::GraphAnchorOrigin::QueryEntity {
                entity_id: "entity:alice".to_string(),
            },
        );
        graph_candidate.evidence.hop_count = Some(2);
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query, &graph_candidate, &policy),
            AdmissionDecision::Admit(AdmissionBasis::GraphRelationship)
        );
    }

    #[test]
    fn graph_seed_limit_is_32_and_keeps_stable_admitted_order() {
        let query = query("alpha beta context");
        let mut facts = vec![candidate("alpha only", None).fact];
        for index in 1..=40 {
            let mut fact = candidate(&format!("alpha beta context evidence {index}"), None).fact;
            fact.fact_id = format!("fact:seed-{index:02}");
            facts.push(fact);
        }

        let selected = crate::memory::retrieval::graph::admitted_graph_seed_facts(&query, &facts);

        assert_eq!(selected.len(), 32);
        let selected_ids = selected
            .iter()
            .map(|fact| fact.fact_id.as_str())
            .collect::<Vec<_>>();
        let expected_ids = (1..=32)
            .map(|index| format!("fact:seed-{index:02}"))
            .collect::<Vec<_>>();
        assert_eq!(
            selected_ids,
            expected_ids.iter().map(String::as_str).collect::<Vec<_>>()
        );
    }

    #[test]
    fn graph_evidence_does_not_admit_general_content_queries() {
        let mut graph_candidate = candidate("An unrelated stored note.", None);
        graph_candidate.evidence.graph_anchor_origin = Some(
            crate::memory::retrieval::types::GraphAnchorOrigin::QueryEntity {
                entity_id: "entity:alice".to_string(),
            },
        );
        graph_candidate.evidence.hop_count = Some(1);
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query("tracing reliability"), &graph_candidate, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn matched_community_summary_admits_its_linked_member_fact() {
        let mut linked = candidate("An unrelated stored note.", None);
        linked.fact.entity_links = vec!["entity:alpha".to_string()];
        linked.evidence.community = Some(super::super::types::CommunityAdmissionEvidence {
            community_id: "community:alpha".to_string(),
            member_entity_id: "entity:alpha".to_string(),
            summary_terms: vec![
                "alpha".to_string(),
                "launch".to_string(),
                "workstream".to_string(),
            ],
            matched_summary_terms: vec!["launch".to_string(), "workstream".to_string()],
        });
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query("launch workstream"), &linked, &policy),
            AdmissionDecision::Admit(AdmissionBasis::CommunitySummary)
        );
    }

    #[test]
    fn community_summary_cannot_admit_a_fact_outside_its_membership() {
        let mut unlinked = candidate("An unrelated stored note.", None);
        unlinked.fact.entity_links = vec!["entity:beta".to_string()];
        unlinked.evidence.community = Some(super::super::types::CommunityAdmissionEvidence {
            community_id: "community:alpha".to_string(),
            member_entity_id: "entity:alpha".to_string(),
            summary_terms: vec![
                "alpha".to_string(),
                "launch".to_string(),
                "workstream".to_string(),
            ],
            matched_summary_terms: vec!["launch".to_string(), "workstream".to_string()],
        });
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query("launch workstream"), &unlinked, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn community_summary_must_meet_the_query_content_floor() {
        let mut linked = candidate("An unrelated stored note.", None);
        linked.fact.entity_links = vec!["entity:alpha".to_string()];
        linked.evidence.community = Some(super::super::types::CommunityAdmissionEvidence {
            community_id: "community:alpha".to_string(),
            member_entity_id: "entity:alpha".to_string(),
            summary_terms: vec!["alpha".to_string(), "launch".to_string()],
            matched_summary_terms: vec!["launch".to_string()],
        });
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query("launch workstream"), &linked, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn repeated_query_topic_admits_experience_with_matching_index_keys() {
        let mut experience = candidate("I prefer quiet hotels away from nightlife.", None);
        experience.fact.fact_type = "experience".to_string();
        experience.fact.index_keys = vec!["conference".to_string(), "hotel".to_string()];
        let mut query = query("conference venue");
        query.repeated_topics = vec![super::super::types::RepeatedTopicEvidence {
            term: "hotel".to_string(),
            supporting_fact_ids: vec![
                "fact:conference-one".to_string(),
                "fact:conference-two".to_string(),
            ],
        }];
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query, &experience, &policy),
            AdmissionDecision::Admit(AdmissionBasis::RepeatedTopic)
        );
    }

    #[test]
    fn one_fact_cannot_establish_a_repeated_topic_experience_path() {
        let mut experience = candidate("I prefer quiet hotels away from nightlife.", None);
        experience.fact.fact_type = "experience".to_string();
        experience.fact.index_keys = vec!["conference".to_string(), "hotel".to_string()];
        let mut query = query("conference venue");
        query.repeated_topics = vec![super::super::types::RepeatedTopicEvidence {
            term: "hotel".to_string(),
            supporting_fact_ids: vec!["fact:conference-one".to_string()],
        }];
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query, &experience, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn relationship_intent_rejects_graph_evidence_without_anchor_origin() {
        let query = build_query_evidence(
            Some("What is the connection path between Alice and Atlas?"),
            Vec::new(),
            &[],
            &QueryFlags {
                wants_graph_path: true,
                ..QueryFlags::default()
            },
        );
        let mut graph_candidate = candidate("An unrelated stored note.", None);
        graph_candidate.evidence.hop_count = Some(2);
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        assert_eq!(
            evaluate_candidate(&query, &graph_candidate, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn adjacent_month_query_admits_an_april_fact() {
        let mut fact = candidate("The annual review was approved.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-04-15T09:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(
                &query("Show records from March and April 2026"),
                &fact,
                &policy,
            ),
            AdmissionDecision::Admit(AdmissionBasis::CalendarPeriod)
        );
    }

    #[test]
    fn adjacent_month_query_admits_a_december_fact_at_year_end() {
        let query = query("November December 2026");
        let mut fact = candidate("The annual review was approved.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2026-12-31T23:59:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(AdmissionBasis::CalendarPeriod)
        );
    }

    #[test]
    fn adjacent_month_query_rejects_a_fact_after_the_year_boundary() {
        let query = query("November December 2026");
        let mut fact = candidate("The annual review was approved.", None);
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2027-01-01T00:00:00Z")
            .expect("valid reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn semantic_calendar_admission_rejects_getting_a_chance_as_a_purchase() {
        let mut fact = candidate(
            "Calvin: I'm so excited to learn about Japanese culture and get a chance to expand.",
            Some(0.99),
        );
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-23T12:00:00Z")
            .expect("valid source reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(
                &query("What items did Calvin buy in March 2023?"),
                &fact,
                &policy,
            ),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn purchase_query_accepts_getting_a_new_item_in_the_requested_period() {
        let mut fact = candidate("Calvin: I just got a new car and it's amazing.", Some(0.99));
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-26T12:00:00Z")
            .expect("valid source reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(
                &query("What items did Calvin buy in March 2023?"),
                &fact,
                &policy,
            ),
            AdmissionDecision::Admit(AdmissionBasis::CalendarAcquisition)
        );
    }

    #[test]
    fn calendar_purchase_admission_rejects_a_different_requested_object() {
        let mut fact = candidate("Calvin: I bought a new bicycle in March 2023.", Some(0.99));
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-26T12:00:00Z")
            .expect("valid source reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(
                &query("Which car did Calvin buy in March 2023?"),
                &fact,
                &policy
            ),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn calendar_purchase_admission_requires_the_requested_reference() {
        let mut fact = candidate("Calvin: I bought a new car in March 2023.", Some(0.99));
        fact.fact.t_valid = chrono::DateTime::parse_from_rfc3339("2023-03-26T12:00:00Z")
            .expect("valid source reference date")
            .with_timezone(&Utc);
        fact.fact.t_ingested = fact.fact.t_valid;
        let access = AccessPayload::default();
        let policy =
            AdmissionPolicy::new(0.7, fact.fact.t_valid + chrono::Duration::days(1), &access);

        assert_eq!(
            evaluate_candidate(
                &query("Which car did Calvin buy for task OPS-42 in March 2023?"),
                &fact,
                &policy,
            ),
            AdmissionDecision::Reject(RejectReason::InsufficientEvidence)
        );
    }

    #[test]
    fn explicit_requested_subject_assertion_is_not_rejected_for_a_different_speaker() {
        let fact = candidate("Deborah: Jolene has two cats.", Some(0.99));
        let query = build_query_evidence(
            Some("What pets does Jolene have?"),
            Vec::new(),
            &["Jolene".to_string()],
            &QueryFlags::default(),
        );
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        std::assert_matches!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Admit(_)
        );
    }

    #[test]
    fn a_vocative_does_not_make_a_different_speakers_fact_about_the_subject() {
        let fact = candidate("Deborah: Jolene, I have two pets.", Some(0.99));
        let query = build_query_evidence(
            Some("What pets does Jolene have?"),
            Vec::new(),
            &["Jolene".to_string()],
            &QueryFlags::default(),
        );
        let access = AccessPayload::default();
        let policy = AdmissionPolicy::new(0.7, Utc::now(), &access);

        std::assert_matches!(
            evaluate_candidate(&query, &fact, &policy),
            AdmissionDecision::Reject(_)
        );
    }

    #[test]
    fn raw_episode_fallback_must_not_mistake_a_vocative_for_subject_attribution() {
        let query = build_query_evidence(
            Some("What pets does Jolene have?"),
            Vec::new(),
            &["Jolene".to_string()],
            &QueryFlags::default(),
        );
        let advice = "Deborah: Jolene, I have two pets.";

        assert!(!episode_candidate_is_admitted_at_reference_time(
            &query, advice, None
        ));
        assert!(!episode_candidate_is_rerankable_at_reference_time(
            &query, advice, None
        ));
    }
}
