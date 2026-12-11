//! Validation helpers for service operations.

use crate::error::MemoryError;
use crate::models::EntityCandidate;
use crate::models::IngestRequest;

/// Validate an ingest request.
pub fn validate_ingest_request(request: &IngestRequest) -> Result<(), MemoryError> {
    if request.source_type.trim().is_empty() {
        return Err(MemoryError::Validation("source_type is required".into()));
    }
    if request.source_id.trim().is_empty() {
        return Err(MemoryError::Validation("source_id is required".into()));
    }
    if request.content.trim().is_empty() {
        return Err(MemoryError::Validation("content is required".into()));
    }

    let credential_bearing = std::iter::once(request.source_type.as_str())
        .chain(std::iter::once(request.source_id.as_str()))
        .chain(std::iter::once(request.content.as_str()))
        .chain(request.policy_tags.iter().map(String::as_str))
        .chain(
            request
                .source_context
                .iter()
                .map(|context| context.group.as_str()),
        )
        .any(crate::models::contains_credential_material);
    if credential_bearing {
        return Err(MemoryError::Validation(
            "ingest refused because the content or metadata resembles credential material".into(),
        ));
    }

    if let Some(context) = &request.source_context
        && (context.group.trim().is_empty()
            || context.position == 0
            || context.position > i64::MAX as u64)
    {
        return Err(MemoryError::Validation(
            "source_context requires a non-empty group and a positive, storable position".into(),
        ));
    }

    Ok(())
}

/// Validate an entity candidate.
pub fn validate_entity_candidate(candidate: &EntityCandidate) -> Result<(), MemoryError> {
    if candidate.entity_type.trim().is_empty() {
        return Err(MemoryError::Validation("entity_type is required".into()));
    }
    if candidate.canonical_name.trim().is_empty() {
        return Err(MemoryError::Validation("canonical_name is required".into()));
    }
    Ok(())
}

/// Validate fact input parameters.
///
/// The final argument is retained for source compatibility with older direct
/// callers. It is legacy metadata and is deliberately not validated or used
/// for routing; storage is selected by the process-bound Active Namespace.
pub fn validate_fact_input(
    fact_type: &str,
    content: &str,
    quote: &str,
    source_episode: &str,
    _legacy_scope: &str,
) -> Result<(), MemoryError> {
    if fact_type.trim().is_empty() {
        return Err(MemoryError::Validation("fact_type is required".into()));
    }
    if content.trim().is_empty() {
        return Err(MemoryError::Validation("content is required".into()));
    }
    if quote.trim().is_empty() {
        return Err(MemoryError::Validation("quote is required".into()));
    }
    if source_episode.trim().is_empty() {
        return Err(MemoryError::Validation("source_episode is required".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn create_valid_ingest_request() -> IngestRequest {
        IngestRequest {
            source_context: None,
            source_type: "email".to_string(),
            source_id: "msg-123".to_string(),
            content: "Test content".to_string(),
            t_ref: Utc::now(),
            t_ingested: None,
            policy_tags: vec![],
        }
    }

    #[test]
    fn validate_ingest_request_accepts_valid_input() {
        let request = create_valid_ingest_request();
        assert!(validate_ingest_request(&request).is_ok());
    }

    #[test]
    fn validate_ingest_request_rejects_empty_source_type() {
        let mut request = create_valid_ingest_request();
        request.source_type = "".to_string();
        let result = validate_ingest_request(&request);
        std::assert_matches!(
            result, Err(MemoryError::Validation(msg)) if msg.contains("source_type")
        );
    }

    #[test]
    fn validate_ingest_request_rejects_whitespace_only_source_type() {
        let mut request = create_valid_ingest_request();
        request.source_type = "   ".to_string();
        let result = validate_ingest_request(&request);
        std::assert_matches!(
            result, Err(MemoryError::Validation(msg)) if msg.contains("source_type")
        );
    }

    #[test]
    fn validate_ingest_request_rejects_empty_source_id() {
        let mut request = create_valid_ingest_request();
        request.source_id = "".to_string();
        let result = validate_ingest_request(&request);
        std::assert_matches!(result, Err(MemoryError::Validation(msg)) if msg.contains("source_id"));
    }

    #[test]
    fn validate_ingest_request_rejects_empty_content() {
        let mut request = create_valid_ingest_request();
        request.content = "".to_string();
        let result = validate_ingest_request(&request);
        std::assert_matches!(result, Err(MemoryError::Validation(msg)) if msg.contains("content"));
    }

    #[test]
    fn validate_ingest_request_rejects_unstorable_source_position() {
        let mut request = create_valid_ingest_request();
        request.source_context = Some(crate::models::SourceContext {
            group: "dialogue".into(),
            position: u64::MAX,
        });
        std::assert_matches!(
            validate_ingest_request(&request),
            Err(MemoryError::Validation(message)) if message.contains("source_context")
        );
    }

    fn create_valid_entity_candidate() -> EntityCandidate {
        EntityCandidate {
            entity_type: "person".to_string(),
            canonical_name: "John Doe".to_string(),
            aliases: vec![],
        }
    }

    #[test]
    fn validate_entity_candidate_accepts_valid_input() {
        let candidate = create_valid_entity_candidate();
        assert!(validate_entity_candidate(&candidate).is_ok());
    }

    #[test]
    fn validate_entity_candidate_rejects_empty_entity_type() {
        let mut candidate = create_valid_entity_candidate();
        candidate.entity_type = "".to_string();
        let result = validate_entity_candidate(&candidate);
        std::assert_matches!(
            result, Err(MemoryError::Validation(msg)) if msg.contains("entity_type")
        );
    }

    #[test]
    fn validate_entity_candidate_rejects_empty_canonical_name() {
        let mut candidate = create_valid_entity_candidate();
        candidate.canonical_name = "".to_string();
        let result = validate_entity_candidate(&candidate);
        std::assert_matches!(
            result, Err(MemoryError::Validation(msg)) if msg.contains("canonical_name")
        );
    }

    #[test]
    fn validate_entity_candidate_accepts_with_aliases() {
        let mut candidate = create_valid_entity_candidate();
        candidate.aliases = vec!["JD".to_string(), "Johnny".to_string()];
        assert!(validate_entity_candidate(&candidate).is_ok());
    }

    #[test]
    fn validate_fact_input_accepts_valid_input() {
        let result = validate_fact_input("note", "Test content", "Quote", "episode:123", "org");
        assert!(result.is_ok());
    }

    #[test]
    fn validate_fact_input_rejects_empty_fact_type() {
        let result = validate_fact_input("", "content", "quote", "episode:123", "org");
        std::assert_matches!(result, Err(MemoryError::Validation(msg)) if msg.contains("fact_type"));
    }

    #[test]
    fn validate_fact_input_rejects_empty_content() {
        let result = validate_fact_input("note", "", "quote", "episode:123", "org");
        std::assert_matches!(result, Err(MemoryError::Validation(msg)) if msg.contains("content"));
    }

    #[test]
    fn validate_fact_input_rejects_empty_quote() {
        let result = validate_fact_input("note", "content", "", "episode:123", "org");
        std::assert_matches!(result, Err(MemoryError::Validation(msg)) if msg.contains("quote"));
    }

    #[test]
    fn validate_fact_input_rejects_empty_source_episode() {
        let result = validate_fact_input("note", "content", "quote", "", "org");
        std::assert_matches!(
            result, Err(MemoryError::Validation(msg)) if msg.contains("source_episode")
        );
    }

    #[test]
    fn validate_fact_input_accepts_empty_legacy_scope() {
        let result = validate_fact_input("note", "content", "quote", "episode:123", "");
        assert!(
            result.is_ok(),
            "legacy scope must not affect validation: {result:?}"
        );
    }

    #[test]
    fn validate_fact_input_accepts_various_fact_types() {
        for fact_type in ["note", "metric", "promise", "decision"] {
            let result = validate_fact_input(fact_type, "content", "quote", "episode:123", "org");
            assert!(result.is_ok(), "Failed for fact_type: {}", fact_type);
        }
    }

    #[test]
    fn validate_fact_input_trims_whitespace() {
        let result = validate_fact_input("  note  ", "content", "quote", "episode:123", "org");
        assert!(result.is_ok());
    }
}
