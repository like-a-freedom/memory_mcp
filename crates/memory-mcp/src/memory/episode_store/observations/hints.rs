//! Search for leads on a topic. All results are explicitly partial.

use std::collections::{BTreeMap, BTreeSet};

use super::{IdentityEvidence, Value, json, query};
use crate::knowledge::entity_resolution::normalize_entity_name;
use crate::memory::retrieval::{has_ascii_digit, observation_literal_pattern};
use crate::shared::search::{search_surface_terms, unique_query_terms};

pub(super) enum Search<'a> {
    Topic(&'a str),
    Required {
        predicate: &'a str,
        terms: &'a str,
    },
    Named {
        text: &'a str,
        identity: &'a IdentityEvidence,
        literal: Option<&'a str>,
    },
}

/// Restrict the full-text search to the supplied query or the resolved
/// leading name. Only the remaining text may contribute topical support.
fn split_binding<'a>(vars: &mut Value, search: Search<'a>) -> Option<(Option<String>, &'a str)> {
    match search {
        Search::Topic(text) => Some((None, text)),
        Search::Required { predicate, terms } => Some((Some(predicate.to_owned()), terms)),
        Search::Named {
            text,
            identity,
            literal,
        } => {
            let name = normalize_entity_name(&identity.name);
            let suffix = text.strip_prefix(&name)?;
            let alias = literal.and_then(|s| s.strip_suffix(suffix)).map(str::trim);
            let predicate = query::predicate(vars, &name, alias, None, None);
            Some((Some(predicate), suffix))
        }
    }
}

fn topic_terms(vars: &mut Value, text: &str) -> Option<Vec<String>> {
    // Dropping a negation or part of a quoted condition can reverse
    // the request. Keep the ordinary all-terms match in these cases.
    if text.contains(['"', '«', '»', '“', '”'])
        || text
            .to_lowercase()
            .split(|c: char| !c.is_alphabetic() && c != '\'' && c != '’')
            .any(|word| query::negation(word) || word.ends_with("n't") || word.ends_with("n’t"))
    {
        return None;
    }
    // Keep a digit-bearing spelling intact before lexical normalization.
    // Otherwise the two word fragments in a single code can qualify a
    // record containing a different code, or even unrelated prose.
    // Keep word order for phrase matching. Removing a repeated word,
    // binding or literal before taking pairs would invent new neighbours.
    let tokens = text.split_whitespace().collect::<Vec<_>>();
    let runs = tokens
        .split(|word| has_ascii_digit(word))
        .filter(|run| !run.is_empty())
        .map(|run| run.join(" "))
        .collect::<Vec<_>>();
    let terms = unique_query_terms(&search_surface_terms(&runs.join(" ")))
        .into_iter()
        .filter(|term| term.chars().all(char::is_alphabetic))
        .collect::<Vec<_>>();
    vars["hint_runs"] = json!(runs);
    (!terms.is_empty()).then_some(terms)
}

/// The class tokenizer gives at most one stem per alphabetic term.
/// Two different term positions differ in at least one bit. For each bit,
/// intersect the postings for its two groups, then union the intersections.
/// This needs logarithmically many predicates instead of all word pairs.
/// The analyzer still checks distinct stems on the surviving rows.
fn two_term_candidates(vars: &mut Value, terms: &[String]) -> (String, usize) {
    let mut clauses = Vec::new();
    let mut slot = 0;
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

// A period applies to observation time. Independent written values
// (e.g. a reference number) remain useful even within that period.
fn period_match(vars: &mut Value, text: &str) -> &'static str {
    if let Some((from, before)) = crate::memory::retrieval::observation_period_hint(text) {
        vars["hint_from"] = json!(from);
        vars["hint_before"] = json!(before);
        "(t_ref IS NOT NONE AND t_ref IS NOT NULL AND t_ref >= type::datetime($hint_from)
            AND t_ref < type::datetime($hint_before))"
    } else {
        "false"
    }
}

// These fragments are expressions in the per-row projection. A nested
// RETURN would exit that projection before assembling the candidate.
/// Every exact numeric spelling contains a complete run of ASCII digits.
/// Only test patterns whose run occurs in the source. Pick the longest run
/// to avoid checking a long list of unrelated identifiers for each row.
fn literal_matches(vars: &mut Value, values: &BTreeSet<String>) -> &'static str {
    if values.is_empty() {
        return "[]";
    }
    let mut by_number = BTreeMap::<_, Vec<Value>>::new();
    for spelling in values {
        if let Some(number) = spelling
            .split(|c: char| !c.is_ascii_digit())
            .max_by_key(|s| s.len())
        {
            let pattern = observation_literal_pattern([spelling.as_str()]);
            by_number
                .entry(number)
                .or_default()
                .push(json!({ "spelling": spelling, "pattern": pattern }));
        }
    }
    vars["hint_numbers"] = json!(by_number.keys().collect::<Vec<_>>());
    vars["hint_literals"] = json!(by_number);
    r#"{
        LET $source = string::lowercase(content);
        LET $numbers = array::intersect($hint_numbers, string::words(string::replace($source, /[^0-9]+/, ' ')));
        LET $possible = array::flatten(array::map($numbers, |$n| $hint_literals[$n]));
        array::filter($possible, |$entry| string::contains($source, $entry.spelling)
            AND string::matches($source, $entry.pattern)).spelling
    }"#
}

// A code such as NORTH-A1 can contain the very word intended to
// corroborate it. Only if the stems overlap, check which words occur
// outside the matched codes. Keep the original text for length and scoring.
// A match consumes both delimiters. Preserve a space for each neighbour
// so a second pass can mask every skipped code in a run such as A1 A1 A1 A1.
const INDEPENDENT_WORD_HITS: &str = "{
    LET $hits = array::intersect($words, $tokens);
    IF array::intersect($hits, $code_parts) = [] OR array::intersect($literals, $hint_codes) = [] {
        $hits
    } ELSE {
        LET $rest = string::replace(string::lowercase(content), $code_mask, '  ');
        LET $other = string::replace($rest, $code_mask, ' ');
        array::intersect($hits, search::analyze('memory_fts', $other))
    }
}";

// Project the same match slots that participate in the index scan. A
// standalone @n@ in a nested block has no index context in SurrealDB 4.
// Intersect stems, not slots: two inflections can represent just one clue.
fn indexed_hits(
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

/// One statement keeps identity, withdrawals and relevance on the same
/// database view. Carry only the counts and references past text matching.
pub(super) fn statement(
    vars: &mut Value,
    search: Search<'_>,
    eligible: impl FnOnce(&str) -> String,
) -> Option<String> {
    let (binding, text) = split_binding(vars, search)?;
    let mut terms = topic_terms(vars, text)?;
    vars["hints"] = json!(terms.join(" "));
    // Neither spelling of a required name nor an inflection of a
    // mandatory term supplies independent topical support.
    let required = if binding.is_some() {
        "array::concat(search::analyze('memory_fts', $match1),
            IF $match2 != NONE { search::analyze('memory_fts', $match2) } ELSE { [] })"
    } else {
        "[]"
    };
    let aligned = period_match(vars, text);
    let values = query::numeric_tokens(text)
        .map(str::to_lowercase)
        .collect::<BTreeSet<_>>();
    // A whole alphanumeric spelling can corroborate one topic word.
    // A plain number or date cannot.
    let mut codes = values
        .iter()
        .map(String::as_str)
        .filter(|value| value.chars().any(char::is_alphabetic))
        .collect::<Vec<_>>();
    // A binding changes how much evidence is required, never whether a
    // fragment of a supplied code counts as an independent word.
    let (hits, prepare_codes) = if codes.is_empty() {
        ("array::intersect($words, $tokens)", "")
    } else {
        // Prefer a complete outer spelling before any shorter alternative.
        codes.sort_unstable_by_key(|s| std::cmp::Reverse(s.len()));
        vars["hint_pattern"] = json!(observation_literal_pattern(codes.iter().copied()));
        vars["hint_codes"] = json!(codes);
        (
            INDEPENDENT_WORD_HITS,
            "LET $code_parts = search::analyze('memory_fts', array::join($hint_codes, ' '));
             LET $code_mask = <regex>$hint_pattern;",
        )
    };
    let ((mut predicate, next_slot), support, prepare_terms) = if let Some(binding) = &binding {
        (
            (format!("content @0,OR@ $hints AND {binding}"), 0),
            "array::len(hits) >= 1",
            prepare_codes,
        )
    } else if codes.is_empty() {
        if terms.len() < 2 {
            return None;
        }
        // Only the index analyzer knows when different spellings reduce
        // to one word. NULL requests the ordinary all-terms fallback.
        (
            two_term_candidates(vars, &terms),
            "array::len(hits) >= 2",
            "IF array::len($words) < 2 { RETURN [NULL]; };",
        )
    } else {
        // Every complete code contributes at least one indexed part.
        // Keep all alternatives in one position so two codes alone
        // cannot supply two clues. Verify the whole spelling below.
        terms.push(query::observation_fts_query(&codes.join(" ")).into_owned());
        (
            two_term_candidates(vars, &terms),
            "array::len(hits) >= 2 OR (array::len(hits) = 1 AND array::intersect(literals, $hint_codes) != [])",
            prepare_codes,
        )
    };
    let literals = literal_matches(vars, &values);
    vars["hint_values"] = json!(values);
    // Bound the extra match slots. Codes require independent evidence
    // outside their spelling and cannot be verified from postings alone.
    const MAX_INDEXED_WORDS: usize = 8;
    let mut prepare_stems = "";
    let projection = if binding.is_none() && terms.len() <= MAX_INDEXED_WORDS && values.is_empty() {
        prepare_stems =
            "LET $stems = array::map($surface, |$term| search::analyze('memory_fts', $term)[0]);";
        let indexed = indexed_hits(vars, &terms, &mut predicate, next_slot);
        format!(
            "id, episode_id, known_revision, {aligned} AS aligned, [] AS literals, {indexed} AS hits"
        )
    } else {
        format!(
            "VALUE {{
            LET $tokens = search::analyze('memory_fts', content);
            LET $literals = {literals};
            LET $matched = {hits};
            RETURN {{ id: id, episode_id: episode_id, known_revision: known_revision,
                aligned: {aligned}, literals: $literals, hits: $matched }};
        }}"
        )
    };
    let from = eligible(&predicate);
    let matched = format!(
        "(SELECT *, array::len(hits) + (IF aligned OR literals != [] {{ 1 }} ELSE {{ 0 }}) AS support FROM (
            SELECT {projection} FROM {from}
        ) WHERE {support})"
    );
    let pool = super::authorized_pool(
        "id, episode_id, known_revision, aligned, literals, hits, support",
        &matched,
        "derived ASC, support DESC, known_revision DESC, episode_id ASC LIMIT 512",
    );
    // Keep only compact statistics per authorized candidate. The same
    // token stream supplies length, term frequencies and adjacent pairs.
    // Point reads (including id IN $pool.id) retain full records in the
    // transaction cache. Stream the same indexed predicate instead. Only
    // records in the authorized pool may reach the analyzer or ranking.
    let statistics = format!("LET $by_id = object::from_entries(SELECT VALUE [<string>id, $this] FROM $pool);
        LET $rankable = SELECT VALUE {{
            LET $tokens = search::analyze('memory_fts', content);
            LET $row = $by_id[<string>id];
            LET $hits = $row.hits;
            LET $tf = array::map($hits, |$term| count(array::matches($tokens, $term)));
            LET $phrases = array::filter($pairs, |$p| $hits CONTAINSALL $p AND array::any(
                array::boolean_and(array::matches($tokens, $p[0]),
                    array::slice(array::matches($tokens, $p[1]), 1))));
            RETURN object::extend($row, {{stats:{{size: array::len($tokens), tf: $tf, phrases: $phrases}}}});
         }} FROM episode WHERE ({predicate}) AND $by_id[<string>id] IS NOT NONE;");
    // BM25 with k1 = 1.2 and b = 0.75. Credit each adjacent pair once.
    let rows = super::hydrate(
        "SELECT *, false AS lead_only, {
            LET $hits = hits;
            LET $tf = stats.tf;
            LET $phrases = stats.phrases;
            LET $norm = 1.2 * (0.25 + 0.75 * stats.size / $average);
            LET $phrase = math::sum(array::map($phrases, |$p|
                ($idf[array::find_index($words, $p[0])] + $idf[array::find_index($words, $p[1])]) / 2.0));
            LET $literal = math::sum(array::map(literals, |$value|
                $idf[array::find_index($features, $value)])) / $value_count;
            RETURN $phrase + $literal + (IF aligned { $context_weight } ELSE { 0 }) + math::sum(array::map($hits, |$hit, $i|
                $idf[array::find_index($words, $hit)] * 2.2 * $tf[$i] / ($tf[$i] + $norm)));
         } AS score
         FROM $rankable ORDER BY derived ASC, score DESC, known_revision DESC, episode_id ASC LIMIT $limit"
    );
    Some(format!(
        "RETURN {{ LET $words = array::complement(array::distinct(search::analyze('memory_fts', $hints)), {required});
            {prepare_terms}
            {prepare_stems}
            {pool}
            IF array::len($pool) = 0 {{ RETURN []; }};
            LET $pairs = array::filter(array::distinct(array::flatten(array::map(
                $hint_runs, |$run| array::windows(search::analyze('memory_fts', $run), 2)
            ))), |$pair| $pair[0] != $pair[1] AND $words CONTAINSALL $pair);
            {statistics}
            LET $average = math::mean($rankable.stats.size);
            LET $context_weight = math::ln((array::len($pool) + 1.0) / (count($pool.aligned) + 0.5));
            LET $value_count = math::max([1, array::len($hint_values)]);
            LET $features = array::concat($words, array::distinct(array::flatten($pool.literals)));
            LET $all = array::flatten(array::concat($pool.hits, $pool.literals));
            LET $idf = array::map($features, |$term| math::ln((array::len($pool) + 1.0) /
                (count(array::matches($all, $term)) + 0.5)));
            {rows}
        }}"
    ))
}
