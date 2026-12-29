//! Classify SDK request decoding failures without accepting the untagged
//! `CustomRequest` fallback for malformed standard methods.
use rmcp::model::{self, ConstString};
use serde_json::Value;

/// Standard methods deliberately absent from this service's capability set.
/// Keep this explicit: adding a handler requires adding its grant policy too.
pub(crate) fn unimplemented_method(method: &str) -> bool {
    matches!(
        method,
        "completion/complete"
            | "logging/setLevel"
            | "prompts/get"
            | "prompts/list"
            | "resources/subscribe"
            | "resources/unsubscribe"
            | "resources/directory/read"
            | "tasks/list"
            | "tasks/result"
    )
}

/// Validates method-specific parameters only. Transport envelope, protocol
/// metadata and capability checks retain their own ordering and ownership.
/// Notifications and unreadable request IDs are left to the transport.
pub(crate) fn request_dispatch_error(
    frame: &Value,
    subscriptions: bool,
) -> Option<rmcp::ErrorData> {
    frame
        .get("id")
        .filter(|id| id.is_string() || id.is_i64() || id.is_u64())?;
    let method = frame.get("method")?.as_str()?;
    // Classify unavailable routes before inspecting their filters. HTTP
    // delivers this error only after authentication and grant checks.
    if unimplemented_method(method) || (method == "subscriptions/listen" && !subscriptions) {
        return Some(rmcp::ErrorData::new(
            model::ErrorCode::METHOD_NOT_FOUND,
            "method not found",
            None,
        ));
    }
    let mut request = serde_json::json!({"method":method});
    if let Some(params) = frame.get("params") {
        request["params"] = if let Some(params) = params.as_object() {
            Value::Object(
                params
                    .iter()
                    .filter(|(key, _)| key.as_str() != "_meta")
                    .map(|(key, value)| {
                        // The SDK validates arguments as an object, but leaves its
                        // contents to the tool. Do not copy large ingestion payloads
                        // merely to validate the outer tools/call request.
                        let value =
                            if method == "tools/call" && key == "arguments" && value.is_object() {
                                serde_json::json!({})
                            } else {
                                value.clone()
                            };
                        (key.clone(), value)
                    })
                    .collect(),
            )
        } else {
            params.clone()
        };
    }
    macro_rules! classify {
        ($($request:ident => $method:ident),+ $(,)?) => {
            match method {
                $(<model::$method as ConstString>::VALUE => {
                    serde_json::from_value::<model::$request>(request).err().map(|_| {
                        rmcp::ErrorData::invalid_params("invalid method parameters", None)
                    })
                })+
                _ => Some(rmcp::ErrorData::new(model::ErrorCode::METHOD_NOT_FOUND, "method not found", None)),
            }
        };
    }
    classify!(
        PingRequest => PingRequestMethod,
        InitializeRequest => InitializeResultMethod,
        DiscoverRequest => DiscoverRequestMethod,
        ListResourcesRequest => ListResourcesRequestMethod,
        ListResourceTemplatesRequest => ListResourceTemplatesRequestMethod,
        ReadResourceRequest => ReadResourceRequestMethod,
        SubscriptionsListenRequest => SubscriptionsListenRequestMethod,
        CallToolRequest => CallToolRequestMethod,
        ListToolsRequest => ListToolsRequestMethod,
        GetTaskRequest => GetTaskMethod,
        UpdateTaskRequest => UpdateTaskMethod,
        CancelTaskRequest => CancelTaskMethod,
        ListSkillsRequest => ListSkillsRequestMethod,
        GetSkillRequest => GetSkillRequestMethod,
    )
}

/// Restore task subscription fields that rmcp's typed filter currently drops.
/// Transports call this only for an available subscriptions/listen route.
pub(crate) fn task_subscription_error(frame: &Value) -> Option<rmcp::ErrorData> {
    if frame.get("method").and_then(Value::as_str) != Some("subscriptions/listen")
        || frame
            .pointer("/params/_meta/io.modelcontextprotocol~1protocolVersion")
            .and_then(Value::as_str)
            != Some("2026-07-28")
        || frame
            .get("id")
            .cloned()
            .and_then(|id| serde_json::from_value::<model::RequestId>(id).ok())
            .is_none()
    {
        return None;
    }
    let tasks = frame.pointer("/params/notifications/taskIds")?;
    let Some(tasks) = tasks
        .as_array()
        .filter(|ids| ids.iter().all(Value::is_string))
    else {
        return Some(rmcp::ErrorData::invalid_params(
            "taskIds must be an array of strings",
            None,
        ));
    };
    if tasks.is_empty() || frame.pointer("/params/_meta/io.modelcontextprotocol~1clientCapabilities/extensions/io.modelcontextprotocol~1tasks").is_some_and(Value::is_object) {
        return None;
    }
    Some(rmcp::ErrorData::missing_required_client_capability(
        model::ClientCapabilities::builder().enable_tasks().build(),
    ))
}

#[cfg(test)]
mod task_subscription_tests {
    use super::task_subscription_error;
    use serde_json::json;

    fn request(tasks: serde_json::Value, capabilities: serde_json::Value) -> serde_json::Value {
        json!({"id":7,"method":"subscriptions/listen","params":{
            "notifications":{"taskIds":tasks},"_meta":{
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientCapabilities":capabilities
            }
        }})
    }

    #[test]
    fn empty_task_filter_does_not_require_task_capability() {
        assert!(task_subscription_error(&request(json!([]), json!({}))).is_none());
    }

    #[test]
    fn malformed_task_filter_reports_invalid_params() {
        let error =
            task_subscription_error(&request(json!([7]), json!({}))).expect("invalid taskIds");
        assert_eq!(error.code.0, -32602);
    }

    #[test]
    fn malformed_task_capability_does_not_authorize_task_filter() {
        let error = task_subscription_error(&request(
            json!(["task-1"]),
            json!({"extensions":{"io.modelcontextprotocol/tasks":null}}),
        ))
        .expect("missing task capability");
        assert_eq!(error.code.0, -32021);
    }
}
