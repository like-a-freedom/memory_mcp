mod acquisition;
mod calendar;
mod preference;
mod references;
mod subject;
use acquisition::query_text_requests_acquisition;
pub(super) use acquisition::{content_asserts_acquisition, query_requests_acquisition};
use calendar::{
    asks_for_event_time, has_calendar_acquisition_support, has_calendar_period_and_topic_support,
    has_timeline_topic_support, has_topically_grounded_event_time, is_calendar_period_component,
    parse_calendar_period, parse_explicit_calendar_date,
};
use preference::{candidate_conflicts_with_query_preference, preference_polarity};
pub(super) use preference::{
    source_question_conflicts_with_query_preference, source_question_predicates_compatible,
};
use references::{
    candidate_conflicts_with_query_reference, extract_qualified_references, extract_url_references,
    is_literal_reference_recall_request, measurement_question_subject, reference_component_terms,
    reference_family, strip_project_scope, strip_url_tokens,
};
pub(super) use subject::{
    bind_episode_query_subject, candidate_has_explicit_subject_support,
    candidate_matches_bound_query_subject, candidate_matches_declared_query_subject,
    candidate_matches_entity_names, candidate_matches_explicit_query_subject,
    episode_candidate_matches_query_subject, episode_subject_evidence, explicit_query_subject,
};
use subject::{
    content_asserts_self_reported_relief, inferred_subject_terms,
    query_requests_shared_personal_relief, speaker_conflicts_with_requested_subject,
};

use super::filtering::{fact_allowed_by_access, fact_is_active_at};
use super::query_mode::{QueryFlags, query_clauses};
use super::types::{AdmissionBasis, RankedContextFact};
use crate::models::AccessPayload;
use crate::shared::search::{search_query_term_set, search_query_terms};
use chrono::{DateTime, Utc};
use rust_stemmers::{Algorithm, Stemmer};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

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

/// An explicit period can help rank nearby observations. A bare year may
/// be a value or identifier. Avoid picking one year out of a comparison.
pub(in crate::memory) fn observation_period_hint(
    text: &str,
) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let period = parse_calendar_period(text)?;
    if (period.end_exclusive - period.start).num_days() >= 365
        || text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| crate::shared::search_lexical::is_four_digit_year(t))
            .nth(1)
            .is_some()
    {
        return None;
    }
    Some((
        period.start.and_hms_opt(0, 0, 0)?.and_utc(),
        period.end_exclusive.and_hms_opt(0, 0, 0)?.and_utc(),
    ))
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

pub(super) fn source_episode_has_hard_query_conflict(query: &QueryEvidence, content: &str) -> bool {
    candidate_conflicts_with_query_reference(query, content)
        || candidate_conflicts_with_query_preference(query, content)
        || speaker_conflicts_with_requested_subject(query, content)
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

fn unique_terms(terms: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    terms
        .into_iter()
        .filter(|term| seen.insert(term.clone()))
        .collect()
}

#[cfg(test)]
mod tests;
