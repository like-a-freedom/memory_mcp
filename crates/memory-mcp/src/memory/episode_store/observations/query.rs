//! Indexed lexical predicates for strict and descriptive observation search.

use crate::memory::api::IdentityEvidence;
use crate::memory::retrieval::{WORD_HYPHENS, trim_observation_term};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Index punctuation can be grouped with surrounding prose (for example
/// the percent sign in "45%."). Use alphanumeric terms to find candidates
/// for numeric tokens. The separate literal predicate enforces the entire
/// spelling before LIMIT, including signs, units and internal punctuation.
fn observation_fts_query(query: &str) -> std::borrow::Cow<'_, str> {
    let query = query.trim_end().trim_end_matches(['?', '!', '.']);
    if !query.contains(WORD_HYPHENS) && !query.bytes().any(|b| b.is_ascii_digit()) {
        return std::borrow::Cow::Borrowed(query);
    }
    let mut normalized = String::with_capacity(query.len());
    for word in query.split_whitespace() {
        if !normalized.is_empty() {
            normalized.push(' ');
        }
        let numeric = word.bytes().any(|b| b.is_ascii_digit());
        for (i, c) in word.char_indices() {
            let separates_words = WORD_HYPHENS.contains(&c)
                && word[..i].ends_with(char::is_alphabetic)
                && word[i + c.len_utf8()..].starts_with(char::is_alphabetic);
            normalized.push(if separates_words || (numeric && !c.is_alphanumeric()) {
                ' '
            } else {
                c
            });
        }
    }
    std::borrow::Cow::Owned(normalized)
}

// Keep the full numeric spelling, including signs, fractions and identifiers.
// The class tokenizer can split "A7" into "A" and "7". Membership in the
// index alone cannot distinguish the identifier from two unrelated words.
fn numeric_token_patterns(query: &str) -> BTreeSet<String> {
    // Whitespace, brackets and quotes delimit a token. Sentence punctuation
    // may trail it, while internal separators belong to the value itself.
    const LEFT: &str = r#"(?i)(?:^|[\s\p{Ps}\p{Pi}"'\x60])"#;
    const RIGHT: &str = r#"[.,:;!?]*(?:$|[\s\p{Pe}\p{Pf}"'\x60])"#;
    query
        .split_whitespace()
        .filter(|word| word.bytes().any(|b| b.is_ascii_digit()))
        .map(|word| {
            let token = trim_observation_term(word);
            format!("{LEFT}{}{RIGHT}", regex::escape(token))
        })
        .collect()
}

pub(super) struct DescriptiveQuery {
    pub(super) topic: String,
    pub(super) alias: Option<String>,
    pub(super) terms: Vec<String>,
}

pub(super) const OPENING: &str = "array::join(string::words(content)[0..16], ' ')";

/// Reuse each strict predicate's complete spelling, including numeric guards.
/// A broad mention in a long source still qualifies, but cannot crowd out a
/// note that brings the whole subject and its qualifiers together up front.
pub(super) fn focused_candidates(eligible: &str) -> String {
    format!(
        "({{ LET $primary = search::analyze('memory_fts', $match1);
            LET $alternate = IF $match2 != NONE {{ search::analyze('memory_fts', $match2) }};
            (SELECT id, episode_id, known_revision, {{
                LET $lead = {OPENING};
                LET $opening = search::analyze('memory_fts', $lead);
                RETURN ($opening CONTAINSALL $primary
                    AND array::all($numbers1 ?? [], |$pattern| string::matches($lead, $pattern)))
                    OR ($alternate != NONE AND $opening CONTAINSALL $alternate
                    AND array::all($numbers2 ?? [], |$pattern| string::matches($lead, $pattern)));
            }} AS focused FROM {eligible}); }})"
    )
}

/// Bind the two possible spellings independently. A numeric alias must not
/// restrict canonical-name matches, or occupy their slots before LIMIT.
pub(super) fn predicate(
    vars: &mut Value,
    query: &str,
    literal: Option<&str>,
    description: Option<&DescriptiveQuery>,
) -> String {
    const MAX_TERMS: usize = 8;
    let mut index = 0;
    let mut branch = |full: &str, topic: Option<&str>| {
        let mut bind = |text: &str| {
            index += 1;
            vars[format!("match{index}")] = json!(text);
            format!("content @{index}@ $match{index}")
        };
        let matches = match (description, topic) {
            // Every eligible record has the topic and at least one descriptor.
            // Intersect postings, falling back to a topic scan for long inputs.
            (Some(d), Some(topic)) if d.terms.len() <= MAX_TERMS => {
                let clauses = d
                    .terms
                    .iter()
                    .map(|term| bind(&format!("{topic} {term}")))
                    .collect::<Vec<_>>();
                format!("({})", clauses.join(" OR "))
            }
            (_, Some(topic)) => bind(topic),
            _ => bind(&observation_fts_query(full)),
        };
        let patterns = numeric_token_patterns(full);
        if patterns.is_empty() {
            return matches;
        }
        vars[format!("numbers{index}")] = json!(patterns);
        format!(
            "({matches} AND array::all($numbers{index}, |$pattern| string::matches(content, $pattern)))"
        )
    };
    let named = branch(query, description.map(|d| d.topic.as_str()));
    if let Some(alias) = literal {
        let other = branch(alias, description.and_then(|d| d.alias.as_deref()));
        format!("({named} OR {other})")
    } else {
        named
    }
}

/// Keep the resolved leading name (including a multi-word alias) intact.
/// For unbound searches the first word is the required topic. Never relax
/// quoted text or negation. Words containing digits must match literally
/// and cannot contribute to the optional descriptor threshold.
pub(super) fn descriptive_query(
    query: &str,
    binding: Option<&IdentityEvidence>,
    literal: Option<&str>,
) -> Option<DescriptiveQuery> {
    use crate::knowledge::entity_resolution::normalize_entity_name;
    use crate::shared::search::{search_surface_terms, unique_query_terms};

    let query = query.trim();
    let topic = match binding {
        Some(identity) => normalize_entity_name(&identity.name),
        None => query.split_whitespace().next()?.to_owned(),
    };
    let suffix = query.strip_prefix(&topic)?;
    let alias = match literal {
        Some(text) => Some(text.strip_suffix(suffix)?.trim()),
        None => None,
    };
    let mut required = search_surface_terms(&topic);
    if required.is_empty() || alias == Some("") {
        return None;
    }
    if let Some(name) = alias {
        required.extend(search_surface_terms(name));
    }
    // Exclude whole literals before FTS splits punctuation into separate
    // words. The SQL predicate still requires each original spelling.
    let mut descriptors = Vec::new();
    for token in suffix.trim_end_matches(['?', '!', '.']).split_whitespace() {
        if token.bytes().any(|b| b.is_ascii_digit())
            && token
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '+' | '.' | '/' | '_' | ':'))
        {
            continue;
        }
        descriptors.push(token);
    }
    let text = observation_fts_query(&descriptors.join(" ")).to_lowercase();
    for word in text.split_whitespace() {
        if !word.chars().all(char::is_alphabetic)
            || matches!(
                word,
                "no" | "not"
                    | "never"
                    | "without"
                    | "except"
                    | "не"
                    | "нет"
                    | "без"
                    | "кроме"
                    | "никогда"
            )
        {
            return None;
        }
    }
    let mut terms = unique_query_terms(&search_surface_terms(&text));
    terms.retain(|term| !required.contains(term) && !term.bytes().any(|b| b.is_ascii_digit()));
    if terms.len() < 3 {
        return None;
    }
    Some(DescriptiveQuery {
        topic: observation_fts_query(&topic).into_owned(),
        alias: alias.map(|s| observation_fts_query(s).into_owned()),
        terms,
    })
}
