//! Indexed lexical predicates for strict and descriptive observation search.

use crate::memory::api::IdentityEvidence;
use crate::memory::retrieval::{
    DOUBLE_QUOTES, PreviewTerms, WORD_HYPHENS, has_ascii_digit, observation_literal_pattern,
    trim_observation_term,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

// The index treats a straight double quote as a term, even if it occurs
// elsewhere in the source. Only discard unambiguous pairs around whole
// words. Keep the original query for literal guards and relaxation policy.
fn paired_prose_quotes(query: &str) -> bool {
    let mut quotes = query.match_indices('"');
    let mut paired = false;
    while let Some((open, _)) = quotes.next() {
        let Some((close, _)) = quotes.next() else {
            return false;
        };
        if (open != 0 && !query[..open].ends_with(char::is_whitespace))
            || (close + 1 != query.len() && !query[close + 1..].starts_with(char::is_whitespace))
            || !query[open + 1..close].contains(char::is_alphanumeric)
        {
            return false;
        }
        paired = true;
    }
    paired
}

/// Index punctuation can be grouped with surrounding prose (for example
/// the percent sign in "45%."). Use alphanumeric terms to find candidates
/// for numeric tokens. The separate literal predicate enforces the entire
/// spelling before LIMIT, including signs, units and internal punctuation.
pub(super) fn observation_fts_query(query: &str) -> std::borrow::Cow<'_, str> {
    let query = query.trim_end().trim_end_matches(['?', '!', '.']);
    let omit_quotes = paired_prose_quotes(query);
    if !omit_quotes && !query.contains(WORD_HYPHENS) && !has_ascii_digit(query) {
        return std::borrow::Cow::Borrowed(query);
    }
    let mut normalized = String::with_capacity(query.len());
    for word in query.split_whitespace() {
        if !normalized.is_empty() {
            normalized.push(' ');
        }
        let numeric = has_ascii_digit(word);
        for (i, c) in word.char_indices() {
            if omit_quotes && c == '"' {
                continue;
            }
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

pub(super) fn numeric_tokens(query: &str) -> impl Iterator<Item = &str> {
    query
        .split_whitespace()
        .filter(|word| has_ascii_digit(word))
        .map(trim_observation_term)
}

// Keep the full numeric spelling, including signs, fractions and identifiers.
// The class tokenizer can split "A7" into "A" and "7". Membership in the
// index alone cannot distinguish the identifier from two unrelated words.
pub(super) fn numeric_token_patterns(query: &str) -> BTreeSet<String> {
    numeric_tokens(query)
        .map(|token| observation_literal_pattern([token]))
        .collect()
}

pub(super) struct DescriptiveQuery {
    pub(super) topic: String,
    pub(super) alias: Option<String>,
    pub(super) terms: Vec<String>,
}

// Do not split the entire source to read the first sixteen words. Seeing
// a seventeenth word proves that the prefix did not cut the sixteenth.
const OPENING: &str = "{
    LET $prefix = string::words(string::slice(content, 0, 256));
    IF array::len($prefix) > 16 {
        array::join($prefix[0..16], ' ')
    } ELSE {
        array::join(string::words(content)[0..16], ' ')
    }
}";

/// A compact strict passage is enough even when it occurs late. The
/// indexed opening also recognizes inflected forms and numeric aliases.
pub(super) fn scattered(rows: &[Value], query: &str, literal: Option<&str>) -> bool {
    if rows.iter().any(|row| row["match_score"] == true) {
        return false;
    }
    let terms = PreviewTerms::new(query);
    let alias = literal.map(PreviewTerms::new);
    rows.iter().all(|row| {
        row["content"].as_str().is_some_and(|text| {
            !terms.together(text) && !alias.as_ref().is_some_and(|a| a.together(text))
        })
    })
}

// Keep a small prefix of the explicit expansion. Do not spend more than
// one full source's text allowance on unsolicited alternatives.
pub(super) const SUPPLEMENT_LIMIT: usize = 8;

pub(super) fn bound_supplement(rows: &mut Vec<Value>) -> Result<(), crate::MemoryError> {
    let mut remaining = crate::memory::api::RecallDetail::Full.scalar_limit();
    let mut best = None;
    for (index, row) in rows.iter().enumerate() {
        let (Some(score), Some(text)) = (row["match_score"].as_u64(), row["content"].as_str())
        else {
            return Err(crate::MemoryError::Storage(
                "invalid related observation".into(),
            ));
        };
        let size = text.chars().take(remaining + 1).count();
        if index == SUPPLEMENT_LIMIT || score != *best.get_or_insert(score) || size > remaining {
            rows.truncate(index);
            break;
        }
        remaining -= size;
    }
    Ok(())
}

// Keep the analyzer bindings in the outer statement. A nested block in
// FROM turns the indexed episode search into an opaque values expression
// when the parent query also resolves the source identity.

/// Reuse each strict predicate's complete spelling, including numeric guards.
/// A broad mention in a long source still qualifies, but cannot crowd out a
/// note that brings the whole subject and its qualifiers together up front.
pub(super) fn focused_candidates(eligible: &str) -> (&'static str, String) {
    let terms = "LET $primary = search::analyze('memory_fts', $match1);
        LET $alternate = IF $match2 != NONE { search::analyze('memory_fts', $match2) };";
    let from = format!(
        "(SELECT id, episode_id, known_revision, {{
                LET $lead = {OPENING};
                LET $opening = search::analyze('memory_fts', $lead);
                RETURN ($opening CONTAINSALL $primary
                    AND array::all($guards1 ?? [], |$pattern| string::matches($lead, $pattern)))
                    OR ($alternate != NONE AND $opening CONTAINSALL $alternate
                    AND array::all($guards2 ?? [], |$pattern| string::matches($lead, $pattern)));
            }} AS focused FROM {eligible})"
    );
    (terms, from)
}

// Cap per-word projections separately from the pair predicate budget.
// Longer inputs still use all words via row-local analysis.
pub(super) const MAX_INDEXED_WORDS: usize = 16;
const MAX_PAIR_SLOTS: usize = 16;
pub(super) const PREPARE_STEMS: &str =
    "LET $stems = array::map($surface, |$term| search::analyze('memory_fts', $term)[0]);";

// Project the same match slots that participate in the index scan. A
// standalone @n@ in a nested block has no index context in SurrealDB 4.
// Intersect stems, not slots: two inflections can represent just one clue.
pub(super) fn indexed_hits(
    vars: &mut Value,
    terms: &[String],
    predicate: &mut String,
    first_slot: usize,
) -> String {
    vars["surface"] = json!(terms);
    let mut slots = Vec::new();
    let mut hits = Vec::new();
    for (i, term) in terms.iter().enumerate() {
        vars[format!("word{i}")] = json!(term);
        let slot = format!("content @{}@ $word{i}", first_slot + i);
        hits.push(format!("IF {slot} THEN $stems[{i}] END"));
        slots.push(slot);
    }
    predicate.push_str(&format!(" AND ({})", slots.join(" OR ")));
    format!("array::intersect($words, [{}])", hits.join(", "))
}

/// The index can collapse distinct words to a single stem. Remove both
/// subject spellings again after analysis so an inflection of the subject
/// cannot count as a second independent constraint. Intersect each distinct
/// descriptor once before hydrating dependencies or ranking the result.
/// A lead must also open on the topic and meet the 25% term support floor
/// used for context admission. Keep leads separate from ordinary matches.
pub(super) fn descriptive_candidates(
    vars: &mut Value,
    descriptors: &[String],
    mut predicate: String,
    eligible: impl FnOnce(&str) -> String,
) -> (String, String) {
    let mut prepare_stems = "";
    let terms = "LET $required = search::analyze('memory_fts', $topic);
            LET $other = IF $alias != NULL { search::analyze('memory_fts', $alias) };
            LET $words = array::complement(array::distinct(search::analyze('memory_fts', $terms)),
                array::concat($required, $other ?? []));";
    // The pair filter uses slots 1..=16. With up to eight descriptors
    // the grouped alternative uses at most two subjects and six group slots.
    let focused = format!(
        "{{
        LET $lead = {OPENING};
        LET $opening = search::analyze('memory_fts', $lead);
        ($opening CONTAINSALL $required OR ($other != NONE AND $opening CONTAINSALL $other))
    }}"
    );
    let projection = if descriptors.len() <= MAX_INDEXED_WORDS
        && descriptors
            .iter()
            .all(|word| word.chars().all(char::is_alphabetic))
    {
        prepare_stems = PREPARE_STEMS;
        let hits = indexed_hits(vars, descriptors, &mut predicate, MAX_PAIR_SLOTS + 1);
        format!(
            "id, episode_id,
            fts_length_v1 ?? array::len(search::analyze('memory_fts', content)) AS size,
            array::len({hits}) AS score, {focused} AS focused"
        )
    } else {
        // Keep the token stream local to each row. Compute focus outside
        // the object to keep long queries below the SQL parser depth limit.
        format!(
            "VALUE {{
            LET $tokens = search::analyze('memory_fts', content);
            LET $focus = {focused};
            RETURN {{id: id, episode_id: episode_id, size: array::len($tokens),
                score: array::len(array::intersect($words, $tokens)), focused: $focus }};
        }}"
        )
    };
    let from = eligible(&predicate);
    let from = format!(
        "(SELECT id, episode_id, score, size, focused, (score * 2 < array::len($words)) AS lead_only
            FROM (SELECT {projection} FROM {from})
            WHERE score >= 2 AND (score * 2 >= array::len($words)
                OR ($allow_leads AND focused AND score * 4 >= array::len($words))))"
    );
    (format!("{prepare_stems} {terms}"), from)
}

/// Bind the two possible spellings independently. A numeric alias must not
/// restrict canonical-name matches, or occupy their slots before LIMIT.
// Slot zero is reserved for clues. Ordinary predicates start at one.
pub(super) fn strict_hints(vars: &mut Value, text: &str) -> String {
    vars["match0"] = json!(observation_fts_query(text));
    guarded(
        vars,
        0,
        "content @0@ $match0".into(),
        numeric_token_patterns(text),
    )
}

fn guarded(vars: &mut Value, index: usize, matches: String, patterns: BTreeSet<String>) -> String {
    if patterns.is_empty() {
        return matches;
    }
    vars[format!("guards{index}")] = json!(patterns);
    format!(
        "({matches} AND array::all($guards{index}, |$pattern| string::matches(content, $pattern)))"
    )
}

/// The class tokenizer gives at most one stem per alphabetic term.
/// Two different term positions differ in at least one bit. For each bit,
/// intersect the postings for its two groups, then union the intersections.
/// This needs logarithmically many predicates instead of all word pairs.
/// The analyzer still checks distinct stems on the surviving rows.
pub(super) fn two_term_candidates(
    vars: &mut Value,
    terms: &[String],
    mut slot: usize,
) -> (String, usize) {
    let mut clauses = Vec::new();
    for bit in 0..terms.len().next_power_of_two().ilog2() {
        let mut groups = [Vec::new(), Vec::new()];
        for (index, word) in terms.iter().enumerate() {
            groups[(index >> bit) & 1].push(word.as_str());
        }
        let [left, right] = groups.map(|group| {
            let index = slot;
            slot += 1;
            vars[format!("group{index}")] = json!(group.join(" "));
            format!("content @{index},OR@ $group{index}")
        });
        clauses.push(format!("({left} AND {right})"));
    }
    (format!("({})", clauses.join(" OR ")), slot)
}

pub(super) fn predicate(
    vars: &mut Value,
    query: &str,
    literal: Option<&str>,
    alternate_word: Option<&str>,
    description: Option<&DescriptiveQuery>,
) -> String {
    // A small union of exact pairs is selective. Above that budget,
    // intersect descriptor groups once across both subject spellings.
    let spellings = if literal.is_some() { 2 } else { 1 };
    let alphabetic = description.filter(|d| {
        d.terms
            .iter()
            .all(|word| word.chars().all(char::is_alphabetic))
    });
    let paired = alphabetic.filter(|d| {
        let n = d.terms.len();
        n.saturating_mul(n.saturating_sub(1)) / 2 <= MAX_PAIR_SLOTS / spellings
    });
    let mut index = 0;
    let mut branch = |full: &str, topic: Option<&str>, word: Option<&str>| {
        let mut bind = |text: &str| {
            index += 1;
            vars[format!("match{index}")] = json!(text);
            format!("content @{index}@ $match{index}")
        };
        let matches = match (paired, topic) {
            (Some(d), Some(topic)) => {
                let mut clauses = Vec::new();
                for (i, term) in d.terms.iter().enumerate() {
                    for other in &d.terms[..i] {
                        clauses.push(bind(&format!("{topic} {term} {other}")));
                    }
                }
                format!("({})", clauses.join(" OR "))
            }
            (_, Some(topic)) => bind(topic),
            _ => bind(&observation_fts_query(full)),
        };
        let mut patterns = numeric_token_patterns(full);
        patterns.extend(word.map(str::to_owned));
        guarded(vars, index, matches, patterns)
    };
    let named = branch(query, description.map(|d| d.topic.as_str()), None);
    let subject = if let Some(alias) = literal {
        let other = branch(
            alias,
            description.and_then(|d| d.alias.as_deref()),
            alternate_word,
        );
        format!("({named} OR {other})")
    } else {
        named
    };
    if let Some(d) = alphabetic
        && paired.is_none()
    {
        let (groups, _) = two_term_candidates(vars, &d.terms, index + 1);
        format!("({subject} AND {groups})")
    } else {
        subject
    }
}

pub(super) fn negation(word: &str) -> bool {
    matches!(
        word,
        "no" | "not" | "never" | "without" | "except" | "не" | "нет" | "без" | "кроме" | "никогда"
    )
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

    if query.contains(DOUBLE_QUOTES) {
        return None;
    }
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
        if has_ascii_digit(token)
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
        if !word.chars().all(char::is_alphabetic) || negation(word) {
            return None;
        }
    }
    let mut terms = unique_query_terms(&search_surface_terms(&text));
    terms.retain(|term| !required.contains(term) && !has_ascii_digit(term));
    if terms.len() < 3 {
        return None;
    }
    Some(DescriptiveQuery {
        topic: observation_fts_query(&topic).into_owned(),
        alias: alias.map(|s| observation_fts_query(s).into_owned()),
        terms,
    })
}
