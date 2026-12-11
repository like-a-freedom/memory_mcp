//! anno-backed NER entity extractor.

use std::collections::BTreeMap;

use anno::{EntityCategory, HeuristicNER, Model, RegexNER, StackedNER};
use async_trait::async_trait;

use crate::models::EntityCandidate;

use super::{BackendBoxFuture, EntityExtractor, MemoryError};

pub(crate) fn scheduling() -> super::NerScheduling {
    super::NerScheduling::Inline
}

/// Builds the anno backend — no async work needed.
pub(crate) fn build(
    config: crate::config::NerExtractorConfig,
    _context: super::NerBuildContext,
) -> BackendBoxFuture {
    Box::pin(async move {
        let crate::config::NerExtractorConfig::Anno { max_input_bytes } = config else {
            return Err(MemoryError::ConfigInvalid(
                "anno::build requires NER_EXTRACTOR=anno".to_string(),
            ));
        };
        Ok(
            std::sync::Arc::new(AnnoEntityExtractor::with_max_input_bytes(max_input_bytes)?)
                as std::sync::Arc<dyn EntityExtractor>,
        )
    })
}

/// Extracts entity candidates with `anno`'s stacked NER model.
pub struct AnnoEntityExtractor {
    model: StackedNER,
    max_input_bytes: usize,
}

impl AnnoEntityExtractor {
    /// Creates a new anno-backed extractor.
    pub fn new() -> Result<Self, MemoryError> {
        Self::with_max_input_bytes(crate::config::DEFAULT_ANNO_MAX_INPUT_BYTES)
    }

    /// Creates an extractor with an explicit whole-input UTF-8 byte limit.
    pub fn with_max_input_bytes(max_input_bytes: usize) -> Result<Self, MemoryError> {
        if !(1..=crate::config::MAX_ANNO_INPUT_BYTES).contains(&max_input_bytes) {
            return Err(MemoryError::ConfigInvalid(format!(
                "ANNO_MAX_INPUT_BYTES must be between 1 and {}",
                crate::config::MAX_ANNO_INPUT_BYTES
            )));
        }
        // Build the dependency-light rule stack explicitly. With anno's
        // `onnx` feature enabled, `StackedNER::default()` becomes
        // cache- and download-sensitive (it probes BERT/NuNER/GLiNER ONNX
        // backends through Hugging Face), which would break the
        // zero-configuration download-free default. The explicit
        // Regex + Heuristic stack is exactly what the pre-onnx default built.
        Ok(Self {
            model: StackedNER::builder()
                .layer(RegexNER::new())
                .layer(HeuristicNER::new())
                .build(),
            max_input_bytes,
        })
    }
}

impl std::fmt::Debug for AnnoEntityExtractor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnnoEntityExtractor").finish()
    }
}

#[async_trait]
impl EntityExtractor for AnnoEntityExtractor {
    fn provider_name(&self) -> &'static str {
        "anno"
    }

    fn fingerprint(&self) -> super::ExtractorFingerprint {
        super::ExtractorFingerprint::new("anno|identity-admission=v12")
    }

    fn max_input_bytes(&self) -> Option<usize> {
        Some(self.max_input_bytes)
    }

    fn scheduling(&self) -> super::NerScheduling {
        scheduling()
    }

    async fn extract_candidates(&self, content: &str) -> Result<Vec<EntityCandidate>, MemoryError> {
        self.extract_observing(content, |_| {})
    }
}

impl AnnoEntityExtractor {
    fn extract_observing(
        &self,
        content: &str,
        mut observe: impl FnMut(&[anno::Entity]),
    ) -> Result<Vec<EntityCandidate>, MemoryError> {
        crate::knowledge::api::validate_entity_extraction_input(self, content)?;
        if content.trim().is_empty() {
            return Ok(Vec::new());
        }

        let entities = self
            .model
            .extract_entities(content, None)
            .map_err(|err| MemoryError::Validation(format!("anno NER error: {err}")))?;

        observe(&entities);
        let mut candidates = BTreeMap::new();
        let declared_identity =
            quoted_named_identity(content).or_else(|| registered_named_identity(content));
        if let Some(declaration) = &declared_identity {
            candidates.insert(
                declaration.name.to_string(),
                (
                    EntityCandidate {
                        entity_type: declaration.role.to_string(),
                        canonical_name: declaration.name.to_string(),
                        aliases: Vec::new(),
                    },
                    true,
                ),
            );
        }
        let registered_company = registered_company_name(content);
        // Declarations describe the input prefix, not each entity's ever-growing
        // preceding text. Parse once instead of rescanning that prefix per entity.
        let named_role = source_named_declaration(content);
        let leading_bytes = content.len() - content.trim_start().len();
        let leading_scalar = content[..leading_bytes].chars().count();
        let designated_company = entities.iter().find_map(|entity| {
            source_company_name(entity, content).map(|name| (entity.text.as_str(), name))
        });
        // An affirmative source declaration establishes its subject identity
        // independently of backend span deduplication. Keep the exact source name.
        if let Some(declaration) = &registered_company
            && entities
                .iter()
                .any(|entity| entity.text == declaration.name)
        {
            candidates.insert(
                declaration.name.to_string(),
                (
                    EntityCandidate {
                        entity_type: "company".to_string(),
                        canonical_name: declaration.name.to_string(),
                        aliases: Vec::new(),
                    },
                    true,
                ),
            );
        }

        for entity in &entities {
            // This occurrence is already represented by the complete declared
            // name; fragments and naming syntax are not additional identities.
            if declared_identity.as_ref().is_some_and(|declaration| {
                entity.start() < declaration.syntax_end && entity.end() > declaration.syntax_start
            }) {
                continue;
            }
            // Words in the fixed declaration predicate describe the role;
            // they do not name another identity (for example, "Firma").
            if registered_company.as_ref().is_some_and(|declaration| {
                entity.start() >= declaration.predicate_range.start
                    && entity.end() <= declaration.predicate_range.end
            }) {
                continue;
            }
            let designated_company_name = designated_company
                .filter(|(spelling, _)| entity.text == *spelling)
                .map(|(_, name)| name);
            let named_identity = named_role.and_then(|(start, role)| {
                // A heuristic span may include the naming keyword ("NaMeD
                // Wren"). Keep only its source-backed name suffix, rather than
                // storing the declaration syntax as part of the identity.
                let offset = start.checked_sub(entity.start())?;
                let (byte, _) = entity.text.char_indices().nth(offset)?;
                Some((&entity.text[byte..], role))
            });
            let source_role = registered_company
                .as_ref()
                .and_then(|declaration| {
                    (entity.start() == declaration.name_range.start
                        && entity.end() == declaration.name_range.end
                        && entity.text == declaration.name)
                        .then_some("company")
                })
                .or_else(|| named_identity.map(|(_, role)| role))
                .or_else(|| source_project_role(entity, leading_scalar))
                .or_else(|| designated_company_name.map(|_| "company"));
            // Pattern-recognized values do not establish durable identity.
            // Retain the backend's semantic category before label mapping loses it.
            if source_role.is_none()
                && (matches!(
                    entity.entity_type.category(),
                    EntityCategory::Numeric | EntityCategory::Temporal
                ) || is_metric_dimension(entity, &entities, content)
                    || is_storage_quantity_unit(entity, content))
            {
                continue;
            }
            let canonical_name = designated_company_name
                .or_else(|| named_identity.map(|(name, _)| name))
                .unwrap_or_else(|| entity.text.trim());
            if canonical_name.is_empty() {
                continue;
            }

            let label = entity.entity_type.to_string();
            let candidate = EntityCandidate {
                entity_type: source_role.unwrap_or_else(|| map_label(&label)).to_string(),
                canonical_name: canonical_name.to_string(),
                aliases: Vec::new(),
            };
            let entry = candidates
                .entry(canonical_name.to_string())
                .or_insert_with(|| (candidate.clone(), source_role.is_some()));
            // An untyped repeat must not erase an explicit source declaration.
            if source_role.is_some() || !entry.1 {
                *entry = (candidate, source_role.is_some());
            }
        }

        Ok(candidates
            .into_values()
            .map(|(candidate, _)| candidate)
            .collect())
    }

    #[cfg(feature = "eval-support")]
    pub(crate) fn observe_candidates(
        &self,
        content: &str,
    ) -> Result<serde_json::Value, MemoryError> {
        let mut raw = Vec::new();
        let candidates = self.extract_observing(content, |entities| {
            raw = entities
                .iter()
                .map(|entity| {
                    serde_json::json!({
                        "text": entity.text,
                        "start_scalar": entity.start(),
                        "end_scalar": entity.end(),
                        "label": entity.entity_type.to_string(),
                        "category": format!("{:?}", entity.entity_type.category()),
                        "confidence": entity.confidence.value(),
                    })
                })
                .collect();
        })?;
        Ok(
            serde_json::json!({"raw": raw, "candidates": candidates, "fingerprint": self.fingerprint()}),
        )
    }
}

/// An isolated uppercase label immediately predicated on a typed numeric value
/// is an attribute dimension, rather than evidence of an organization identity.
/// Keep the span grammar local to the original occurrence; a genuine named
/// occurrence elsewhere in the same text can still establish the entity.
fn is_metric_dimension(entity: &anno::Entity, entities: &[anno::Entity], content: &str) -> bool {
    // French determiners can be part of the heuristic backend's span. They
    // do not make an otherwise uppercase measure label a named actor.
    // Unknown phrases stay identities; this is a finite predicate grammar.
    let name = entity.text.trim();
    let name = name
        .strip_prefix("Le ")
        .or_else(|| name.strip_prefix("La "))
        .or_else(|| name.strip_prefix("Les "))
        .unwrap_or(name);
    if name.chars().count() < 2 || !name.chars().all(char::is_uppercase) {
        return false;
    }
    let Some(value) = entities
        .iter()
        .filter(|value| {
            value.entity_type.category() == EntityCategory::Numeric && value.start() >= entity.end()
        })
        .min_by_key(|value| value.start())
    else {
        return false;
    };
    // A number can modify a following predicate ("60% funded") rather than
    // complete a metric assertion. Do not erase its named subject in that case.
    let continuation = content
        .chars()
        .skip(value.end())
        .find(|c| !c.is_whitespace());
    if !matches!(
        continuation,
        None | Some('.' | ',' | ';' | '!' | '?' | ')' | ']' | '}')
    ) {
        return false;
    }
    let predicate = content
        .chars()
        .skip(entity.end())
        .take(value.start() - entity.end())
        .collect::<String>();
    ["is", "grew to", "est de", "составляет"]
        .iter()
        .any(|known| predicate.trim().eq_ignore_ascii_case(known))
}

/// Storage-unit symbols following a numeric literal describe a quantity.
/// The same symbol without that occurrence-local quantity remains eligible as
/// a name. Keep case: MB and Mb are different units, not normalized names.
fn is_storage_quantity_unit(entity: &anno::Entity, content: &str) -> bool {
    if !matches!(
        entity.text.as_str(),
        "B" | "KB"
            | "MB"
            | "GB"
            | "TB"
            | "PB"
            | "EB"
            | "KiB"
            | "MiB"
            | "GiB"
            | "TiB"
            | "PiB"
            | "EiB"
    ) {
        return false;
    }
    // A following noun can make the symbol a company modifying that noun
    // ("16 KB employees"). Only admit a closed quantity here; uncertain
    // continuations retain the original candidate.
    let after = content.chars().skip(entity.end()).collect::<String>();
    if !matches!(
        after.trim_start().chars().next(),
        None | Some('.' | ',' | ';' | ':' | ')' | ']' | '!' | '?')
    ) {
        return false;
    }
    let before = content.chars().take(entity.start()).collect::<String>();
    if !before.ends_with(char::is_whitespace) {
        return false;
    }
    before
        .rsplit(['\n', '\r'])
        .next()
        .and_then(|line| line.split_whitespace().next_back())
        // A trailing period is a sentence boundary, not a quantity prefix.
        .filter(|number| number.ends_with(|c: char| c.is_ascii_digit()))
        .and_then(|number| number.parse::<f64>().ok())
        .is_some_and(f64::is_finite)
}

/// A closed source declaration supplies identity independently of NER recall.
struct DeclaredIdentity<'a> {
    name: &'a str,
    role: &'static str,
    syntax_start: usize,
    syntax_end: usize,
}

fn registered_named_identity(content: &str) -> Option<DeclaredIdentity<'_>> {
    let body = content.trim_start();
    let (name, predicate) = body.split_once(" is the registered name of a ")?;
    // Keep the unquoted grammar bounded: one identifier, optionally followed
    // by a numeric component. Capitalization alone cannot distinguish a
    // multiword name from an embedded reporting or negating clause.
    let mut words = name.split_whitespace();
    let first = words.next()?;
    let numeric_suffix = words.next();
    if name.is_empty()
        || name != name.trim()
        || name.contains(['\n', '\r'])
        || !first.starts_with(|c: char| c.is_uppercase() || c.is_numeric())
        || !first.chars().all(char::is_alphanumeric)
        || numeric_suffix.is_some_and(|word| !word.chars().all(|c| c.is_ascii_digit()))
        || words.next().is_some()
    {
        return None;
    }
    let role = ["company", "project", "person"].into_iter().find(|role| {
        predicate.strip_prefix(role).is_some_and(|tail| {
            tail.is_empty()
                || tail
                    .strip_prefix('.')
                    .is_some_and(|after| after.is_empty() || after.starts_with(char::is_whitespace))
        })
    })?;
    let start = content.len() - body.len();
    let end = content.len() - predicate.len() + role.len();
    Some(DeclaredIdentity {
        name,
        role,
        syntax_start: content[..start].chars().count(),
        syntax_end: content[..end].chars().count(),
    })
}

fn quoted_named_identity(content: &str) -> Option<DeclaredIdentity<'_>> {
    let body = content.trim_start();
    let (article, rest) = body.split_once(char::is_whitespace)?;
    let (kind, rest) = rest.trim_start().split_once(char::is_whitespace)?;
    let (naming, rest) = rest.trim_start().split_once(char::is_whitespace)?;
    if !article.eq_ignore_ascii_case("the") || !naming.eq_ignore_ascii_case("named") {
        return None;
    }
    let role = if kind.eq_ignore_ascii_case("company") {
        "company"
    } else if kind.eq_ignore_ascii_case("project") {
        "project"
    } else if kind.eq_ignore_ascii_case("person") {
        "person"
    } else {
        return None;
    };
    let (name, tail) = rest.trim_start().strip_prefix('"')?.split_once('"')?;
    if name.is_empty()
        || name != name.trim()
        || name.contains(['\\', '\n', '\r'])
        || !tail.starts_with(char::is_whitespace)
    {
        return None;
    }
    let start = content.len() - body.len();
    let end = content.len() - tail.len();
    Some(DeclaredIdentity {
        name,
        role,
        syntax_start: content[..start].chars().count(),
        syntax_end: content[..end].chars().count(),
    })
}

/// One input-leading affirmative registered-name declaration and its exact spans.
struct RegisteredCompany<'a> {
    name: &'a str,
    name_range: std::ops::Range<usize>,
    predicate_range: std::ops::Range<usize>,
}

/// A complete declaration supplies an exact subject span independently of
/// backend deduplication. Following sentences do not erase that declaration or
/// become part of the predicate's generic-noun exclusion range.
fn registered_company_name(content: &str) -> Option<RegisteredCompany<'_>> {
    const PREDICATE: &str = " ist der eingetragene Name einer Firma";
    let body = content.trim();
    let (name, remainder) = body.split_once(PREDICATE)?;
    let complete_clause = remainder.is_empty()
        || remainder
            .strip_prefix('.')
            .is_some_and(|tail| tail.is_empty() || tail.starts_with(char::is_whitespace));
    if !complete_clause || name.is_empty() || name != name.trim() || name.starts_with("Nicht ") {
        return None;
    }
    let leading_bytes = content.len() - content.trim_start().len();
    let start = content[..leading_bytes].chars().count();
    let name_end = start + name.chars().count();
    Some(RegisteredCompany {
        name,
        name_range: start..name_end,
        predicate_range: name_end..name_end + PREDICATE.chars().count(),
    })
}

/// An input-leading Russian company designator describes the detected name's
/// role, whether the backend included that designator in its span or not.
/// Quoted text and ordinary lower-case continuations are not declarations.
fn source_company_name<'a>(entity: &'a anno::Entity, content: &str) -> Option<&'a str> {
    if !content
        .trim_start()
        .strip_prefix("Компания")
        .is_some_and(|tail| tail.starts_with(char::is_whitespace))
    {
        return None;
    }
    let prefix = content.chars().take(entity.start()).collect::<String>();
    let name = if prefix.trim().is_empty() {
        entity.text.strip_prefix("Компания ")?
    } else if prefix.trim() == "Компания" {
        entity.text.trim()
    } else {
        return None;
    };
    // Nominal definitions and negated clauses do not establish an affirmative
    // descriptor. Leave their source spelling and backend role untouched.
    let predicate = content
        .chars()
        .skip(entity.end())
        .skip_while(|c| c.is_whitespace())
        .take_while(|c| !c.is_whitespace())
        .collect::<String>();
    if matches!(predicate.chars().next(), Some('—' | '–' | '-' | ':' | '='))
        || matches!(predicate.to_lowercase().as_str(), "не" | "нет")
    {
        return None;
    }
    name.chars()
        .next()
        .is_some_and(char::is_uppercase)
        .then_some(name)
}

/// An explicit naming declaration can supply a role the heuristic missed.
/// Only recognize an affirmative input-leading declaration. Arbitrary prior
/// prose, quotes and negations are deliberately not interpreted as assertions.
/// The caller refines an existing detected span to its source-backed name suffix;
/// this never introduces an identity absent from the detected span.
fn source_named_declaration(content: &str) -> Option<(usize, &'static str)> {
    let (article, rest) = content.trim_start().split_once(char::is_whitespace)?;
    let (kind, rest) = rest.trim_start().split_once(char::is_whitespace)?;
    let (naming, rest) = rest.trim_start().split_once(char::is_whitespace)?;
    if !article.eq_ignore_ascii_case("the") || !naming.eq_ignore_ascii_case("named") {
        return None;
    }
    let role = if kind.eq_ignore_ascii_case("project") {
        "project"
    } else if kind.eq_ignore_ascii_case("company") {
        "company"
    } else {
        return None;
    };
    let name = rest.trim_start();
    if name.is_empty() {
        return None;
    }
    let prefix_bytes = content.len() - name.len();
    Some((content[..prefix_bytes].chars().count(), role))
}

fn source_project_role(entity: &anno::Entity, leading_scalar: usize) -> Option<&'static str> {
    (entity.start() == leading_scalar
        && entity
            .text
            .strip_prefix("Project ")
            .is_some_and(|name| name.chars().next().is_some_and(char::is_uppercase)))
    .then_some("project")
}

fn map_label(label: &str) -> &'static str {
    let normalized = label.trim().to_ascii_uppercase();
    match normalized.as_str() {
        "PER" | "PERSON" => "person",
        "ORG" | "ORGANIZATION" | "COMPANY" => "company",
        "LOC" | "GPE" | "LOCATION" => "location",
        "PRODUCT" | "PROD" => "product",
        "EVENT" => "event",
        "TECH" | "TECHNOLOGY" => "technology",
        _ => "concept",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[tokio::test]
    async fn anno_adapter_rejects_input_over_explicit_byte_limit() {
        let extractor = AnnoEntityExtractor::with_max_input_bytes(8)
            .expect("test limit is within the supported range");
        let input = "123456789";

        let error = extractor
            .extract_candidates(input)
            .await
            .expect_err("input over the explicit limit must be refused");

        std::assert_matches!(
            &error,
            MemoryError::Validation(message)
                if message == "entity extraction input too large: provider=anno actual_bytes=9 max_bytes=8"
        );
        assert!(!error.to_string().contains(input));
    }

    #[tokio::test]
    async fn anno_accepts_exact_byte_limit() {
        let extractor = AnnoEntityExtractor::with_max_input_bytes(8)
            .expect("test limit is within the supported range");

        assert!(extractor.extract_candidates("12345678").await.is_ok());
    }

    #[tokio::test]
    async fn anno_counts_utf8_bytes_not_characters() {
        let extractor = AnnoEntityExtractor::with_max_input_bytes(8)
            .expect("test limit is within the supported range");
        let input = "é".repeat(5);

        let error = extractor
            .extract_candidates(&input)
            .await
            .expect_err("five two-byte characters exceed an eight-byte limit");

        std::assert_matches!(
            error,
            MemoryError::Validation(message)
                if message == "entity extraction input too large: provider=anno actual_bytes=10 max_bytes=8"
        );
    }

    #[tokio::test]
    async fn anno_rejects_oversized_whitespace_before_empty_shortcut() {
        let extractor = AnnoEntityExtractor::with_max_input_bytes(8)
            .expect("test limit is within the supported range");

        let error = extractor
            .extract_candidates("         ")
            .await
            .expect_err("oversized whitespace must be refused before empty-input handling");

        std::assert_matches!(
            error,
            MemoryError::Validation(message)
                if message == "entity extraction input too large: provider=anno actual_bytes=9 max_bytes=8"
        );
    }

    #[tokio::test]
    async fn anno_labels_path_obeys_same_limit() {
        let extractor = AnnoEntityExtractor::with_max_input_bytes(8)
            .expect("test limit is within the supported range");
        let labels = vec!["person".to_string()];

        let error = extractor
            .extract_candidates_with_labels("123456789", &labels)
            .await
            .expect_err("labels path must enforce the extractor input limit");

        std::assert_matches!(
            error,
            MemoryError::Validation(message)
                if message == "entity extraction input too large: provider=anno actual_bytes=9 max_bytes=8"
        );
    }

    #[tokio::test]
    async fn anno_extractor_finds_person_names() {
        let extractor = AnnoEntityExtractor::new().unwrap();
        let candidates = extractor
            .extract_candidates("Alice Smith met Bob Jones at OpenAI")
            .await
            .unwrap();

        let names: Vec<_> = candidates
            .iter()
            .map(|candidate| candidate.canonical_name.as_str())
            .collect();

        assert!(names.contains(&"Alice Smith") || names.contains(&"Bob Jones"));
    }

    #[tokio::test]
    async fn anno_extractor_returns_sorted_deduped_candidates() {
        let extractor = AnnoEntityExtractor::new().unwrap();
        let candidates = extractor
            .extract_candidates("Alice Smith Alice Smith OpenAI")
            .await
            .unwrap();

        let names: Vec<_> = candidates
            .iter()
            .map(|candidate| candidate.canonical_name.as_str())
            .collect();
        let unique: HashSet<_> = names.iter().copied().collect();

        assert_eq!(names.len(), unique.len());
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(names, sorted);
    }

    #[tokio::test]
    async fn anno_extractor_ignores_sentence_case_common_nouns() {
        let extractor = AnnoEntityExtractor::new().unwrap();
        let candidates = extractor
            .extract_candidates("Yesterday we reviewed the draft and discussed next steps.")
            .await
            .unwrap();

        let names: Vec<_> = candidates
            .iter()
            .map(|candidate| candidate.canonical_name.as_str())
            .collect();

        assert!(
            !names.contains(&"Yesterday"),
            "anno extractor should not re-introduce regex-only sentence-case noise"
        );
    }

    #[tokio::test]
    async fn anno_extractor_empty_string_returns_empty() {
        let extractor = AnnoEntityExtractor::new().unwrap();
        let candidates = extractor.extract_candidates("").await.unwrap();

        assert!(candidates.is_empty());
    }
}
