use super::{PreferencePolarity, QueryEvidence};
use crate::shared::search::search_query_terms;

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

pub(in crate::memory::retrieval) fn source_question_conflicts_with_query_preference(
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

pub(in crate::memory::retrieval) fn source_question_predicates_compatible(
    query: &str,
    source: &str,
) -> bool {
    if query == source {
        return true;
    }

    matches!(
        (preference_polarity(query), preference_polarity(source)),
        (Some(query), Some(source)) if query == source
    )
}

pub(super) fn candidate_conflicts_with_query_preference(
    query: &QueryEvidence,
    content: &str,
) -> bool {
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

pub(super) fn preference_polarity(text: &str) -> Option<PreferencePolarity> {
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
