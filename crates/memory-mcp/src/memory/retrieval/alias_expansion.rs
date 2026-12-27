//! Alias expansion for query broadening.

use std::collections::HashSet;

use serde_json::Value;

use super::query_mode::query_phrase_candidates;
use crate::memory::api::{IdentityEvidence, ObservationSearch, SubjectMatch};

pub(in crate::memory) struct ObservationQuery {
    pub(super) effective: String,
    pub(super) literal: Option<String>,
    pub(in crate::memory) subject: SubjectMatch,
}

/// Resolve direct names before interpreting a question. Within each form the
/// longest declared name wins. Do one scoped lookup, including on continuation.
pub(in crate::memory) async fn observation_subject(
    search: &(impl ObservationSearch + ?Sized),
    tags: &[String],
    query: &str,
) -> Result<ObservationQuery, crate::MemoryError> {
    use crate::knowledge::entity_resolution::normalize_entity_name;

    let question =
        profile_body(query.trim()).or_else(|| super::query_mode::observation_question_body(query));
    let topic = question.and_then(|body| {
        let (word, rest) = body.split_once(char::is_whitespace)?;
        let prefix = word.to_ascii_lowercase();
        let mut opening = query.split_whitespace();
        let quantity = matches!(prefix.as_str(), "many" | "much")
            && opening.next()?.eq_ignore_ascii_case("how")
            && opening.next()? == word;
        (quantity || matches!(prefix.as_str(), "a" | "an" | "the")).then(|| rest.trim_start())
    });
    let mut forms = [Some(query), question, topic]
        .into_iter()
        .flatten()
        .map(|raw| {
            let (subject, quoted_name) = subject_parts(raw);
            let lookup = quoted_name.as_deref().map(normalize_entity_name);
            (raw, normalize_entity_name(&subject), lookup)
        })
        .filter(|(_, form, _)| !form.is_empty())
        .collect::<Vec<_>>();
    forms.dedup_by(|a, b| a.1 == b.1 && a.2 == b.2);
    fn prefixes(form: &str) -> impl Iterator<Item = &str> {
        std::iter::once(form).chain(form.rmatch_indices(' ').map(|(i, _)| &form[..i]))
    }
    let keys = forms
        .iter()
        .flat_map(|(_, form, quoted)| prefixes(quoted.as_deref().unwrap_or(form)))
        .collect::<Vec<_>>();
    let mut bindings = if keys.is_empty() {
        Vec::new()
    } else {
        search.lookup_identities(&keys, tags).await?
    };
    if bindings.is_empty() {
        let keywords = topic.or(question).filter(|body| {
            body.bytes().any(|b| b.is_ascii_digit())
                || crate::shared::search::has_search_query_terms(body)
        });
        return Ok(ObservationQuery {
            effective: keywords.unwrap_or(query).to_owned(),
            literal: None,
            subject: SubjectMatch::Unbound,
        });
    }
    let matches = |binding: &IdentityEvidence, key: &str| {
        std::iter::once(&binding.name)
            .chain(&binding.aliases)
            .any(|value| normalize_entity_name(value) == key)
    };
    let Some((raw, form, key)) = forms.iter().find_map(|(raw, form, quoted)| {
        prefixes(quoted.as_deref().unwrap_or(form))
            .find(|key| bindings.iter().any(|b| matches(b, key)))
            .map(|key| (*raw, form, key))
    }) else {
        return Err(crate::MemoryError::Storage(
            "inconsistent identity lookup".into(),
        ));
    };
    bindings.retain(|b| matches(b, key));
    let name = normalize_entity_name(&bindings[0].name);
    if bindings
        .iter()
        .any(|b| b.name_origin != bindings[0].name_origin || normalize_entity_name(&b.name) != name)
    {
        return Ok(ObservationQuery {
            effective: query.to_owned(),
            literal: None,
            subject: SubjectMatch::Ambiguous(bindings),
        });
    }
    // Keep the existing handling of a lone delimiter. With two or more,
    // only the original spelling tells us which marks form a pair.
    let surface = raw
        .matches(super::DOUBLE_QUOTES)
        .nth(1)
        .map(|_| super::query_mode::evidence_query_surface(raw));
    let subject = SubjectMatch::Resolved {
        matched: key.to_owned(),
        bindings,
    };
    let (opening, suffix) = if let Some(text) = surface.as_deref()
        && form != key
    {
        let Some(context) = quoted_context(text, key) else {
            // If a normalized key cuts through a single original token,
            // keep the caller's spelling instead of guessing where to split.
            return Ok(ObservationQuery {
                effective: text.to_owned(),
                literal: None,
                subject,
            });
        };
        context
    } else {
        ("", &form[key.len()..])
    };
    Ok(ObservationQuery {
        literal: (key != name).then(|| format!("{opening}{key}{suffix}")),
        effective: format!("{opening}{name}{suffix}"),
        subject,
    })
}

// Name lookup folds Unicode and trims punctuation. For a quoted search,
// replace just the matched prefix. Keep the caller's delimiters and literal
// qualifiers on both branches. A normalized byte offset cannot index raw text.
fn quoted_context<'a>(raw: &'a str, key: &str) -> Option<(&'a str, &'a str)> {
    use crate::knowledge::entity_resolution::normalize_entity_name;

    let text = profile_body(raw.trim()).unwrap_or(raw.trim());
    let (prefix, _) = text.split_once(subject_span(text))?;
    let mut suffix = &text[prefix.len()..];
    let mut remaining = key;
    loop {
        let word = suffix.trim_start();
        let (token, rest) = word.split_at(word.find(char::is_whitespace)?);
        // The closing mark belongs to the literal search, not the name.
        // Leave it in the suffix so replacement keeps the original pair.
        if let Some(close) = closing_quote(text)
            && let Some(bare) = token.strip_suffix(close)
            && normalize_entity_name(bare) == remaining
        {
            suffix = &word[bare.len()..];
            break;
        }
        let normalized = normalize_entity_name(token);
        suffix = rest;
        if remaining == normalized {
            break;
        }
        remaining = remaining.strip_prefix(&normalized)?.strip_prefix(' ')?;
    }
    // Keep what precedes a quote. Dropping a mention marker from @"name
    // would turn an embedded mark into a word boundary.
    let opening = prefix.trim_end_matches(|c| !super::DOUBLE_QUOTES.contains(&c));
    Some((opening, suffix))
}

fn profile_body(query: &str) -> Option<&str> {
    [
        "what do you know about ",
        "tell me about ",
        "profile of ",
        "everything about ",
    ]
    .iter()
    .find_map(|prefix| {
        let (start, rest) = query.split_at_checked(prefix.len())?;
        (start.eq_ignore_ascii_case(prefix) && !rest.trim().is_empty()).then(|| rest.trim())
    })
}

pub(super) fn normalized_subject(query: &str) -> String {
    subject_parts(query).0
}

// A closing quote ends the identity even when a longer stored alias
// matches the following search terms. Keep these terms in the query.
fn subject_parts(query: &str) -> (String, Option<String>) {
    let query_surface = super::query_mode::evidence_query_surface(query);
    let lowered = query_surface.trim().to_lowercase();
    let subject = profile_body(&lowered).unwrap_or(&lowered);
    let span = subject_span(subject);
    // Match a quoted leading name before any following qualifiers. A mark
    // inside a word or code is literal, as is an unmatched delimiter.
    if let Some(close) = closing_quote(subject)
        && let Some((name, suffix)) = span.split_once(close)
        && suffix.starts_with(char::is_whitespace)
    {
        return (
            crate::shared::search::normalize_text(&format!("{name}{suffix}")),
            Some(crate::shared::search::normalize_text(name)),
        );
    }
    (crate::shared::search::normalize_text(span), None)
}

fn closing_quote(text: &str) -> Option<char> {
    match text.chars().next()? {
        '"' => Some('"'),
        '«' => Some('»'),
        '“' => Some('”'),
        _ => None,
    }
}

fn subject_span(subject: &str) -> &str {
    // Outer prose punctuation can wrap a subject. Stripping every symbol
    // also removes signs and units that disambiguate a numeric constraint.
    let mut subject = super::trim_observation_term(subject);
    let numeric = |word: &str| word.bytes().any(|b| b.is_ascii_digit());
    if !subject.split_whitespace().next().is_some_and(numeric) {
        subject = subject.trim_start_matches(|c: char| !c.is_alphanumeric());
    }
    if !subject.split_whitespace().next_back().is_some_and(numeric) {
        subject = subject.trim_end_matches(|c: char| !c.is_alphanumeric());
    }
    subject
}

#[derive(serde::Serialize)]
pub(super) struct SubjectBinding {
    pub(super) entity_id: String,
    pub(super) canonical_name: String,
    pub(super) matched_name: String,
}

pub(super) struct ResolvedQuerySubjects {
    pub(super) bare_entity_ids: Vec<String>,
    pub(super) mentioned_names: Vec<String>,
    pub(super) bindings: Vec<SubjectBinding>,
}

/// Resolve exact declared names mentioned by the query. Only an entire
/// bare/profile subject enters the membership-only recall channel.
pub(super) async fn resolve_entity_subject(
    service: &crate::memory::retrieval::RetrievalContext,
    query: &str,
) -> Result<ResolvedQuerySubjects, crate::MemoryError> {
    let normalized = normalized_subject(query);
    let query_surface = super::query_mode::evidence_query_surface(query);
    let query = query_surface.as_ref();
    if normalized.is_empty() {
        return Ok(ResolvedQuerySubjects {
            bare_entity_ids: Vec::new(),
            mentioned_names: Vec::new(),
            bindings: Vec::new(),
        });
    }
    let mut lookup_names = query_phrase_candidates(query)
        .into_iter()
        .flat_map(|phrase| {
            let possessive_subject = phrase
                .split_whitespace()
                .map(|word| {
                    word.strip_suffix("'s")
                        .or_else(|| word.strip_suffix("’s"))
                        .unwrap_or(word)
                })
                .collect::<Vec<_>>()
                .join(" ");
            [
                crate::shared::search::normalize_text(&phrase),
                crate::shared::search::normalize_text(&possessive_subject),
            ]
        })
        .collect::<Vec<_>>();
    lookup_names.push(normalized.clone());
    lookup_names.sort();
    lookup_names.dedup();
    let rows = service
        .knowledge_store()
        .select_entities_batch(&lookup_names)
        .await?;
    let mut subjects = Vec::new();
    let mut mentioned = Vec::new();
    let mut bindings = Vec::new();
    for row in rows {
        let Some(object) = row.as_object() else {
            continue;
        };
        let Some(canonical) = object.get("canonical_name").and_then(Value::as_str) else {
            continue;
        };
        let names = std::iter::once(canonical)
            .chain(
                object
                    .get("aliases")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str),
            )
            .collect::<Vec<_>>();
        if names
            .iter()
            .any(|name| crate::shared::search::normalize_text(name) == normalized)
            && let Some(id) = object.get("entity_id").and_then(Value::as_str)
        {
            subjects.push(id.to_owned());
        }
        for name in names
            .into_iter()
            .filter(|name| lookup_names.contains(&crate::shared::search::normalize_text(name)))
        {
            mentioned.push(name.to_owned());
            if let Some(id) = object.get("entity_id").and_then(Value::as_str) {
                bindings.push(SubjectBinding {
                    entity_id: id.to_owned(),
                    canonical_name: canonical.to_owned(),
                    matched_name: name.to_owned(),
                });
            }
        }
    }
    subjects.sort();
    subjects.dedup();
    mentioned.sort();
    mentioned.dedup();
    Ok(ResolvedQuerySubjects {
        bare_entity_ids: subjects,
        mentioned_names: mentioned,
        bindings,
    })
}

/// Expands a search query with entity aliases for broader recall.
///
/// Looks up entities whose canonical names appear in the query,
/// and returns additional query terms derived from their aliases.
pub(crate) async fn expand_query_with_aliases(
    service: &crate::memory::retrieval::RetrievalContext,
    query: &str,
) -> Vec<String> {
    let terms: Vec<&str> = query.split_whitespace().collect();
    if terms.is_empty() {
        return Vec::new();
    }

    let phrase_entries = query_phrase_candidates(query)
        .into_iter()
        .filter_map(|phrase| {
            let (position, phrase_len) = {
                let phrase_terms = phrase.split_whitespace().collect::<Vec<_>>();
                let phrase_len = phrase_terms.len();
                let position = terms
                    .windows(phrase_len)
                    .position(|window| window == phrase_terms.as_slice());
                (position, phrase_len)
            };

            position.map(|start| (phrase, start, start + phrase_len))
        })
        .collect::<Vec<_>>();

    // Deduplicate normalized names for batch lookup
    let normalized_names: Vec<String> = phrase_entries
        .iter()
        .map(|(phrase, _, _)| crate::shared::search::normalize_text(phrase))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    // Single batch query instead of O(N²) individual lookups
    let entities = service
        .knowledge_store()
        .select_entities_batch(&normalized_names)
        .await
        .unwrap_or_default();

    // Build lookup map: normalized_name → aliases
    let mut entity_aliases: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    for entity in &entities {
        let Some(obj) = entity.as_object() else {
            continue;
        };
        let canonical_norm = obj
            .get("canonical_name_normalized")
            .and_then(Value::as_str)
            .map(String::from)
            .or_else(|| {
                obj.get("canonical_name")
                    .and_then(Value::as_str)
                    .map(crate::shared::search::normalize_text)
            })
            .unwrap_or_default();
        let aliases: Vec<String> =
            obj.get("aliases")
                .and_then(Value::as_array)
                .map_or_default(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect()
                });
        if !canonical_norm.is_empty() && !aliases.is_empty() {
            entity_aliases.entry(canonical_norm).or_insert(aliases);
        }
    }

    // Expand queries using matched entities
    let mut expanded = HashSet::new();
    for (phrase, start, end) in &phrase_entries {
        let normalized = crate::shared::search::normalize_text(phrase);
        if let Some(aliases) = entity_aliases.get(&normalized) {
            for alias_str in aliases {
                let mut parts: Vec<String> = terms[..*start]
                    .iter()
                    .map(|term| (*term).to_string())
                    .collect();
                parts.push(alias_str.clone());
                parts.extend(terms[*end..].iter().map(|term| (*term).to_string()));
                let alias_expanded = parts.join(" ");

                if alias_expanded != query {
                    expanded.insert(alias_expanded);
                }
            }
        }
    }

    let expanded = expanded.into_iter().collect::<Vec<_>>();
    // Analyzer equality proves equivalence for one native spelling only.
    if crate::shared::search::russian_noun_surface(query).is_some() {
        return expanded;
    }
    let query_terms = crate::shared::search::search_query_terms(query);
    let equivalent = expanded
        .iter()
        .filter(|expanded| {
            crate::shared::search::search_query_terms(expanded) == query_terms
                && crate::shared::search::russian_noun_surface(expanded).is_none()
        })
        .collect::<Vec<_>>();
    if equivalent.is_empty() {
        return expanded;
    }
    let inputs = std::iter::once(query)
        .chain(equivalent.iter().map(|query| query.as_str()))
        .collect::<Vec<_>>();
    // A missing/unsupported analyzer is an optimization miss. Keep all aliases
    // rather than guessing equivalence or discarding independent evidence.
    let Ok(streams) = service
        .knowledge_store()
        .analyze_fact_queries(&inputs)
        .await
    else {
        return expanded;
    };
    let redundant = equivalent
        .iter()
        .zip(streams.iter().skip(1))
        .filter(|(_, tokens)| !tokens.is_empty() && **tokens == streams[0])
        .map(|(query, _)| query.as_str())
        .collect::<HashSet<_>>();
    expanded
        .iter()
        .filter(|query| !redundant.contains(query.as_str()))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::expand_query_with_aliases;
    use crate::storage::DbClient;
    use serde_json::json;
    use std::sync::Arc;

    #[tokio::test]
    async fn expand_query_with_aliases_supports_multi_word_entities() {
        let db_name = format!(
            "alias_expansion_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let db_client = Arc::new(
            crate::storage::SurrealDbClient::connect_in_memory_with_namespaces(
                &db_name,
                &["org".to_string()],
                "warn",
            )
            .await
            .expect("connect in memory db"),
        );
        db_client
            .apply_migrations("org")
            .await
            .expect("apply migrations");

        // Seed the multi-word entity the mock used to return from `select_entities_batch`.
        db_client
            .create(
                "entity:alice_smith",
                json!({
                    "entity_id": "entity:alice_smith",
                    "entity_type": "person",
                    "canonical_name": "Alice Smith",
                    "canonical_name_normalized": "alice smith",
                    "aliases": ["alice s."],
                }),
                "org",
                crate::knowledge::queries::ENTITY_TEMPORAL_FIELDS,
            )
            .await
            .expect("seed entity");

        let service = crate::service::MemoryService::new(
            db_client,
            "org".to_string(),
            "warn".to_string(),
            50,
            100,
        )
        .expect("service");

        let retrieval = crate::memory::retrieval_deps::AssembleContextDeps::from(&service);
        let expanded = expand_query_with_aliases(&retrieval, "alice smith atlas").await;

        assert!(
            expanded.iter().any(|query| query == "alice s. atlas"),
            "multi-word entity alias should expand the full phrase, got: {expanded:?}"
        );
    }
}
