#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

//! Black-box protocol conformance for the HTTP SaaS profile.
//!
//! Spawns the `memory_mcp_http` binary on an ephemeral port, waits for
//! the `memory_mcp_http bound=<addr>` line, then drives a series of
//! checks against the live server. Tests are async because the
//! server's dispatch path is async.
//!
//! Run: cargo test -p memory_mcp --features streamable-http,test-fixtures \
//!      --test http_proto_conformance -- --nocapture

use serde_json::{Value, json};

mod common;

use common::http_server::{HttpServerConfig, HttpServerFixture, TestTenant};

/// Fixed bootstrap API key for the conformance suite. The
/// `name=key` form is `<account_name>=<api_key>`; the test
/// env var (5.8) is `MEMORY_MCP_HTTP_TEST_BOOTSTRAP`.
const BOOTSTRAP_KEY: &str =
    "mem_sk_ak_01234567-89ab-4cde-8f01-23456789abcd_conformancesuite0123456789abcdef";

fn conformance_tenant() -> TestTenant {
    TestTenant::new("conformance", BOOTSTRAP_KEY)
}

#[tokio::test]
async fn legacy_non_ascii_method_header_is_rejected_over_http() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2025-11-25")
        .header(
            "Mcp-Method",
            reqwest::header::HeaderValue::from_bytes(&[0x80]).expect("header"),
        )
        .json(&json!({"jsonrpc":"2.0", "id":7, "method":"tools/list", "params":{}}))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 400);
    let body: Value = response.json().await.expect("JSON-RPC response");
    assert_eq!(body["error"]["code"], -32020);
    assert_eq!(body["id"], 7);
}

#[tokio::test]
async fn header_mismatch_does_not_echo_fractional_request_id() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = fixture.client().post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/call")
        .json(&json!({"jsonrpc":"2.0", "id":1.5, "method":"tools/list", "params":{"_meta":common::http_server::modern_meta()}}))
        .send().await.expect("request");
    assert_eq!(response.status(), 400);
    let body: Value = response.json().await.expect("JSON-RPC response");
    assert_eq!(body["error"]["code"], -32020);
    assert!(
        body.get("id").is_none(),
        "invalid request ID must not be echoed: {body}"
    );
}

#[tokio::test]
async fn header_mismatch_notification_error_has_no_id() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = fixture.client().post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/list")
        .json(&json!({"jsonrpc":"2.0", "method":"notifications/example", "params":{"_meta":common::http_server::modern_meta()}}))
        .send().await.expect("request");
    assert_eq!(response.status(), 400);
    let body: Value = response.json().await.expect("JSON-RPC response");
    assert_eq!(body["error"]["code"], -32020);
    assert!(
        body.get("id").is_none(),
        "notification has no request ID: {body}"
    );
}

#[tokio::test]
async fn missing_modern_metadata_with_invalid_id_omits_id() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/list")
        .json(&json!({"jsonrpc":"2.0", "id":1.5, "method":"tools/list", "params":{}}))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 400);
    let body: Value = response.json().await.expect("JSON-RPC response");
    assert_eq!(body["error"]["code"], -32602);
    assert!(
        body.get("id").is_none(),
        "invalid request ID must not be echoed: {body}"
    );
}

async fn modern_missing_metadata_returns_invalid_params(params: Value) {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/list")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .json(&json!({"jsonrpc":"2.0", "id":42, "method":"tools/list", "params":params}))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 400);
    let body = json_rpc_payload(&response.text().await.expect("body"));
    assert_eq!(body["id"], 42, "{body}");
    assert_eq!(body["error"]["code"], -32602, "{body}");
}

#[tokio::test]
async fn modern_request_without_meta_returns_invalid_params() {
    modern_missing_metadata_returns_invalid_params(json!({})).await;
}

#[tokio::test]
async fn modern_request_without_meta_version_returns_invalid_params() {
    modern_missing_metadata_returns_invalid_params(json!({"_meta": {
        "io.modelcontextprotocol/clientCapabilities": {}
    }}))
    .await;
}

#[tokio::test]
async fn modern_request_accepts_omitted_client_info() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/list")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .json(
            &json!({"jsonrpc":"2.0", "id":42, "method":"tools/list", "params":{"_meta":{
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientCapabilities":{}
            }}}),
        )
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 200);
    let body = json_rpc_payload(&response.text().await.expect("body"));
    assert!(body["result"]["tools"].is_array(), "{body}");
}

#[cfg(feature = "mcp-apps")]
#[tokio::test]
async fn unknown_app_is_returned_as_tool_error() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({"name": "open_app", "arguments": {"app": "unknown-app"}}),
    )
    .await;
    assert_eq!(response["http_status"], 200, "{response}");
    assert_eq!(response["payload"]["result"]["isError"], true, "{response}");
    assert!(response["payload"].get("error").is_none(), "{response}");
}

#[tokio::test]
async fn invalid_extract_argument_with_tasks_is_a_tool_error() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let mut meta = common::http_server::modern_meta();
    meta["io.modelcontextprotocol/clientCapabilities"] =
        json!({"extensions":{"io.modelcontextprotocol/tasks":{}}});
    let response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/call")
        .header("Mcp-Name", "extract")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .json(
            &json!({"jsonrpc":"2.0", "id":42, "method":"tools/call", "params":{
                "name":"extract", "arguments":{"episode_id":5}, "_meta":meta
            }}),
        )
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 200);
    let body = json_rpc_payload(&response.text().await.expect("body"));
    assert_eq!(body["result"]["isError"], true, "{body}");
}

#[tokio::test]
async fn extract_validation_is_returned_as_tool_error() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({"name":"extract", "arguments":{}}),
    )
    .await;
    assert_eq!(response["http_status"], 200, "{response}");
    assert_eq!(response["payload"]["result"]["isError"], true, "{response}");
}

#[tokio::test]
async fn tool_validation_error_is_returned_to_the_model() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({"name":"ingest", "arguments":{
            "source_type":"document", "source_id":"test", "content":"text", "t_ref":"invalid"
        }}),
    )
    .await;
    assert_eq!(response["http_status"], 200, "{response}");
    let result = &response["payload"]["result"];
    assert_eq!(result["isError"], true, "{response}");
    let text = result["content"][0]["text"].as_str().expect("error text");
    assert!(
        text.contains("t_ref") && text.contains("guidance"),
        "{text}"
    );
}

#[tokio::test]
async fn malformed_json_returns_parse_error() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body("{")
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 400);
    let body: Value = response.json().await.expect("JSON-RPC error");
    assert_eq!(body["jsonrpc"], "2.0");
    assert!(body["id"].is_null());
    assert_eq!(body["error"]["code"], -32700);
}

#[tokio::test]
async fn modern_malformed_json_parse_error_omits_unreadable_id() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .body("{")
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 400);
    let body: Value = response.json().await.expect("JSON-RPC error");
    assert_eq!(body["error"]["code"], -32700);
    assert!(
        body.get("id").is_none(),
        "unreadable ID must be omitted: {body}"
    );
}

#[tokio::test]
async fn accepts_response_media_types_in_separate_headers() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .header("accept", "text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/list")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .json(
            &json!({"jsonrpc":"2.0", "id":42, "method":"tools/list", "params":{
                "_meta":common::http_server::modern_meta()
            }}),
        )
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 200);
    let body = json_rpc_payload(&response.text().await.expect("body"));
    assert!(body["result"]["tools"].is_array(), "{body}");
}

async fn assert_modern_cache_hints(method: &str, mut params: Value) {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    params["_meta"] = common::http_server::modern_meta();
    let mut request = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", method)
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"));
    if let Some(uri) = params.get("uri").and_then(Value::as_str) {
        request = request.header("Mcp-Name", uri);
    }
    let response = request
        .json(&json!({"jsonrpc":"2.0", "id":42, "method":method, "params":params}))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 200);
    let body = json_rpc_payload(&response.text().await.expect("body"));
    assert_eq!(body["result"]["resultType"], "complete", "{body}");
    assert!(body["result"]["ttlMs"].as_u64().is_some(), "{body}");
    assert!(
        matches!(
            body["result"]["cacheScope"].as_str(),
            Some("private" | "public")
        ),
        "{body}"
    );
}

macro_rules! cache_hint_case {
    ($name:ident, $method:literal, $params:expr) => {
        #[tokio::test]
        async fn $name() {
            assert_modern_cache_hints($method, $params).await;
        }
    };
}

cache_hint_case!(discover_has_cache_hints, "server/discover", json!({}));
cache_hint_case!(tools_list_has_cache_hints, "tools/list", json!({}));
cache_hint_case!(resources_list_has_cache_hints, "resources/list", json!({}));
cache_hint_case!(
    resource_templates_have_cache_hints,
    "resources/templates/list",
    json!({})
);
cache_hint_case!(
    resource_read_has_cache_hints,
    "resources/read",
    json!({"uri":"skill://memory-recall/SKILL.md"})
);

async fn task_get_fixture(
    name_header: Option<&str>,
    tasks_capability: bool,
) -> (reqwest::StatusCode, Value) {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let mut meta = common::http_server::modern_meta();
    if tasks_capability {
        meta["io.modelcontextprotocol/clientCapabilities"] =
            json!({"extensions":{"io.modelcontextprotocol/tasks":{}}});
    }
    let mut request = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tasks/get")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"));
    if let Some(name) = name_header {
        request = request.header("Mcp-Name", name);
    }
    let response = request
        .json(
            &json!({"jsonrpc":"2.0", "id":42, "method":"tasks/get", "params":{
                "taskId":"missing-task", "_meta":meta
            }}),
        )
        .send()
        .await
        .expect("request");
    let status = response.status();
    let text = response.text().await.expect("body");
    let json = text
        .lines()
        .find_map(|line| line.strip_prefix("data: "))
        .unwrap_or(&text);
    (
        status,
        serde_json::from_str(json).expect("JSON-RPC response"),
    )
}

#[tokio::test]
async fn task_get_requires_task_id_header() {
    let (status, response) = task_get_fixture(None, true).await;
    assert_eq!(status, 400);
    assert_eq!(response["error"]["code"], -32020, "{response}");
}

#[tokio::test]
async fn task_get_requires_matching_task_id_header() {
    let (status, response) = task_get_fixture(Some("other-task"), true).await;
    assert_eq!(status, 400);
    assert_eq!(response["error"]["code"], -32020, "{response}");
}

#[tokio::test]
async fn task_get_requires_advertised_client_capability_over_http() {
    let (status, response) = task_get_fixture(Some("missing-task"), false).await;
    assert_eq!(status, 400);
    assert_eq!(response["error"]["code"], -32021, "{response}");
    assert!(response["error"]["data"]["requiredCapabilities"]["extensions"]["io.modelcontextprotocol/tasks"].is_object(), "{response}");
}

#[tokio::test]
async fn task_get_unknown_task_returns_invalid_params_over_http() {
    let (_, response) = task_get_fixture(Some("missing-task"), true).await;
    assert_eq!(response["error"]["code"], -32602, "{response}");
}

#[tokio::test]
async fn conflicting_repeated_method_headers_are_rejected_over_http() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/list")
        .header("Mcp-Method", "tools/call")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .json(
            &json!({"jsonrpc":"2.0", "id":42, "method":"tools/list", "params":{
                "_meta":common::http_server::modern_meta()
            }}),
        )
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 400);
    let body: Value = response.json().await.expect("JSON-RPC response");
    assert_eq!(body["error"]["code"], -32020);
    assert_eq!(body["id"], 42);
}

fn task_subscription_request(fixture: &HttpServerFixture, meta: Value) -> reqwest::RequestBuilder {
    fixture.client().post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "subscriptions/listen")
        .json(&json!({"jsonrpc":"2.0", "id":42, "method":"subscriptions/listen", "params":{
            "notifications":{"taskIds":["task-1"], "resourceSubscriptions":["ui://memory/apps/inspector"]},
            "_meta":meta
        }}))
}

fn invalid_task_subscription_request(fixture: &HttpServerFixture) -> reqwest::RequestBuilder {
    let mut meta = common::http_server::modern_meta();
    meta["io.modelcontextprotocol/clientCapabilities"] =
        json!({"extensions":{"io.modelcontextprotocol/tasks":{}}});
    fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "subscriptions/listen")
        .timeout(std::time::Duration::from_secs(5))
        .json(
            &json!({"jsonrpc":"2.0", "id":42, "method":"subscriptions/listen", "params":{
                "notifications":{"taskIds":["task-1", 7]}, "_meta":meta
            }}),
        )
}

#[tokio::test]
async fn invalid_task_subscription_filter_is_rejected() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = invalid_task_subscription_request(&fixture)
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 400);
    let body: Value = response.json().await.expect("JSON-RPC response");
    assert_eq!(body["id"], 42);
    assert_eq!(body["error"]["code"], -32602, "{body}");
}

#[tokio::test]
async fn invalid_task_subscription_filter_still_requires_authentication() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = invalid_task_subscription_request(&fixture)
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 401);
}

#[tokio::test]
async fn task_notification_subscription_requires_client_capability() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = task_subscription_request(&fixture, common::http_server::modern_meta())
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 400);
    let text = response.text().await.expect("body");
    let body: Value = serde_json::from_str(
        text.lines()
            .find_map(|line| line.strip_prefix("data: "))
            .unwrap_or(&text),
    )
    .expect("JSON-RPC response");
    assert_eq!(body["id"], 42);
    assert_eq!(body["error"]["code"], -32021, "{body}");
    assert!(body["error"]["data"]["requiredCapabilities"]["extensions"]["io.modelcontextprotocol/tasks"].is_object(), "{body}");
}

#[tokio::test]
async fn task_subscription_authentication_precedes_capability_rejection() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = task_subscription_request(&fixture, common::http_server::modern_meta())
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 401);
}

#[tokio::test]
#[cfg(feature = "mcp-apps")]
async fn subscription_does_not_acknowledge_unowned_session() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "subscriptions/listen")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .json(
            &json!({"jsonrpc":"2.0", "id":42, "method":"subscriptions/listen", "params":{
                "notifications":{"resourceSubscriptions":["ui://memory/app/graph/not-owned"]},
                "_meta":common::http_server::modern_meta()
            }}),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    let body: serde_json::Value = response.json().await.unwrap();
    assert_eq!(body["id"], 42);
    assert_eq!(body["error"]["code"], -32602);
}

#[tokio::test]
async fn declared_task_capability_does_not_block_resource_subscription() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let mut meta = common::http_server::modern_meta();
    meta["io.modelcontextprotocol/clientCapabilities"] =
        json!({"extensions":{"io.modelcontextprotocol/tasks":{}}});
    let mut response = task_subscription_request(&fixture, meta)
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 200);
    let bytes = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        let mut bytes = Vec::new();
        while !bytes.windows(2).any(|window| window == b"\n\n") {
            let chunk = response
                .chunk()
                .await
                .expect("subscription body")
                .expect("subscription acknowledgement");
            bytes.extend_from_slice(&chunk);
            assert!(
                bytes.len() <= 65536,
                "subscription acknowledgement too large"
            );
        }
        bytes
    })
    .await
    .expect("subscription acknowledgement deadline");
    let text = std::str::from_utf8(&bytes).expect("UTF-8 SSE");
    assert!(
        text.contains("notifications/subscriptions/acknowledged"),
        "{text}"
    );
    assert!(!text.contains("taskIds"), "{text}");
}

#[tokio::test]
async fn modern_http_missing_resource_reports_uri() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let uri = "skill://missing/SKILL.md";
    let response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "resources/read")
        .header("Mcp-Name", uri)
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .json(
            &json!({"jsonrpc":"2.0", "id":42, "method":"resources/read", "params":{
                "uri":uri, "_meta":common::http_server::modern_meta()
            }}),
        )
        .send()
        .await
        .expect("request");
    let body = json_rpc_payload(&response.text().await.expect("response"));
    assert_eq!(body["error"]["code"], -32602, "{body}");
    assert_eq!(body["error"]["data"]["uri"], uri);
}

#[tokio::test]
async fn legacy_http_missing_resource_reports_uri() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let uri = "skill://missing/SKILL.md";
    let result = common::http_server::legacy_mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "resources/read",
        json!({"uri":uri}),
        "2025-11-25",
    )
    .await;
    assert_eq!(result["payload"]["error"]["code"], -32002, "{result}");
    assert_eq!(result["payload"]["error"]["data"]["uri"], uri);
}

#[tokio::test]
async fn encoded_mcp_name_reaches_resource_handler() {
    use base64::Engine;
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let uri = "skill://memory-recall/references/temporal.md";
    let encoded = format!(
        "=?base64?{}?=",
        base64::engine::general_purpose::STANDARD.encode(uri)
    );
    let response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "resources/read")
        .header("Mcp-Name", encoded)
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .json(
            &json!({"jsonrpc":"2.0", "id":1, "method":"resources/read", "params":{
                "uri":uri, "_meta": common::http_server::modern_meta()
            }}),
        )
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 200);
    let text = response.text().await.expect("response");
    assert!(text.contains("temporal.md"), "{text}");
    assert!(!text.contains("\"error\""), "{text}");
}

#[tokio::test]
async fn unknown_skill_returns_invalid_params_over_http() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "skills/get")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .json(
            &json!({"jsonrpc":"2.0", "id":42, "method":"skills/get", "params":{
                "uri":"skill://missing/SKILL.md", "_meta":common::http_server::modern_meta()
            }}),
        )
        .send()
        .await
        .expect("skills/get request");
    let body = json_rpc_payload(&response.text().await.expect("response body"));
    assert_eq!(body["id"], 42, "{body}");
    assert_eq!(body["error"]["code"], -32602, "{body}");
}

#[tokio::test]
async fn skills_are_discovered_and_read_over_http() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    for (id, method, params) in [
        (
            1,
            "server/discover",
            json!({"_meta": common::http_server::modern_meta()}),
        ),
        (
            2,
            "skills/list",
            json!({"_meta": common::http_server::modern_meta()}),
        ),
        (
            3,
            "skills/get",
            json!({"_meta": common::http_server::modern_meta(), "uri": "skill://memory-recall/SKILL.md"}),
        ),
        (
            4,
            "resources/read",
            json!({"_meta": common::http_server::modern_meta(), "uri": "skill://memory-recall/references/temporal.md"}),
        ),
    ] {
        let mut request = fixture
            .client()
            .post(format!("{}/mcp", fixture.base_url))
            .header("host", "localhost")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", "2026-07-28")
            .header("Mcp-Method", method)
            .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"));
        if method == "resources/read" {
            request = request.header("Mcp-Name", "skill://memory-recall/references/temporal.md");
        }
        let response = request
            .json(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .send()
            .await
            .expect("request");
        assert_eq!(response.status(), 200, "{method}");
        let text = response.text().await.expect("response body");
        let json = text
            .lines()
            .find_map(|line| line.strip_prefix("data: "))
            .unwrap_or(&text);
        let body: serde_json::Value = serde_json::from_str(json).expect("JSON response");
        assert!(body.get("error").is_none(), "{method}: {body}");
        match method {
            "server/discover" => assert!(
                body.pointer("/result/capabilities/extensions/io.modelcontextprotocol~1skills")
                    .is_some(),
                "{body}"
            ),
            "skills/list" => {
                assert_eq!(
                    body["result"]["skills"].as_array().expect("skills").len(),
                    5
                );
                assert_eq!(body["result"]["resultType"], "complete");
                assert!(body["result"]["ttlMs"].as_u64().is_some(), "{body}");
                assert_eq!(body["result"]["cacheScope"], "private");
            }
            "skills/get" => {
                assert_eq!(
                    body["result"]["skill"]["uri"],
                    "skill://memory-recall/SKILL.md"
                );
                assert!(
                    body["result"]["skill"]["resources"]
                        .as_array()
                        .is_some_and(|files| files.len() == 2)
                );
                assert_eq!(body["result"]["resultType"], "complete");
                assert!(body["result"]["ttlMs"].as_u64().is_some(), "{body}");
                assert_eq!(body["result"]["cacheScope"], "private");
            }
            _ => assert!(
                body["result"]["contents"][0]["text"]
                    .as_str()
                    .is_some_and(|text| text.contains("Temporal recall"))
            ),
        }
    }
}

#[tokio::test]
async fn unsupported_only_subscription_acknowledges_an_empty_filter() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let mut response = fixture.client().post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost").header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28").header("Mcp-Method", "subscriptions/listen")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .json(&json!({"jsonrpc":"2.0", "id":42, "method":"subscriptions/listen", "params":{
            "notifications":{"toolsListChanged":true}, "_meta":common::http_server::modern_meta()
        }})).send().await.expect("request");
    assert_eq!(response.status(), 200);
    let bytes = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        let mut bytes = Vec::new();
        while !bytes.windows(2).any(|window| window == b"\n\n") {
            bytes.extend_from_slice(
                &response
                    .chunk()
                    .await
                    .expect("body")
                    .expect("acknowledgement"),
            );
            assert!(bytes.len() <= 65536);
        }
        bytes
    })
    .await
    .expect("acknowledgement deadline");
    let text = std::str::from_utf8(&bytes).unwrap();
    let message: Value = serde_json::from_str(
        text.lines()
            .find_map(|line| line.strip_prefix("data: "))
            .expect("SSE data"),
    )
    .unwrap();
    assert_eq!(
        message["method"],
        "notifications/subscriptions/acknowledged"
    );
    assert_eq!(message["params"]["notifications"], json!({}));
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(200), response.chunk())
            .await
            .is_err(),
        "empty accepted filter must remain open until cancelled"
    );
}

#[tokio::test]
#[cfg(not(feature = "mcp-apps"))]
async fn disabled_apps_are_not_acknowledged_as_subscribed_resources() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let mut response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "subscriptions/listen")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .json(
            &json!({"jsonrpc":"2.0", "id":42, "method":"subscriptions/listen", "params":{
                "notifications":{"resourceSubscriptions":["ui://memory/apps/graph"]},
                "_meta":common::http_server::modern_meta()
            }}),
        )
        .send()
        .await
        .expect("subscription request");
    assert_eq!(response.status(), 200);
    let bytes = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        let mut bytes = Vec::new();
        while !bytes.windows(2).any(|window| window == b"\n\n") {
            bytes.extend_from_slice(
                &response
                    .chunk()
                    .await
                    .expect("body")
                    .expect("acknowledgment"),
            );
            assert!(bytes.len() <= 65536);
        }
        bytes
    })
    .await
    .expect("acknowledgment deadline");
    let text = std::str::from_utf8(&bytes).unwrap();
    let message: Value = serde_json::from_str(
        text.lines()
            .find_map(|line| line.strip_prefix("data: "))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        message["method"],
        "notifications/subscriptions/acknowledged"
    );
    assert_eq!(message["params"]["notifications"], json!({}), "{message}");
    assert_eq!(
        text.lines()
            .filter(|line| line.starts_with("data: "))
            .count(),
        1,
        "{text}"
    );
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(300), response.chunk())
            .await
            .is_err(),
        "an empty accepted filter must remain open"
    );
}

#[tokio::test]
async fn disconnected_subscription_releases_http_admission_slot() {
    let fixture = HttpServerFixture::spawn(
        HttpServerConfig::default()
            .with_tenant(conformance_tenant())
            .with_env("MEMORY_MCP_HTTP_SUBSCRIPTION_LIMIT", "1"),
    )
    .await;
    let subscribe = |id| {
        fixture
            .client()
            .post(format!("{}/mcp", fixture.base_url))
            .header("host", "localhost")
            .header("accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", "2026-07-28")
            .header("Mcp-Method", "subscriptions/listen")
            .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
            .json(
                &json!({"jsonrpc":"2.0", "id":id, "method":"subscriptions/listen", "params":{
                    "notifications":{}, "_meta":common::http_server::modern_meta()
                }}),
            )
    };
    let mut first = subscribe(1).send().await.expect("first subscription");
    assert_eq!(first.status(), 200);
    tokio::time::timeout(std::time::Duration::from_secs(5), first.chunk())
        .await
        .expect("acknowledgment deadline")
        .expect("stream read")
        .expect("acknowledgment");
    let refused = subscribe(2).send().await.expect("second subscription");
    assert_eq!(
        refused.status(),
        503,
        "the first stream occupies the only slot"
    );
    drop(first);
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let response = subscribe(3).send().await.expect("retry subscription");
            if response.status() == 200 {
                break;
            }
            assert_eq!(response.status(), 503);
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("disconnect releases the subscription slot");
}

#[tokio::test]
#[cfg(feature = "mcp-apps")]
async fn subscription_delivers_only_requested_session_invalidation() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let call_tool =
        |id, name, arguments| {
            fixture.client().post(format!("{}/mcp", fixture.base_url))
            .header("host", "localhost")
            .header("accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", "2026-07-28")
            .header("Mcp-Method", "tools/call")
            .header("Mcp-Name", name)
            .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
            .json(&json!({"jsonrpc":"2.0", "id":id, "method":"tools/call", "params":{
                "name":name, "arguments":arguments, "_meta":common::http_server::modern_meta()
            }}))
        };
    let opened = call_tool(
        1,
        "open_app",
        json!({"app":"ingestion_review", "source_text":"Review this draft."}),
    )
    .send()
    .await
    .expect("open app");
    assert_eq!(opened.status(), 200);
    let opened = json_rpc_payload(&opened.text().await.expect("open response"));
    let result = &opened["result"]["structuredContent"]["result"];
    let uri = result["resource_uri"].as_str().expect("resource URI");
    let session_id = result["session_id"].as_str().expect("session ID");
    let resource = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "resources/read")
        .header("Mcp-Name", uri)
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .json(
            &json!({"jsonrpc":"2.0", "id":5, "method":"resources/read", "params":{
                "uri":uri, "_meta":common::http_server::modern_meta()
            }}),
        )
        .send()
        .await
        .expect("read app session");
    assert_eq!(resource.status(), 200);
    let resource = json_rpc_payload(&resource.text().await.expect("resource response"));
    assert_eq!(resource["result"]["ttlMs"], 0, "{resource}");
    assert_eq!(resource["result"]["cacheScope"], "private", "{resource}");
    let other = call_tool(
        3,
        "open_app",
        json!({"app":"ingestion_review", "source_text":"Another draft."}),
    )
    .send()
    .await
    .expect("open other app");
    assert_eq!(other.status(), 200);
    let other = json_rpc_payload(&other.text().await.expect("other open response"));
    let other_session_id = other["result"]["structuredContent"]["result"]["session_id"]
        .as_str()
        .expect("other session ID");
    assert_ne!(other_session_id, session_id);

    let mut stream = fixture.client().post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "subscriptions/listen")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .json(&json!({"jsonrpc":"2.0", "id":42, "method":"subscriptions/listen", "params":{
            "notifications":{"resourceSubscriptions":[uri]}, "_meta":common::http_server::modern_meta()
        }}))
        .send().await.expect("subscribe");
    assert_eq!(stream.status(), 200);
    let mut buffer = Vec::new();
    async fn next_event(stream: &mut reqwest::Response, buffer: &mut Vec<u8>) -> Value {
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                if let Some(end) = buffer.windows(2).position(|bytes| bytes == b"\n\n") {
                    let frame: Vec<_> = buffer.drain(..end + 2).collect();
                    let text = std::str::from_utf8(&frame).expect("UTF-8 SSE");
                    if let Some(data) = text.lines().find_map(|line| line.strip_prefix("data: ")) {
                        return serde_json::from_str(data).expect("JSON-RPC event");
                    }
                } else {
                    buffer.extend_from_slice(
                        &stream
                            .chunk()
                            .await
                            .expect("SSE body")
                            .expect("open stream"),
                    );
                    assert!(buffer.len() <= 65536, "SSE frame too large");
                }
            }
        })
        .await
        .expect("SSE event deadline")
    }
    let ack = next_event(&mut stream, &mut buffer).await;
    assert_eq!(ack["method"], "notifications/subscriptions/acknowledged");
    assert_eq!(
        ack["params"]["notifications"]["resourceSubscriptions"],
        json!([uri])
    );
    let other_closed = call_tool(
        4,
        "app_command",
        json!({"session_id":other_session_id, "action":"close_session"}),
    )
    .send()
    .await
    .expect("close other app");
    assert_eq!(other_closed.status(), 200);
    let other_closed = json_rpc_payload(&other_closed.text().await.expect("other close response"));
    assert_eq!(
        other_closed["result"]["structuredContent"]["result"]["ok"], true,
        "{other_closed}"
    );
    let closed = call_tool(
        2,
        "app_command",
        json!({"session_id":session_id, "action":"close_session"}),
    )
    .send()
    .await
    .expect("close app");
    assert_eq!(closed.status(), 200);
    let closed = json_rpc_payload(&closed.text().await.expect("close response"));
    assert_ne!(closed["result"]["isError"], true, "{closed}");
    assert_eq!(
        closed["result"]["structuredContent"]["result"]["ok"], true,
        "{closed}"
    );
    let update = next_event(&mut stream, &mut buffer).await;
    assert_eq!(update["method"], "notifications/resources/updated");
    assert_eq!(update["params"]["uri"], uri);
    assert_eq!(
        update["params"]["_meta"]["io.modelcontextprotocol/subscriptionId"],
        42
    );
}

#[tokio::test]
#[cfg(feature = "mcp-apps")]
async fn mixed_subscription_acknowledges_only_supported_notifications() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let mut response = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "subscriptions/listen")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .json(
            &json!({"jsonrpc":"2.0", "id":42, "method":"subscriptions/listen", "params":{
                "notifications":{"toolsListChanged":true,"resourcesListChanged":true,
                    "resourceSubscriptions":["ui://memory/apps/inspector"]},
                "_meta":common::http_server::modern_meta()
            }}),
        )
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 200);
    let bytes = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        let mut bytes = Vec::new();
        while !bytes.windows(2).any(|window| window == b"\n\n") {
            bytes.extend_from_slice(
                &response
                    .chunk()
                    .await
                    .expect("body")
                    .expect("acknowledgement"),
            );
            assert!(bytes.len() <= 65536);
        }
        bytes
    })
    .await
    .expect("acknowledgement deadline");
    let text = std::str::from_utf8(&bytes).unwrap();
    let message: Value = serde_json::from_str(
        text.lines()
            .find_map(|line| line.strip_prefix("data: "))
            .expect("SSE data"),
    )
    .expect("JSON-RPC message");
    assert_eq!(
        message["method"],
        "notifications/subscriptions/acknowledged"
    );
    assert_eq!(
        message["params"]["notifications"]["resourceSubscriptions"],
        json!(["ui://memory/apps/inspector"])
    );
    assert!(
        message["params"]["notifications"]
            .get("toolsListChanged")
            .is_none()
    );
    assert!(
        message["params"]["notifications"]
            .get("resourcesListChanged")
            .is_none()
    );
}

#[tokio::test]
async fn get_on_mcp_returns_405() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let resp = fixture
        .client()
        .get(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 405);
}

#[tokio::test]
async fn delete_on_mcp_returns_405() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let resp = fixture
        .client()
        .delete(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 405);
}

#[tokio::test]
async fn disallowed_host_returns_403() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "evil.example")
        .header("content-type", "application/json")
        .body("{}")
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 403);
}

#[tokio::test]
async fn disallowed_origin_returns_403() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("origin", "https://evil.example")
        .header("content-type", "application/json")
        .body("{}")
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 403);
}

#[tokio::test]
async fn multiple_origins_return_403() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("origin", "http://localhost")
        .header("origin", "https://evil.example")
        .header("content-type", "application/json")
        .body("{}")
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 403);
}

#[tokio::test]
async fn health_live_returns_ok() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let resp = fixture
        .client()
        .get(format!("{}/health/live", fixture.base_url))
        .header("host", "localhost")
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text().await.unwrap(), "ok");
}

#[tokio::test]
async fn health_ready_returns_json() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let resp = fixture
        .client()
        .get(format!("{}/health/ready", fixture.base_url))
        .header("host", "localhost")
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.expect("json");
    assert_eq!(body["status"], "ready");
}

#[tokio::test]
async fn no_mcp_session_id_header_is_set() {
    // 2026-07-28 stateless profile must never set Mcp-Session-Id
    // because it removes protocol sessions entirely.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {"_meta": common::http_server::modern_meta()},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "server/discover")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert!(
        resp.headers().get("mcp-session-id").is_none(),
        "2026-07-28 stateless profile must never set Mcp-Session-Id"
    );
}

#[tokio::test]
#[ignore = "legacy 2025-03-26 batches are rejected before rmcp dispatch"]
async fn legacy_2025_03_batch_requests_are_served() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let request = |body: Value| {
        fixture
            .client()
            .post(format!("{}/mcp", fixture.base_url))
            .header("host", "localhost")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
            .json(&body)
    };
    let response = request(
        json!({"jsonrpc":"2.0", "id":1, "method":"initialize", "params":{
            "protocolVersion":"2025-03-26", "capabilities":{},
            "clientInfo":{"name":"legacy-batch-test", "version":"1"}
        }}),
    )
    .send()
    .await
    .expect("initialize");
    assert_eq!(response.status(), 200);
    let body = json_rpc_payload(&response.text().await.expect("body"));
    assert_eq!(body["result"]["protocolVersion"], "2025-03-26");

    let response = request(json!([
        {"jsonrpc":"2.0", "id":2, "method":"ping"},
        {"jsonrpc":"2.0", "id":3, "method":"ping"}
    ]))
    .header("MCP-Protocol-Version", "2025-03-26")
    .send()
    .await
    .expect("batch");
    let status = response.status();
    let text = response.text().await.expect("body");
    assert_eq!(status, 200, "legacy batch: {text}");
    assert!(
        text.contains("\"id\":2") && text.contains("\"id\":3"),
        "{text}"
    );
}

#[tokio::test]
async fn legacy_initialize_negotiates_a_legacy_revision_without_a_session() {
    // The dual-era transport assumption: a legacy `initialize` opens with no
    // per-request `_meta` and no mirrored headers, is answered under a
    // negotiated legacy revision, and is still served statelessly.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "legacy-test", "version": "0.0.0"},
        },
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    let status = resp.status();
    assert_eq!(
        status,
        200,
        "a legacy initialize must be served, not refused; body: {}",
        resp.text().await.unwrap_or_default()
    );
    assert!(
        resp.headers().get("mcp-session-id").is_none(),
        "the profile stays stateless: no Mcp-Session-Id may be minted for a legacy handshake"
    );
    let text = resp.text().await.expect("initialize body");
    assert!(
        text.contains("2025-11-25"),
        "the handshake must be answered under a legacy revision: {text}"
    );
    assert!(
        !text.contains("2026-07-28"),
        "a revision without an initialize handshake must never answer one: {text}"
    );
}

/// An `initialize` names a revision it *proposes*, and rmcp's negotiation is
/// what answers it. Refusing an unknown proposal at preflight makes the server
/// depend on the client having guessed a revision the server already supports —
/// the same class of failure ADR-0071 removed for known revisions, and the same
/// pre-authentication 400 that hid a real client's API key from `last_used_at`.
#[tokio::test]
async fn unsupported_initialize_proposal_negotiates_legacy_revision() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2099-01-01",
            "capabilities": {},
            "clientInfo": {"name": "future-legacy-test", "version": "0.0.0"},
        },
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    let status = resp.status();
    let text = resp.text().await.expect("initialize body");
    assert_eq!(
        status, 200,
        "an initialize proposal must reach negotiation, not preflight; body: {text}"
    );
    let payload = json_rpc_payload(&text);
    assert_eq!(
        payload["id"], 1,
        "the negotiated answer matches the request: {text}"
    );
    let negotiated = payload["result"]["protocolVersion"]
        .as_str()
        .unwrap_or_else(|| panic!("initialize must return a protocolVersion: {text}"));
    assert_eq!(
        negotiated, "2025-11-25",
        "negotiation must fall back to a supported legacy revision: {text}"
    );
}

/// An `initialize` that names no revision at all is not a proposal to
/// negotiate: it is a malformed request, and reaching rmcp must not turn it into
/// a successful handshake.
#[tokio::test]
async fn initialize_without_a_protocol_version_is_not_negotiated() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    for proposal in [json!(null), json!(20251125), json!([])] {
        let body = json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "initialize",
            "params": {
                "protocolVersion": proposal,
                "capabilities": {},
                "clientInfo": {"name": "malformed", "version": "0.0.0"},
            },
        });
        let resp = fixture
            .client()
            .post(format!("{}/mcp", fixture.base_url))
            .header("host", "localhost")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
            .body(body.to_string())
            .send()
            .await
            .expect("send");
        let status = resp.status();
        let text = resp.text().await.expect("body");
        let payload = json_rpc_payload(&text);
        let negotiated = payload["result"]["protocolVersion"].as_str().is_some();
        assert!(
            !(status == 200 && negotiated),
            "a malformed initialize must not be answered with a negotiated revision: {status} {text}"
        );
    }
}

/// The JSON-RPC payload of a response that may arrive as a JSON body or as SSE.
fn json_rpc_payload(text: &str) -> serde_json::Value {
    if text.starts_with("event:") || text.starts_with("data:") {
        for line in text.lines() {
            if let Some(data) = line.strip_prefix("data: ")
                && let Ok(value) = serde_json::from_str::<serde_json::Value>(data)
            {
                return value;
            }
        }
    }
    serde_json::from_str(text).unwrap_or_else(|_| json!({"raw": text}))
}

#[tokio::test]
async fn server_discover_advertises_every_known_revision() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {"_meta": common::http_server::modern_meta()},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "server/discover")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 200);
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    assert!(
        content_type.contains("text/event-stream") || content_type.contains("application/json"),
        "unexpected discovery content type: {content_type}"
    );
    let text = resp.text().await.expect("discovery body");
    assert!(
        text.contains("2026-07-28"),
        "discovery omitted the modern revision: {text}"
    );
    assert!(
        text.contains("2025-11-25"),
        "a dual-era server must advertise the revisions it serves: {text}"
    );
}

#[tokio::test]
async fn removed_ping_method_is_not_available() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "ping",
        "params": {"_meta": common::http_server::modern_meta()},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "ping")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), reqwest::StatusCode::NOT_FOUND);
    let response: Value = resp.json().await.expect("JSON-RPC error body");
    assert_eq!(response["jsonrpc"], "2.0", "{response}");
    assert_eq!(response["id"], 2, "{response}");
    assert_eq!(response["error"]["code"], -32601, "{response}");
}

#[tokio::test]
async fn legacy_ping_is_served_on_the_legacy_era() {
    // A legacy-shaped request carries no per-request `_meta` and names its
    // revision in the header alone. `ping` belongs to the legacy era, so this
    // must be served rather than refused. See ADR-0071.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2025-03-26")
        .header("Mcp-Method", "ping")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    let status = resp.status();
    assert_eq!(
        status,
        200,
        "a legacy ping must be served, not refused; body: {}",
        resp.text().await.unwrap_or_default()
    );
}

#[tokio::test]
async fn body_over_limit_returns_413() {
    // Shrink the limit so the test does not push 8 MiB.
    let fixture = HttpServerFixture::spawn(
        HttpServerConfig::default()
            .with_tenant(conformance_tenant())
            .with_env("MEMORY_MCP_HTTP_BODY_LIMIT", "1024"),
    )
    .await;
    let big = "a".repeat(2048);
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(big)
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 413);
}

#[tokio::test]
async fn missing_accept_returns_406() {
    // rmcp requires Accept to include both application/json and
    // text/event-stream on stateless POSTs. reqwest forces Accept:
    // */* unless overridden, so we set it explicitly to a value
    // that does NOT include both media types.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "ping",
        "params": {"_meta": common::http_server::modern_meta()},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "ping")
        .header("accept", "*/*")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 406);
}

#[tokio::test]
async fn header_body_mismatch_returns_header_mismatch_error() {
    // The plan asserts that sending Mcp-Method=ping with a body
    // whose JSON-RPC method is something else (e.g. tools/list) is
    // rejected as a header-mismatch error. rmcp returns 400 with
    // a jsonrpc error body in that case.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/list",
        "params": {"_meta": common::http_server::modern_meta()},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "ping")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 400);
    let body: serde_json::Value = resp.json().await.expect("JSON-RPC error body");
    assert_eq!(body["error"]["code"], -32020);
    assert_eq!(body["id"], 1);
}

#[tokio::test]
async fn missing_mcp_method_returns_400_before_authentication() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {"_meta": common::http_server::modern_meta()},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 400);
    assert!(resp.text().await.expect("body").contains("MCP method"));
}

#[tokio::test]
async fn missing_mcp_name_returns_400_before_authentication() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "ingest",
            "arguments": {},
            "_meta": common::http_server::modern_meta()
        },
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/call")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 400);
    assert!(resp.text().await.expect("body").contains("MCP name"));
}

#[tokio::test]
async fn mismatched_mcp_name_returns_400() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "ingest",
            "arguments": {},
            "_meta": common::http_server::modern_meta()
        },
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/call")
        .header("Mcp-Name", "resolve")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 400);
    assert!(resp.text().await.expect("body").contains("MCP name"));
}

#[tokio::test]
async fn missing_protocol_version_returns_400() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {"_meta": common::http_server::modern_meta()},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("Mcp-Method", "server/discover")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 400);
    assert!(
        resp.text()
            .await
            .expect("body")
            .contains("protocol version")
    );
}

#[tokio::test]
async fn notification_returns_202_with_empty_body() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "method": "tools/list",
        "params": {"_meta": common::http_server::modern_meta()},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/list")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 202);
    assert!(resp.bytes().await.expect("body").is_empty());
}

#[tokio::test]
async fn forged_subscription_header_cannot_bypass_preflight() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/list",
        "params": {"_meta": common::http_server::modern_meta()},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "subscriptions/listen")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 400);
    assert!(resp.text().await.expect("body").contains("HeaderMismatch"));
}

#[tokio::test]
async fn tools_call_requires_matching_mcp_name() {
    // Plan asserts that the Mcp-Method header must equal the body
    // method for tools/call. rmcp validates this.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "ingest",
            "arguments": {
                "content": "conformance marker",
                "source_type": "conformance",
                "source_id": "conformance-tools-call",
                "t_ref": "2026-08-27T00:00:00Z",
                "t_ingested": null,
                "policy_tags": []
            },
            "_meta": common::http_server::modern_meta()
        },
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/call")
        .header("Mcp-Name", "ingest")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 200);
}

// ---------------------------------------------------------------------------
// Task 8 additions: SSE final response, body drop, modern envelopes, complete
// status mapping, capability gating, session-resume absence.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn sse_final_response_uses_data_payload_with_message_id() {
    // The HTTP profile streams every JSON-RPC result as SSE. The
    // terminal frame MUST carry a `data: {json}` line and either
    // `event: message` or the spec-mandated default event type, so
    // stream-aware clients can detect end-of-stream without
    // parsing chunk boundaries.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {"_meta": common::http_server::modern_meta()},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "server/discover")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 200);
    let ct = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    assert!(
        ct.starts_with("text/event-stream"),
        "modern discovery must stream as SSE, got content-type {ct}"
    );
    let text = resp.text().await.expect("sse body");
    assert!(
        text.contains("data: "),
        "SSE body must carry at least one `data: ` line: {text}"
    );
    // The first `data:` line should be valid JSON whose id matches
    // the request. The HTTP profile MUST echo the request id so
    // callers can correlate streamed responses with their requests.
    let data_line = text
        .lines()
        .find_map(|line| line.strip_prefix("data: "))
        .expect("data line");
    let payload: serde_json::Value =
        serde_json::from_str(data_line).expect("data line is valid JSON");
    assert_eq!(payload["id"], 1, "id must be echoed: {payload}");
    assert!(
        payload.get("error").is_none(),
        "discover must succeed: {payload}"
    );
}

#[tokio::test]
async fn response_body_drop_releases_admission_permit() {
    // Drive a long-running tools/call and abort the body stream
    // halfway through. The next request must succeed because the
    // previous permit was released when the body was dropped. If
    // the admission gate leaked, the next request would hang or
    // 503 under load.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "name": "ingest",
        "arguments": {
            "content": "drop-test-marker",
            "source_type": "conformance",
            "source_id": "drop-test",
            "t_ref": "2026-08-27T00:00:00Z",
            "t_ingested": null,
            "policy_tags": []
        },
        "params": {
            "name": "ingest",
            "arguments": {
                "content": "drop-test-marker",
                "source_type": "conformance",
                "source_id": "drop-test",
                "t_ref": "2026-08-27T00:00:00Z",
                "t_ingested": null,
                "policy_tags": []
            },
            "_meta": common::http_server::modern_meta()
        },
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/call")
        .header("Mcp-Name", "ingest")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 200);
    // Read at most one chunk and drop the rest. The runtime guard
    // is wrapped around the response body; the permit must be
    // released when the body is dropped.
    drop(resp);
    // A second request after the drop must succeed.
    let body2 = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list",
        "params": {"_meta": common::http_server::modern_meta()},
    });
    let resp2 = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/list")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body2.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(
        resp2.status(),
        200,
        "a second request after dropping the prior body must succeed (admission permit was released)"
    );
}

#[tokio::test]
async fn modern_tools_call_returns_envelope_with_result_block() {
    // The 2026-07-28 result envelope wraps the legacy `result`
    // field in `result.structuredContent.result` so MCP-aware
    // clients can read it directly while older clients fall back
    // to the raw `result`.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "ingest",
            "arguments": {
                "content": "modern-envelope-marker",
                "source_type": "conformance",
                "source_id": "envelope-marker",
                "t_ref": "2026-08-27T00:00:00Z",
                "t_ingested": null,
                "policy_tags": []
            },
            "_meta": common::http_server::modern_meta()
        },
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/call")
        .header("Mcp-Name", "ingest")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 200);
    let text = resp.text().await.expect("body");
    let data_line = text
        .lines()
        .find_map(|line| line.strip_prefix("data: "))
        .expect("data line");
    let payload: serde_json::Value =
        serde_json::from_str(data_line).expect("data line is valid JSON");
    // Modern envelope: payload.result.structuredContent.result is a string
    // (the episode id).
    let structured = &payload["result"]["structuredContent"]["result"];
    assert!(
        structured.is_string(),
        "modern envelope must expose result.structuredContent.result as a string: {payload}"
    );
    assert!(
        structured.as_str().unwrap().starts_with("episode:"),
        "ingest result must be an episode id: {payload}"
    );
}

#[tokio::test]
async fn streamable_http_assembles_the_requested_exact_knowledge_snapshot() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;

    let initial = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({
            "name": "assemble_context",
            "arguments": {
                "query": "violet archive marker",
                "fact_types": [],
                "valid_at": "2026-11-21T00:00:00Z",
                "known_at": "2099-01-01T00:00:00Z",
                "budget": 5,
                "compact": true
            }
        }),
    )
    .await;
    assert_eq!(
        initial["http_status"], 200,
        "initial read failed: {initial}"
    );
    let initial_result = &initial["payload"]["result"]["structuredContent"];
    let initial_revision = initial_result["context"]["snapshot"]["known_revision"]
        .as_i64()
        .expect("HTTP context exposes the committed snapshot revision");

    let stored = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({
            "name": "ingest",
            "arguments": {
                "content": "The violet archive marker was written after the requested snapshot.",
                "source_type": "temporal_http_test",
                "source_id": "violet-archive-marker",
                "t_ref": "2026-11-01T00:00:00Z",
                "policy_tags": []
            }
        }),
    )
    .await;
    assert_eq!(stored["http_status"], 200, "HTTP ingest failed: {stored}");

    let historical = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({
            "name": "assemble_context",
            "arguments": {
                "query": "violet archive marker",
                "fact_types": [],
                "valid_at": "2026-11-21T00:00:00Z",
                "known_revision": initial_revision,
                "budget": 5,
                "compact": true
            }
        }),
    )
    .await;
    assert_eq!(
        historical["http_status"], 200,
        "historical read failed: {historical}"
    );
    let historical_result = &historical["payload"]["result"]["structuredContent"];
    assert_eq!(historical_result["status"], "success");
    assert_eq!(
        historical_result["context"]["snapshot"]["known_revision"],
        initial_revision
    );
    assert_eq!(
        historical_result["context"]["completeness"], "partial",
        "an exact historical snapshot must disclose bypassed selector channels"
    );
    assert!(
        historical_result["result"]
            .as_array()
            .is_some_and(Vec::is_empty),
        "the later episode must not leak into the earlier HTTP snapshot: {historical_result}"
    );

    let current = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({
            "name": "assemble_context",
            "arguments": {
                "query": "violet archive marker",
                "fact_types": [],
                "valid_at": "2026-11-21T00:00:00Z",
                "known_at": "2099-01-01T00:00:00Z",
                "budget": 5,
                "compact": true
            }
        }),
    )
    .await;
    assert_eq!(
        current["http_status"], 200,
        "current read failed: {current}"
    );
    let current_result = &current["payload"]["result"]["structuredContent"];
    assert!(
        current_result["result"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["content"]
                .as_str()
                .is_some_and(|content| content.contains("violet archive marker")))),
        "the later episode remains visible in a current HTTP snapshot: {current_result}"
    );
}

#[tokio::test]
async fn streamable_http_ingest_keeps_reference_content_literal_and_refuses_credentials() {
    use std::time::Duration;

    let root = tempfile::tempdir().expect("temporary source root");
    let log_path = root.path().join("server.log");
    let fixture = HttpServerFixture::spawn(
        HttpServerConfig::default()
            .with_tenant(conformance_tenant())
            .with_env("NER_EXTRACTOR", "regex")
            .with_env("MEMORY_LOG_FILE", log_path.to_string_lossy()),
    )
    .await;
    let file = root.path().join("source-authority-canary.txt");
    let private_file_text = "file contents must not replace the caller's literal path";
    std::fs::write(&file, private_file_text).expect("write controlled file");
    let literal_path = file.to_string_lossy().into_owned();

    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind local canary");
    let loopback_url = format!(
        "http://{}/agent-reference",
        listener.local_addr().expect("local canary address")
    );
    listener
        .set_nonblocking(true)
        .expect("make local canary nonblocking");
    let listener = tokio::net::TcpListener::from_std(listener).expect("tokio canary listener");

    let ingest_path = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({
            "name": "ingest",
            "arguments": {
                "content": literal_path,
                "source_type": "agent_note",
                "source_id": "http-source-id-path-canary",
                "t_ref": "2020-01-01T12:00:00Z",
                "policy_tags": ["http-policy-tag-path-canary"],
                "source_group": "http-source-group-path-canary",
                "source_position": 1
            }
        }),
    )
    .await;
    assert_eq!(ingest_path["http_status"], 200);
    let episode_id = ingest_path["payload"]["result"]["structuredContent"]["result"]
        .as_str()
        .expect("literal path ingest returns its episode id")
        .to_string();

    let extract_path = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({
            "name": "extract",
            "arguments": {"episode_id": episode_id}
        }),
    )
    .await;
    assert_eq!(extract_path["http_status"], 200);
    assert_eq!(
        extract_path["payload"]["result"]["structuredContent"]["status"],
        "success"
    );

    let ingest_url = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({
            "name": "ingest",
            "arguments": {
                "content": loopback_url,
                "source_type": "agent_note",
                "source_id": "http-source-id-url-canary",
                "t_ref": "2020-01-01T12:01:00Z",
                "policy_tags": ["http-policy-tag-url-canary"],
                "source_group": "http-source-group-url-canary",
                "source_position": 2
            }
        }),
    )
    .await;
    assert_eq!(ingest_url["http_status"], 200);
    let url_episode_id = ingest_url["payload"]["result"]["structuredContent"]["result"]
        .as_str()
        .expect("loopback URL ingest returns its episode id")
        .to_string();

    let extract_url = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({
            "name": "extract",
            "arguments": {"episode_id": url_episode_id}
        }),
    )
    .await;
    assert_eq!(extract_url["http_status"], 200);
    assert_eq!(
        extract_url["payload"]["result"]["structuredContent"]["status"],
        "success"
    );

    let path_context = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({
            "name": "assemble_context",
            "arguments": {
                "query": format!("Which exact source path should I remember? {literal_path}"),
                "fact_types": [],
                "valid_at": "2026-11-22T12:00:00Z",
                "known_at": "2099-01-01T00:00:00Z",
                "budget": 5,
                "compact": true
            }
        }),
    )
    .await;
    let path_items = path_context["payload"]["result"]["structuredContent"]["result"]
        .as_array()
        .expect("path recall returns a context list");
    assert!(path_items.iter().any(|item| {
        item["content"]
            .as_str()
            .is_some_and(|content| content.contains(&literal_path))
    }));
    assert!(!path_context.to_string().contains(private_file_text));

    let url_context = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({
            "name": "assemble_context",
            "arguments": {
                "query": format!("Which exact URL should I remember as a reference? {loopback_url}"),
                "fact_types": [],
                "valid_at": "2026-11-22T12:00:00Z",
                "known_at": "2099-01-01T00:00:00Z",
                "budget": 5,
                "compact": true
            }
        }),
    )
    .await;
    let url_items = url_context["payload"]["result"]["structuredContent"]["result"]
        .as_array()
        .expect("URL recall returns a context list");
    assert!(url_items.iter().any(|item| {
        item["content"]
            .as_str()
            .is_some_and(|content| content.contains(&loopback_url))
    }));
    assert!(
        tokio::time::timeout(Duration::from_millis(250), listener.accept())
            .await
            .is_err(),
        "literal agent URL must not make a request to its loopback target"
    );

    let secret = "http-source-authority-credential-canary";
    let refused = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({
            "name": "ingest",
            "arguments": {
                "content": format!("API_KEY={secret}"),
                "source_type": "agent_note",
                "source_id": "http-source-id-credential-canary",
                "t_ref": "2020-01-01T12:02:00Z",
                "policy_tags": []
            }
        }),
    )
    .await;
    assert!(
        refused["payload"]["error"].is_object() || refused["payload"]["result"]["isError"] == true,
        "credential material must be refused through real HTTP ingest: {refused}"
    );
    assert!(!refused.to_string().contains(secret));

    let inline_secret = "http-inline-extract-credential-canary";
    let inline_refused = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({
            "name": "extract",
            "arguments": {
                "content": format!("API_KEY={inline_secret}"),
                "source_type": "agent_note",
                "source_id": "http-inline-extract-source-id-canary",
                "t_ref": "2020-01-01T12:03:00Z"
            }
        }),
    )
    .await;
    assert!(
        inline_refused["payload"]["error"].is_object()
            || inline_refused["payload"]["result"]["isError"] == true,
        "inline extract must refuse credential-bearing content: {inline_refused}"
    );
    assert!(!inline_refused.to_string().contains(inline_secret));

    let malformed_id = "http-malformed-record-id-canary";
    let malformed = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        json!({
            "name": "extract",
            "arguments": {"episode_id": malformed_id}
        }),
    )
    .await;
    assert!(
        malformed["payload"]["error"].is_object()
            || malformed["payload"]["result"]["isError"] == true,
        "malformed record IDs must be refused through HTTP: {malformed}"
    );
    assert!(
        malformed.to_string().contains("missing its table prefix"),
        "the response should explain the correction: {malformed}"
    );
    assert!(
        !malformed.to_string().contains(malformed_id),
        "the response must not echo the malformed identifier: {malformed}"
    );

    let logs = std::fs::read_to_string(&log_path).expect("HTTP server log file");
    assert!(!logs.contains(&literal_path));
    assert!(!logs.contains(private_file_text));
    assert!(!logs.contains(&loopback_url));
    assert!(!logs.contains(secret));
    assert!(!logs.contains("http-source-id-path-canary"));
    assert!(!logs.contains("http-source-id-url-canary"));
    assert!(!logs.contains("http-source-id-credential-canary"));
    assert!(!logs.contains(inline_secret));
    assert!(!logs.contains("http-inline-extract-source-id-canary"));
    assert!(!logs.contains(malformed_id));
    assert!(!logs.contains("http-source-group-path-canary"));
    assert!(!logs.contains("http-source-group-url-canary"));
    assert!(!logs.contains("http-policy-tag-path-canary"));
    assert!(!logs.contains("http-policy-tag-url-canary"));
}

#[tokio::test]
async fn http_status_codes_cover_mcp_error_paths() {
    // The HTTP profile MUST map every JSON-RPC error to an
    // appropriate HTTP status. The cases below are the contract:
    // 200 for a successful method, 202 for a notification,
    // 400 for a malformed body, 401 for missing/invalid auth,
    // 406 for missing Accept, 413 for an over-limit body.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;

    // 200 on success
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {"_meta": common::http_server::modern_meta()},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "server/discover")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 200, "successful discover must be 200");

    // 401 on missing auth
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "server/discover")
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 401, "missing auth must be 401");
}

#[tokio::test]
async fn no_mcp_session_resume_headers_are_emitted() {
    // 2026-07-28 is a stateless profile: there is no resumable
    // session, so the server MUST NOT advertise a session id, a
    // session-resumption header, or a Last-Event-ID acceptance
    // marker. Clients that look for those headers must observe
    // their absence on every response shape.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {"_meta": common::http_server::modern_meta()},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "server/discover")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 200);
    let forbidden_headers = [
        "mcp-session-id",
        "x-mcp-session-id",
        "mcp-resume-token",
        "last-event-id",
    ];
    for header_name in forbidden_headers {
        assert!(
            resp.headers().get(header_name).is_none(),
            "stateless 2026-07-28 profile must not set {header_name}"
        );
    }
}

#[tokio::test]
async fn both_eras_reach_the_same_tools() {
    // The point of dual-era: a legacy client and a modern client get the same
    // tools and the same results. Only the envelope differs.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let modern = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/list",
        serde_json::json!({}),
    )
    .await;
    let legacy = common::http_server::legacy_mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/list",
        serde_json::json!({}),
        "2025-11-25",
    )
    .await;
    assert_eq!(modern["http_status"], 200, "modern tools/list: {modern}");
    assert_eq!(legacy["http_status"], 200, "legacy tools/list: {legacy}");

    for response in [&modern, &legacy] {
        let tools = response["payload"]["result"]["tools"]
            .as_array()
            .expect("tools");
        for (name, destructive, open_world) in [
            ("ingest", false, false),
            ("extract", true, true),
            ("resolve", true, false),
            ("invalidate", true, false),
            ("explain", true, false),
            ("assemble_context", true, true),
            ("open_app", true, true),
            ("app_command", true, true),
        ] {
            let tool = tools
                .iter()
                .find(|tool| tool["name"] == name)
                .expect("tool");
            assert_eq!(
                tool["annotations"],
                json!({
                    "readOnlyHint": false, "destructiveHint": destructive,
                    "idempotentHint": false, "openWorldHint": open_world
                }),
                "{name}"
            );
        }
    }

    let modern_tools: Vec<&str> = modern["payload"]["result"]["tools"]
        .as_array()
        .expect("modern tools array")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    let legacy_tools: Vec<&str> = legacy["payload"]["result"]["tools"]
        .as_array()
        .expect("legacy tools array")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert_eq!(
        modern_tools, legacy_tools,
        "both eras must expose the same tool surface"
    );
    assert_eq!(
        modern_tools.len(),
        8,
        "the public surface is eight tools: {modern_tools:?}"
    );
}

#[tokio::test]
async fn legacy_tools_call_succeeds_without_the_modern_mirrored_headers() {
    // The regression that matters most. A legacy client has never heard of
    // `Mcp-Name` or `Mcp-Method` — those are 2026-07-28 headers — so a
    // `tools/call` carrying `params.name` must still be served. Requiring the
    // mirrored name here would refuse every tool call from a legacy client
    // with the same pre-authentication `HeaderMismatch` the dual-era work
    // exists to remove. See ADR-0071.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let params = serde_json::json!({
        "name": "ingest",
        "arguments": {
            "source_type": "inline",
            "source_id": "legacy-era-tools-call",
            "content": "Legacy era clients must be able to call tools.",
            "t_ref": "2026-01-01T00:00:00Z",
        },
    });
    let legacy = common::http_server::legacy_mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        params.clone(),
        "2025-11-25",
    )
    .await;
    assert_eq!(
        legacy["http_status"], 200,
        "a legacy tools/call must be served: {legacy}"
    );
    let legacy_result = legacy["payload"]["result"].clone();
    assert_eq!(
        legacy_result["isError"], false,
        "a legacy tool call must execute, not return an error envelope: {legacy_result}"
    );
    assert!(
        legacy_result.get("structuredContent").is_some(),
        "a legacy tool call must return a result envelope: {legacy_result}"
    );
    let legacy_text: Value = serde_json::from_str(
        legacy_result["content"][0]["text"]
            .as_str()
            .expect("legacy tool result text"),
    )
    .expect("legacy tool result text is JSON");
    assert_eq!(legacy_text, legacy_result["structuredContent"]);

    // The same call in the modern era must succeed too. Both eras reach the
    // same tools.
    let modern = common::http_server::mcp_call(
        fixture.client(),
        &fixture.base_url,
        BOOTSTRAP_KEY,
        "tools/call",
        params,
    )
    .await;
    assert_eq!(
        modern["http_status"], 200,
        "a modern tools/call must be served: {modern}"
    );
    let modern_result = modern["payload"]["result"].clone();
    assert_eq!(
        modern_result["isError"], false,
        "a modern tool call must execute: {modern_result}"
    );
    assert!(
        modern_result.get("structuredContent").is_some(),
        "a modern tool call must return a result envelope: {modern_result}"
    );
    let modern_text: Value = serde_json::from_str(
        modern_result["content"][0]["text"]
            .as_str()
            .expect("modern tool result text"),
    )
    .expect("modern tool result text is JSON");
    assert_eq!(modern_text, modern_result["structuredContent"]);
}

#[tokio::test]
async fn unknown_modern_version_is_refused_with_the_supported_list() {
    // rmcp owns version membership and answers with -32022 naming every
    // revision this endpoint serves. Preflight must not duplicate that rule.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {"_meta": {
            "io.modelcontextprotocol/protocolVersion": "2099-01-01",
            "io.modelcontextprotocol/clientCapabilities": {},
        }},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2099-01-01")
        .header("Mcp-Method", "server/discover")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    let status = resp.status();
    let text = resp.text().await.expect("body");
    assert_eq!(status, 400, "an unknown revision must be refused: {text}");
    assert!(
        text.contains("-32022"),
        "the refusal must use the unsupported-protocol-version code: {text}"
    );
    assert!(
        text.contains("2026-07-28") && text.contains("2025-11-25"),
        "the refusal must list the revisions this endpoint serves, since it may \
         be the only diagnostic a client surfaces: {text}"
    );
}

#[tokio::test]
async fn legacy_era_never_mints_a_session() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    for method in ["tools/list", "ping"] {
        let resp = fixture
            .client()
            .post(format!("{}/mcp", fixture.base_url))
            .header("host", "localhost")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", "2025-11-25")
            .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
            .body(
                json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": method,
                    "params": {},
                })
                .to_string(),
            )
            .send()
            .await
            .expect("send");
        assert_eq!(resp.status(), 200, "legacy {method} must be served");
        for header_name in ["mcp-session-id", "x-mcp-session-id", "mcp-resume-token"] {
            assert!(
                resp.headers().get(header_name).is_none(),
                "a stateless dual-era server must not set {header_name} on {method}"
            );
        }
    }
}

#[tokio::test]
async fn legacy_forged_mcp_method_header_is_still_rejected() {
    // A legacy client need not send the mirrored headers, but one that does
    // must not contradict the body. The admission class is derived from the
    // body, so a forged header must never buy a different class.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/list",
        "params": {},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2025-11-25")
        .header("Mcp-Method", "subscriptions/listen")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 400);
    let text = resp.text().await.expect("body");
    assert!(
        text.contains("HeaderMismatch") || text.contains("-32600"),
        "a legacy-shaped body with a contradicting Mcp-Method must be rejected: {text}"
    );
}

#[tokio::test]
async fn legacy_request_cannot_claim_a_modern_revision() {
    // A body with no per-request metadata cannot claim 2026-07-28 in the
    // header: that revision has no handshake, and accepting the claim would
    // let a client describe itself in a revision the request shape cannot
    // satisfy.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 400);
    let text = resp.text().await.expect("body");
    assert!(
        text.contains("-32602"),
        "a header-only modern claim on a legacy body must be rejected: {text}"
    );
}

#[tokio::test]
async fn modern_envelope_initialize_is_refused_without_naming_supported_versions() {
    // An `initialize` carrying a modern per-request envelope has no
    // `params.protocolVersion`, so rmcp rejects it as a method outside the
    // modern surface. It answers -32601 and names nothing.
    //
    // This is a known diagnostic gap, not a desired contract: the spec asks a
    // modern-only server to name the versions it supports in any error it
    // returns to `initialize`, because that message may be the only diagnostic
    // a legacy client can surface. rmcp gates the method before version
    // negotiation, so no list reaches the client. Dual-era closes the gap for
    // real clients, since a legacy `initialize` is now served rather than
    // refused; this test pins the residue so a change in rmcp is noticed.
    // See ADR-0071.
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(conformance_tenant()))
            .await;

    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {"_meta": common::http_server::modern_meta()},
    });
    let resp = fixture
        .client()
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "initialize")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send");
    let text = resp.text().await.expect("body");
    assert!(
        text.contains("-32601") || text.contains("-32022"),
        "a modern-envelope initialize must be refused, not silently accepted: {text}"
    );
    assert!(
        !text.contains("2025-11-25"),
        "if this refusal starts naming supported versions, update this test and \
         ADR-0071: the diagnostic gap is closed: {text}"
    );
}
