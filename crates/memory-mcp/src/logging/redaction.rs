use super::upgrade;
use serde_json::Value;
use std::collections::HashMap;

/// Redact values whose field names can carry memory content, caller-controlled
/// source metadata, credentials, or opaque identifiers. This is the final
/// boundary shared by stderr, file logging, human formatting and JSON logging;
/// product responses and explicitly enabled query-history storage are separate
/// data contracts and are not altered here.
pub(super) fn sanitize_log_event(event: &HashMap<String, Value>) -> HashMap<String, Value> {
    event
        .iter()
        .map(|(key, value)| (key.clone(), sanitize_log_value(key, value)))
        .collect()
}

pub(super) fn sanitize_log_value(key: &str, value: &Value) -> Value {
    let normalized = key.to_ascii_lowercase().replace('-', "_");
    let structured_container =
        matches!(normalized.as_str(), "args" | "params" | "payload") && value.is_object();
    if (normalized == "namespace" && upgrade::run_id().is_some())
        || (is_sensitive_log_field(key) && !structured_container)
    {
        return Value::String("[redacted]".to_string());
    }

    match value {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), sanitize_log_value(key, value)))
                .collect(),
        ),
        Value::Array(values) => Value::Array(
            values
                .iter()
                .map(|value| sanitize_log_value("", value))
                .collect(),
        ),
        _ => value.clone(),
    }
}

fn is_sensitive_log_field(key: &str) -> bool {
    let normalized = key.to_ascii_lowercase().replace('-', "_");
    matches!(
        normalized.as_str(),
        "content"
            | "query"
            | "input"
            | "arguments"
            | "args"
            | "params"
            | "prompt"
            | "response"
            | "payload"
            | "path"
            | "url"
            | "uri"
            | "source"
            | "source_id"
            | "source_type"
            | "source_group"
            | "source_position"
            | "policy_tags"
            | "tags"
            | "labels"
            | "name"
            | "canonical_name"
            | "alias"
            | "aliases"
            | "fact_id"
            | "episode_id"
            | "entity_id"
            | "claim_id"
            | "record_id"
            | "error"
            | "message"
            | "detail"
            | "token"
            | "secret"
            | "credential"
            | "password"
            | "authorization"
            | "api_key"
            | "sql"
            | "statement"
    ) || normalized.ends_with("_content")
        || normalized.ends_with("_query")
        || normalized.ends_with("_input")
        || normalized.ends_with("_name")
        || normalized.ends_with("_alias")
        || normalized.ends_with("_prompt")
        || normalized.ends_with("_source_id")
        || normalized.ends_with("_source_type")
        || normalized.ends_with("_source_group")
        || normalized.ends_with("_path")
        || normalized.ends_with("_url")
        || normalized.ends_with("_uri")
        || normalized.ends_with("_fact_id")
        || normalized.ends_with("_episode_id")
        || normalized.ends_with("_entity_id")
        || normalized.ends_with("_claim_id")
        || normalized.ends_with("_record_id")
        || normalized.ends_with("_token")
        || normalized.ends_with("_secret")
        || normalized.ends_with("_credential")
        || normalized.ends_with("_password")
        || normalized.ends_with("_authorization")
        || normalized.ends_with("_api_key")
}
