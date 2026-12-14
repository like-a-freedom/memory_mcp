use super::answer_slots::{has_question_answer_slot, source_question_matches_answer_slot};
use super::{QUESTION_FUNCTION_TERMS, canonical_question_term, source_assertion_text};
use std::collections::HashSet;

pub(in crate::memory::retrieval) fn source_question_matches_query(
    content: &str,
    query: &str,
    subject_terms: &[String],
) -> bool {
    if super::super::admission::source_question_conflicts_with_query_preference(
        query,
        subject_terms,
        content,
    ) || source_question_has_unrequested_follow_up_modifier(content, query)
    {
        return false;
    }
    let query_terms = question_focus_terms(query, subject_terms);
    if query_terms.is_empty() {
        return false;
    }
    let has_answer_slot = has_question_answer_slot(query, subject_terms);
    let required_overlap = query_terms.len().min(2);
    let body = source_assertion_text(content)
        .split_once(':')
        .map_or(source_assertion_text(content), |(_, body)| body);
    source_question_clauses(body).into_iter().any(|question| {
        if has_answer_slot {
            return source_question_matches_answer_slot(query, question, subject_terms);
        }
        question_topic_overlap(question, query, subject_terms) >= required_overlap
    })
}

pub(in crate::memory::retrieval) fn source_question_matches_query_via_context(
    content: &str,
    query: &str,
    subject_terms: &[String],
    anchor: &str,
) -> bool {
    if super::super::admission::source_question_conflicts_with_query_preference(
        query,
        subject_terms,
        content,
    ) {
        return false;
    }
    if source_question_matches_query(content, query, subject_terms) {
        return true;
    }

    let body = source_assertion_text(content)
        .split_once(':')
        .map_or(source_assertion_text(content), |(_, body)| body);
    let has_answer_slot = has_question_answer_slot(query, subject_terms);
    source_question_clauses(body).into_iter().any(|question| {
        let question_is_grounded_in_anchor =
            source_question_is_supported_by_assertion(question, query, anchor, subject_terms);
        if asks_for_calendar_date(query)
            && asks_for_duration(question)
            && source_question_contains_anaphoric_reference(question)
            && has_explicit_duration(anchor)
            && question_is_grounded_in_anchor
        {
            return true;
        }
        if has_answer_slot && !source_question_matches_answer_slot(query, question, subject_terms) {
            return false;
        }
        if !same_specific_interrogative(query, question) {
            return false;
        }
        if question_is_grounded_in_anchor {
            return true;
        }
        is_underspecified_location_follow_up(question)
            && source_context_query_overlap(query, anchor) > 0
    })
}

pub(in crate::memory::retrieval) fn source_question_is_context_only_follow_up(
    content: &str,
    query: &str,
    subject_terms: &[String],
) -> bool {
    if super::super::admission::source_question_conflicts_with_query_preference(
        query,
        subject_terms,
        content,
    ) || !source_question_has_unrequested_follow_up_modifier(content, query)
    {
        return false;
    }
    let query_terms = question_focus_terms(query, subject_terms);
    let required_overlap = query_terms.len().min(2);
    let body = source_assertion_text(content)
        .split_once(':')
        .map_or(source_assertion_text(content), |(_, body)| body);
    let has_answer_slot = has_question_answer_slot(query, subject_terms);
    source_question_clauses(body).into_iter().any(|question| {
        (!has_answer_slot || source_question_matches_answer_slot(query, question, subject_terms))
            && question_topic_overlap(question, query, subject_terms) >= required_overlap
    })
}

fn is_underspecified_location_follow_up(question: &str) -> bool {
    let lower = question.to_ascii_lowercase();
    let first = lower
        .split(|character: char| !character.is_alphabetic())
        .find(|term| !term.is_empty());
    if first != Some("where") {
        return false;
    }
    let focus_terms = question_focus_terms(question, &[]);
    !focus_terms.is_empty()
        && focus_terms.iter().all(|term| {
            matches!(
                term.as_str(),
                "back" | "go" | "get" | "head" | "travel" | "visit" | "way" | "went"
            )
        })
}

fn source_question_has_unrequested_follow_up_modifier(question: &str, query: &str) -> bool {
    const FOLLOW_UP_MODIFIERS: &[&str] = &["other", "another", "additional", "more"];
    let words = |text: &str| {
        text.split(|character: char| !character.is_alphabetic())
            .filter(|word| !word.is_empty())
            .map(str::to_ascii_lowercase)
            .collect::<HashSet<_>>()
    };
    let query_words = words(query);
    let body = source_assertion_text(question)
        .split_once(':')
        .map_or(source_assertion_text(question), |(_, body)| body);
    source_question_clauses(body).into_iter().any(|clause| {
        let question_words = words(clause);
        FOLLOW_UP_MODIFIERS
            .iter()
            .any(|modifier| question_words.contains(*modifier) && !query_words.contains(*modifier))
    })
}

pub(super) fn question_focus_terms(query: &str, subject_terms: &[String]) -> HashSet<String> {
    let subjects = subject_terms
        .iter()
        .map(|term| canonical_question_term(term))
        .collect::<HashSet<_>>();
    crate::shared::search::search_query_terms(query)
        .into_iter()
        .map(|term| canonical_question_term(&term))
        .filter(|term| !QUESTION_FUNCTION_TERMS.contains(&term.as_str()))
        .filter(|term| !subjects.contains(term))
        .collect()
}

pub(super) fn question_topic_overlap(
    question: &str,
    query: &str,
    subject_terms: &[String],
) -> usize {
    let query_terms = question_focus_terms(query, subject_terms);
    let question_terms = question_focus_terms(question, &[]);
    query_terms.intersection(&question_terms).count()
}

pub(super) fn source_question_clauses(body: &str) -> Vec<&str> {
    let mut questions = Vec::new();
    let mut clause_start = 0;
    for (index, character) in body.char_indices() {
        if character == '?' {
            questions.push(body[clause_start..=index].trim());
            clause_start = index + character.len_utf8();
        } else if matches!(character, '.' | '!' | '\n') {
            clause_start = index + character.len_utf8();
        }
    }
    questions
}

pub(in crate::memory::retrieval) fn source_question_contains_anaphoric_reference(
    content: &str,
) -> bool {
    let body = source_assertion_text(content)
        .split_once(':')
        .map_or(source_assertion_text(content), |(_, body)| body);
    source_question_clauses(body).into_iter().any(|question| {
        question
            .split(|character: char| !character.is_alphabetic())
            .any(|term| {
                matches!(
                    term.to_ascii_lowercase().as_str(),
                    "it" | "its"
                        | "this"
                        | "that"
                        | "one"
                        | "ones"
                        | "these"
                        | "those"
                        | "they"
                        | "them"
                        | "their"
                )
            })
    })
}

fn source_question_shares_personal_pronoun(question: &str, assertion: &str) -> bool {
    const PERSONAL_PRONOUNS: &[&str] = &[
        "he", "her", "hers", "him", "his", "it", "its", "she", "their", "them", "they",
    ];
    let pronouns = |text: &str| {
        let body = source_assertion_text(text)
            .split_once(':')
            .map_or(source_assertion_text(text), |(_, body)| body);
        body.split(|character: char| !character.is_alphabetic())
            .filter(|term| !term.is_empty())
            .map(str::to_ascii_lowercase)
            .filter(|term| PERSONAL_PRONOUNS.contains(&term.as_str()))
            .collect::<HashSet<_>>()
    };
    !pronouns(question).is_disjoint(&pronouns(assertion))
}

fn source_question_duration_topic_is_grounded(
    question: &str,
    query: &str,
    assertion: &str,
    subject_terms: &[String],
) -> bool {
    const DURATION_TERMS: &[&str] = &[
        "ago", "day", "long", "many", "month", "since", "time", "week", "year",
    ];
    let body = source_assertion_text(question)
        .split_once(':')
        .map_or(source_assertion_text(question), |(_, body)| body);
    let duration_clause = body
        .split([',', ';'])
        .flat_map(|segment| {
            let lower = segment.to_ascii_lowercase();
            let mut clauses = Vec::new();
            let mut start = 0;
            while let Some(relative_index) = lower[start..].find(" and ") {
                let split_index = start + relative_index;
                clauses.push(&segment[start..split_index]);
                start = split_index + " and ".len();
            }
            clauses.push(&segment[start..]);
            clauses
        })
        .find(|clause| asks_for_duration(clause))
        .unwrap_or(body);
    let duration_topics = question_focus_terms(duration_clause, subject_terms)
        .into_iter()
        .filter(|term| !DURATION_TERMS.contains(&term.as_str()))
        .collect::<HashSet<_>>();
    if duration_topics.is_empty() {
        return true;
    }

    let query_terms = question_focus_terms(query, subject_terms);
    let assertion_terms = crate::shared::search::search_query_terms(assertion)
        .into_iter()
        .map(|term| canonical_question_term(&term))
        .collect::<HashSet<_>>();
    duration_topics
        .iter()
        .any(|term| query_terms.contains(term) && assertion_terms.contains(term))
}

fn same_specific_interrogative(query: &str, question: &str) -> bool {
    fn family(text: &str) -> Option<&'static str> {
        let text = text
            .split_once(':')
            .map_or(text, |(_, body)| body)
            .to_ascii_lowercase();
        if asks_for_duration(&text) {
            return Some("duration");
        }
        if asks_for_calendar_date(&text) {
            return Some("date");
        }
        let text = text.trim_start();
        let first = text
            .split(|character: char| !character.is_alphabetic())
            .find(|token| !token.is_empty())?;
        match first {
            "where" => Some("where"),
            "when" => Some("when"),
            "who" | "whom" | "whose" => Some("who"),
            _ => None,
        }
    }

    family(query).is_some() && family(query) == family(question)
}

fn asks_for_duration(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("how long") || lower.contains("how many years")
}

fn asks_for_calendar_date(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("when")
        || lower.contains("what year")
        || lower.contains("which year")
        || lower.contains("what date")
        || lower.contains("which date")
}

fn has_explicit_duration(text: &str) -> bool {
    let lower = source_assertion_text(text).to_ascii_lowercase();
    [
        " year", " years", " month", " months", " week", " weeks", " day", " days", " ago",
        "since ",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn source_context_query_overlap(query: &str, source_context: &str) -> usize {
    let mut query_terms = question_focus_terms(query, &[]);
    query_terms.retain(|term| {
        !matches!(
            term.as_str(),
            "enjoy" | "watch" | "like" | "favorite" | "type" | "kind" | "main" | "hobby"
        )
    });
    let content = source_assertion_text(source_context)
        .split_once(':')
        .map_or(source_context, |(_, content)| content);
    let speaker_terms = source_context
        .split_once(':')
        .map_or_default(|(speaker, _)| crate::shared::search::search_query_terms(speaker));
    for term in speaker_terms {
        query_terms.remove(&term);
    }
    let content_terms = crate::shared::search::search_query_terms(content)
        .into_iter()
        .map(|term| canonical_question_term(&term))
        .collect::<HashSet<_>>();
    query_terms.intersection(&content_terms).count()
}

pub(in crate::memory::retrieval) fn source_question_is_supported_by_assertion(
    question: &str,
    query: &str,
    assertion: &str,
    subject_terms: &[String],
) -> bool {
    let question_body = source_assertion_text(question)
        .split_once(':')
        .map_or(source_assertion_text(question), |(_, body)| body);
    let assertion_body = source_assertion_text(assertion)
        .split_once(':')
        .map_or(source_assertion_text(assertion), |(_, body)| body);
    let assertion_terms = crate::shared::search::search_query_terms(assertion_body)
        .into_iter()
        .map(|term| canonical_question_term(&term))
        .collect::<HashSet<_>>();
    let clause_is_supported = |clause: &str| {
        let question_terms = question_focus_terms(clause, subject_terms);
        !question_terms.is_empty()
            && question_terms.intersection(&assertion_terms).count() >= question_terms.len().min(2)
    };
    if source_question_clauses(question_body)
        .into_iter()
        .any(|question_clause| {
            asks_for_duration(question_clause)
                && source_question_contains_anaphoric_reference(question_clause)
                && has_explicit_duration(assertion_body)
                && (clause_is_supported(question_clause)
                    || source_question_shares_personal_pronoun(question_clause, assertion_body)
                        && source_question_duration_topic_is_grounded(
                            question_clause,
                            query,
                            assertion_body,
                            subject_terms,
                        ))
        })
    {
        return true;
    }
    if source_question_clauses(question_body)
        .into_iter()
        .any(clause_is_supported)
    {
        return true;
    }

    // Anaphoric questions such as "Is this your first one?" can be grounded
    // by a preceding clause that names the object. Other preamble clauses do
    // not qualify a source answer to a different question.
    source_question_contains_anaphoric_reference(question) && clause_is_supported(question_body)
}

pub(in crate::memory::retrieval) fn anaphoric_response_asserts_requested_acquisition(
    query: &str,
    question: &str,
    response: &str,
) -> bool {
    let query_evidence = super::super::admission::build_query_evidence(
        Some(query),
        Vec::new(),
        &[],
        &super::super::query_mode::QueryFlags::default(),
    );
    super::super::admission::query_requests_acquisition(&query_evidence)
        && source_question_references_acquisition(question)
        && super::super::admission::content_asserts_acquisition(source_assertion_text(response))
}

fn source_question_references_acquisition(question: &str) -> bool {
    let body = source_assertion_text(question)
        .split_once(':')
        .map_or(source_assertion_text(question), |(_, body)| body);
    body.split(|character: char| !character.is_alphabetic())
        .filter(|term| !term.is_empty())
        .map(str::to_ascii_lowercase)
        .any(|term| {
            matches!(
                term.as_str(),
                "acquire"
                    | "acquired"
                    | "acquiring"
                    | "buy"
                    | "buys"
                    | "bought"
                    | "buying"
                    | "get"
                    | "gets"
                    | "got"
                    | "obtain"
                    | "obtains"
                    | "obtained"
                    | "obtaining"
                    | "own"
                    | "owns"
                    | "owned"
                    | "owning"
                    | "purchase"
                    | "purchases"
                    | "purchased"
                    | "purchasing"
            )
        })
}

pub(in crate::memory::retrieval) fn source_context_is_related_support(
    query: &str,
    answer: &str,
    support: &str,
) -> bool {
    let query_overlap = source_context_query_overlap(query, support);
    let temporal_query = same_specific_interrogative(query, "When did the event happen?");
    let answer_text = source_assertion_text(answer).to_ascii_lowercase();
    let has_duration_answer = has_explicit_duration(answer);
    let query_has_explicit_date = query
        .split_whitespace()
        .any(|token| token.chars().any(char::is_numeric));
    let assertion_terms = |content: &str| {
        let body = source_assertion_text(content)
            .split_once(':')
            .map_or(source_assertion_text(content), |(_, body)| body);
        crate::shared::search::search_query_terms(body)
            .into_iter()
            .map(|term| canonical_question_term(&term))
            .filter(|term| term.len() >= 4)
            .collect::<HashSet<_>>()
    };
    let answer_terms = assertion_terms(answer);
    let support_terms = assertion_terms(support);
    if source_context_explains_requested_transition(
        query,
        answer,
        support,
        &answer_terms,
        &support_terms,
    ) {
        return true;
    }
    if source_context_has_explicit_additive_link_with_terms(
        query,
        answer,
        support,
        &answer_terms,
        &support_terms,
    ) {
        return true;
    }

    let answer_has_anaphor = answer_text
        .split(|character: char| !character.is_alphabetic())
        .any(|term| {
            matches!(
                term,
                "it" | "its"
                    | "they"
                    | "them"
                    | "their"
                    | "he"
                    | "him"
                    | "his"
                    | "she"
                    | "her"
                    | "this"
                    | "these"
                    | "those"
                    | "one"
                    | "ones"
                    | "other"
                    | "another"
            )
        });
    let specific_query_link = query_overlap >= 2
        || ((temporal_query && has_duration_answer) || query_has_explicit_date)
            && query_overlap > 0;
    answer_has_anaphor && specific_query_link
}

pub(in crate::memory::retrieval) fn source_context_supports_requested_transition(
    query: &str,
    answer: &str,
    support: &str,
) -> bool {
    let assertion_terms = |content: &str| {
        let body = source_assertion_text(content)
            .split_once(':')
            .map_or(source_assertion_text(content), |(_, body)| body);
        crate::shared::search::search_query_terms(body)
            .into_iter()
            .map(|term| canonical_question_term(&term))
            .filter(|term| term.len() >= 4)
            .collect::<HashSet<_>>()
    };
    source_context_explains_requested_transition(
        query,
        answer,
        support,
        &assertion_terms(answer),
        &assertion_terms(support),
    )
}

pub(in crate::memory::retrieval) fn source_context_has_explicit_additive_link(
    query: &str,
    answer: &str,
    support: &str,
) -> bool {
    let terms = |content: &str| {
        let body = source_assertion_text(content)
            .split_once(':')
            .map_or(source_assertion_text(content), |(_, body)| body);
        crate::shared::search::search_query_terms(body)
            .into_iter()
            .map(|term| canonical_question_term(&term))
            .filter(|term| term.len() >= 4)
            .collect::<HashSet<_>>()
    };
    let answer_terms = terms(answer);
    let support_terms = terms(support);
    source_context_has_explicit_additive_link_with_terms(
        query,
        answer,
        support,
        &answer_terms,
        &support_terms,
    )
}

fn source_context_has_explicit_additive_link_with_terms(
    query: &str,
    answer: &str,
    support: &str,
    answer_terms: &HashSet<String>,
    support_terms: &HashSet<String>,
) -> bool {
    let query_terms = question_focus_terms(query, &[]);
    let shares_answer_topic = answer_terms
        .intersection(support_terms)
        .any(|term| term.len() >= 5 && !query_terms.contains(term));
    let answer_text = source_assertion_text(answer).to_ascii_lowercase();
    let answer_words = answer_text
        .split(|character: char| !character.is_alphabetic())
        .filter(|word| !word.is_empty())
        .collect::<HashSet<_>>();
    let answer_marks_additive_link = [
        "also",
        "too",
        "second",
        "another",
        "likewise",
        "similarly",
        "both",
    ]
    .iter()
    .any(|word| answer_words.contains(word))
        || ["same here", "as well", "me too"]
            .iter()
            .any(|phrase| answer_text.contains(phrase));

    shares_answer_topic
        && (answer_marks_additive_link
            || source_context_has_old_current_contrast(
                answer,
                support,
                answer_terms,
                support_terms,
            ))
}

fn source_context_explains_requested_transition(
    query: &str,
    answer: &str,
    support: &str,
    answer_terms: &HashSet<String>,
    support_terms: &HashSet<String>,
) -> bool {
    let terms = |text: &str| {
        text.split(|character: char| !character.is_alphanumeric())
            .filter(|term| !term.is_empty())
            .map(str::to_ascii_lowercase)
            .collect::<HashSet<_>>()
    };
    let query_terms = terms(query);
    let requests_transition = ["after", "before", "following", "since", "then"]
        .iter()
        .any(|term| query_terms.contains(*term));
    requests_transition
        && source_context_has_old_current_contrast(answer, support, answer_terms, support_terms)
}

fn source_context_has_old_current_contrast(
    answer: &str,
    support: &str,
    answer_terms: &HashSet<String>,
    support_terms: &HashSet<String>,
) -> bool {
    let terms = |text: &str| {
        text.split(|character: char| !character.is_alphanumeric())
            .filter(|term| !term.is_empty())
            .map(str::to_ascii_lowercase)
            .collect::<HashSet<_>>()
    };
    let answer_words = terms(answer);
    let support_words = terms(support);
    let old_markers = ["old", "previous", "former", "earlier"];
    let current_markers = ["new", "current", "latest", "replacement", "now"];
    let contrasts_old_and_current = old_markers.iter().any(|term| support_words.contains(*term))
        && current_markers
            .iter()
            .any(|term| answer_words.contains(*term))
        || current_markers
            .iter()
            .any(|term| support_words.contains(*term))
            && old_markers.iter().any(|term| answer_words.contains(*term));
    let shares_specific_subject = answer_terms
        .intersection(support_terms)
        .any(|term| term.len() >= 4);

    contrasts_old_and_current && shares_specific_subject
}

pub(in crate::memory::retrieval) fn source_context_is_travel_event_antecedent(
    query: &str,
    source_question: &str,
    antecedent: &str,
) -> bool {
    if !same_specific_interrogative(query, "Where did they go?") {
        return false;
    }
    let question_body = source_assertion_text(source_question)
        .split_once(':')
        .map_or(source_assertion_text(source_question), |(_, body)| body);
    if !source_question_clauses(question_body)
        .into_iter()
        .any(|clause| same_specific_interrogative(query, clause))
    {
        return false;
    }

    let query_terms = question_focus_terms(query, &[]);
    let antecedent_terms = question_focus_terms(antecedent, &[]);
    if query_terms.contains("family") && !antecedent_terms.contains("family") {
        return false;
    }
    [
        "getaway", "holiday", "journey", "roadtrip", "tour", "travel", "trip", "vacation",
    ]
    .iter()
    .any(|term| antecedent_terms.contains(*term))
}
