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
pub(crate) fn request_dispatch_error(frame: &Value) -> Option<rmcp::ErrorData> {
    frame
        .get("id")
        .filter(|id| id.is_string() || id.is_i64() || id.is_u64())?;
    let method = frame.get("method")?.as_str()?;
    if unimplemented_method(method) {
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
