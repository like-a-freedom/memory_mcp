use super::QueryEvidence;
use super::references::strip_url_tokens;
use crate::shared::search::search_query_terms;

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
pub(super) const SALE_TERMS: &[&str] = &["sale", "sell", "selling", "sells", "sold"];
pub(super) fn content_asserts_requested_calendar_acquisition(
    query: &QueryEvidence,
    content: &str,
) -> bool {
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
                && super::super::temporal::month_number(term).is_none()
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

pub(in crate::memory::retrieval) fn query_requests_acquisition(query: &QueryEvidence) -> bool {
    query.requests_acquisition
        || query
            .content_terms
            .iter()
            .any(|term| ACQUISITION_INTENT_TERMS.contains(&term.as_str()))
}

pub(super) fn query_text_requests_acquisition(query: &str) -> bool {
    query
        .split(|character: char| !character.is_alphabetic())
        .filter(|term| !term.is_empty())
        .any(|term| ACQUISITION_INTENT_TERMS.contains(&term.to_ascii_lowercase().as_str()))
}

pub(super) fn content_asserts_calendar_acquisition(content: &str) -> bool {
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

pub(in crate::memory::retrieval) fn content_asserts_acquisition(content: &str) -> bool {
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
