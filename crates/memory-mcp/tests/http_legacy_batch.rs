#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

use serde_json::{Value, json};
mod common;
use common::http_server::{HttpServerConfig, HttpServerFixture, TestTenant};
const KEY: &str = "mem_sk_ak_01234567-89ab-4cde-8f01-23456789abcd_conformancesuite0123456789abcdef";

async fn fixture() -> HttpServerFixture {
    HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(TestTenant::new("batch", KEY)))
        .await
}
fn post(f: &HttpServerFixture, body: Value) -> reqwest::RequestBuilder {
    f.client()
        .post(format!("{}/mcp", f.base_url))
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("authorization", format!("Bearer {KEY}"))
        .json(&body)
}
fn events(text: &str) -> Vec<Value> {
    text.lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| serde_json::from_str(data).expect("JSON-RPC event"))
        .collect()
}

#[tokio::test]
async fn legacy_batch_dispatches_real_methods_without_header_and_omits_notifications() {
    let f = fixture().await;
    let response = post(
        &f,
        json!([
            {"jsonrpc":"2.0","method":"notifications/initialized"},
            {"jsonrpc":"2.0","id":"tools","method":"tools/list"},
            {"jsonrpc":"2.0","id":3,"method":"resources/list"}
        ]),
    )
    .send()
    .await
    .expect("batch");
    assert_eq!(response.status(), 200);
    let replies = events(&response.text().await.expect("body"));
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0]["id"], "tools");
    assert!(replies[0]["result"]["tools"].is_array());
    assert_eq!(replies[1]["id"], 3);
    assert!(replies[1]["result"]["resources"].is_array());
}

#[tokio::test]
async fn legacy_batch_invalid_members_and_nested_array_preserve_valid_siblings() {
    let f = fixture().await;
    let response = post(
        &f,
        json!([
            {"jsonrpc":"2.0","id":1,"method":"ping"},
            7,
            [{"jsonrpc":"2.0","id":99,"method":"ping"}],
            {"jsonrpc":"2.0","id":2,"method":"does/not/exist"},
            {"jsonrpc":"2.0","id":3,"method":"ping"}
        ]),
    )
    .header("MCP-Protocol-Version", "2025-03-26")
    .send()
    .await
    .expect("batch");
    assert_eq!(response.status(), 200);
    let replies = events(&response.text().await.expect("body"));
    assert_eq!(replies.len(), 5);
    assert_eq!(replies[0]["id"], 1);
    assert_eq!(replies[1]["error"]["code"], -32600);
    assert_eq!(replies[1]["id"], Value::Null);
    assert_eq!(replies[2]["error"]["code"], -32600);
    assert_eq!(replies[3]["error"]["code"], -32601);
    assert_eq!(replies[4]["id"], 3);
    assert_eq!(replies[4]["result"], json!({}));
}

#[tokio::test]
async fn legacy_batch_notifications_only_returns_empty_accepted() {
    let f = fixture().await;
    let response = post(
        &f,
        json!([
            {"jsonrpc":"2.0","method":"notifications/initialized"},
            {"jsonrpc":"2.0","method":"notifications/initialized"}
        ]),
    )
    .send()
    .await
    .expect("batch");
    assert_eq!(response.status(), 202);
    assert!(response.bytes().await.expect("body").is_empty());
}

#[tokio::test]
async fn legacy_batch_requires_authentication() {
    let f = fixture().await;
    let mut request = post(&f, json!([{"jsonrpc":"2.0","id":1,"method":"ping"}]))
        .build()
        .expect("request");
    request.headers_mut().insert(
        "authorization",
        reqwest::header::HeaderValue::from_static("Bearer invalid"),
    );
    let response = f.client().execute(request).await.expect("batch");
    assert_eq!(response.status(), 401);
    assert!(response.headers().contains_key("www-authenticate"));
}

#[tokio::test]
async fn modern_batch_is_rejected() {
    let f = fixture().await;
    let response = post(&f, json!([{"jsonrpc":"2.0","id":1,"method":"ping"}]))
        .header("MCP-Protocol-Version", "2025-11-25")
        .send()
        .await
        .expect("batch");
    assert_eq!(response.status(), 400);
    assert_eq!(
        response.json::<Value>().await.expect("body")["error"]["code"],
        -32600
    );
}

#[tokio::test]
async fn headerless_batch_cannot_smuggle_modern_metadata() {
    let f = fixture().await;
    let response = post(
        &f,
        json!([{"jsonrpc":"2.0","id":1,"method":"ping","params":{
            "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}
        }}]),
    )
    .send()
    .await
    .expect("batch");
    assert_eq!(response.status(), 400);
}

#[tokio::test]
async fn legacy_batch_empty_array_is_invalid_request() {
    let f = fixture().await;
    let response = post(&f, json!([])).send().await.expect("batch");
    assert_eq!(response.status(), 400);
    let body = response.json::<Value>().await.expect("body");
    assert_eq!(body["error"]["code"], -32600);
    assert_eq!(body["id"], Value::Null);
}

#[tokio::test]
async fn legacy_batch_member_count_is_bounded() {
    let f = fixture().await;
    let response = post(
        &f,
        Value::Array(vec![json!({"jsonrpc":"2.0","id":1,"method":"ping"}); 65]),
    )
    .send()
    .await
    .expect("batch");
    assert_eq!(response.status(), 413);
}

#[tokio::test]
async fn legacy_batch_validates_mirrored_header_for_each_member() {
    let f = fixture().await;
    let response = post(
        &f,
        json!([
            {"jsonrpc":"2.0","id":1,"method":"ping"},
            {"jsonrpc":"2.0","id":2,"method":"tools/list"}
        ]),
    )
    .header("Mcp-Method", "ping")
    .send()
    .await
    .expect("batch");
    assert_eq!(response.status(), 200);
    let replies = events(&response.text().await.expect("body"));
    assert_eq!(replies[0]["result"], json!({}));
    assert_eq!(replies[1]["error"]["code"], -32020);
}

#[tokio::test]
async fn legacy_batch_scope_refusal_does_not_discard_successful_siblings() {
    let f = fixture().await;
    let response = post(&f, json!([
        {"jsonrpc":"2.0","id":1,"method":"ping"},
        {"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
            "name":"app_command","arguments":{"session_id":"unused","action":"recompute_decay","confirmed":true}
        }},
        {"jsonrpc":"2.0","id":3,"method":"ping"}
    ])).send().await.expect("batch");
    assert_eq!(response.status(), 200);
    let replies = events(&response.text().await.expect("body"));
    assert_eq!(replies.len(), 3);
    assert_eq!(replies[0]["result"], json!({}));
    assert_eq!(replies[1]["error"]["data"]["httpStatus"], 403);
    assert_eq!(replies[2]["result"], json!({}));
}

#[tokio::test]
async fn legacy_batch_reserves_ingest_quota_for_each_member() {
    let f = HttpServerFixture::spawn(
        HttpServerConfig::default()
            .with_tenant(TestTenant::new("batch", KEY))
            .with_env("MEMORY_MCP_HTTP_MAX_INGESTED_BYTES", "1024")
            .with_env("MEMORY_MCP_HTTP_MAX_EPISODE_COUNT", "20")
            .with_env("MEMORY_MCP_HTTP_INGEST_PER_MINUTE", "10")
            .with_env("MEMORY_MCP_HTTP_MAX_OPEN_APP_SESSIONS", "8")
            .with_env("MEMORY_MCP_HTTP_MAX_ACTIVE_API_KEYS", "5")
            .with_env("MEMORY_MCP_HTTP_PER_TENANT_REQUEST_CONCURRENCY", "4")
            .with_env("MEMORY_MCP_HTTP_EXTRACTION_CONCURRENCY", "2"),
    )
    .await;
    let response = post(
        &f,
        json!([
            {"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
                "name":"remember","arguments":{"items":[{"content":"a".repeat(1024)}]}
            }},
            {"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
                "name":"remember","arguments":{"items":[{"content":"over quota"}]}
            }},
            {"jsonrpc":"2.0","id":3,"method":"ping"}
        ]),
    )
    .send()
    .await
    .expect("batch");
    assert_eq!(response.status(), 200);
    let replies = events(&response.text().await.expect("body"));
    assert_eq!(replies.len(), 3);
    assert_eq!(
        replies[0]["result"]["structuredContent"]["results"][0]["status"],
        "stored"
    );
    assert_eq!(replies[1]["id"], 2);
    assert_eq!(
        replies[1]["error"]["data"]["httpStatus"], 429,
        "{:?}",
        replies[1]
    );
    assert_eq!(replies[2]["result"], json!({}));
}

#[tokio::test]
async fn legacy_batch_malformed_known_method_is_invalid_params() {
    let f = fixture().await;
    let response = post(
        &f,
        json!([
            {"jsonrpc":"2.0","id":1,"method":"resources/read","params":{}},
            {"jsonrpc":"2.0","id":2,"method":"ping"}
        ]),
    )
    .send()
    .await
    .expect("batch");
    assert_eq!(response.status(), 200);
    let replies = events(&response.text().await.expect("body"));
    assert_eq!(replies[0]["error"]["code"], -32602);
    assert_eq!(replies[1]["result"], json!({}));
}

#[tokio::test]
async fn http_unknown_method_returns_not_found_after_authentication() {
    let f = fixture().await;
    let response = post(
        &f,
        json!({"jsonrpc":"2.0","id":1,"method":"does/not/exist"}),
    )
    .send()
    .await
    .expect("request");
    assert_eq!(response.status(), 404);
    let reply: Value = response.json().await.expect("body");
    assert_eq!(reply["error"]["code"], -32601);
    assert_eq!(reply["id"], 1);
}

#[tokio::test]
async fn http_unknown_tool_returns_invalid_params() {
    let f = fixture().await;
    let response = post(
        &f,
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
            "name":"does_not_exist","arguments":{}
        }}),
    )
    .send()
    .await
    .expect("request");
    assert_eq!(response.status(), 400);
    let reply: Value = response.json().await.expect("body");
    assert_eq!(reply["error"]["code"], -32602);
    assert_eq!(reply["id"], 1);
}

#[tokio::test]
async fn legacy_batch_refused_notification_never_generates_rpc_reply() {
    let f = fixture().await;
    let response = post(
        &f,
        json!([
            {"jsonrpc":"2.0","id":1,"method":"ping"},
            {"jsonrpc":"2.0","method":"notifications/unknown"},
            {"jsonrpc":"2.0","id":2,"method":"ping"}
        ]),
    )
    .send()
    .await
    .expect("batch");
    assert_eq!(response.status(), 200);
    let replies = events(&response.text().await.expect("body"));
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0]["id"], 1);
    assert_eq!(replies[1]["id"], 2);
}

#[tokio::test]
async fn legacy_batch_response_only_input_is_refused_like_single_response() {
    let f = fixture().await;
    let response = post(
        &f,
        json!([
            {"jsonrpc":"2.0","id":1,"result":{}},
            {"jsonrpc":"2.0","id":2,"result":{}}
        ]),
    )
    .send()
    .await
    .expect("batch");
    assert_eq!(response.status(), 400);
    assert_eq!(
        response.json::<Value>().await.expect("body")["error"]["code"],
        -32600
    );
}

async fn streaming_router(
    deadline: std::time::Duration,
) -> (axum::Router, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use memory_mcp::http::principal::api_keys::ApiKeyCredential;
    use memory_mcp::http::registry::models::{
        Account, AccountStatus, ApiKey, ApiKeyStatus, KeyedVerifier,
    };
    use memory_mcp::http::test_state::HttpStateTestBuilder;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.preflight_request_limit = 1;
    config.request_deadline = deadline.max(std::time::Duration::from_nanos(1));
    let mut state = HttpStateTestBuilder::new()
        .await
        .with_config(config)
        .build()
        .await
        .expect("HTTP state");
    std::sync::Arc::get_mut(&mut state)
        .expect("single state owner")
        .config
        .request_deadline = deadline;
    state
        .registry
        .stores()
        .accounts()
        .write_account(&Account {
            id: "batch_stream_account".into(),
            tenant_id: "batch_stream_tenant".into(),
            status: AccountStatus::Active,
            created_at: chrono::Utc::now(),
            display_name: None,
        })
        .await
        .expect("account");
    let credential = ApiKeyCredential::parse(KEY).expect("credential");
    state
        .registry
        .stores()
        .api_keys()
        .write_api_key(&ApiKey {
            id: credential.key_id().into(),
            account_id: "batch_stream_account".into(),
            name: "batch test".into(),
            verifier: KeyedVerifier::compute(
                state.config.api_key_pepper.as_bytes(),
                credential.secret(),
            ),
            status: ApiKeyStatus::Active,
            created_at: chrono::Utc::now(),
            expires_at: None,
            last_used_at: None,
            version: 0,
            grants: vec!["memory:read".into()],
        })
        .await
        .expect("key");
    let dispatches = Arc::new(AtomicUsize::new(0));
    let calls = dispatches.clone();
    let router = axum::Router::new()
        .route(
            "/",
            axum::routing::post(move |request: axum::extract::Request| {
                let calls = calls.clone();
                async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    let bytes = axum::body::to_bytes(request.into_body(), 1024)
                        .await
                        .expect("body");
                    let member: Value = serde_json::from_slice(&bytes).expect("member");
                    (
                        [(axum::http::header::CONTENT_TYPE, "application/json")],
                        json!({"jsonrpc":"2.0","id":member["id"],"result":{}}).to_string(),
                    )
                }
            }),
        )
        .layer(axum::middleware::from_fn_with_state(
            state,
            memory_mcp::http::middleware::prevalidate_mcp,
        ));
    (router, dispatches)
}

fn local_request(body: Value) -> axum::extract::Request {
    axum::http::Request::builder()
        .method("POST")
        .uri("/")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("authorization", format!("Bearer {KEY}"))
        .body(axum::body::Body::from(body.to_string()))
        .expect("request")
}

#[tokio::test]
async fn legacy_batch_stream_defers_later_dispatch_and_releases_capacity_on_drop() {
    use http_body_util::BodyExt;
    use std::sync::atomic::Ordering;
    use tower_service::Service;
    let (mut router, dispatches) = streaming_router(std::time::Duration::from_secs(30)).await;
    let response = router
        .call(local_request(json!([
            {"jsonrpc":"2.0","id":1,"method":"ping"},
            {"jsonrpc":"2.0","id":2,"method":"ping"}
        ])))
        .await
        .expect("batch");
    assert_eq!(response.status(), 200);
    assert_eq!(dispatches.load(Ordering::SeqCst), 1);
    let held = router
        .call(local_request(
            json!({"jsonrpc":"2.0","id":3,"method":"ping"}),
        ))
        .await
        .expect("capacity check");
    assert_eq!(held.status(), 503);
    let mut body = response.into_body();
    let frame = body.frame().await.expect("frame").expect("first reply");
    let bytes = frame.into_data().expect("data");
    assert_eq!(
        events(std::str::from_utf8(&bytes).expect("utf8"))[0]["id"],
        1
    );
    assert_eq!(dispatches.load(Ordering::SeqCst), 1);
    drop(body);
    let released = router
        .call(local_request(
            json!({"jsonrpc":"2.0","id":4,"method":"ping"}),
        ))
        .await
        .expect("released capacity");
    assert_eq!(released.status(), 200);
    assert_eq!(dispatches.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn legacy_batch_stream_uses_one_total_deadline() {
    use http_body_util::BodyExt;
    use std::sync::atomic::Ordering;
    use tower_service::Service;
    let (mut router, dispatches) = streaming_router(std::time::Duration::ZERO).await;
    let response = router
        .call(local_request(json!([
            {"jsonrpc":"2.0","id":1,"method":"ping"},
            {"jsonrpc":"2.0","id":2,"method":"ping"}
        ])))
        .await
        .expect("batch");
    let mut body = response.into_body();
    assert!(body.frame().await.expect("deadline frame").is_err());
    assert_eq!(dispatches.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn http_unimplemented_standard_method_returns_not_found_after_authentication() {
    let f = fixture().await;
    let response = post(
        &f,
        json!({"jsonrpc":"2.0","id":1,"method":"completion/complete","params":{
            "ref":{"type":"ref/prompt","name":"unused"},"argument":{"name":"x","value":"y"}
        }}),
    )
    .send()
    .await
    .expect("request");
    assert_eq!(response.status(), 404);
    let reply: Value = response.json().await.expect("body");
    assert_eq!(reply["error"]["code"], -32601);
    assert_eq!(reply["id"], 1);
}
