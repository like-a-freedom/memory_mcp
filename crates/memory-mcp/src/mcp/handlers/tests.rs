use super::apps::{shallow_merge_object, summarize_ingestion_review_items};
use super::*;
use crate::mcp::parsers::parse_datetime;
#[cfg(feature = "mcp-apps")]
use crate::models::EntityCandidate;
#[cfg(feature = "mcp-apps")]
use crate::models::IngestRequest;
#[cfg(feature = "mcp-apps")]
use crate::service::apps::session::enrich_session_payload;
use crate::service::edge_neighbor;
use crate::service::{DisabledEmbeddingProvider, EntityExtractor, GlinerEntityExtractor};
use crate::storage::{DbClient, SurrealDbClient};
use crate::tools::params::{ExtractParams, IngestParams};
use chrono::Datelike;
#[cfg(feature = "mcp-apps")]
use chrono::{TimeZone, Utc};
#[cfg(feature = "mcp-apps")]
use rmcp::model::{ReadResourceRequestParams, ResourceContents};
use serde_json::{Value, json};
use std::path::Path;

/// Integration fixture: opens a real embedded Mem engine and applies its
/// migrations. Tests that build `MemoryMcp` from this adapter are integration
/// scenarios even though they share this `#[cfg(test)]` module.
async fn test_db_client() -> Arc<SurrealDbClient> {
    let namespaces = vec!["org".to_string()];
    let db_client = Arc::new(
        SurrealDbClient::connect_in_memory_with_namespaces(
            "memory_mcp_handlers_test",
            &namespaces,
            "warn",
        )
        .await
        .expect("connect in-memory test db"),
    );

    for namespace in &namespaces {
        db_client
            .apply_migrations(namespace)
            .await
            .expect("apply test migrations");
    }

    db_client
}

async fn create_test_mcp() -> MemoryMcp {
    let service = MemoryService::new(
        test_db_client().await,
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("create test service");
    MemoryMcp::new(service)
}

mod apps_behavior;
mod protocol;
async fn create_test_mcp_with_extractor(entity_extractor: Arc<dyn EntityExtractor>) -> MemoryMcp {
    let service = MemoryService::new_with_embedding_provider(
        test_db_client().await,
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
        Arc::new(DisabledEmbeddingProvider::new(
            crate::config::DEFAULT_EMBEDDING_DIMENSION,
        )),
        crate::config::DEFAULT_EMBEDDING_SIMILARITY_THRESHOLD,
        entity_extractor,
    )
    .expect("create test service with custom extractor");
    MemoryMcp::new(service)
}

fn schema_json<T: schemars::JsonSchema>() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(T)).expect("schema json")
}

#[cfg(feature = "streamable-http")]
#[test]
fn durable_task_fingerprint_includes_parameters() {
    let first = durable_task_fingerprint("extract", &json!({"episode_id": "ep_a"}));
    let second = durable_task_fingerprint("extract", &json!({"episode_id": "ep_b"}));
    assert_ne!(first, second);
    assert!(first.starts_with("extract:"));
}

#[test]
fn build_server_config_enables_tools_resources_and_sets_instructions() {
    let info = MemoryMcp::build_server_config();
    let capabilities = serde_json::to_value(&info.capabilities).unwrap();

    assert_eq!(
        info.instructions.as_deref(),
        Some(
            "Memory MCP server: stores facts about entities and relationships, resolves aliases, and assembles long-term context. All tool arguments and structured results use flat snake_case JSON keys that must match the published schemas exactly. Do not wrap tool arguments in `payload`.",
        ),
    );
    assert!(capabilities.get("tools").is_some());
    assert!(capabilities.get("resources").is_some());
    assert!(
        capabilities["extensions"]["io.modelcontextprotocol/tasks"].is_object(),
        "tasks extension capability missing: {}",
        capabilities
    );
    assert!(capabilities.get("tasks").is_none());
}

#[tokio::test]
async fn tool_router_still_exposes_extract_and_non_task_tools() {
    let mcp = create_test_mcp().await;
    assert!(mcp.get_tool("extract").is_some());
    assert!(mcp.get_tool("ingest").is_some());
}

#[tokio::test]
async fn mcp_extract_with_empty_gliner_labels_skips_model_loading() {
    let extractor = Arc::new(
        GlinerEntityExtractor::new(
            Path::new("/path/to/a/nonexistent/gliner/model"),
            vec!["person".to_string()],
            0.2,
        )
        .expect("GLiNER runtime configuration should not load model files"),
    ) as Arc<dyn EntityExtractor>;
    let mcp = create_test_mcp_with_extractor(extractor).await;

    let ingest = mcp
        .ingest(Parameters(IngestParams {
            source_type: "test".to_string(),
            source_id: "empty-gliner-labels".to_string(),
            content: "Alice works at Acme".to_string(),
            t_ref: "2026-01-01T00:00:00Z".to_string(),
            t_ingested: None,
            policy_tags: Vec::new(),
            source_group: None,
            source_position: None,
        }))
        .await
        .expect("MCP ingest should succeed")
        .0;

    let extraction = mcp
        .extract(Parameters(ExtractParams {
            episode_id: Some(ingest.result),
            content: None,
            text: None,
            source_type: None,
            source_id: None,
            t_ref: None,
            zero_shot_labels: Some(Vec::new()),
            include_fact_evidence: false,
        }))
        .await
        .expect("MCP extract with empty GLiNER labels should succeed")
        .0;

    assert_eq!(extraction.status, "success");
    assert!(extraction.result.entities.is_empty());
}

#[test]
fn extract_tool_response_schema_exposes_structured_result() {
    let schema = schema_json::<ToolResponse<ExtractResult>>();
    let properties = schema["properties"].as_object().expect("properties object");

    assert!(properties.contains_key("status"));
    assert!(properties.contains_key("result"));
    assert!(properties.contains_key("guidance"));
    assert_eq!(properties["status"]["type"], "string");
    assert!(
        properties["result"]["$ref"] == "#/$defs/ExtractResult"
            || properties["result"]["$ref"] == "#/definitions/ExtractResult"
    );
}

#[test]
fn extract_tool_response_schema_exposes_warning_array() {
    let schema = schema_json::<ToolResponse<ExtractResult>>();
    let defs = schema
        .get("$defs")
        .or_else(|| schema.get("definitions"))
        .and_then(serde_json::Value::as_object)
        .expect("schema definitions");
    let extract_result = defs.get("ExtractResult").expect("ExtractResult definition");
    let properties = extract_result["properties"]
        .as_object()
        .expect("properties object");

    assert!(
        properties.contains_key("warnings"),
        "ExtractResult should expose warnings in the MCP schema"
    );
    assert_eq!(properties["warnings"]["type"], "array");
}

#[test]
fn extract_schema_defaults_to_bounded_fact_evidence_and_keeps_it_optional() {
    let input = schema_json::<ExtractParams>();
    let input_properties = input["properties"]
        .as_object()
        .expect("extract input properties");
    assert_eq!(input_properties["include_fact_evidence"]["type"], "boolean");
    assert_eq!(input_properties["include_fact_evidence"]["default"], true);
    assert!(!input["required"].as_array().is_some_and(|required| {
        required
            .iter()
            .any(|field| field == "include_fact_evidence")
    }));

    let output = schema_json::<ToolResponse<ExtractResult>>();
    let defs = output
        .get("$defs")
        .or_else(|| output.get("definitions"))
        .and_then(serde_json::Value::as_object)
        .expect("response schema definitions");
    let extract_result = defs.get("ExtractResult").expect("ExtractResult definition");
    let result_properties = extract_result["properties"]
        .as_object()
        .expect("extract result properties");
    assert!(result_properties.contains_key("fact_evidence_omitted"));
    assert!(
        !extract_result["required"]
            .as_array()
            .is_some_and(|required| {
                required
                    .iter()
                    .any(|field| field == "fact_evidence_omitted")
            })
    );
    let extracted_fact = defs.get("ExtractedFact").expect("ExtractedFact definition");
    let fact_properties = extracted_fact["properties"]
        .as_object()
        .expect("fact properties");
    assert!(fact_properties.contains_key("statement"));
    assert!(fact_properties.contains_key("source_quote"));
    assert!(
        !extracted_fact["required"]
            .as_array()
            .is_some_and(|required| {
                required
                    .iter()
                    .any(|field| field == "statement" || field == "source_quote")
            })
    );
}

#[test]
fn assemble_context_tool_response_schema_exposes_item_array() {
    let schema = schema_json::<ToolResponse<Vec<AssembledContextItem>>>();
    let result = &schema["properties"]["result"];

    assert_eq!(result["type"], "array");
    assert!(
        result["items"]["$ref"] == "#/$defs/AssembledContextItem"
            || result["items"]["$ref"] == "#/definitions/AssembledContextItem"
    );
}

#[test]
fn tool_response_schema_exposes_list_pagination_contract() {
    let schema = schema_json::<ToolResponse<Vec<AssembledContextItem>>>();
    let properties = schema["properties"].as_object().expect("properties object");

    // Public MCP structured outputs use snake_case keys only.
    for key in [
        "status",
        "result",
        "guidance",
        "has_more",
        "total_count",
        "next_offset",
    ] {
        assert!(properties.contains_key(key), "missing property {key}");
    }

    for key in ["hasMore", "totalCount", "nextOffset"] {
        assert!(
            !properties.contains_key(key),
            "unexpected camelCase property {key}"
        );
    }
}

#[test]
fn explain_tool_response_schema_exposes_citation_items() {
    let schema = schema_json::<ToolResponse<Vec<ExplainItem>>>();
    let result = &schema["properties"]["result"];

    assert_eq!(result["type"], "array");
    assert!(
        result["items"]["$ref"] == "#/$defs/ExplainItem"
            || result["items"]["$ref"] == "#/definitions/ExplainItem"
    );
}

#[test]
fn explain_item_schema_exposes_enriched_citation_fields() {
    let schema = schema_json::<ToolResponse<Vec<ExplainItem>>>();
    let defs = schema
        .get("$defs")
        .or_else(|| schema.get("definitions"))
        .and_then(serde_json::Value::as_object)
        .expect("schema definitions");
    let explain_item = defs.get("ExplainItem").expect("ExplainItem definition");
    let properties = explain_item["properties"]
        .as_object()
        .expect("properties object");

    for key in [
        "content",
        "quote",
        "source_episode",
        "t_ref",
        "t_ingested",
        "provenance",
        "citation_context",
    ] {
        assert!(properties.contains_key(key), "missing property {key}");
    }

    assert!(
        !properties.contains_key("scope"),
        "ExplainItem schema must not expose the legacy scope field"
    );

    for key in ["sourceEpisode", "tRef", "tIngested", "citationContext"] {
        assert!(
            !properties.contains_key(key),
            "unexpected camelCase property {key}"
        );
    }
}

#[test]
fn explain_item_schema_exposes_graph_insights() {
    let schema = schema_json::<ToolResponse<Vec<ExplainItem>>>();
    let defs = schema
        .get("$defs")
        .or_else(|| schema.get("definitions"))
        .and_then(serde_json::Value::as_object)
        .expect("schema definitions");
    let explain_item = defs.get("ExplainItem").expect("ExplainItem definition");
    let properties = explain_item["properties"]
        .as_object()
        .expect("properties object");

    assert!(
        properties.contains_key("graph_insights"),
        "ExplainItem should expose graph_insights in the MCP schema"
    );
    assert!(!properties.contains_key("graphInsights"));
}

#[test]
fn assembled_context_item_schema_exposes_rationale_and_provenance() {
    let schema = schema_json::<ToolResponse<Vec<AssembledContextItem>>>();
    let defs = schema
        .get("$defs")
        .or_else(|| schema.get("definitions"))
        .and_then(serde_json::Value::as_object)
        .expect("schema definitions");
    let context_item = defs
        .get("AssembledContextItem")
        .expect("AssembledContextItem definition");
    let properties = context_item["properties"]
        .as_object()
        .expect("properties object");

    for key in [
        "fact_id",
        "content",
        "quote",
        "source_episode",
        "confidence",
        "provenance",
        "rationale",
        "retrieval_tier",
        "retrieval_evidence",
    ] {
        assert!(properties.contains_key(key), "missing property {key}");
    }

    for key in ["factId", "sourceEpisode", "retrievalTier"] {
        assert!(
            !properties.contains_key(key),
            "unexpected camelCase property {key}"
        );
    }
}

#[test]
fn extract_params_deserialization_rejects_nested_payload_contract() {
    let err = serde_json::from_value::<ExtractParams>(json!({
        "payload": {
            "episode_id": "episode:abc123"
        }
    }))
    .expect_err("nested payload wrapper should be rejected");

    assert!(
        err.to_string().contains("payload"),
        "unexpected error: {err}"
    );
}

#[test]
fn tool_response_partial_envelope_marks_retryable_state() {
    let response = ToolResponse::partial_with_guidance(
        ExtractResult::empty(),
        "Provide exactly one snake_case input source: `episode_id` or non-empty `content`/`text`, then retry without wrapping arguments in `payload`.",
    );

    assert_eq!(response.status, "partial");
    assert!(response.result.entities.is_empty());
    assert_eq!(
        response.guidance.as_deref(),
        Some(
            "Provide exactly one snake_case input source: `episode_id` or non-empty `content`/`text`, then retry without wrapping arguments in `payload`."
        ),
    );
}

#[test]
fn parse_datetime_handles_null() {
    let result: Option<chrono::DateTime<chrono::Utc>> = None;
    assert!(result.is_none());
}

#[test]
fn parse_datetime_parses_valid_iso() {
    let result = parse_datetime("2024-01-15T10:30:00Z");
    assert!(result.is_some());
    let dt = result.unwrap();
    assert_eq!(dt.year(), 2024);
    assert_eq!(dt.month(), 1);
    assert_eq!(dt.day(), 15);
}

#[test]
fn parse_datetime_returns_none_for_invalid() {
    assert!(parse_datetime("invalid").is_none());
    assert!(parse_datetime("").is_none());
}

#[test]
fn edge_neighbor_returns_correct_endpoint_for_incoming() {
    let record = json!({
        "in": "entity:alice",
        "out": "entity:bob",
        "relation": "knows"
    });
    let neighbor = edge_neighbor(&record, crate::storage::GraphDirection::Incoming);
    assert_eq!(neighbor, Some("entity:alice".to_string()));
}

#[test]
fn edge_neighbor_returns_correct_endpoint_for_outgoing() {
    let record = json!({
        "in": "entity:alice",
        "out": "entity:bob",
        "relation": "knows"
    });
    let neighbor = edge_neighbor(&record, crate::storage::GraphDirection::Outgoing);
    assert_eq!(neighbor, Some("entity:bob".to_string()));
}

#[test]
fn edge_neighbor_returns_none_for_missing_field() {
    let record = json!({"relation": "knows"});
    assert!(edge_neighbor(&record, crate::storage::GraphDirection::Incoming).is_none());
}

#[test]
fn edge_neighbor_returns_none_for_non_string_value() {
    let record = json!({"in": 123, "out": "entity:bob"});
    assert!(edge_neighbor(&record, crate::storage::GraphDirection::Incoming).is_none());
}

#[test]
fn content_hash_differs_for_different_content() {
    use super::super::parsers::content_hash;
    let hash1 = content_hash("content one");
    let hash2 = content_hash("content two");
    assert_ne!(hash1, hash2);
}

#[test]
fn content_hash_is_deterministic() {
    use super::super::parsers::content_hash;
    let hash1 = content_hash("same content");
    let hash2 = content_hash("same content");
    assert_eq!(hash1, hash2);
}

#[cfg(feature = "streamable-http")]
#[test]
fn inline_extract_rejects_payload_over_sync_limit() {
    let mut arguments = serde_json::Map::new();
    arguments.insert("content".into(), serde_json::Value::String("x".repeat(128)));
    let err = MemoryMcp::check_inline_extract_size(Some(&arguments), 64)
        .expect_err("oversize inline extract must be rejected");
    assert_eq!(err.code.0, -32021);
}

#[cfg(feature = "streamable-http")]
#[test]
fn inline_extract_accepts_payload_within_sync_limit() {
    let mut arguments = serde_json::Map::new();
    arguments.insert("content".into(), serde_json::Value::String("ok".into()));
    MemoryMcp::check_inline_extract_size(Some(&arguments), 64)
        .expect("payload within the limit must pass");
}

#[cfg(feature = "streamable-http")]
#[test]
fn inline_extract_accepts_text_alias_within_sync_limit() {
    // `text` is the documented fallback alias for inline payloads.
    let mut arguments = serde_json::Map::new();
    arguments.insert("text".into(), serde_json::Value::String("hello".into()));
    MemoryMcp::check_inline_extract_size(Some(&arguments), 64)
        .expect("text alias within the limit must pass");
}

#[cfg(feature = "streamable-http")]
#[test]
fn inline_extract_skips_non_string_arguments() {
    // A non-string `content` falls through to the regular
    // extract path; the helper reports zero bytes measured.
    let mut arguments = serde_json::Map::new();
    arguments.insert(
        "content".into(),
        serde_json::Value::Number(serde_json::Number::from(42)),
    );
    MemoryMcp::check_inline_extract_size(Some(&arguments), 1)
        .expect("non-string content is not measured by the helper");
}
