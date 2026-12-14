use super::*;
#[cfg(feature = "streamable-http")]
struct CompletedTaskFixture;

#[cfg(feature = "streamable-http")]
#[async_trait::async_trait]
impl crate::provisioning::api::DurableTaskPort for CompletedTaskFixture {
    async fn enqueue(&self, _: String, _: Value) -> Result<String, crate::error::MemoryError> {
        Ok("task-1".into())
    }
    async fn load(
        &self,
        id: &str,
    ) -> Result<Option<crate::provisioning::api::TaskView>, crate::error::MemoryError> {
        if id != "task-1" {
            return Ok(None);
        }
        let created = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
            .unwrap()
            .to_utc();
        let updated = chrono::DateTime::parse_from_rfc3339("2026-01-02T00:00:00Z")
            .unwrap()
            .to_utc();
        Ok(Some(crate::provisioning::api::TaskView {
            task_id: "task-1".into(),
            state: crate::provisioning::api::TaskState::CompletedBeforeCancel,
            created_at: created,
            updated_at: updated,
            retention_expiry: created + chrono::Duration::days(3),
            progress: None,
            result: Some(json!({"status": "success", "result": "extracted"})),
            error: None,
        }))
    }
    async fn set_cancellation_intent(&self, _: &str) -> Result<(), crate::error::MemoryError> {
        Err(crate::error::MemoryError::NotFound("task not found".into()))
    }
}

#[cfg(feature = "streamable-http")]
struct FailedTaskFixture;

#[cfg(feature = "streamable-http")]
struct ToolErrorTaskFixture;

#[cfg(feature = "streamable-http")]
#[async_trait::async_trait]
impl crate::provisioning::api::DurableTaskPort for ToolErrorTaskFixture {
    async fn enqueue(&self, _: String, _: Value) -> Result<String, crate::error::MemoryError> {
        Ok("task-1".into())
    }
    async fn load(
        &self,
        id: &str,
    ) -> Result<Option<crate::provisioning::api::TaskView>, crate::error::MemoryError> {
        Ok(CompletedTaskFixture.load(id).await?.map(|mut task| {
                task.result = Some(json!({"mcp_tool_error_v1":{"code":-32602,"message":"invalid input","data":{"guidance":"correct it"}}}));
                task
            }))
    }
    async fn set_cancellation_intent(&self, _: &str) -> Result<(), crate::error::MemoryError> {
        Ok(())
    }
}

#[cfg(feature = "streamable-http")]
#[async_trait::async_trait]
impl crate::provisioning::api::DurableTaskPort for FailedTaskFixture {
    async fn enqueue(&self, _: String, _: Value) -> Result<String, crate::error::MemoryError> {
        Ok("task-1".into())
    }
    async fn load(
        &self,
        id: &str,
    ) -> Result<Option<crate::provisioning::api::TaskView>, crate::error::MemoryError> {
        Ok(CompletedTaskFixture.load(id).await?.map(|mut task| {
                task.state = crate::provisioning::api::TaskState::Failed;
                task.result = None;
                task.error = Some(json!({"code": -32602, "message": "episode missing", "data": {"guidance": "check the ID"}}));
                task
            }))
    }
    async fn set_cancellation_intent(&self, _: &str) -> Result<(), crate::error::MemoryError> {
        Ok(())
    }
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn durable_failed_task_returns_the_original_protocol_error() {
    use rmcp::ServiceExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let server = create_test_mcp()
        .await
        .with_durable_tasks(Arc::new(FailedTaskFixture));
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { server.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":1, "method":"tasks/get", "params":{
        "taskId":"task-1", "_meta": {
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
        }
    }});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["result"]["status"], "failed", "{response}");
    assert_eq!(
        response["result"]["error"],
        json!({"code": -32602, "message": "episode missing", "data": {"guidance": "check the ID"}})
    );
    drop(writer);
    task.abort();
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn cancelling_unknown_durable_task_returns_invalid_params() {
    use rmcp::ServiceExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let server = create_test_mcp()
        .await
        .with_durable_tasks(Arc::new(CompletedTaskFixture));
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { server.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":1, "method":"tasks/cancel", "params":{
        "taskId":"missing", "_meta": {
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
        }
    }});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["error"]["code"], -32602, "{response}");
    drop(writer);
    task.abort();
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn durable_task_ignores_unknown_input_responses() {
    use rmcp::ServiceExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let server = create_test_mcp()
        .await
        .with_durable_tasks(Arc::new(CompletedTaskFixture));
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { server.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":1, "method":"tasks/update", "params":{
        "taskId":"task-1", "inputResponses":{"unknown":{"action":"accept"}}, "_meta": {
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
        }
    }});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["result"]["resultType"], "complete", "{response}");
    drop(writer);
    task.abort();
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn oversized_inline_extract_requires_tasks_capability() {
    use rmcp::ServiceExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let server = create_test_mcp().await.with_task_sync_max_bytes(1);
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { server.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
        "name":"extract", "arguments":{"content":"too large"}, "_meta": {
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{}
        }
    }});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["error"]["code"], -32021, "{response}");
    assert!(response["error"]["data"]["requiredCapabilities"]["extensions"]["io.modelcontextprotocol/tasks"].is_object(), "{response}");
    drop(writer);
    task.abort();
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn repeated_extract_returns_existing_task_status_and_timestamps() {
    use rmcp::ServiceExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let server = create_test_mcp()
        .await
        .with_durable_tasks(Arc::new(CompletedTaskFixture));
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { server.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
        "name":"extract", "arguments":{"content":"example"}, "_meta": {
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
        }
    }});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["result"]["status"], "completed", "{response}");
    assert_eq!(response["result"]["ttlMs"], 259_200_000);
    assert_eq!(response["result"]["createdAt"], "2026-01-01T00:00:00+00:00");
    assert_eq!(
        response["result"]["lastUpdatedAt"],
        "2026-01-02T00:00:00+00:00"
    );
    drop(writer);
    task.abort();
}

#[tokio::test]
async fn resource_list_rejects_an_invalid_cursor() {
    assert_invalid_resource_cursor("resources/list").await;
}

#[tokio::test]
async fn modern_stdio_can_open_and_cancel_an_empty_subscription() {
    use rmcp::ServiceExt;
    use std::time::Duration;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let server = create_test_mcp().await;
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { server.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":7, "method":"subscriptions/listen", "params":{
        "notifications":{"toolsListChanged":true}, "_meta": {
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{}
        }
    }});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(Duration::from_secs(5), reader.read_line(&mut line))
        .await
        .unwrap()
        .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(
        response["method"], "notifications/subscriptions/acknowledged",
        "{response}"
    );
    assert_eq!(response["params"]["notifications"], json!({}));
    assert_eq!(
        response["params"]["_meta"]["io.modelcontextprotocol/subscriptionId"],
        7
    );
    let cancel =
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}});
    writer
        .write_all(format!("{cancel}\n").as_bytes())
        .await
        .unwrap();
    let discovery = json!({"jsonrpc":"2.0", "id":8, "method":"server/discover", "params":{"_meta":{
        "io.modelcontextprotocol/protocolVersion":"2026-07-28",
        "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
        "io.modelcontextprotocol/clientCapabilities":{}
    }}});
    writer
        .write_all(format!("{discovery}\n").as_bytes())
        .await
        .unwrap();
    line.clear();
    tokio::time::timeout(Duration::from_secs(5), reader.read_line(&mut line))
        .await
        .unwrap()
        .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["id"], 8, "{response}");
    assert_eq!(response["result"]["resultType"], "complete", "{response}");
    drop(writer);
    task.abort();
}

#[tokio::test]
async fn task_get_requires_client_capability() {
    assert_task_capability_required("tasks/get", json!({"taskId":"missing"})).await;
}

#[tokio::test]
async fn task_cancel_requires_client_capability() {
    assert_task_capability_required("tasks/cancel", json!({"taskId":"missing"})).await;
}

#[tokio::test]
async fn task_update_requires_client_capability() {
    assert_task_capability_required(
        "tasks/update",
        json!({"taskId":"missing", "inputResponses":{}}),
    )
    .await;
}

async fn assert_task_capability_required(method: &str, mut params: Value) {
    use rmcp::ServiceExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion":"2026-07-28",
        "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
        "io.modelcontextprotocol/clientCapabilities":{}
    });
    let server = create_test_mcp().await;
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { server.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":1, "method":method, "params":params});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["error"]["code"], -32021, "{response}");
    assert!(response["error"]["data"]["requiredCapabilities"]["extensions"]["io.modelcontextprotocol/tasks"].is_object(), "{response}");
    drop(writer);
    task.abort();
}

#[tokio::test]
async fn resource_template_list_rejects_an_invalid_cursor() {
    assert_invalid_resource_cursor("resources/templates/list").await;
}

async fn assert_invalid_resource_cursor(method: &str) {
    use rmcp::ServiceExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let server = create_test_mcp().await;
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { server.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":1, "method":method, "params":{
            "cursor":"invalid", "_meta": {
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
                "io.modelcontextprotocol/clientCapabilities":{}
            }
    }});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["error"]["code"], -32602, "{method}: {response}");
    drop(writer);
    task.abort();
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn durable_completed_task_returns_the_original_tool_result() {
    use rmcp::ServiceExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let server = create_test_mcp()
        .await
        .with_durable_tasks(Arc::new(CompletedTaskFixture));
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { server.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":1, "method":"tasks/get", "params":{
        "taskId":"task-1", "_meta": {
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
        }
    }});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["result"]["status"], "completed", "{response}");
    assert_eq!(response["result"]["ttlMs"], 259_200_000);
    assert_eq!(
        response["result"]["result"]["structuredContent"]["result"],
        "extracted"
    );
    assert_eq!(
        response["result"]["lastUpdatedAt"],
        "2026-01-02T00:00:00+00:00"
    );
    drop(writer);
    task.abort();
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn durable_completed_task_exposes_stored_tool_error() {
    use rmcp::ServiceExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let server = create_test_mcp()
        .await
        .with_durable_tasks(Arc::new(ToolErrorTaskFixture));
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move { server.serve(server_io).await });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let request = json!({"jsonrpc":"2.0", "id":1, "method":"tasks/get", "params":{
        "taskId":"task-1", "_meta": {
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
        }
    }});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .unwrap()
    .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["result"]["status"], "completed", "{response}");
    assert_eq!(response["result"]["result"]["isError"], true, "{response}");
    assert!(
        response["result"]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("correct it")
    );
    drop(writer);
    task.abort();
}

struct BlockingExtractor {
    entered: Arc<tokio::sync::Notify>,
    dropped: Arc<tokio::sync::Notify>,
}

struct ExtractionDropped(Arc<tokio::sync::Notify>);
impl Drop for ExtractionDropped {
    fn drop(&mut self) {
        self.0.notify_one();
    }
}

#[async_trait::async_trait]
impl EntityExtractor for BlockingExtractor {
    fn scheduling(&self) -> crate::knowledge::entity_extraction::NerScheduling {
        crate::knowledge::entity_extraction::NerScheduling::Inline
    }

    async fn extract_candidates(
        &self,
        _: &str,
    ) -> Result<Vec<crate::models::EntityCandidate>, crate::error::MemoryError> {
        let _guard = ExtractionDropped(self.dropped.clone());
        self.entered.notify_one();
        std::future::pending().await
    }
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
// Integration test: embedded storage and the real rmcp HTTP transport.
async fn http_disconnect_cancels_inflight_extraction() {
    use std::time::Duration;

    let entered = Arc::new(tokio::sync::Notify::new());
    let dropped = Arc::new(tokio::sync::Notify::new());
    let server = create_test_mcp_with_extractor(Arc::new(BlockingExtractor {
        entered: entered.clone(),
        dropped: dropped.clone(),
    }))
    .await;
    let config = crate::http::transport::build_server_config(
        &crate::http::config::HttpConfig::default_for_test(),
    );
    let service = crate::http::transport::build_mcp_service(move || Ok(server.clone()), config);
    let request = axum::http::Request::builder()
        .method("POST")
        .uri("/mcp")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2026-07-28")
        .header("mcp-method", "tools/call")
        .header("mcp-name", "extract")
        .body(axum::body::Body::from(
            json!({
                "jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
                    "name":"extract", "arguments":{"content":"Alice met Bob."},
                    "_meta":{
                        "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                        "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
                        "io.modelcontextprotocol/clientCapabilities":{}
                    }
                }
            })
            .to_string(),
        ))
        .unwrap();
    let response = tokio::spawn(crate::http::transport::forward(service, request));
    tokio::time::timeout(Duration::from_secs(5), entered.notified())
        .await
        .expect("extraction starts");
    response.abort();
    assert!(
        response
            .await
            .expect_err("request is cancelled")
            .is_cancelled()
    );
    tokio::time::timeout(Duration::from_secs(5), dropped.notified())
        .await
        .expect("disconnect cancels extraction");
}

#[tokio::test]
async fn modern_stdio_cancellation_stops_work_and_suppresses_response() {
    use rmcp::ServiceExt;
    use std::time::Duration;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let entered = Arc::new(tokio::sync::Notify::new());
    let dropped = Arc::new(tokio::sync::Notify::new());
    let server = create_test_mcp_with_extractor(Arc::new(BlockingExtractor {
        entered: entered.clone(),
        dropped: dropped.clone(),
    }))
    .await;
    let (server_io, client_io) = tokio::io::duplex(8192);
    let task = tokio::spawn(async move {
        let service = server.serve(server_io).await.unwrap();
        service.waiting().await.unwrap();
    });
    let (reader, mut writer) = tokio::io::split(client_io);
    let mut reader = BufReader::new(reader);
    let meta = json!({"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}});
    let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{"name":"extract", "arguments":{"content":"Alice met Bob."}, "_meta":meta}});
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), entered.notified())
        .await
        .unwrap();
    let cancel =
        json!({"jsonrpc":"2.0", "method":"notifications/cancelled", "params":{"requestId":1}});
    writer
        .write_all(format!("{cancel}\n").as_bytes())
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), dropped.notified())
        .await
        .unwrap();
    let probe =
        json!({"jsonrpc":"2.0", "id":2, "method":"server/discover", "params":{"_meta":meta}});
    writer
        .write_all(format!("{probe}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(Duration::from_secs(5), reader.read_line(&mut line))
        .await
        .unwrap()
        .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(
        response["id"], 2,
        "cancelled request must not receive a response: {response}"
    );
    line.clear();
    assert!(
        tokio::time::timeout(Duration::from_millis(100), reader.read_line(&mut line))
            .await
            .is_err(),
        "unexpected response: {line}"
    );
    drop(writer);
    task.abort();
}
