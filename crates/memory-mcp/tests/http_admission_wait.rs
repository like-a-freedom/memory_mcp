#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

#[path = "common/agent_http.rs"]
#[allow(dead_code)]
mod agent_http;

use axum::http::StatusCode;
use memory_mcp::http::{config::HttpConfig, router::build_router};
use serde_json::json;
use std::time::Duration;

#[tokio::test]
async fn request_waits_for_released_admission_slot_without_503() {
    let mut config = HttpConfig::default_for_test();
    config.global_request_limit = 2;
    config.runtime_capacity_wait = Duration::from_secs(2);
    let (state, _, key) = agent_http::configured_keys(&["memory:read"], config).await;
    let router = build_router(state.clone(), None).expect("router");
    let _first = state.admission.try_acquire().expect("first slot");
    let second = state.admission.try_acquire().expect("second slot");

    let mut pending = tokio::spawn(async move {
        agent_http::response(
            &router,
            &key,
            "tools/call",
            "recall",
            json!({"name":"recall","arguments":{"query":"sample"}}),
        )
        .await
    });

    let early = tokio::time::timeout(Duration::from_millis(50), &mut pending).await;
    assert!(
        early.is_err(),
        "request should wait for a freed slot rather than failing immediately: {early:?}"
    );
    drop(second);

    let (status, body) = tokio::time::timeout(Duration::from_secs(2), pending)
        .await
        .expect("waiting request finishes after slot release")
        .expect("request task");
    assert_eq!(status, StatusCode::OK, "body: {body:?}");
}

#[tokio::test]
async fn four_concurrent_recalls_share_two_admission_slots_without_503() {
    let mut config = HttpConfig::default_for_test();
    config.global_request_limit = 2;
    config.runtime_capacity_wait = Duration::from_secs(5);
    let (state, _, key) = agent_http::configured_keys(&["memory:read"], config).await;
    let router = build_router(state, None).expect("router");

    let mut tasks = Vec::new();
    for i in 0..4 {
        let router = router.clone();
        let key = key.clone();
        tasks.push(tokio::spawn(async move {
            agent_http::response(
                &router,
                &key,
                "tools/call",
                "recall",
                json!({"name":"recall","arguments":{"query":format!("sample {i}")}}),
            )
            .await
        }));
    }

    for task in tasks {
        let (status, body) = tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .expect("concurrent recall finishes within budget")
            .expect("recall task");
        assert_eq!(status, StatusCode::OK, "body: {body:?}");
    }
}

#[tokio::test]
async fn request_admission_wait_is_bounded_by_request_deadline() {
    let mut config = HttpConfig::default_for_test();
    config.global_request_limit = 1;
    config.runtime_capacity_wait = Duration::from_secs(30);
    config.request_deadline = Duration::from_millis(100);
    let (state, _, key) = agent_http::configured_keys(&["memory:read"], config).await;
    let router = build_router(state.clone(), None).expect("router");
    let _held = state.admission.try_acquire().expect("held slot");

    let (status, body) = tokio::time::timeout(
        Duration::from_secs(2),
        agent_http::response(
            &router,
            &key,
            "tools/call",
            "recall",
            json!({"name":"recall","arguments":{"query":"sample"}}),
        ),
    )
    .await
    .expect("admission wait must not exceed request deadline");
    assert!(
        status == StatusCode::SERVICE_UNAVAILABLE || status == StatusCode::REQUEST_TIMEOUT,
        "unexpected status {status}: {body:?}"
    );
}

#[tokio::test]
async fn request_admission_wait_wakes_promptly_when_gate_closes() {
    let mut config = HttpConfig::default_for_test();
    config.global_request_limit = 1;
    config.runtime_capacity_wait = Duration::from_secs(30);
    let (state, _, key) = agent_http::configured_keys(&["memory:read"], config).await;
    let router = build_router(state.clone(), None).expect("router");
    let _held = state.admission.try_acquire().expect("held slot");

    let mut pending = tokio::spawn(async move {
        agent_http::response(
            &router,
            &key,
            "tools/call",
            "recall",
            json!({"name":"recall","arguments":{"query":"sample"}}),
        )
        .await
    });

    let early = tokio::time::timeout(Duration::from_millis(50), &mut pending).await;
    assert!(
        early.is_err(),
        "request should wait while gate is open: {early:?}"
    );
    state.admission.close();

    let (status, body) = tokio::time::timeout(Duration::from_secs(1), pending)
        .await
        .expect("closing admission gate wakes waiting requests")
        .expect("request task");
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body, "admission capacity exhausted");
}

#[tokio::test]
async fn subscription_request_does_not_wait_when_subscription_gate_is_full() {
    let mut config = HttpConfig::default_for_test();
    config.subscription_limit = 1;
    config.runtime_capacity_wait = Duration::from_secs(30);
    let (state, _, key) = agent_http::configured_keys(&["memory:read"], config).await;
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
