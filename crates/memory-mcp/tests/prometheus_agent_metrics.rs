#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]
#[path = "common/agent_http.rs"]
#[allow(dead_code)]
mod agent_http;

use memory_mcp::http::{router::build_router, tasks::scheduler::scheduler_job_with_options};
use serde_json::json;

fn value(rendered: &str, name: &str, labels: &[&str]) -> u64 {
    rendered
        .lines()
        .filter(|l| {
            l.split(['{', ' ']).next() == Some(name) && labels.iter().all(|label| l.contains(label))
        })
        .map(|l| l.split_whitespace().nth(1).unwrap().parse::<u64>().unwrap())
        .sum()
}

async fn scrape(router: &axum::Router) -> String {
    use tower_service::Service;
    let request = axum::http::Request::builder()
        .uri("/metrics")
        .header("host", "localhost")
        .body(axum::body::Body::empty())
        .unwrap();
    let response = router.clone().call(request).await.unwrap();
    assert!(response.status().is_success());
    String::from_utf8(
        axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap()
}

// A single isolated process owns the global recorder throughout this sequence.
#[tokio::test]
async fn http_agent_metrics_distinguish_receipts_commits_and_task_polling() {
    let handle = memory_mcp::observability::shared_test_handle().expect("recorder");
    let (state, _, key) = agent_http::key_pair(
        &["memory:read", "memory:write", "memory:retract"],
        Some(350),
    )
    .await;
    let router = build_router(state.clone(), None).unwrap();
    // A missing series also sums to zero. A real sample before the first
    // request is what lets increase() see the first event after this scrape.
    let baseline = scrape(&router).await;
    assert!(
        baseline
            .contains(r#"memory_http_requests_total{method="write",outcome="5xx",route="/mcp"} 0"#)
    );
    assert!(baseline.contains(r#"memory_agent_calls_total{tool="recall",outcome="error"} 0"#));
    assert!(
        baseline.contains(r#"memory_agent_recall_pages_total{selector="query",signal="all"} 0"#)
    );
    assert!(baseline.contains("memory_agent_commits_total 0"));
    assert!(baseline.contains(r#"memory_agent_tasks_total{outcome="failed"} 0"#));
    assert!(!baseline.contains("memory_agent_call_duration_seconds{"));
    let call = async |tool: &str, args: serde_json::Value| {
        agent_http::request(
            &router,
            &key,
            "tools/call",
            tool,
            json!({"name":tool,"arguments":args}),
        )
        .await
    };
    let args = json!({"items":[{"content":"Atlas secret-marker"},{"content":""}],"idempotency_key":"secret-marker"});
    let first = call("remember", args.clone()).await;
    let id = first["result"]["structuredContent"]["results"][0]["id"]
        .as_str()
        .expect("stored");
    let replay = call("remember", args).await;
    assert_eq!(first["result"], replay["result"]);
    let page = call("recall", json!({"query":"missing-marker"})).await;
    let size = page["result"]["content"][0]["text"].as_str().unwrap().len();
    let search = scrape(&router).await;
    let recall_stage = |metrics: &str, stage: &str| {
        value(
            metrics,
            "memory_pipeline_stage_duration_seconds_count",
            &["operation=\"recall\"", &format!("stage=\"{stage}\"")],
        )
    };
    assert_eq!(recall_stage(&search, "strict_search"), 1);
    assert_eq!(recall_stage(&search, "grant_check"), 1);
    assert_eq!(recall_stage(&search, "grant_recheck"), 1);
    assert_eq!(recall_stage(&search, "snapshot"), 1);
    assert_eq!(recall_stage(&search, "addressed_sources"), 0);
    assert!(!search.contains("missing-marker"));
    call("recall", json!({"ids":[id,"src_missing"]})).await;
    let addressed = scrape(&router).await;
    assert_eq!(recall_stage(&addressed, "addressed_sources"), 1);
    assert_eq!(recall_stage(&addressed, "source_content"), 1);
    assert_eq!(recall_stage(&addressed, "strict_search"), 1);
    call("recall", json!({"cursor":"cursor_B"})).await;
    call("retract", json!({"ids":[id],"reason":"secret-marker"})).await;
    call("retract", json!({"ids":[id],"reason":"secret-marker"})).await;
    let metrics = handle.render();
    assert_eq!(value(&metrics, "memory_agent_commits_total", &[]), 1);
    assert_eq!(
        value(
            &metrics,
            "memory_agent_calls_total",
            &["tool=\"remember\"", "outcome=\"mixed\""]
        ),
        2
    );
    assert_eq!(
        value(
            &metrics,
            "memory_agent_results_total",
            &["result=\"stored\""]
        ),
        2
    );
    assert_eq!(
        value(
            &metrics,
            "memory_agent_results_total",
            &["result=\"rejected\""]
        ),
        2
    );
    assert_eq!(
        value(
            &metrics,
            "memory_agent_results_total",
            &["result=\"retracted\""]
        ),
        1
    );
    assert_eq!(
        value(
            &metrics,
            "memory_agent_results_total",
            &["result=\"already_retracted\""]
        ),
        1
    );
    assert_eq!(
        value(
            &metrics,
            "memory_agent_calls_total",
            &["outcome=\"cursor_invalidated\""]
        ),
        1
    );
    assert_eq!(
        value(
            &metrics,
            "memory_agent_recall_pages_total",
            &["selector=\"query\"", "signal=\"empty\""]
        ),
        1
    );
    assert_eq!(
        value(
            &metrics,
            "memory_agent_recall_pages_total",
            &["selector=\"ids\"", "signal=\"unavailable\""]
        ),
        1
    );
    assert!(!metrics.contains("secret-marker") && !metrics.contains(id));
    let payload =
        json!({"items":[{"content":"long ".repeat(120)}],"idempotency_key":"secret-task-key"});
    let created = call("remember", payload.clone()).await;
    let task = created["result"]["taskId"].as_str().expect("accepted");
    assert_eq!(
        value(&handle.render(), "memory_agent_commits_total", &[]),
        1
    );
    scheduler_job_with_options(Default::default())
        .invoke(state.registry.clone(), Default::default())
        .await
        .expect("tick");
    let poll = async || {
        agent_http::request(&router, &key, "tasks/get", task, json!({"taskId":task})).await
    };
    assert_eq!(
        poll().await["result"]["result"]["structuredContent"]["results"][0]["status"],
        "stored"
    );
    assert_eq!(
        poll().await["result"]["result"]["structuredContent"]["results"][0]["status"],
        "stored"
    );
    let metrics = handle.render();
    assert_eq!(
        value(
            &metrics,
            "memory_agent_tasks_total",
            &["outcome=\"completed\""]
        ),
        1
    );
    assert_eq!(
        value(
            &metrics,
            "memory_agent_calls_total",
            &["outcome=\"accepted\""]
        ),
        1
    );
    assert_eq!(value(&metrics, "memory_agent_commits_total", &[]), 2);
    assert_eq!(
        value(
            &metrics,
            "memory_agent_results_total",
            &["result=\"stored\""]
        ),
        3
    );
    assert_eq!(
        value(&metrics, "memory_agent_task_duration_seconds_count", &[]),
        1
    );
    assert_eq!(
        value(
            &metrics,
            "memory_agent_task_dispatch_age_seconds_count",
            &[]
        ),
        1
    );
    assert_eq!(
        value(
            &metrics,
            "memory_agent_task_attempts_total",
            &["attempt=\"initial\""]
        ),
        1
    );
    assert_eq!(
        value(&metrics, "memory_agent_call_duration_seconds_count", &[]),
        8
    );
    assert!(!metrics.contains(task));

    let malformed = call("remember", json!({})).await;
    assert_eq!(
        malformed["result"]["structuredContent"]["code"],
        "invalid_arguments"
    );
    let (status, body) = agent_http::response(
        &router,
        &key,
        "tools/call",
        "secret-marker",
        json!({"name":"secret-marker","arguments":{}}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
    let response: serde_json::Value =
        serde_json::from_str(body.as_str().expect("error body")).expect("JSON-RPC error");
    assert_eq!(response["error"]["code"], -32602);
    let metrics = handle.render();
    assert_eq!(
        value(
            &metrics,
            "memory_agent_calls_total",
            &["outcome=\"invalid\""]
        ),
        1
    );
    assert_eq!(value(&metrics, "memory_agent_calls_total", &[]), 9);
    assert!(!metrics.contains("secret-marker"));

    let reused = call("remember", payload).await;
    assert_eq!(reused["result"]["taskId"], task);
    assert_eq!(
        value(&handle.render(), "memory_agent_task_enqueued_total", &[]),
        1
    );
    assert!(!handle.render().contains("secret-task-key"));
    let queued = call(
        "remember",
        json!({"items":[{"content":"retry ".repeat(120)}]}),
    )
    .await;
    let retry = queued["result"]["taskId"].as_str().unwrap();
    use memory_mcp::http::tasks::{state::TaskStore, worker::DurableTaskStore};
    let account = state
        .registry
        .api_keys()
        .find_api_key(agent_http::SCOPED_ID)
        .await
        .unwrap()
        .unwrap()
        .account_id;
    let (db, tenant) = agent_http::task_tenant(&state.registry, &account).await;
    let bound = memory_mcp::storage::BoundDbClient::new(db, tenant.namespace_binding.namespace);
    let queue = DurableTaskStore::new(std::sync::Arc::new(bound), tenant.id);
    assert_eq!(
        queue
            .claim_next_due("lost-worker")
            .await
            .unwrap()
            .unwrap()
            .task_id,
        retry
    );
    queue.force_requeue_all_for_test().await.unwrap();
    scheduler_job_with_options(Default::default())
        .invoke(state.registry.clone(), Default::default())
        .await
        .unwrap();
    assert_eq!(
        value(
            &handle.render(),
            "memory_agent_task_attempts_total",
            &["attempt=\"retry\""]
        ),
        1
    );

    let queued = call(
        "remember",
        json!({"items":[{"content":"cancel ".repeat(120)}]}),
    )
    .await;
    let id = queued["result"]["taskId"].as_str().unwrap();
    let cancel =
        async || agent_http::request(&router, &key, "tasks/cancel", id, json!({"taskId":id})).await;
    cancel().await;
    cancel().await;
    let metrics = handle.render();
    assert_eq!(
        value(
            &metrics,
            "memory_agent_tasks_total",
            &["outcome=\"cancelled\""]
        ),
        1
    );
    assert_eq!(value(&metrics, "memory_agent_commits_total", &[]), 3);

    let (readonly, _, reader) = agent_http::key_pair(&["memory:read"], None).await;
    let reader_router = build_router(readonly, None).unwrap();
    let denied = agent_http::response(
        &reader_router,
        &reader,
        "tools/call",
        "remember",
        json!({"name":"remember","arguments":{"items":[{"content":"not-authorized"}]}}),
    )
    .await;
    assert_eq!(denied.0, 403);
    let after = scrape(&router).await;
    assert_eq!(
        value(&after, "memory_agent_calls_total", &[]),
        value(&metrics, "memory_agent_calls_total", &[])
    );
    assert_eq!(value(&after, "memory_agent_commits_total", &[]), 3);
    assert_eq!(
        value(
            &after,
            "memory_agent_recall_pages_total",
            &["selector=\"ids\"", "signal=\"evidence\""]
        ),
        1
    );
    assert!(
        !after.contains(&reader)
            && !after.contains("not-authorized")
            && !after.contains("secret-marker")
    );

    assert_eq!(
        value(
            &after,
            "memory_agent_scope_denials_total",
            &["tool=\"remember\""]
        ),
        1
    );
    assert_eq!(
        value(
            &after,
            "memory_agent_recall_payload_bytes_sum",
            &["selector=\"query\""]
        ),
        size as u64
    );
    assert_eq!(
        value(&after, "memory_agent_recall_payload_bytes_count", &[]),
        2
    );

    let persisted = poll().await;
    let stored = persisted["result"]["result"]["structuredContent"]["results"][0]["id"]
        .as_str()
        .expect("task source");
    let first = call("recall", json!({"ids":[stored],"detail":"brief"})).await;
    let cursor = first["result"]["structuredContent"]["cursor"]
        .as_str()
        .expect("continuation");
    let next = call("recall", json!({"cursor":cursor})).await;
    assert!(
        next["result"]["structuredContent"]["items"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty())
    );
    let hints = agent_http::request(
        &reader_router,
        &reader,
        "tools/call",
        "recall",
        json!({"name":"recall","arguments":{"hints":"private-hint","detail":"overview"}}),
    )
    .await;
    assert!(
        hints["result"]["structuredContent"]["limitations"]
            .as_array()
            .is_some_and(|limits| limits.iter().any(|v| v == "search_hints"))
    );
    let rendered = scrape(&router).await;
    assert!(!rendered.contains("private-hint"));
    assert_eq!(recall_stage(&rendered, "hint_search"), 1);
    assert!(recall_stage(&rendered, "handle_save") >= 1);
    assert!(recall_stage(&rendered, "handle_lookup") >= 1);
    assert_eq!(
        value(
            &rendered,
            "memory_agent_recall_pages_total",
            &["selector=\"query\"", "signal=\"search_hints\""]
        ),
        1
    );
    assert_eq!(
        value(
            &rendered,
            "memory_agent_recall_pages_total",
            &["selector=\"ids\"", "signal=\"has_more\""]
        ),
        1
    );
    assert!(!rendered.contains(cursor));
}
