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

#[derive(Clone, Copy)]
enum ReplyMode {
    Normal,
    Large(usize),
    ReadFailure,
    PendingSecond,
}

async fn streaming_router(
    deadline: std::time::Duration,
) -> (axum::Router, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    streaming_router_with_reply(deadline, ReplyMode::Normal).await
}

async fn streaming_router_with_reply(
    deadline: std::time::Duration,
    reply_mode: ReplyMode,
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
    let state = HttpStateTestBuilder::new()
        .await
        .with_config(config)
        .build()
        .await
        .expect("HTTP state");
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
                    use axum::response::IntoResponse;
                    if matches!(reply_mode, ReplyMode::PendingSecond) && member["id"] == 2 {
                        std::future::pending::<()>().await;
                    }
                    if matches!(reply_mode, ReplyMode::ReadFailure) {
                        return axum::response::Response::new(axum::body::Body::new(FailingReply));
                    }
                    let result = match reply_mode {
                        ReplyMode::Large(bytes) => json!({"text":"x".repeat(bytes)}),
                        _ => json!({}),
                    };
                    (
                        [(axum::http::header::CONTENT_TYPE, "application/json")],
                        json!({"jsonrpc":"2.0","id":member["id"],"result":result}).to_string(),
                    )
                        .into_response()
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
    assert_eq!(events(str::from_utf8(&bytes).expect("utf8"))[0]["id"], 1);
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
async fn legacy_batch_stream_preserves_shorter_outer_deadline_after_headers() {
    use http_body_util::BodyExt;
    use std::sync::atomic::Ordering;
    use tower_service::Service;
    let (router, dispatches) =
        streaming_router_with_reply(std::time::Duration::from_secs(30), ReplyMode::PendingSecond)
            .await;
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.request_deadline = std::time::Duration::from_secs(1);
    let state = memory_mcp::http::test_state::HttpStateTestBuilder::new()
        .await
        .with_config(config)
        .build()
        .await
        .expect("outer deadline state");
    let mut router = router.layer(axum::middleware::from_fn_with_state(
        state,
        memory_mcp::http::middleware::request_deadline,
    ));
    let response = router
        .call(local_request(json!([
            {"jsonrpc":"2.0","id":1,"method":"ping"},
            {"jsonrpc":"2.0","id":2,"method":"ping"}
        ])))
        .await
        .expect("batch");
    assert_eq!(response.status(), 200);
    let mut body = response.into_body();
    assert!(body.frame().await.expect("first reply").is_ok());
    let result = tokio::time::timeout(std::time::Duration::from_secs(5), body.frame())
        .await
        .expect("the original 1s budget must bound the stream, rather than a renewed 30s budget");
    assert!(result.expect("deadline frame").is_err());
    assert_eq!(dispatches.load(Ordering::SeqCst), 2);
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

struct FailingReply;

impl http_body::Body for FailingReply {
    type Data = bytes::Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        std::task::Poll::Ready(Some(Err(std::io::Error::other(
            "controlled response read failure",
        ))))
    }
}

#[tokio::test]
async fn legacy_batch_small_upload_limit_preserves_larger_tool_catalog() {
    let f = HttpServerFixture::spawn(
        HttpServerConfig::default()
            .with_tenant(TestTenant::new("batch", KEY))
            .with_env("MEMORY_MCP_HTTP_BODY_LIMIT", "256"),
    )
    .await;
    let response = post(&f, json!([{"jsonrpc":"2.0","id":1,"method":"tools/list"}]))
        .send()
        .await
        .expect("batch");
    assert_eq!(response.status(), 200);
    let body = response.text().await.expect("body");
    assert!(body.len() > 256);
    let replies = events(&body);
    assert!(replies[0]["result"]["tools"].is_array());
}

#[tokio::test]
async fn legacy_batch_small_upload_limit_preserves_successful_remember_receipt() {
    let f = HttpServerFixture::spawn(
        HttpServerConfig::default()
            .with_tenant(TestTenant::new("batch", KEY))
            .with_env("MEMORY_MCP_HTTP_BODY_LIMIT", "256"),
    )
    .await;
    let response = post(&f,json!([{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
        "name":"remember","arguments":{"items":[{"content":"a small input with a full receipt"}]}
    }}])).send().await.expect("batch");
    assert_eq!(response.status(), 200);
    let body = response.text().await.expect("body");
    assert!(body.len() > 256);
    let replies = events(&body);
    assert_eq!(
        replies[0]["result"]["structuredContent"]["results"][0]["status"],
        "stored"
    );
}

#[tokio::test]
async fn legacy_batch_response_has_independent_bounded_capacity() {
    use tower_service::Service;
    let (mut router, _) = streaming_router_with_reply(
        std::time::Duration::from_secs(30),
        ReplyMode::Large(9 * 1024 * 1024),
    )
    .await;
    let response = router
        .call(local_request(
            json!([{"jsonrpc":"2.0","id":1,"method":"ping"}]),
        ))
        .await
        .expect("batch");
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .expect("error receipt");
    let replies = events(str::from_utf8(&body).expect("utf8"));
    assert_eq!(replies[0]["error"]["data"]["httpStatus"], 413);
    assert_eq!(
        replies[0]["error"]["message"],
        "batch member response exceeded its limit"
    );
}

#[tokio::test]
async fn legacy_batch_response_read_failure_is_distinct_from_capacity_refusal() {
    use tower_service::Service;
    let (mut router, _) =
        streaming_router_with_reply(std::time::Duration::from_secs(30), ReplyMode::ReadFailure)
            .await;
    let response = router
        .call(local_request(
            json!([{"jsonrpc":"2.0","id":1,"method":"ping"}]),
        ))
        .await
        .expect("batch");
    let body = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .expect("error receipt");
    let replies = events(str::from_utf8(&body).expect("utf8"));
    assert_eq!(replies[0]["error"]["data"]["httpStatus"], 502);
    assert_eq!(
        replies[0]["error"]["message"],
        "batch member response could not be read"
    );
}

#[tokio::test]
async fn future_protocol_version_precedes_unknown_tool_classification() {
    let f = fixture().await;
    let response = post(
        &f,
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
            "name":"does_not_exist","arguments":{},"_meta":{
                "io.modelcontextprotocol/protocolVersion":"2099-01-01",
                "io.modelcontextprotocol/clientCapabilities":{}
            }
        }}),
    )
    .header("MCP-Protocol-Version", "2099-01-01")
    .header("Mcp-Method", "tools/call")
    .header("Mcp-Name", "does_not_exist")
    .send()
    .await
    .expect("request");
    assert_eq!(response.status(), 400);
    let body = response.text().await.expect("body");
    assert!(body.contains("-32022"), "{body}");
    assert!(body.contains("2026-07-28"), "{body}");
    assert!(body.contains("2025-11-25"), "{body}");
}

const OPERATOR_KEY: &str =
    "mem_sk_ak_11234567-89ab-4cde-8f01-23456789abcd_operatorbatchtest0123456789abcdef";

async fn operator_router(grants: &[&str]) -> axum::Router {
    use memory_mcp::http::principal::api_keys::ApiKeyCredential;
    let credential = ApiKeyCredential::parse(OPERATOR_KEY).expect("credential");
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.operator_key_ids = Some(vec![credential.key_id().to_owned()]);
    let state = memory_mcp::http::test_state::HttpStateTestBuilder::new()
        .await
        .with_config(config)
        .build()
        .await
        .expect("operator state");
    memory_mcp::http::test_bootstrap::apply_bootstrap_entries(
        &state,
        &format!("batch_operator={KEY}"),
    )
    .await
    .expect("operator bootstrap");
    let store = state.registry.stores().api_keys();
    let bootstrap = ApiKeyCredential::parse(KEY).expect("bootstrap credential");
    let mut key = store
        .find_api_key(bootstrap.key_id())
        .await
        .expect("key lookup")
        .expect("key");
    key.id = credential.key_id().to_owned();
    key.verifier = memory_mcp::http::registry::models::KeyedVerifier::compute(
        state.config.api_key_pepper.as_bytes(),
        credential.secret(),
    );
    key.grants = grants.iter().map(|grant| (*grant).to_owned()).collect();
    store
        .write_api_key(&key)
        .await
        .expect("operator fixture key");
    memory_mcp::http::router::build_router(state, None).expect("operator router")
}

async fn operator_app_command(
    router: &mut axum::Router,
    arguments: Value,
) -> axum::response::Response {
    use tower_service::Service;
    let mut request = local_request(
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
            "name":"app_command","arguments":arguments
        }}),
    );
    *request.uri_mut() = "/mcp".parse().expect("uri");
    request.headers_mut().insert(
        "authorization",
        axum::http::HeaderValue::from_str(&format!("Bearer {OPERATOR_KEY}"))
            .expect("authorization"),
    );
    request
        .headers_mut()
        .insert("host", axum::http::HeaderValue::from_static("localhost"));
    router.call(request).await.expect("operator request")
}

#[tokio::test]
async fn authorized_operator_missing_app_action_is_tool_validation_error() {
    let mut router = operator_router(&["memory:read", "memory:write", "memory:retract"]).await;
    let response = operator_app_command(&mut router, json!({"session_id":"unused"})).await;
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("body");
    let replies = events(str::from_utf8(&body).expect("utf8"));
    assert_eq!(replies[0]["result"]["isError"], true, "{:?}", replies[0]);
}

#[tokio::test]
async fn authorized_operator_unknown_app_action_is_tool_validation_error() {
    let mut router = operator_router(&["memory:read", "memory:write", "memory:retract"]).await;
    let response = operator_app_command(
        &mut router,
        json!({"session_id":"unused","action":"does_not_exist"}),
    )
    .await;
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("body");
    let replies = events(str::from_utf8(&body).expect("utf8"));
    assert_eq!(replies[0]["result"]["isError"], true, "{:?}", replies[0]);
}

#[tokio::test]
async fn missing_app_action_cannot_weaken_operator_grants() {
    let mut router = operator_router(&["memory:read", "memory:write"]).await;
    let response = operator_app_command(&mut router, json!({"session_id":"unused"})).await;
    assert_eq!(response.status(), 403);
}

#[cfg(feature = "mcp-apps")]
async fn operator_fixture() -> HttpServerFixture {
    HttpServerFixture::spawn(
        HttpServerConfig::default()
            .with_tenant(TestTenant::new("batch", KEY))
            .with_env(
                "MEMORY_MCP_HTTP_OPERATOR_KEY_IDS",
                "ak_01234567-89ab-4cde-8f01-23456789abcd",
            ),
    )
    .await
}

#[tokio::test]
#[cfg(feature = "mcp-apps")]
async fn http_empty_task_subscription_does_not_require_tasks_capability() {
    let f = operator_fixture().await;
    let mut response = post(
        &f,
        json!({"jsonrpc":"2.0","id":1,"method":"subscriptions/listen","params":{
            "notifications":{"taskIds":[]},"_meta":common::http_server::modern_meta()
        }}),
    )
    .header("MCP-Protocol-Version", "2026-07-28")
    .header("Mcp-Method", "subscriptions/listen")
    .send()
    .await
    .expect("request");
    assert_eq!(response.status(), 200);
    let bytes = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        let mut bytes = Vec::new();
        while !bytes.array_windows::<2>().any(|window| window == b"\n\n") {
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
    let replies = events(str::from_utf8(&bytes).expect("utf8"));
    assert_eq!(
        replies[0]["method"],
        "notifications/subscriptions/acknowledged"
    );
    assert_eq!(replies[0]["params"]["notifications"], json!({}));
}

#[tokio::test]
#[cfg(feature = "mcp-apps")]
async fn http_task_subscription_null_extension_does_not_advertise_tasks() {
    let f = operator_fixture().await;
    let mut meta = common::http_server::modern_meta();
    meta["io.modelcontextprotocol/clientCapabilities"] =
        json!({"extensions":{"io.modelcontextprotocol/tasks":null}});
    let response = post(
        &f,
        json!({"jsonrpc":"2.0","id":1,"method":"subscriptions/listen","params":{
            "notifications":{"taskIds":["task-1"]},"_meta":meta
        }}),
    )
    .header("MCP-Protocol-Version", "2026-07-28")
    .header("Mcp-Method", "subscriptions/listen")
    .send()
    .await
    .expect("request");
    assert_eq!(response.status(), 400);
    let reply: Value = response.json().await.expect("body");
    assert_eq!(reply["error"]["code"], -32021);
    assert!(reply["error"]["data"]["requiredCapabilities"]["extensions"]["io.modelcontextprotocol/tasks"].is_object());
}
