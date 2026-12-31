//! Parameter structures for MCP tool calls.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(crate) use crate::tools::params::{
    AssembleContextParams, ExplainParams, ExtractParams, IngestParams, InvalidateParams,
    ResolveParams,
};

pub use crate::tools::params::RecallParams;

/// Parameters for the public `open_app` launcher.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[schemars(extend("allOf"=[
    {"if":{"required":["as_of"],"properties":{"as_of":{"type":"string"}}},
     "then":{"properties":{"app":{"enum":["graph","graph_path"]}}}},
    {"if":{"anyOf":[
        {"required":["time_axis"],"properties":{"time_axis":{"type":"string"}}},
        {"required":["as_of_left"],"properties":{"as_of_left":{"type":"string"}}},
        {"required":["as_of_right"],"properties":{"as_of_right":{"type":"string"}}}
    ]},"then":{"properties":{"app":{"enum":["diff","temporal_diff"]}}}},
    {"if":{"properties":{"app":{"enum":["inspector","memory_inspector"]}}},
     "then":{"required":["target_type","target_id"],"properties":{
         "target_type":{"enum":["entity","fact","episode"]},"target_id":{"type":"string"}}}},
    {"if":{"properties":{"app":{"enum":["diff","temporal_diff"]}}},
     "then":{"required":["as_of_left","as_of_right"],"properties":{
         "as_of_left":{"type":"string"},"as_of_right":{"type":"string"}},
         "oneOf":[
            {"properties":{"target_type":{"enum":["all",null]},"target_id":{"type":"null"}}},
            {"required":["target_id"],"properties":{"target_type":{"enum":["entity",null]},"target_id":{"type":"string","pattern":"^entity:.+"}}},
            {"required":["target_type","target_id"],"properties":{"target_type":{"const":"fact"},"target_id":{"type":"string","pattern":"^fact:.+"}}},
            {"required":["target_type","target_id"],"properties":{"target_type":{"const":"episode"},"target_id":{"type":"string","pattern":"^episode:.+"}}}
         ]}},
    {"if":{"properties":{"app":{"enum":["graph","graph_path"]}}},
     "then":{"required":["from_entity_id","to_entity_id"],"properties":{
         "from_entity_id":{"type":"string"},"to_entity_id":{"type":"string"}}}},
    {"if":{"properties":{"app":{"enum":["ingestion_review","ingestion"]}}},
     "then":{"oneOf":[
        {"required":["source_text"],"properties":{"source_text":{"type":"string","pattern":r"\S"}}},
        {"required":["draft_episode_id"],"properties":{"draft_episode_id":{"type":"string","pattern":r"\S"}}}
     ]}}
]))]
pub struct OpenAppParams {
    /// Public app identifier (for example: inspector, diff, ingestion_review, lifecycle, graph).
    #[schemars(extend("enum"=["inspector","diff","graph","ingestion_review","lifecycle",
        "memory_inspector","temporal_diff","graph_path","ingestion","lifecycle_console"]))]
    pub app: String,

    /// Use entity, fact or episode with a matching target_id. A diff defaults to all records without an ID, or entity with an ID.
    pub target_type: Option<String>,
    /// Record ID including its prefix, such as entity:atlas. Omit for a diff of all records.
    pub target_id: Option<String>,
    /// Source entity for graph navigation.
    pub from_entity_id: Option<String>,
    /// Destination entity for graph navigation.
    pub to_entity_id: Option<String>,
    /// Stores a draft episode immediately. Supply this or draft_episode_id, never both.
    pub source_text: Option<String>,
    /// Existing draft episode identifier for ingestion review.
    pub draft_episode_id: Option<String>,
    /// Graph only. ISO timestamp with an offset for both validity and recording.
    /// Omit to use the graph opening time. Inspector always shows current records.
    pub as_of: Option<String>,
    /// Left boundary timestamp for temporal diff.
    pub as_of_left: Option<String>,
    /// Right boundary timestamp for temporal diff.
    pub as_of_right: Option<String>,
    /// Diff only. Compare validity (valid, default) or recording time (ingested).
    #[schemars(extend("enum"=["valid","ingested",null]))]
    pub time_axis: Option<String>,
    /// Reserved for compatibility. Has no effect.
    pub view: Option<String>,
    /// Reserved for compatibility. Has no effect.
    pub cursor: Option<String>,
    /// Reserved for compatibility. Has no effect.
    pub page_size: Option<i32>,
    /// Maximum path depth for graph navigation.
    pub max_depth: Option<i32>,
    /// Positive seconds until a representable expiry on stdio. Omit for no expiry.
    /// HTTP sessions use the server lifetime policy.
    #[schemars(extend("minimum"=1))]
    pub ttl_seconds: Option<i64>,
}

/// Parameters for the public `app_command` bridge.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[schemars(extend("allOf"=[
    {"if":{"required":["dry_run"],"properties":{"dry_run":{"const":true}}},
     "then":{"properties":{"action":{"enum":crate::service::apps::PREVIEW_ACTIONS}}}},
    {"if":{"properties":{"action":{"enum":["approve_items","approve_ingestion_items","reject_items","reject_ingestion_items"]}}},
     "then":{"required":["item_ids"],"properties":{"item_ids":{"minItems":1}}}},
    {"if":{"properties":{"action":{"const":"edit_item"}}},
     "then":{"required":["item_id","patch_json"],"properties":{"item_id":{"type":"string"},"patch_json":{"type":"string"}}}},
    {"if":{"properties":{"action":{"enum":["archive_candidates","restore_archived"]}}},
     "then":{"required":["target_ids"],"properties":{"target_ids":{"minItems":1}}}},
    {"if":{"properties":{"action":{"const":"restore_archived"}}},
     "then":{"required":["confirmed"],"properties":{"confirmed":{"const":true}}}},
    {"if":{"properties":{"action":{"enum":crate::service::apps::PREVIEW_ACTIONS}}},
     "then":{"anyOf":[{"required":["dry_run"],"properties":{"dry_run":{"const":true}}},
                      {"required":["confirmed"],"properties":{"confirmed":{"const":true}}}]}},
    {"if":{"properties":{"action":{"const":"export_diff"}}},
     "then":{"required":["format"],"properties":{"format":{"type":"string"}}}},
    {"if":{"properties":{"action":{"enum":["expand_neighbors","open_edge_details"]}}},
     "then":{"required":["target_id"],"properties":{"target_id":{"type":"string"}}}},
    {"if":{"properties":{"action":{"const":"expand_neighbors"}}},
     "then":{"required":["direction"],"properties":{"direction":{"type":"string"}}}}
]))]
pub struct AppCommandParams {
    /// Session identifier returned by `open_app`.
    pub session_id: String,
    /// Action for the active session. edit_item marks an unclassified item edited, even with an empty patch. commit_review and commit_ingestion_review write approved and edited items and close the session.
    #[schemars(extend("enum"=[
        "approve_items","approve_ingestion_items","reject_items","reject_ingestion_items",
        "edit_item","commit_review","commit_ingestion_review","cancel_review","cancel_ingestion_review",
        "archive_candidates","restore_archived","recompute_decay","rebuild_communities",
        "export_diff","expand_neighbors","open_edge_details","use_path_as_context","close_session"
    ]))]
    pub action: String,
    /// Draft item identifiers for bulk review actions.
    #[serde(default)]
    pub item_ids: Vec<String>,
    /// Generic target identifiers for lifecycle and graph-like batch actions.
    #[serde(default)]
    pub target_ids: Vec<String>,
    /// Generic singular target identifier for graph-like session actions.
    pub target_id: Option<String>,
    /// Singular draft item identifier for edit-like actions.
    pub item_id: Option<String>,
    /// Optional JSON object payload encoded as a string for edit-like actions.
    pub patch_json: Option<String>,
    /// Optional rationale for rejection-like actions.
    pub reason: Option<String>,
    /// Preview archive_candidates, recompute_decay or rebuild_communities. Other actions reject true.
    pub dry_run: Option<bool>,
    /// Optional explicit confirmation flag for destructive actions.
    pub confirmed: Option<bool>,
    /// Optional export format for diff-like actions.
    pub format: Option<String>,
    /// Direction of expand_neighbors at the original graph cutoff.
    #[schemars(extend("enum"=["incoming","outgoing","both",null]))]
    pub direction: Option<String>,
    /// Optional graph traversal depth for graph exploration commands.
    pub depth: Option<i32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema_json<T: JsonSchema>() -> serde_json::Value {
        serde_json::to_value(schemars::schema_for!(T)).expect("schema json")
    }

    #[test]
    fn open_app_params_schema_is_scope_free() {
        let schema = schema_json::<OpenAppParams>();
        let properties = schema["properties"].as_object().expect("properties object");

        for key in [
            "app",
            "target_type",
            "target_id",
            "from_entity_id",
            "to_entity_id",
            "source_text",
            "draft_episode_id",
            "as_of",
            "as_of_left",
            "as_of_right",
            "time_axis",
            "view",
            "cursor",
            "page_size",
            "max_depth",
            "ttl_seconds",
        ] {
            assert!(properties.contains_key(key), "missing property {key}");
        }

        assert!(!properties.contains_key("scope"));
        assert!(
            !properties.contains_key("targetType"),
            "open_app should keep snake_case field names for parity"
        );

        let err = serde_json::from_value::<OpenAppParams>(serde_json::json!({
            "app": "graph",
            "scope": "org"
        }))
        .expect_err("legacy app scope must be rejected");
        assert!(err.to_string().contains("scope"));
    }

    #[test]
    fn app_command_params_schema_preserves_historical_snake_case_contract() {
        let schema = schema_json::<AppCommandParams>();
        let properties = schema["properties"].as_object().expect("properties object");

        for key in [
            "session_id",
            "action",
            "item_ids",
            "target_ids",
            "target_id",
            "item_id",
            "patch_json",
            "reason",
            "dry_run",
            "confirmed",
            "format",
            "direction",
            "depth",
        ] {
            assert!(properties.contains_key(key), "missing property {key}");
        }

        assert!(
            !properties.contains_key("sessionId"),
            "app_command should keep snake_case field names for parity"
        );
    }
}
