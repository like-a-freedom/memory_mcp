#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

#[path = "common/agent_http.rs"]
#[allow(dead_code)]
mod agent_http;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
    response::Response,
};
use memory_mcp::http::{config::HttpConfig, router::build_router};
use serde_json::{Value, json};
use std::time::Duration;
use tower_service::Service;

fn recall_request(key: &str, query: &str) -> Request<Body> {
    let params = json!({
        "name": "recall",
        "arguments": { "query": query },
        "_meta": {
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientInfo": { "name": "admission-wait-test", "version": "1" },
            "io.modelcontextprotocol/clientCapabilities": {}
        }
    });
    Request::builder()
        .method("POST")
        .uri("/mcp")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/call")
        .header("Mcp-Name", "recall")
        .header("authorization", format!("Bearer {key}"))
        .body(Body::from(
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":params}).to_string(),
        ))
        .expect("recall request")
}

async fn open_recall(router: &Router, key: &str, query: &str) -> Response {
    tokio::time::timeout(
        Duration::from_secs(5),
        router.clone().call(recall_request(key, query)),
    )
    .await
    .expect("recall headers deadline")
    .expect("recall response")
}

async fn assert_recall_succeeded(response: Response) {
    let status = response.status();
    let bytes = tokio::time::timeout(
        Duration::from_secs(5),
        axum::body::to_bytes(response.into_body(), 64 * 1024),
    )
    .await
    .expect("recall body deadline")
    .expect("recall body");
    let text = std::str::from_utf8(&bytes).expect("utf8 body");
    assert_eq!(status, StatusCode::OK, "unexpected body: {text}");
    let payload: Value =
        if text.trim_start().starts_with("event:") || text.trim_start().starts_with("data:") {
            let data = text
                .lines()
                .filter_map(|line| line.strip_prefix("data:").map(str::trim))
                .find(|line| !line.is_empty())
                .expect("SSE data line");
            serde_json::from_str(data).expect("JSON-RPC payload in SSE")
        } else {
            serde_json::from_str(text).expect("JSON-RPC payload")
        };
    assert!(
        payload.get("error").is_none(),
        "unexpected JSON-RPC error: {payload}"
    );
    let result = &payload["result"];
    assert_ne!(
        result.get("isError").and_then(Value::as_bool),
        Some(true),
        "tool returned error: {payload}"
    );
    assert!(
        result["structuredContent"].is_object(),
        "expected structuredContent object in recall result: {payload}"
    );
}

async fn wait_for_waiters(gate: &memory_mcp::http::runtime::pool::AdmissionGate, expected: usize) {
    tokio::time::timeout(Duration::from_secs(2), async {
        while gate.waiting_requests() < expected {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "expected {expected} queued admission waiter(s), saw {}",
            gate.waiting_requests()
        )
    });
}

#[tokio::test]
async fn request_waits_for_released_admission_slot_without_503() {
    let mut config = HttpConfig::default_for_test();
    config.global_request_limit = 2;
    config.runtime_capacity_wait = Duration::from_secs(2);
    let (state, _, key) = agent_http::configured_keys(&["memory:read"], config).await;
    let router = build_router(state.clone(), None).expect("router");
    let _first = state.admission.try_acquire().expect("first slot");
    let second = state.admission.try_acquire().expect("second slot");

    let pending = tokio::spawn({
        let router = router.clone();
        let key = key.clone();
        async move { open_recall(&router, &key, "sample").await }
    });

    wait_for_waiters(&state.admission, 1).await;
    assert!(
        !pending.is_finished(),
        "request must wait while both admission slots are held"
    );
    drop(second);

    let response = tokio::time::timeout(Duration::from_secs(2), pending)
        .await
        .expect("waiting request finishes after slot release")
        .expect("request task");
    assert_recall_succeeded(response).await;
    assert_eq!(state.admission.waiting_requests(), 0);
}

#[tokio::test]
async fn four_concurrent_recalls_wait_behind_two_held_responses_without_503() {
    let mut config = HttpConfig::default_for_test();
    config.global_request_limit = 2;
    config.runtime_capacity_wait = Duration::from_secs(5);
    let (state, _, key) = agent_http::configured_keys(&["memory:read"], config).await;
    let router = build_router(state.clone(), None).expect("router");

    // Open the first two recalls and hold their response bodies so their
    // ResponseLease keeps both global admission slots occupied simultaneously.
    let first = open_recall(&router, &key, "sample 0").await;
    let second = open_recall(&router, &key, "sample 1").await;
    assert!(
        state.admission.try_acquire().is_err(),
        "both global admission slots must be held by open responses"
    );

    let third = tokio::spawn({
        let router = router.clone();
        let key = key.clone();
        async move { open_recall(&router, &key, "sample 2").await }
    });
    let fourth = tokio::spawn({
        let router = router.clone();
        let key = key.clone();
        async move { open_recall(&router, &key, "sample 3").await }
    });

    wait_for_waiters(&state.admission, 2).await;
    assert!(!third.is_finished(), "third recall must be queued");
    assert!(!fourth.is_finished(), "fourth recall must be queued");

    // Draining the first two responses releases both slots; all four must return valid MCP results.
    assert_recall_succeeded(first).await;
    assert_recall_succeeded(second).await;
    let third_resp = tokio::time::timeout(Duration::from_secs(5), third)
        .await
        .expect("third recall completes after release")
        .expect("third task");
    let fourth_resp = tokio::time::timeout(Duration::from_secs(5), fourth)
        .await
        .expect("fourth recall completes after release")
        .expect("fourth task");
    assert_recall_succeeded(third_resp).await;
    assert_recall_succeeded(fourth_resp).await;
    assert_eq!(state.admission.waiting_requests(), 0);
}

#[tokio::test]
async fn request_admission_wait_is_bounded_by_request_deadline() {
    let mut config = HttpConfig::default_for_test();
    config.global_request_limit = 1;
    config.runtime_capacity_wait = Duration::from_secs(30);
    config.request_deadline = Duration::from_millis(200);
    let (state, _, key) = agent_http::configured_keys(&["memory:read"], config).await;
    let router = build_router(state.clone(), None).expect("router");
    let _held = state.admission.try_acquire().expect("held slot");

    let pending = tokio::spawn({
        let router = router.clone();
        let key = key.clone();
        async move {
            agent_http::response(
                &router,
                &key,
                "tools/call",
                "recall",
                json!({"name":"recall","arguments":{"query":"sample"}}),
            )
            .await
        }
    });
    wait_for_waiters(&state.admission, 1).await;

    let (status, body) = tokio::time::timeout(Duration::from_secs(2), pending)
        .await
        .expect("admission wait must not exceed request deadline")
        .expect("request task");
    assert!(
        status == StatusCode::SERVICE_UNAVAILABLE || status == StatusCode::REQUEST_TIMEOUT,
        "unexpected status {status}: {body:?}"
    );
    assert_eq!(state.admission.waiting_requests(), 0);
}

#[tokio::test]
async fn request_admission_wait_wakes_promptly_when_gate_closes() {
    let mut config = HttpConfig::default_for_test();
    config.global_request_limit = 1;
    config.runtime_capacity_wait = Duration::from_secs(30);
    let (state, _, key) = agent_http::configured_keys(&["memory:read"], config).await;
    let router = build_router(state.clone(), None).expect("router");
    let _held = state.admission.try_acquire().expect("held slot");

    let pending = tokio::spawn(async move {
        agent_http::response(
            &router,
            &key,
            "tools/call",
            "recall",
            json!({"name":"recall","arguments":{"query":"sample"}}),
        )
        .await
    });

    wait_for_waiters(&state.admission, 1).await;
    assert!(
        !pending.is_finished(),
        "request must be parked before close"
    );
    state.admission.close();

    let (status, body) = tokio::time::timeout(Duration::from_secs(1), pending)
        .await
        .expect("closing admission gate wakes waiting requests")
        .expect("request task");
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body, "admission capacity exhausted");
    assert_eq!(state.admission.waiting_requests(), 0);
}

#[tokio::test]
async fn subscription_request_does_not_wait_when_subscription_gate_is_full() {
    let mut config = HttpConfig::default_for_test();
    config.subscription_limit = 1;
    config.operator_key_ids = Some(vec![agent_http::SCOPED_ID.into()]);
    config.runtime_capacity_wait = Duration::from_secs(30);
    let (state, _, key) =
        agent_http::configured_keys(&["memory:read", "memory:write"], config).await;
    let router = build_router(state.clone(), None).expect("router");
    let _held = state.admission.try_acquire_for(true).expect("subscription");

    let (status, body) = tokio::time::timeout(
        Duration::from_secs(1),
        agent_http::response(
            &router,
            &key,
            "subscriptions/listen",
            "",
            json!({"notifications": {}}),
        ),
    )
    .await
    .expect("subscription refusal must remain nonblocking");
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body, "admission capacity exhausted");
}
