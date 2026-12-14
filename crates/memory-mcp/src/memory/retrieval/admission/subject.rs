use super::super::query_mode::query_clauses;
use super::references::{collapse_identifier, extract_qualified_references};
use super::{QueryEvidence, unique_terms};
use crate::shared::search::search_query_terms;
use std::collections::{HashMap, HashSet};

/// Identity binding supplies the subject only. Attribute support must come
/// independently from the episode text under the existing admission policy.
pub(in crate::memory::retrieval) fn bind_episode_query_subject(
    query: &mut QueryEvidence,
    binding: &super::super::alias_expansion::SubjectBinding,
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

pub(super) fn query_requests_shared_personal_relief(query: &str, subject_terms: &[String]) -> bool {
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

pub(super) fn inferred_subject_terms(query: &str) -> Vec<String> {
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
    let query = super::super::query_mode::evidence_query_surface(query);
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
pub(in crate::memory::retrieval) fn explicit_query_subject(query: &str) -> Option<String> {
    let query = super::super::query_mode::evidence_query_surface(query);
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
pub(in crate::memory::retrieval) fn candidate_matches_explicit_query_subject(
    query: &str,
    content: &str,
) -> bool {
    let Some(subject) = explicit_query_subject(query) else {
        return true;
    };
    candidate_matches_entity_names(&[&subject], content, false)
}

/// A stored binding supplies identity without capitalization-based inference.
pub(in crate::memory::retrieval) fn candidate_matches_bound_query_subject(
    binding: &super::super::alias_expansion::SubjectBinding,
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
pub(in crate::memory::retrieval) fn episode_subject_evidence(
    content: &str,
    binding: &super::super::alias_expansion::SubjectBinding,
    competing_ids: &[String],
    entities: &HashMap<String, (String, Vec<String>)>,
) -> String {
    let target_names = [&binding.canonical_name, &binding.matched_name]
        .map(|name| crate::knowledge::entity_resolution::normalize_entity_name(name));
    let mut belongs_to_subject = true;
    let mut clauses = Vec::new();
    for clause in super::super::query_mode::query_clauses(content) {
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

pub(in crate::memory::retrieval) fn candidate_matches_entity_names(
    names: &[&str],
    content: &str,
    linked: bool,
) -> bool {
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

pub(in crate::memory::retrieval) fn candidate_matches_declared_query_subject(
    query: &str,
    content: &str,
) -> bool {
    let fields = crate::knowledge::claims_policy::structural::explicit_schema_fields(content);
    fields
        .get("subject")
        .is_none_or(|_| candidate_matches_explicit_query_subject(query, content))
}

pub(in crate::memory::retrieval) fn candidate_has_explicit_subject_support(
    query: &str,
    content: &str,
) -> bool {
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

pub(super) fn speaker_conflicts_with_requested_subject(
    query: &QueryEvidence,
    content: &str,
) -> bool {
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

pub(in crate::memory::retrieval) fn episode_candidate_matches_query_subject(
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

pub(super) fn content_asserts_self_reported_relief(content: &str) -> bool {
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
