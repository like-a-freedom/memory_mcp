//! Parameter structures for protocol-agnostic tool calls.
//!
//! Candidate calls share strict observation, selection and withdrawal contracts.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::memory::api::{BatchPosition, IdentityAssertion, RememberItem, SubmittedBatch};
use crate::memory::episode_store::ItemRejection;
use serde_json::Value;

use crate::memory::api::{
    EvidenceWindow, RecallBoundary, RecallDetail, RecallPageRequest, RecallRequest, RecallSelector,
    WindowAxis,
};

fn addressed_ids(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({"type":"array","minItems":1,"maxItems":64,
        "items":{"type":"string","pattern":r"\S","maxLength":128}})
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend(
    "oneOf"=[{"anyOf":[{"required":["query"]},{"required":["hints"]}]},{"required":["ids"]},{"required":["cursor"]}],
    "dependentSchemas"={
        "cursor":{"maxProperties":1},
        "include_partial":{"required":["query"],"not":{"required":["hints"]}},
        "page_size":{"required":["detail"],"properties":{"detail":{"const":"overview"}}}
    },
    "not"={"required":["snapshot"],"anyOf":[{"required":["valid_at"]},{"required":["known_at"]}]}
))]
pub struct RecallParams {
    /// The combined UTF-8 size of query and hints must be at most 4096 bytes.
    /// Find a specific source by subject and distinctive words. Short questions ending in ? can match answers without the opener.
    /// With hints, all query terms constrain the search. Keep required numbers, signs, units and codes as written. A standalone 7 excludes A7, -7 and 7%. Dates are literal. Use window for time filters.
    #[schemars(default,with="String",skip_serializing_if="Option::is_none",extend("pattern"=r"\S"))]
    query: Option<String>,
    /// The combined UTF-8 size of hints and query must be at most 4096 bytes.
    /// Discover related sources with distinct clues about one subject. Use different words, as inflections can count once. A whole alphanumeric code and a word outside it can match even when a proposed amount is absent. Verify names, numbers and dates in the source. Put mandatory terms in query alongside hints. Omit include_partial.
    #[schemars(default,with="String",skip_serializing_if="Option::is_none",extend("pattern"=r"\S"))]
    hints: Option<String>,
    /// With query only. True adds related sources after strict matches. False skips additions. Omit for a few additions when terms are scattered. All settings allow fallback on a miss. Treat partial_matches_only as leads and verify missing details.
    #[schemars(default, with = "bool", skip_serializing_if = "Option::is_none")]
    include_partial: Option<bool>,
    /// Read public source or claim IDs directly. Current access and withdrawals still apply on a snapshot.
    #[schemars(
        default,
        schema_with = "addressed_ids",
        skip_serializing_if = "Option::is_none"
    )]
    ids: Option<Vec<String>>,
    /// Send the returned cursor alone. It carries the detail level and filters. With selection_limit, narrow the query or window on the same snapshot for matches outside this selection.
    #[schemars(default, with = "String", skip_serializing_if = "Option::is_none")]
    cursor: Option<String>,
    /// Per-source text limit in Unicode scalars: brief 300, standard 1200 (default), full 8000.
    /// Use overview to scan up to 300 scalars near search terms (prefix for ids). If no spelling matches, excerpts may follow English or Russian word forms. A present preview_offset marks clipped text, counting skipped Unicode scalars. Zero means a clipped prefix. Verify selected ids with the same snapshot, window and full detail.
    /// The page byte budget can shorten any level. When a long first result is split, other_matches may preview later hits. Continue the first result with cursor alone.
    #[schemars(
        default,
        with = "RecallDetail",
        skip_serializing_if = "Option::is_none"
    )]
    detail: Option<RecallDetail>,
    /// Only with detail=overview. Limit positions per page (1–64). With hints, default 8. Larger pages cost more context. Order and byte limit stay fixed. Send any cursor alone.
    #[schemars(default, with = "u8", skip_serializing_if = "Option::is_none", extend("minimum"=1,"maximum"=64))]
    page_size: Option<u8>,
    /// Reuse both cutoffs from a previous read. Omit valid_at and known_at.
    #[schemars(default, with = "String", skip_serializing_if = "Option::is_none")]
    snapshot: Option<String>,
    /// When the evidence must be valid. Defaults to server time. Set this for a different reference date.
    #[schemars(default,with="String",skip_serializing_if="Option::is_none", extend("format"="date-time"))]
    valid_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Only include evidence recorded by this time. Defaults to server time. Omit to use what is known now.
    #[schemars(default,with="String",skip_serializing_if="Option::is_none", extend("format"="date-time"))]
    known_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Restrict dates independently of search words. Choose an axis and at least one bound. Omit response-only inferred.
    #[schemars(
        default,
        with = "RecallWindow",
        skip_serializing_if = "Option::is_none"
    )]
    window: Option<RecallWindow>,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("anyOf"=[{"required":["from"]},{"required":["before"]}]))]
struct RecallWindow {
    /// Use observation for when something was observed, recording for when it was stored, or event for explicit occurrence days. An ambiguous axis leaves the range unapplied.
    #[schemars(default, with = "WindowAxis", skip_serializing_if = "Option::is_none")]
    axis: Option<WindowAxis>,
    /// Inclusive start. UTC date (YYYY-MM-DD) or RFC 3339 instant with offset.
    #[schemars(default, with = "String", skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    /// Exclusive end. UTC date (YYYY-MM-DD) or RFC 3339 instant with offset.
    #[schemars(default, with = "String", skip_serializing_if = "Option::is_none")]
    before: Option<String>,
}
impl RecallParams {
    /// Parse the original selection interface without losing an explicit cap.
    /// Use [Self::parse_page] for inputs that may set `page_size`.
    pub fn parse(value: serde_json::Value) -> Result<RecallRequest, crate::MemoryError> {
        let page = Self::parse_page(value)?;
        if page.page_size.is_some() {
            return Err(crate::MemoryError::Validation(
                "Use RecallParams::parse_page for page_size.".into(),
            ));
        }
        Ok(page.request)
    }

    pub fn parse_page(value: Value) -> Result<RecallPageRequest, crate::MemoryError> {
        Self::parse_input(value)
            .map_err(|(_, message)| crate::MemoryError::Validation(message.into()))
    }

    /// Only static, caller-safe advice crosses the CLI and MCP boundaries.
    pub(crate) fn parse_input(
        mut value: Value,
    ) -> Result<RecallPageRequest, (&'static str, &'static str)> {
        let invalid = || {
            (
                "input",
                "Use query, hints or ids with optional filters, or cursor alone. Omit unused fields.",
            )
        };
        let fields = value.as_object().ok_or_else(invalid)?;
        if fields.contains_key("cursor") && fields.len() != 1 {
            return Err((
                "cursor",
                "Send the cursor alone. It carries the detail level and filters. With selection_limit, narrow the query or window on the same snapshot for matches outside this selection.",
            ));
        }
        let bad_size = || {
            (
                "page_size",
                "Use an integer from 1 to 64 with detail=overview.",
            )
        };
        // JSON Schema integers include values such as 1.0 and 1e1.
        let page_size = fields
            .get("page_size")
            .map(|v| {
                v.as_f64()
                    .filter(|n| n.fract() == 0.0 && (1.0..=64.0).contains(n))
                    .map(|n| n as u8)
                    .ok_or_else(bad_size)
            })
            .transpose()?;
        if fields
            .get("hints")
            .is_some_and(|v| v.as_str().is_none_or(|s| s.trim().is_empty()))
        {
            return Err(("hints", "Supply hints as one non-empty string."));
        }
        if fields.contains_key("include_partial")
            && (!fields.contains_key("query") || fields.contains_key("hints"))
        {
            return Err((
                "include_partial",
                "Use include_partial only with query and without hints.",
            ));
        }
        if fields
            .get("window")
            .and_then(|w| w.get("inferred"))
            .is_some()
        {
            return Err((
                "window",
                "Reuse the applied axis and present bounds (from, before). Omit the response-only inferred field.",
            ));
        }
        if fields.values().any(Value::is_null)
            || fields
                .get("window")
                .and_then(Value::as_object)
                .is_some_and(|window| window.values().any(Value::is_null))
        {
            return Err(invalid());
        }
        if let Some(size) = page_size {
            value["page_size"] = Value::from(size);
        }
        let p: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        let detail = p.detail.unwrap_or_default();
        let selector = match (p.query, p.hints, p.ids, p.cursor) {
            (None, None, None, Some(key)) => {
                return RecallPageRequest::new(RecallRequest::Resume(key), None)
                    .map_err(|_| invalid());
            }
            (query, Some(hints), None, None)
                if !hints.trim().is_empty()
                    && query.as_ref().is_none_or(|q| !q.trim().is_empty()) =>
            {
                RecallSelector::Hints { query, hints }
            }
            (Some(q), None, None, None) if !q.trim().is_empty() => match p.include_partial {
                Some(true) => RecallSelector::ExpandedQuery(q),
                Some(false) => RecallSelector::Query(q),
                None => RecallSelector::AutomaticQuery(q),
            },
            (None, None, Some(ids), None) if !ids.is_empty() => RecallSelector::Ids(ids),
            _ => return Err(invalid()),
        };
        let boundary = match p.snapshot {
            Some(key) if p.valid_at.is_none() && p.known_at.is_none() => {
                RecallBoundary::Snapshot(key)
            }
            Some(_) => {
                return Err((
                    "snapshot",
                    "A snapshot replaces both valid_at and known_at. Omit both cutoffs or start a new selection.",
                ));
            }
            None => RecallBoundary::Times {
                valid_at: p.valid_at,
                known_at: p.known_at,
            },
        };
        let query = selector.query_text().unwrap_or_default();
        let window = p
            .window
            .map(|w| EvidenceWindow::resolve(w.axis, w.from.as_deref(), w.before.as_deref(), query))
            .transpose()
            .map_err(|_| ("window", "Supply from or before as a UTC date or RFC 3339 instant. If both are present, from must precede before."))?;
        RecallPageRequest::new(
            RecallRequest::Select {
                selector,
                boundary,
                window,
                detail,
            },
            p.page_size,
        )
        .map_err(|_| bad_size())
    }
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RetractParams {
    /// Source or claim IDs, up to 128 UTF-8 bytes each.
    #[schemars(schema_with = "addressed_ids")]
    pub ids: Vec<String>,
    /// Audit reason, up to 4096 UTF-8 bytes.
    #[schemars(extend("pattern"=r"\S","maxLength"=crate::memory::api::MAX_WITHDRAWAL_REASON_BYTES))]
    pub reason: String,
}

#[derive(serde::Serialize)]
#[serde(untagged)]
pub(crate) enum Position {
    Observation(Box<RememberItem>),
    Malformed(Value),
}

impl Position {
    fn decode(value: Value) -> Self {
        if value
            .as_object()
            .is_some_and(|fields| !fields.values().any(Value::is_null))
            && let Ok(item) = RememberItem::deserialize(&value)
        {
            return Self::Observation(Box::new(item));
        }
        Self::Malformed(value)
    }
}

impl BatchPosition for Position {
    fn content_bytes(&self) -> usize {
        match self {
            Self::Observation(item) => item.content_bytes(),
            Self::Malformed(value) => value["content"].as_str().map_or(0, str::len),
        }
    }

    fn observation(&self) -> Result<&RememberItem, ItemRejection> {
        match self {
            Self::Observation(item) => item.observation(),
            Self::Malformed(value) => {
                let field = if !value["content"].is_string() {
                    Some("content")
                } else if value
                    .get("identity")
                    .is_some_and(|v| IdentityAssertion::deserialize(v).is_err())
                {
                    Some("identity")
                } else {
                    [
                        "observed_at",
                        "valid_from",
                        "corrects",
                        "interpretation",
                        "source_ref",
                        "origin",
                    ]
                    .into_iter()
                    .find(|f| value.get(*f).is_some_and(|v| !v.is_string()))
                };
                Err(ItemRejection {
                    code: "invalid_item".into(),
                    field: field.map(str::to_owned),
                    message: "Supply an observation matching the item schema. Omit unknown values."
                        .into(),
                })
            }
        }
    }
}

/// Measure the same bounded content at HTTP admission and tool dispatch.
/// A malformed position cannot hide the bytes of its valid siblings.
pub(crate) fn observation_bytes(items: &[Value]) -> Option<u64> {
    let sizes = items
        .iter()
        .map(|item| item["content"].as_str().map_or(0, str::len));
    crate::memory::api::bounded_observations(sizes.clone()).then(|| sizes.sum::<usize>() as u64)
}

pub(crate) fn parse_remember(
    raw: Value,
    limit: usize,
) -> Result<(SubmittedBatch<Position>, String), (&'static str, &'static str)> {
    let encoded = raw.to_string();
    if encoded.len() > limit {
        return Err(("items", "Reduce the request size."));
    }
    if raw
        .get("idempotency_key")
        .is_some_and(|v| !v.as_str().is_some_and(crate::memory::api::valid_retry_key))
    {
        return Err((
            "idempotency_key",
            "Supply a nonblank retry key of at most 512 bytes.",
        ));
    }
    let batch = serde_json::from_value::<SubmittedBatch<Value>>(raw).map_err(|_| {
        (
            "items",
            "Supply an items array and optional idempotency_key.",
        )
    })?;
    if observation_bytes(&batch.items).is_none() {
        return Err((
            "items",
            "Supply 1 to 64 observations of at most 256 KiB of content each.",
        ));
    }
    Ok((
        SubmittedBatch {
            items: batch.items.into_iter().map(Position::decode).collect(),
            idempotency_key: batch.idempotency_key,
        },
        encoded,
    ))
}

/// Parameters for the `ingest` tool.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct IngestParams {
    /// Type of source (e.g., "email", "tfs_work_item", "document")
    pub source_type: String,
    /// Unique identifier for the source
    pub source_id: String,
    /// Content to ingest
    pub content: String,
    /// Reference timestamp (ISO 8601 format)
    pub t_ref: String,
    /// Deprecated compatibility field. Omit it: transaction time is assigned by the memory server.
    pub t_ingested: Option<String>,
    /// Policy tags (optional)
    #[serde(default)]
    pub policy_tags: Vec<String>,
    /// Producer-declared identity of an ordered source stream (optional).
    pub source_group: Option<String>,
    /// One-based turn position within source_group (optional; supply both).
    pub source_position: Option<u64>,
}

/// Parameters for the `explain` tool.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ExplainParams {
    /// JSON array string of context items to explain.
    ///
    /// Accepted forms inside the JSON array:
    /// - objects with snake_case keys such as `content`, `quote`, `fact_id`, and `source_episode`
    /// - plain source ID strings such as `episode:abc123`
    pub context_items: String,
    /// Request compact (token-efficient) response. Defaults to true.
    #[serde(default = "crate::tools::parsers::default_compact")]
    pub compact: bool,
    /// Zero-based Unicode scalar offset into one selected source.
    pub source_offset: Option<usize>,
    /// Maximum scalars for an explicit source read (at most 8000).
    pub source_limit_scalars: Option<usize>,
    /// Zero-based offset into one item's ordered provenance.
    pub provenance_offset: Option<usize>,
    /// Zero-based offset selecting one submitted context item.
    pub item_offset: Option<usize>,
}

impl Default for ExplainParams {
    fn default() -> Self {
        Self {
            context_items: String::new(),
            compact: crate::tools::parsers::default_compact(),
            source_offset: None,
            source_limit_scalars: None,
            provenance_offset: None,
            item_offset: None,
        }
    }
}

/// Parameters for the `extract` tool.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ExtractParams {
    /// Episode ID to extract from (optional if content provided).
    /// Use the canonical `episode:<id>` form exactly as returned by `ingest`;
    /// a bare hex ID without the `episode:` prefix is rejected.
    pub episode_id: Option<String>,
    /// Content to analyze (optional if episode_id provided)
    pub content: Option<String>,
    /// Alternative content field
    pub text: Option<String>,
    /// Source type (default: "ad-hoc")
    pub source_type: Option<String>,
    /// Source ID (optional)
    pub source_id: Option<String>,
    /// Reference timestamp (ISO 8601 format, optional)
    pub t_ref: Option<String>,

    /// Custom zero-shot entity labels for GLiNER (opt-in, overrides default labels)
    pub zero_shot_labels: Option<Vec<String>>,
    /// Include extracted statements and supporting source quotes in the result;
    /// callers can set this to false to request the compact response.
    #[serde(default = "default_include_fact_evidence")]
    #[schemars(default = "default_include_fact_evidence")]
    pub include_fact_evidence: bool,
}

fn default_include_fact_evidence() -> bool {
    true
}

/// Parameters for the `resolve` tool.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ResolveParams {
    /// Type of entity (e.g., "person", "project", "company")
    pub entity_type: String,
    /// Canonical name for the entity
    pub canonical_name: String,
    /// Known aliases for the entity
    #[serde(default)]
    pub aliases: Vec<String>,
}

/// Parameters for the `invalidate` tool.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct InvalidateParams {
    /// ID of the fact to invalidate.
    /// Use the canonical `fact:<id>` form exactly as returned by `extract`;
    /// a bare hex ID without the `fact:` prefix is rejected.
    pub fact_id: String,
    /// Reason for invalidation
    pub reason: String,
    /// Timestamp when fact became invalid (ISO 8601 format)
    pub t_invalid: String,
}

/// Parameters for the `assemble_context` tool.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct AssembleContextParams {
    /// The query to assemble context for
    pub query: String,

    /// Optional fact types to include in the response
    #[serde(default)]
    pub fact_types: Vec<String>,
    /// The timestamp to assemble context as-of (ISO 8601 format, default: now)
    #[serde(default)]
    pub as_of: String,
    /// Valid-time boundary (ISO 8601), independent of server knowledge time.
    #[serde(default)]
    pub valid_at: Option<String>,
    /// Server-knowledge boundary (ISO 8601), resolved to a committed revision.
    #[serde(default)]
    pub known_at: Option<String>,
    /// Exact committed knowledge revision; mutually exclusive with known_at.
    #[serde(default)]
    pub known_revision: Option<i64>,
    /// Maximum number of facts to return (default: 5)
    #[serde(default = "crate::tools::parsers::default_budget")]
    pub budget: i32,
    /// Optional retrieval view mode (for example, "timeline")
    pub view_mode: Option<String>,
    /// Optional lower bound for result timestamps (ISO 8601 format)
    pub window_start: Option<String>,
    /// Optional upper bound for result timestamps (ISO 8601 format)
    pub window_end: Option<String>,
    /// Request compact (token-efficient) response. Defaults to true.
    /// Set to false for verbose debug output including full rationale strings.
    #[serde(default = "crate::tools::parsers::default_compact")]
    pub compact: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema_json<T: JsonSchema>() -> serde_json::Value {
        serde_json::to_value(schemars::schema_for!(T)).expect("schema json")
    }

    #[test]
    fn ingest_params_schema_exposes_expected_fields() {
        let schema = schema_json::<IngestParams>();
        let properties = schema["properties"].as_object().expect("properties object");

        // Public MCP tool parameters use snake_case keys only.
        for key in [
            "source_type",
            "source_id",
            "content",
            "t_ref",
            "t_ingested",
            "policy_tags",
            "source_group",
            "source_position",
        ] {
            assert!(properties.contains_key(key), "missing property {key}");
        }

        for key in ["sourceType", "sourceId", "tRef", "tIngested", "policyTags"] {
            assert!(
                !properties.contains_key(key),
                "unexpected camelCase property {key}"
            );
        }
    }

    #[test]
    fn ingest_params_accepts_ordered_source_stream() {
        let params: IngestParams = serde_json::from_value(serde_json::json!({
            "source_type": "conversation",
            "source_id": "dialogue:1",
            "content": "A turn",
            "t_ref": "2026-01-01T00:00:00Z",
            "source_group": "dialogue",
            "source_position": 1
        }))
        .expect("source order is part of the ingest contract");
        assert_eq!(params.source_group.as_deref(), Some("dialogue"));
        assert_eq!(params.source_position, Some(1));
    }

    #[test]
    fn ingest_params_reject_legacy_partition_fields() {
        let err = serde_json::from_value::<IngestParams>(serde_json::json!({
            "source_type": "email",
            "source_id": "msg-1",
            "content": "hello",
            "t_ref": "2026-01-01T00:00:00Z",
            "scope": "org"
        }))
        .expect_err("legacy scope must be rejected");
        assert!(err.to_string().contains("scope"));

        let err = serde_json::from_value::<IngestParams>(serde_json::json!({
            "source_type": "email",
            "source_id": "msg-1",
            "content": "hello",
            "t_ref": "2026-01-01T00:00:00Z",
            "project": "atlas"
        }))
        .expect_err("legacy project must be rejected");
        assert!(err.to_string().contains("project"));
    }

    #[test]
    fn ingest_params_reject_camel_case_fields() {
        let err = serde_json::from_value::<IngestParams>(serde_json::json!({
            "sourceType": "email",
            "sourceId": "msg-1",
            "content": "hello",
            "tRef": "2026-01-01T00:00:00Z"
        }))
        .expect_err("camelCase ingest params should be rejected");

        assert!(
            err.to_string().contains("sourceType") || err.to_string().contains("sourceId"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn resolve_params_schema_models_aliases_as_string_array() {
        let schema = schema_json::<ResolveParams>();
        let aliases = &schema["properties"]["aliases"];

        assert_eq!(aliases["type"], "array");
        assert_eq!(aliases["items"]["type"], "string");
    }

    #[test]
    fn explain_params_schema_requires_json_array_string() {
        let schema = schema_json::<ExplainParams>();
        assert_eq!(schema["properties"]["context_items"]["type"], "string");
        assert!(schema["properties"].get("contextItems").is_none());
        assert_eq!(schema["properties"]["compact"]["type"], "boolean");
    }

    #[test]
    fn explain_params_compact_defaults_true_when_omitted() {
        let params: ExplainParams =
            serde_json::from_value(serde_json::json!({"context_items": "[]"})).unwrap();
        assert!(params.compact, "compact must default to true");
    }

    #[test]
    fn explain_params_compact_explicit_false() {
        let params: ExplainParams =
            serde_json::from_value(serde_json::json!({"context_items": "[]", "compact": false}))
                .unwrap();
        assert!(!params.compact);
    }

    #[test]
    fn extract_params_schema_exposes_both_episode_and_inline_content_entry_points() {
        let schema = schema_json::<ExtractParams>();
        let properties = schema["properties"].as_object().expect("properties object");

        // Public MCP tool parameters use snake_case keys only.
        for key in [
            "episode_id",
            "content",
            "text",
            "source_type",
            "source_id",
            "t_ref",
            "zero_shot_labels",
        ] {
            assert!(properties.contains_key(key), "missing property {key}");
        }

        for key in [
            "episodeId",
            "sourceType",
            "sourceId",
            "tRef",
            "zeroShotLabels",
        ] {
            assert!(
                !properties.contains_key(key),
                "unexpected camelCase property {key}"
            );
        }

        // Verify zero_shot_labels is an optional array of strings.
        assert_eq!(
            properties["zero_shot_labels"]["type"],
            serde_json::json!(["array", "null"])
        );

        // Verify the items in zero_shot_labels array are strings.
        let zero_shot_labels_schema = &properties["zero_shot_labels"];
        assert_eq!(
            zero_shot_labels_schema["items"]["type"], "string",
            "zero_shot_labels items should be strings"
        );
    }

    #[test]
    fn extract_params_reject_nested_payload_and_camel_case_fields() {
        let camel_case_err = serde_json::from_value::<ExtractParams>(serde_json::json!({
            "episodeId": "episode:123"
        }))
        .expect_err("camelCase extract params should be rejected");
        assert!(
            camel_case_err.to_string().contains("episodeId"),
            "unexpected error: {camel_case_err}"
        );

        let payload_err = serde_json::from_value::<ExtractParams>(serde_json::json!({
            "payload": {
                "episode_id": "episode:123"
            }
        }))
        .expect_err("nested payload wrapper should be rejected");
        assert!(
            payload_err.to_string().contains("payload"),
            "unexpected error: {payload_err}"
        );
    }

    #[test]
    fn record_id_fields_document_canonical_table_prefix_form() {
        let extract = schema_json::<ExtractParams>();
        let episode_description = extract["properties"]["episode_id"]["description"]
            .as_str()
            .expect("episode_id description");
        assert!(
            episode_description.contains("episode:<id>"),
            "episode_id description must name the canonical form: {episode_description}"
        );

        let invalidate = schema_json::<InvalidateParams>();
        let fact_description = invalidate["properties"]["fact_id"]["description"]
            .as_str()
            .expect("fact_id description");
        assert!(
            fact_description.contains("fact:<id>"),
            "fact_id description must name the canonical form: {fact_description}"
        );
    }

    #[test]
    fn assemble_context_params_schema_keeps_flat_primitives() {
        let schema = schema_json::<AssembleContextParams>();
        let properties = schema["properties"].as_object().expect("properties object");

        // Public MCP tool parameters use snake_case keys only.
        assert_eq!(properties["query"]["type"], "string");
        assert!(!properties.contains_key("scope"));
        assert!(!properties.contains_key("project"));
        assert_eq!(properties["fact_types"]["type"], "array");
        assert_eq!(properties["as_of"]["type"], "string");
        assert_eq!(
            properties["valid_at"]["type"],
            serde_json::json!(["string", "null"])
        );
        assert_eq!(
            properties["known_at"]["type"],
            serde_json::json!(["string", "null"])
        );
        assert_eq!(
            properties["known_revision"]["type"],
            serde_json::json!(["integer", "null"])
        );
        assert_eq!(properties["budget"]["type"], "integer");
        assert_eq!(
            properties["view_mode"]["type"],
            serde_json::json!(["string", "null"])
        );
        assert_eq!(
            properties["window_start"]["type"],
            serde_json::json!(["string", "null"])
        );
        assert_eq!(
            properties["window_end"]["type"],
            serde_json::json!(["string", "null"])
        );

        for key in ["factTypes", "asOf", "viewMode", "windowStart", "windowEnd"] {
            assert!(
                !properties.contains_key(key),
                "unexpected camelCase property {key}"
            );
        }

        // compact is an optional boolean (not required).
        assert_eq!(properties["compact"]["type"], "boolean");
        let required = schema["required"].as_array().cloned().unwrap_or_default();
        assert!(
            !required.iter().any(|v| v.as_str() == Some("compact")),
            "compact must not be a required property"
        );
    }

    #[test]
    fn assemble_context_params_compact_defaults_true_when_omitted() {
        let params: AssembleContextParams = serde_json::from_value(serde_json::json!({
            "query": "q"
        }))
        .unwrap();
        assert!(
            serde_json::from_value::<AssembleContextParams>(serde_json::json!({
                "query": "q",
                "scope": "org"
            }))
            .is_err()
        );
        assert!(params.compact, "compact must default to true");
    }

    #[test]
    fn assemble_context_params_deserializes_independent_temporal_axes() {
        let params: AssembleContextParams = serde_json::from_value(serde_json::json!({
            "query": "maintenance window",
            "valid_at": "2026-11-01T00:00:00Z",
            "known_at": "2026-11-15T00:00:00Z"
        }))
        .expect("flat temporal parameters");

        assert_eq!(params.valid_at.as_deref(), Some("2026-11-01T00:00:00Z"));
        assert_eq!(params.known_at.as_deref(), Some("2026-11-15T00:00:00Z"));
        assert_eq!(params.known_revision, None);
    }
}
