use super::{QueryEvidence, content_topic_matches, has_sufficient_term_support, unique_terms};
use crate::shared::search::search_query_terms;
use std::collections::HashSet;

pub(super) fn is_literal_reference_recall_request(query: &QueryEvidence) -> bool {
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

pub(super) fn candidate_conflicts_with_query_reference(
    query: &QueryEvidence,
    content: &str,
) -> bool {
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

pub(super) fn strip_url_tokens(raw: &str) -> String {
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

pub(super) fn strip_project_scope(raw: &str) -> (String, Option<String>) {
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

pub(super) fn extract_qualified_references(raw: &str) -> Vec<String> {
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

pub(super) fn extract_url_references(raw: &str) -> Vec<String> {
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

pub(super) fn collapse_identifier(raw: &str) -> String {
    raw.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(super) fn reference_component_terms(raw: &str) -> HashSet<String> {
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

pub(super) fn reference_family(reference: &str) -> String {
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
pub(super) fn measurement_question_subject(raw: &str) -> Option<String> {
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
    if super::super::temporal::month_number(&normalized).is_some() {
        return false;
    }
    matches!(
        normalized.as_str(),
        "task" | "issue" | "ticket" | "req" | "requirement" | "wi" | "bug" | "case" | "pr"
    ) || word.chars().next().is_some_and(char::is_uppercase)
}
