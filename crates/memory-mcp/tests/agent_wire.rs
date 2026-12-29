#![cfg(feature = "test-fixtures")]
mod common;

use memory_mcp::MemoryMcp;
use rmcp::ServiceExt;
use serde_json::{Value, json};
use tokio::io::{BufReader, DuplexStream};

#[path = "common/agent_stdio.rs"]
mod agent_stdio;
use agent_stdio::request;

async fn exchange(io: &mut BufReader<DuplexStream>, method: &str, params: Value) -> Value {
    agent_stdio::frame(io, method, params).await.0
}

#[tokio::test]
async fn modern_catalog_matches_the_built_artifact() {
    let mcp = MemoryMcp::new(common::make_service().await);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    let reply = request(&mut io, "tools/list", json!({})).await;
    assert_catalog(&reply);
    assert_eq!(reply["result"]["cacheScope"], "private");
    drop(io);
    worker.abort();
}

async fn call(io: &mut BufReader<DuplexStream>, name: &str, arguments: Value) -> Value {
    let reply = request(io, "tools/call", json!({"name":name,"arguments":arguments})).await;
    let result = &reply["result"];
    assert_ne!(result["isError"], true, "{reply}");
    let payload = &result["structuredContent"];
    assert_eq!(
        serde_json::from_str::<Value>(result["content"][0]["text"].as_str().expect("text"))
            .expect("json"),
        *payload
    );
    payload.clone()
}

#[tokio::test]
async fn candidate_source_lifecycle() {
    let mcp = MemoryMcp::new(common::make_service().await);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    let saved = call(
        &mut io,
        "remember",
        json!({"items":[{"content":"Atlas uses PostgreSQL."},{"content":" "}]}),
    )
    .await;
    assert_eq!(saved["results"][1]["error"]["code"], "invalid_content");
    let id = saved["results"][0]["id"].as_str().expect("id");
    let read = json!({"ids":[id]});
    let page = call(&mut io, "recall", read.clone()).await;
    assert_eq!(page["items"][0]["id"], id, "{page}");
    assert_eq!(page["items"][0]["content"], "Atlas uses PostgreSQL.");
    let result = call(
        &mut io,
        "retract",
        json!({"ids":[id,id],"reason":"superseded"}),
    )
    .await;
    assert_eq!(result["results"][0]["status"], "retracted");
    assert_eq!(result["results"][1]["status"], "already_retracted");
    assert_eq!(
        call(&mut io, "recall", read).await["items"][0]["status"],
        "unavailable"
    );
    worker.abort();
}

#[tokio::test]
async fn candidate_malformed_item_preserves_sibling_and_retry_identity() {
    let mcp = MemoryMcp::new(common::make_service().await);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    let mut args = json!({"idempotency_key":"batch","items":[{"content":"Atlas","identity":{"aliases":[]}},{"content":"Valid"},{"content":"Other","observed_at":null}]});
    let first = call(&mut io, "remember", args.clone()).await;
    assert_eq!(first["results"][0]["error"]["field"], "identity");
    assert_eq!(first["results"][1]["status"], "stored");
    assert_eq!(first["results"][2]["error"]["field"], "observed_at");
    assert_eq!(first, call(&mut io, "remember", args.clone()).await);
    args["items"][0]["identity"] = json!(false);
    let conflict = request(
        &mut io,
        "tools/call",
        json!({"name":"remember","arguments":args}),
    )
    .await;
    assert_eq!(
        conflict["result"]["structuredContent"]["code"],
        "idempotency_conflict"
    );
    assert_eq!(
        conflict["result"]["structuredContent"]["field"],
        "idempotency_key"
    );
    assert_eq!(
        conflict["result"]["structuredContent"]["message"],
        "The key is bound to the original request. Resend it unchanged or use a fresh key."
    );
    assert_eq!(conflict["result"]["structuredContent"]["retryable"], false);
    worker.abort();
}

#[cfg(feature = "streamable-http")]
#[path = "common/agent_http.rs"]
mod agent_http;

#[cfg(feature = "streamable-http")]
async fn http_fixture() -> (axum::Router, &'static str) {
    let (router, key, _) =
        http_queue(memory_mcp::http::config::HttpConfig::default_for_test()).await;
    (router, key)
}

#[cfg(feature = "streamable-http")]
async fn http_queue(
    config: memory_mcp::http::config::HttpConfig,
) -> (
    axum::Router,
    &'static str,
    memory_mcp::http::registry::RegistryHandle,
) {
    use memory_mcp::http::{
        registry::RegistryHandle, router::build_router, test_bootstrap::apply_bootstrap_entries,
        test_state::HttpStateTestBuilder,
    };
    let registry = RegistryHandle::in_memory_with_default_mem_engine().await;
    let state = HttpStateTestBuilder::new()
        .await
        .with_config(config)
        .with_registry(registry.clone())
        .build()
        .await
        .expect("state");
    let key = "mem_sk_ak_01234567-89ab-4cde-8f01-23456789abcd_conformancesuite0123456789abcdef";
    apply_bootstrap_entries(&state, &format!("test={key}"))
        .await
        .expect("seed");
    let router = build_router(state, None).expect("router");
    (router, key, registry)
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn http_catalog_matches_the_built_artifact() {
    let (router, key) =
        agent_http::candidate_key(&["memory:read", "memory:write", "memory:retract"]).await;
    let key = key.as_str();
    let discovery = agent_http::request(&router, key, "server/discover", "", json!({})).await;
    assert_eq!(discovery["result"]["resultType"], "complete", "{discovery}");

    let list = agent_http::request(&router, key, "tools/list", "", json!({})).await;
    assert_catalog(&list);
    let init = agent_http::legacy(&router, key, "initialize", initialize()).await;
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25", "{init}");
    assert_catalog(&agent_http::legacy(&router, key, "tools/list", json!({})).await);
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn candidate_http_synchronous_write() {
    let (router, key) = http_fixture().await;
    let discovery = agent_http::request(&router, key, "server/discover", "", json!({})).await;
    assert!(!discovery.to_string().contains("assemble_context"));
    let stored = agent_http::request(
        &router,
        key,
        "tools/call",
        "remember",
        json!({"name":"remember","arguments":{"items":[{"content":"Atlas"}]}}),
    )
    .await;
    let id = stored["result"]["structuredContent"]["results"][0]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{stored}"));
    let read = agent_http::request(
        &router,
        key,
        "tools/call",
        "recall",
        json!({"name":"recall","arguments":{"ids":[id]}}),
    )
    .await;
    assert_eq!(
        read["result"]["structuredContent"]["items"][0]["content"], "Atlas",
        "{read}"
    );
}
fn assert_catalog(reply: &Value) {
    let names = reply["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|t| t["name"].as_str().expect("name"))
        .collect::<Vec<_>>();
    let expected = vec!["recall", "remember", "retract"];
    assert_eq!(names, expected);
    let tools = &reply["result"]["tools"];
    let check = |tool: &Value, read_only: bool, destructive: bool, idempotent: bool| {
        assert!(tool["title"].as_str().is_some_and(|s| !s.trim().is_empty()));
        assert_eq!(
            tool["annotations"],
            json!({
                "readOnlyHint":read_only, "destructiveHint":destructive,
                "idempotentHint":idempotent, "openWorldHint":false
            }),
            "{}",
            tool["name"]
        );
        assert_eq!(tool["inputSchema"]["type"], "object");
        assert_eq!(tool["inputSchema"]["additionalProperties"], false);
        assert_eq!(tool["outputSchema"]["type"], "object");
    };
    check(&tools[0], true, false, true);
    check(&tools[1], false, false, false);
    check(&tools[2], false, true, true);
}

fn initialize() -> Value {
    json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"wire","version":"1"}})
}
#[tokio::test]
async fn handshake_catalog_matches_the_built_artifact() {
    let mcp = MemoryMcp::new(common::make_service().await);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    let init = exchange(&mut io, "initialize", initialize()).await;
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25", "{init}");
    assert_catalog(&exchange(&mut io, "tools/list", json!({})).await);
    worker.abort();
}

#[tokio::test]
async fn candidate_retract_limit_precedes_first_mutation() {
    let mcp = MemoryMcp::new(common::make_service().await);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    let saved = call(&mut io, "remember", json!({"items":[{"content":"Atlas"}]})).await;
    let id = saved["results"][0]["id"].as_str().expect("id");
    let reply = request(
        &mut io,
        "tools/call",
        json!({"name":"retract","arguments":{"ids":[id,"a".repeat(129)],"reason":"retired"}}),
    )
    .await;
    assert_eq!(
        reply["result"]["structuredContent"]["field"], "ids",
        "{reply}"
    );
    assert_eq!(
        call(&mut io, "recall", json!({"ids":[id]})).await["items"][0]["id"],
        id
    );
    worker.abort();
}

#[tokio::test]
async fn candidate_discovery_excludes_legacy_surfaces() {
    let mcp = MemoryMcp::new(common::make_service().await);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    let discover = request(&mut io, "server/discover", json!({})).await;
    assert!(discover["result"].is_object(), "{discover}");
    let list = request(&mut io, "tools/list", json!({})).await;
    let combined = format!("{discover}{list}");
    for name in [
        "assemble_context",
        "invalidate",
        "open_app",
        "app_command",
        "ingest",
        "extract",
        "resolve",
        "explain",
    ] {
        assert!(!combined.contains(name), "legacy name {name}");
    }
    let recall = list["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .find(|t| t["name"] == "recall")
        .expect("recall");
    assert_eq!(recall["annotations"]["readOnlyHint"], true);
    let resources = request(&mut io, "resources/list", json!({})).await;
    assert_eq!(
        resources["result"]["resources"].as_array().unwrap().len(),
        4,
        "{resources}"
    );
    let templates = request(&mut io, "resources/templates/list", json!({})).await;
    assert_eq!(
        templates["result"]["resourceTemplates"],
        json!([]),
        "{templates}"
    );
    let skills = request(&mut io, "skills/list", json!({})).await;
    assert_eq!(
        skills["result"]["skills"].as_array().unwrap().len(),
        3,
        "{skills}"
    );
    let read = request(
        &mut io,
        "resources/read",
        json!({"uri":"skill://memory-recall/SKILL.md"}),
    )
    .await;
    let guidance = read["result"]["contents"][0]["text"]
        .as_str()
        .expect("recall skill");
    assert!(guidance.contains("recall") && !guidance.contains("assemble_context"));
    let old_skill = request(
        &mut io,
        "skills/get",
        json!({"uri":"skill://memory-identity/SKILL.md"}),
    )
    .await;
    assert!(old_skill["error"].is_object());
    let old = request(
        &mut io,
        "tools/call",
        json!({"name":"ingest","arguments":{"content":"hidden"}}),
    )
    .await;
    assert!(old["error"].is_object(), "{old}");
    worker.abort();
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn agent_http_subscription_method_is_unavailable() {
    let (router, key) = http_fixture().await;
    let (status, body) = agent_http::response(
        &router,
        key,
        "subscriptions/listen",
        "",
        json!({"notifications":{"toolsListChanged":true}}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::NOT_FOUND, "{body}");
    let error: Value = serde_json::from_str(body.as_str().expect("error body")).unwrap();
    assert_eq!(error["id"], 1);
    assert_eq!(error["error"]["code"], -32601);
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn agent_subscription_hides_resource_ownership() {
    let (router, key) = http_fixture().await;
    let filter = rmcp::model::SubscriptionFilter::builder()
        .resource_subscription("ui://memory/app/graph/closed-session")
        .build();
    let params = serde_json::to_value(rmcp::model::SubscriptionsListenRequestParams::new(filter))
        .expect("subscription");
    let (status, _) = agent_http::response(&router, key, "subscriptions/listen", "", params).await;
    assert_eq!(status, axum::http::StatusCode::NOT_FOUND);
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn candidate_local_task_converges_with_synchronous_keyed_write() {
    let service = common::make_service().await;
    let mcp = MemoryMcp::new(service.clone()).with_task_sync_max_bytes(80);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    let args = json!({"items":[{"content":"Atlas uses PostgreSQL in production."},{"content":" "}],"idempotency_key":"probe"});
    let meta = task_meta();
    let started = exchange(
        &mut io,
        "tools/call",
        json!({"name":"remember","arguments":args,"_meta":meta}),
    )
    .await;
    let task = started["result"]["taskId"]
        .as_str()
        .unwrap_or_else(|| panic!("{started}"));
    let result = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let reply = exchange(&mut io, "tasks/get", json!({"taskId":task,"_meta":meta})).await;
            match reply["result"]["status"].as_str() {
                Some("completed") => break reply["result"]["result"]["structuredContent"].clone(),
                Some("working") => tokio::task::yield_now().await,
                _ => panic!("{reply}"),
            }
        }
    })
    .await
    .expect("task deadline");
    assert_eq!(result["results"][0]["status"], "stored", "{result}");
    assert_eq!(result["results"][1]["status"], "rejected");
    worker.abort();
    let mcp = MemoryMcp::new(service);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    assert_eq!(call(&mut io, "remember", args).await, result);
    worker.abort();
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn candidate_http_queued_remember_survives_disconnect() {
    use memory_mcp::http::{
        leases::scheduler::MaintenanceSchedule, tasks::scheduler::scheduler_job_with_options,
    };
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.task_sync_max_bytes = 30;
    let (router, key, registry) = http_queue(config).await;
    let params = json!({"name":"remember","arguments":{"items":[{"content":"Atlas uses PostgreSQL."},{"content":" "}],"idempotency_key":"atlas"}});
    let started = agent_http::request(&router, key, "tools/call", "remember", params.clone()).await;
    let id = started["result"]["taskId"]
        .as_str()
        .unwrap_or_else(|| panic!("{started}"));
    let retry = agent_http::request(&router, key, "tools/call", "remember", params).await;
    assert_eq!(retry["result"]["taskId"], id);
    scheduler_job_with_options(Default::default())
        .invoke(
            registry,
            std::sync::Arc::new(MaintenanceSchedule::default()),
        )
        .await
        .expect("dispatch");
    let reply = agent_http::request(&router, key, "tasks/get", id, json!({"taskId":id})).await;
    assert_eq!(reply["result"]["status"], "completed", "{reply}");
    let results = &reply["result"]["result"]["structuredContent"]["results"];
    assert_eq!(results[0]["status"], "stored", "{reply}");
    assert_eq!(results[1]["status"], "rejected");
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn candidate_http_revoked_worker_cannot_write_or_poison_retry() {
    use memory_mcp::http::{
        leases::scheduler::MaintenanceSchedule, tasks::scheduler::scheduler_job_with_options,
    };
    use memory_mcp::storage::DbClient;
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.task_sync_max_bytes = 30;
    let (router, key, registry) = http_queue(config).await;
    let params = json!({"name":"remember","arguments":{"items":[{"content":"Atlas uses PostgreSQL."}],"idempotency_key":"atlas"}});
    let started = agent_http::request(&router, key, "tools/call", "remember", params.clone()).await;
    let id = started["result"]["taskId"].as_str().expect("task");
    let keys = registry.api_keys();
    let original = keys
        .find_api_key("ak_01234567-89ab-4cde-8f01-23456789abcd")
        .await
        .unwrap()
        .unwrap();
    keys.revoke_api_key(&original.account_id, &original.id)
        .await
        .unwrap();
    scheduler_job_with_options(Default::default())
        .invoke(
            registry.clone(),
            std::sync::Arc::new(MaintenanceSchedule::default()),
        )
        .await
        .expect("dispatch");
    let (db, tenant) = task_tenant(&registry, &original.account_id).await;
    assert_eq!(
        db.query(
            "SELECT VALUE id FROM episode",
            None,
            &tenant.namespace_binding.namespace
        )
        .await
        .unwrap(),
        json!([])
    );
    use memory_mcp::http::tasks::{
        state::{TaskState, TaskStore},
        worker::DurableTaskStore,
    };
    let bound = memory_mcp::storage::BoundDbClient::new(db, tenant.namespace_binding.namespace);
    let queue = DurableTaskStore::new(std::sync::Arc::new(bound), tenant.id);
    let row = queue.load(id).await.unwrap().unwrap();
    assert!(
        !row.params.to_string().contains("memory:write"),
        "registry grants must not enter tenant storage"
    );
    assert_eq!(row.state, TaskState::Failed);
    assert!(row.result.is_none());
}

#[cfg(feature = "streamable-http")]
use agent_http::task_tenant;

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn candidate_http_recover_cancelled_prefix_and_resume() {
    use memory_mcp::http::{
        leases::scheduler::MaintenanceSchedule,
        tasks::{
            scheduler::scheduler_job_with_options, state::TaskStore, worker::DurableTaskStore,
        },
    };
    use memory_mcp::memory::request_store::RequestStoreClient;
    use memory_mcp::storage::{BoundDbClient, DbClient, EpisodeStoreClient};
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.task_sync_max_bytes = 30;
    let (router, key, registry) = http_queue(config).await;
    let items = json!([{"content":"first"},{"content":"second"}]);
    let params = json!({"name":"remember","arguments":{"items":items,"idempotency_key":"restart"}});
    let started = agent_http::request(&router, key, "tools/call", "remember", params.clone()).await;
    let id = started["result"]["taskId"].as_str().expect("task");
    let original = registry
        .api_keys()
        .find_api_key("ak_01234567-89ab-4cde-8f01-23456789abcd")
        .await
        .unwrap()
        .unwrap();
    let (db, tenant) = task_tenant(&registry, &original.account_id).await;
    let ns = tenant.namespace_binding.namespace;
    let queue = DurableTaskStore::new(
        std::sync::Arc::new(BoundDbClient::new(db.clone(), &ns)),
        tenant.id,
    );
    queue.claim_next_due("lost").await.unwrap().unwrap();
    let row = queue.load(id).await.unwrap().unwrap();
    let request = RequestStoreClient::new(db.clone(), &ns)
        .reserve_remember(
            row.params["owner"].as_str().unwrap(),
            "restart",
            &json!({"items":items}),
        )
        .await
        .unwrap();
    EpisodeStoreClient::new(db.clone(),&ns).create_agent_observation_with_receipt(&request,0,"episode:first","src_first",json!({"episode_id":"episode:first","source_type":"observation","source_id":"first","content":"first","t_ingested":"2026-01-01T00:00:00Z","policy_tags":[]})).await.unwrap();
    queue.set_cancellation_intent(id).await.unwrap();
    db.query(
        "UPDATE type::record('tenant_task',$id) SET lease_expiry=time::now() - 1s",
        Some(json!({"id":id})),
        &ns,
    )
    .await
    .unwrap();
    scheduler_job_with_options(Default::default())
        .invoke(registry.clone(), Default::default())
        .await
        .expect("recovery");
    let reply = agent_http::request(&router, key, "tasks/get", id, json!({"taskId":id})).await;
    let results = &reply["result"]["result"]["structuredContent"]["results"];
    assert_eq!(results[0]["id"], "src_first", "{reply}");
    assert_eq!(results[1]["status"], "unfinished");
    let retry = agent_http::request(&router, key, "tools/call", "remember", params).await;
    let next = retry["result"]["taskId"].as_str().expect("retry");
    assert_ne!(id, next);
    scheduler_job_with_options(Default::default())
        .invoke(
            registry,
            std::sync::Arc::new(MaintenanceSchedule::default()),
        )
        .await
        .expect("resume");
    let reply = agent_http::request(&router, key, "tasks/get", next, json!({"taskId":next})).await;
    let results = &reply["result"]["result"]["structuredContent"]["results"];
    assert_eq!(results[0]["id"], "src_first", "{reply}");
    assert_eq!(results[1]["status"], "stored");
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn candidate_http_retention_preserves_sync_replay_on_new_replica() {
    use memory_mcp::http::{
        router::build_router,
        tasks::{
            scheduler::scheduler_job_with_options, state::TaskStore, worker::DurableTaskStore,
        },
        test_state::HttpStateTestBuilder,
    };
    use memory_mcp::storage::{BoundDbClient, DbClient};
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.task_sync_max_bytes = 30;
    let (router, key, registry) = http_queue(config).await;
    let params = json!({"name":"remember","arguments":{"items":[{"content":"persistent"},{"content":" "}],"idempotency_key":"retention"}});
    let started = agent_http::request(&router, key, "tools/call", "remember", params.clone()).await;
    let id = started["result"]["taskId"].as_str().expect("task");
    scheduler_job_with_options(Default::default())
        .invoke(registry.clone(), Default::default())
        .await
        .expect("dispatch");
    let reply = agent_http::request(&router, key, "tasks/get", id, json!({"taskId":id})).await;
    let receipts = &reply["result"]["result"]["structuredContent"];
    assert_eq!(receipts["results"][0]["status"], "stored", "{reply}");
    drop(router);
    let original = registry
        .api_keys()
        .find_api_key("ak_01234567-89ab-4cde-8f01-23456789abcd")
        .await
        .unwrap()
        .unwrap();
    let (db, tenant) = task_tenant(&registry, &original.account_id).await;
    let ns = tenant.namespace_binding.namespace;
    db.query(
        "UPDATE type::record('tenant_task',$id) SET retention_expiry=time::now() - 1s",
        Some(json!({"id":id})),
        &ns,
    )
    .await
    .unwrap();
    let queue = DurableTaskStore::new(
        std::sync::Arc::new(BoundDbClient::new(db.clone(), &ns)),
        tenant.id,
    );
    assert_eq!(queue.delete_expired().await.unwrap(), 1);
    let state = HttpStateTestBuilder::new()
        .await
        .with_registry(registry)
        .build()
        .await
        .unwrap();
    let replica = build_router(state, None).unwrap();
    let replay = agent_http::request(&replica, key, "tools/call", "remember", params).await;
    assert_eq!(&replay["result"]["structuredContent"], receipts, "{replay}");
    assert_eq!(
        db.query("SELECT VALUE content FROM episode", None, &ns)
            .await
            .unwrap(),
        json!(["persistent"])
    );
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn candidate_http_independent_unkeyed_submissions() {
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.task_sync_max_bytes = 30;
    let (router, key, _) = http_queue(config).await;
    let params = json!({"name":"remember","arguments":{"items":[{"content":"identical payload"}]}});
    let first = agent_http::request(&router, key, "tools/call", "remember", params.clone()).await;
    let second = agent_http::request(&router, key, "tools/call", "remember", params).await;
    assert_ne!(
        first["result"]["taskId"].as_str().expect("first"),
        second["result"]["taskId"].as_str().expect("second")
    );
}

#[tokio::test]
async fn candidate_framed_recall_preserves_escaped_citations() {
    let mcp = MemoryMcp::new(common::make_service().await);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    let content = "🪴\"\\Ж".repeat(2200);
    let saved = call(&mut io, "remember", json!({"items":[{"content":content}]})).await;
    let id = saved["results"][0]["id"].as_str().expect("stored");
    let (reply, bytes) = agent_stdio::framed_request(
        &mut io,
        "tools/call",
        json!({"name":"recall","arguments":{"ids":[id],"detail":"full"}}),
    )
    .await;
    let page = &reply["result"]["structuredContent"];
    let fallback = reply["result"]["content"][0]["text"]
        .as_str()
        .expect("text");
    assert_eq!(serde_json::from_str::<Value>(fallback).unwrap(), *page);
    assert!(fallback.len() <= 32768);
    assert!(
        bytes > 32768,
        "full JSON-RPC frame includes both representations"
    );
    eprintln!("recall payload={} stdio frame={bytes}", fallback.len());
    let cursor = page["cursor"].as_str().expect("next page");
    assert_eq!(
        page["guidance"],
        "Call recall with cursor alone for more text from this source."
    );
    let next = call(&mut io, "recall", json!({"cursor":cursor})).await;
    assert_eq!(page["next_source_offset"], next["source_offset"]);
    assert!(next.get("next_source_offset").is_none());
    assert!(next.get("guidance").is_none());
    let text = |value: &Value| value["items"][0]["content"].as_str().unwrap().to_owned();
    assert_eq!(text(page) + &text(&next), content);
    worker.abort();
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn candidate_http_retained_extract_is_readable_only_until_expiry() {
    use memory_mcp::http::tasks::{
        scheduler::execute_one_task_for_test,
        state::{TASK_KIND_EXTRACT, TaskStore},
        worker::DurableTaskStore,
    };
    use memory_mcp::storage::{BoundDbClient, DbClient};
    use std::sync::Arc;
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.task_sync_max_bytes = 30;
    let (router, key, registry) = http_queue(config).await;
    let submitted = agent_http::request(
        &router,
        key,
        "tools/call",
        "remember",
        json!({"name":"remember","arguments":{"items":[{"content":"bind actor"}]}}),
    )
    .await;
    let task = submitted["result"]["taskId"].as_str().expect("task");
    let original = registry
        .api_keys()
        .find_api_key("ak_01234567-89ab-4cde-8f01-23456789abcd")
        .await
        .unwrap()
        .unwrap();
    let (db, tenant) = task_tenant(&registry, &original.account_id).await;
    let ns = tenant.namespace_binding.namespace;
    let store = DurableTaskStore::new(Arc::new(BoundDbClient::new(db.clone(), &ns)), tenant.id);
    let owner = store.load(task).await.unwrap().unwrap().params["owner"].clone();
    store.set_cancellation_intent(task).await.unwrap();
    let id = store
        .enqueue(
            TASK_KIND_EXTRACT,
            "drain",
            json!({"owner":owner,"arguments":{"content":"sample"}}),
        )
        .await
        .unwrap();
    execute_one_task_for_test(
        &store,
        db.clone(),
        &ns,
        Arc::new(memory_mcp::platform::fault_injection::NoFaults),
        Arc::new(|_| {
            Box::pin(async { Ok(json!({"result":{"episode_id":"episode:old","facts":[]}})) })
        }),
    )
    .await
    .unwrap();
    let read = || agent_http::request(&router, key, "tasks/get", &id, json!({"taskId":id}));
    let reply = read().await;
    assert_eq!(
        reply["result"]["result"]["structuredContent"]["result"]["episode_id"], "episode:old",
        "{reply}"
    );
    db.query(
        "UPDATE type::record('tenant_task',$id) SET retention_expiry=time::now() - 1s",
        Some(json!({"id":id})),
        &ns,
    )
    .await
    .unwrap();
    assert_eq!(read().await["error"]["code"], -32602);
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn candidate_oversized_without_negotiation_does_not_reserve_key() {
    let mcp = MemoryMcp::new(common::make_service().await).with_task_sync_max_bytes(80);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    let large = json!({"name":"remember","arguments":{"items":[{"content":"\\".repeat(24)}],"idempotency_key":"small"}});
    let reply = request(&mut io, "tools/call", large).await;
    assert_eq!(reply["error"]["code"], -32021, "{reply}");
    assert_eq!(
        reply["error"]["data"]["requiredCapabilities"]["extensions"]["io.modelcontextprotocol/tasks"],
        json!({})
    );
    let result = call(
        &mut io,
        "remember",
        json!({"items":[{"content":"small"}],"idempotency_key":"small"}),
    )
    .await;
    assert_eq!(result["results"][0]["status"], "stored");
    worker.abort();
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn candidate_http_maximum_receipts_preserve_every_position() {
    use memory_mcp::http::{
        leases::scheduler::MaintenanceSchedule, tasks::scheduler::scheduler_job_with_options,
    };
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.task_sync_max_bytes = 30;
    let (router, key, registry) = http_queue(config).await;
    // The correction refusal is the longest current server-defined item error.
    // Submitted text and references must not be copied into receipts.
    let item = json!({"content":"я\"\\private-marker".repeat(12),"corrects":"\u{1}".repeat(128)});
    let params =
        json!({"name":"remember","arguments":{"items":vec![item;64],"idempotency_key":"max"}});
    let started = agent_http::request(&router, key, "tools/call", "remember", params).await;
    let id = started["result"]["taskId"].as_str().expect("task");
    scheduler_job_with_options(Default::default())
        .invoke(
            registry,
            std::sync::Arc::new(MaintenanceSchedule::default()),
        )
        .await
        .expect("dispatch");
    let reply = agent_http::request(&router, key, "tasks/get", id, json!({"taskId":id})).await;
    assert_eq!(reply["result"]["status"], "completed");
    let results = reply["result"]["result"]["structuredContent"]["results"]
        .as_array()
        .expect("receipts");
    assert_eq!(results.len(), 64);
    assert!(
        results
            .iter()
            .enumerate()
            .all(|(index, row)| row["index"] == index
                && row["error"]["code"] == "correction_unavailable")
    );
    let wire = reply.to_string();
    assert!(!wire.contains("private-marker"));
    assert!(wire.len() <= 64 * 1024, "{} bytes", wire.len());
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn candidate_http_maximum_withdrawal_preserves_escaped_ids() {
    let (router, key) = agent_http::candidate_key(&["memory:retract"]).await;
    let ids = vec!["\u{1}".repeat(128); 64];
    let params = json!({"name":"retract","arguments":{"ids":ids,"reason":"retired"}});
    let reply = agent_http::request(&router, &key, "tools/call", "retract", params).await;
    let mirror: Value =
        serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(mirror, reply["result"]["structuredContent"]);
    let results = reply["result"]["structuredContent"]["results"]
        .as_array()
        .expect("receipts");
    assert_eq!(results.len(), 64);
    assert!(
        results
            .iter()
            .zip(ids)
            .all(|(item, id)| item["id"] == id && item["status"] == "unavailable")
    );
}

#[cfg(feature = "streamable-http")]
fn task_meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion":"2026-07-28",
        "io.modelcontextprotocol/clientInfo":{"name":"task","version":"1"},
        "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
    })
}

#[cfg(feature = "streamable-http")]
async fn negotiated_at_size(size: usize) -> Value {
    // Invalid position isolates envelope admission from indexing large sources.
    let mut args = json!({"items":["🦀\""]});
    let padding = size - args.to_string().len();
    args["items"][0] = json!(format!("🦀\"{}", "x".repeat(padding)));
    assert_eq!(args.to_string().len(), size);
    let mcp = MemoryMcp::new(common::make_service().await);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    let reply = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        exchange(
            &mut io,
            "tools/call",
            json!({"name":"remember","arguments":args,"_meta":task_meta()}),
        ),
    )
    .await
    .expect("admission");
    worker.abort();
    reply
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn candidate_task_argument_below_limit() {
    let reply = negotiated_at_size(8 * 1024 * 1024 - 1).await;
    assert!(reply["result"]["taskId"].is_string(), "{reply}");
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn candidate_task_argument_at_limit() {
    let reply = negotiated_at_size(8 * 1024 * 1024).await;
    assert!(reply["result"]["taskId"].is_string(), "{reply}");
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn candidate_task_argument_above_limit() {
    let reply = negotiated_at_size(8 * 1024 * 1024 + 1).await;
    assert_eq!(
        reply["result"]["structuredContent"]["code"], "invalid_arguments",
        "{reply}"
    );
}

/// Safe release probe. The router and registry live only in this test database.
#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn isolated_memory_round_trip_honors_the_catalog_and_withdrawal() {
    let (state, _, key) =
        agent_http::key_pair(&["memory:read", "memory:write", "memory:retract"], None).await;
    let router = memory_mcp::http::router::build_router(state, None).unwrap();
    let list = agent_http::request(&router, &key, "tools/list", "", json!({})).await;
    let names = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(names, ["recall", "remember", "retract"]);
    let call = async |tool: &str, args: Value| {
        let reply = agent_http::request(
            &router,
            &key,
            "tools/call",
            tool,
            json!({"name":tool,"arguments":args}),
        )
        .await;
        assert_eq!(reply["result"]["isError"], false);
        reply["result"]["structuredContent"].clone()
    };
    let args = json!({"items":[{"content":"Zephyr uses PostgreSQL.","source_ref":"probe"}],"idempotency_key":"probe"});
    let receipt = call("remember", args.clone()).await;
    let id = receipt["results"][0]["id"].as_str().unwrap();
    assert_eq!(call("remember", args).await, receipt);
    let search = json!({"query":"Zephyr"});
    let visible = call("recall", search.clone()).await;
    assert_eq!(visible["items"].as_array().unwrap().len(), 1);
    assert_eq!(visible["items"][0]["id"], id);
    assert_eq!(visible["items"][0]["attribution"]["source_ref"], "probe");
    let withdrawal = call("retract", json!({"ids":[id],"reason":"end of probe"})).await;
    assert_eq!(withdrawal["results"][0]["status"], "retracted");
    assert_eq!(call("recall", search).await["items"], json!([]));
}

#[cfg(all(feature = "streamable-http", feature = "mcp-apps"))]
async fn operator_http_fixture() -> (axum::Router, String) {
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    config.operator_key_ids = Some(vec![agent_http::SCOPED_ID.into()]);
    let (state, _, operator) =
        agent_http::configured_keys(&["memory:read", "memory:write"], config).await;
    let router = memory_mcp::http::router::build_router(state, None).unwrap();
    (router, operator)
}

#[cfg(all(feature = "streamable-http", feature = "mcp-apps"))]
#[tokio::test]
async fn operator_subscription_rejects_malformed_resource_uri() {
    let (router, operator) = operator_http_fixture().await;
    let (status, body) = agent_http::response(
        &router,
        &operator,
        "subscriptions/listen",
        "",
        json!({"notifications":{"resourceSubscriptions":["not a resource URI"]}}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST, "{body}");
    let error: Value = serde_json::from_str(body.as_str().expect("error body")).unwrap();
    assert_eq!(error["id"], 1);
    assert_eq!(error["error"]["code"], -32602);
}

#[cfg(all(feature = "streamable-http", feature = "mcp-apps"))]
#[tokio::test]
async fn operator_advertises_subscriptions_only_for_modern_discovery() {
    let (router, operator) = operator_http_fixture().await;
    let discover = agent_http::request(&router, &operator, "server/discover", "", json!({})).await;
    let init = agent_http::legacy(&router, &operator, "initialize", initialize()).await;

    assert_eq!(
        discover["result"]["capabilities"]["resources"]["subscribe"], true,
        "{discover}"
    );
    let resources = &init["result"]["capabilities"]["resources"];
    assert!(resources.is_object(), "{init}");
    assert_ne!(resources["subscribe"], true, "{init}");
}
