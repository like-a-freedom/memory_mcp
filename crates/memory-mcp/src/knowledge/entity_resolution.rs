//! Fuzzy entity resolution for deduplicating entity names.
//!
//! Handles cases like "Иван Петров" vs "иван петров" vs "I. Petrov" by combining
//! exact indexed lookup, Unicode normalization, and Levenshtein similarity.

use strsim::normalized_levenshtein;
use unicode_normalization::UnicodeNormalization;

use crate::error::MemoryError;
use crate::knowledge::entity_service::EntityService;
use crate::models::EntityCandidate;

/// A source-attributed name assertion, independent of global entity merges.
#[derive(Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IdentityAssertion {
    #[schemars(extend("pattern"=r"\S"))]
    pub name: String,
    #[schemars(extend("minItems"=1,"uniqueItems"=true,"items"={"type":"string","pattern":r"\S"}))]
    pub aliases: Vec<String>,
}

impl IdentityAssertion {
    pub(crate) fn lookup_keys(&self) -> Option<Vec<String>> {
        if self.aliases.is_empty() {
            return None;
        }
        let mut keys = std::collections::BTreeSet::new();
        for spelling in std::iter::once(&self.name).chain(&self.aliases) {
            let key = normalize_entity_name(spelling);
            if key.is_empty()
                || crate::models::contains_credential_material(spelling)
                || !keys.insert(key)
            {
                return None;
            }
        }
        Some(keys.into_iter().collect())
    }
}

/// Default similarity threshold for fuzzy entity matching.
pub const DEFAULT_FUZZY_THRESHOLD: f64 = 0.85;

/// Resolves entity candidates to existing entities using fuzzy matching,
/// or creates new entities when no suitable match is found.
#[derive(Debug, Clone)]
pub struct EntityResolver {
    /// Minimum normalized Levenshtein similarity for automatic merging.
    pub similarity_threshold: f64,
}

impl EntityResolver {
    pub fn new(similarity_threshold: f64) -> Self {
        Self {
            similarity_threshold,
        }
    }

    /// Resolve an entity candidate: find the best existing match or indicate
    /// that a new entity should be created.
    ///
    /// Returns `(entity_id, was_created)`.
    pub async fn resolve_or_create(
        &self,
        entity_service: &EntityService,
        candidate: EntityCandidate,
    ) -> Result<(String, bool), MemoryError> {
        self.resolve(entity_service, candidate, true).await
    }

    /// A declared structured subject is an identity boundary. Similar spelling
    /// alone cannot turn two declared subjects into one claim slot.
    pub(crate) async fn resolve_explicit_subject(
        &self,
        entity_service: &EntityService,
        candidate: EntityCandidate,
    ) -> Result<(String, bool), MemoryError> {
        self.resolve(entity_service, candidate, false).await
    }

    async fn resolve(
        &self,
        entity_service: &EntityService,
        candidate: EntityCandidate,
        allow_fuzzy: bool,
    ) -> Result<(String, bool), MemoryError> {
        let normalized = normalize_entity_name(&candidate.canonical_name);

        // Fast path: exact match by normalized name (via DB index).
        if let Some(entity_id) = entity_service
            .find_entity_id_by_canonical_name(&normalized)
            .await?
        {
            return Ok((entity_id, false));
        }

        if !allow_fuzzy {
            return Ok((entity_service.create_entity(candidate).await?, true));
        }

        // Alias check: look up by alias for an exact match.
        if let Some(entity_id) = entity_service.find_entity_id_by_alias(&normalized).await? {
            return Ok((entity_id, false));
        }

        // Fuzzy match: find candidates with similar names.
        // Use char_indices to safely extract first 3 characters (not bytes) for prefix search.
        let prefix = normalized
            .char_indices()
            .take(3)
            .last()
            .map(|(end, c)| &normalized[..end + c.len_utf8()])
            .unwrap_or("");
        if prefix.is_empty() {
            // Entity too short for prefix search (less than 1 char). Create directly.
            let entity_id = entity_service.create_entity(candidate).await?;
            return Ok((entity_id, true));
        }
        let candidates = entity_service.find_entities_by_prefix(prefix).await?;

        let best_match = candidates
            .iter()
            .filter_map(|(id, name)| {
                let candidate_normalized = normalize_entity_name(name);
                // Numeric components are identity boundaries, not spelling
                // errors: fuzzy similarity cannot merge Studio 54 with 55 or
                // silently drop a number. Explicit exact aliases above remain
                // authoritative and are not inferred by this heuristic.
                if !numeric_components(&normalized).eq(numeric_components(&candidate_normalized)) {
                    return None;
                }
                let score = normalized_levenshtein(&normalized, &candidate_normalized);
                if score >= self.similarity_threshold {
                    Some((id.clone(), score))
                } else {
                    None
                }
            })
            .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        if let Some((entity_id, score)) = best_match {
            // Record the alias for future exact matches (only when the match
            // wasn't already exact, so we don't store a redundant self-alias).
            if score < 1.0 {
                entity_service
                    .add_alias_to_entity(&entity_id, &candidate.canonical_name)
                    .await?;
            }
            return Ok((entity_id, false));
        }

        // No match found — create a new entity.
        let entity_id = entity_service.create_entity(candidate).await?;
        Ok((entity_id, true))
    }
}

fn numeric_components(name: &str) -> impl Iterator<Item = &str> {
    name.split(|c: char| !c.is_numeric())
        .filter(|part| !part.is_empty())
}

/// Normalize an entity name for comparison.
///
/// Applies NFKC normalization, lowercase, and whitespace collapse.
/// This handles Unicode equivalence (e.g., fullwidth → ASCII),
/// case differences, and whitespace variations.
pub fn normalize_entity_name(s: &str) -> String {
    s.trim()
        .nfkc()
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_entity_name_handles_case() {
        assert_eq!(normalize_entity_name("Alice Smith"), "alice smith");
        assert_eq!(normalize_entity_name("ALICE SMITH"), "alice smith");
    }

    #[test]
    fn normalize_entity_name_handles_whitespace() {
        assert_eq!(normalize_entity_name("  Alice   Smith  "), "alice smith");
    }

    #[test]
    fn normalize_entity_name_handles_cyrillic() {
        assert_eq!(normalize_entity_name("Иван Петров"), "иван петров");
        assert_eq!(normalize_entity_name("ИВАН ПЕТРОВ"), "иван петров");
    }

    #[test]
    fn normalize_entity_name_handles_nfkc() {
        // Fullwidth Latin → ASCII
        assert_eq!(normalize_entity_name("Ａｌｉｃｅ"), "alice");
    }

    #[test]
    fn levenshtein_similarity_basic() {
        let a = normalize_entity_name("Ivan Petrov");
        let b = normalize_entity_name("I. Petrov");
        let score = normalized_levenshtein(&a, &b);
        assert!(score > 0.5, "score={score} should be > 0.5");
    }

    #[test]
    fn levenshtein_similarity_exact() {
        let a = normalize_entity_name("Alice Smith");
        let b = normalize_entity_name("alice smith");
        let score = normalized_levenshtein(&a, &b);
        assert!(
            (score - 1.0).abs() < f64::EPSILON,
            "exact match should score 1.0"
        );
    }

    #[test]
    fn levenshtein_similarity_below_threshold() {
        let a = normalize_entity_name("Alice Smith");
        let b = normalize_entity_name("Bob Jones");
        let score = normalized_levenshtein(&a, &b);
        assert!(
            score < DEFAULT_FUZZY_THRESHOLD,
            "score={score} should be below {DEFAULT_FUZZY_THRESHOLD}"
        );
    }
}
