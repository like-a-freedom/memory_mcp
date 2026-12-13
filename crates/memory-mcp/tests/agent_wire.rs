#![cfg(feature = "test-fixtures")]
mod common;

use memory_mcp::MemoryMcp;
use rmcp::ServiceExt;
use serde_json::{Value, json};
use tokio::io::{BufReader, DuplexStream};

#[path = "common/agent_stdio.rs"]
mod agent_stdio;
use agent_stdio::{exchange, request};

#[tokio::test]
async fn modern_catalog_matches_the_built_artifact() {
    let mcp = MemoryMcp::new(common::make_service().await);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    let reply = request(&mut io, "tools/list", json!({})).await;
    assert_catalog(&reply);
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
#[ignore = "requires MEMORY_MCP_AGENT_CATALOG=candidate at build time"]
async fn candidate_source_lifecycle() {
    assert_eq!(option_env!("MEMORY_MCP_AGENT_CATALOG"), Some("candidate"));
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
#[ignore = "requires MEMORY_MCP_AGENT_CATALOG=candidate at build time"]
async fn candidate_malformed_item_preserves_sibling_and_retry_identity() {
    assert_eq!(option_env!("MEMORY_MCP_AGENT_CATALOG"), Some("candidate"));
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
    assert_eq!(conflict["result"]["structuredContent"]["retryable"], false);
    worker.abort();
}

#[cfg(feature = "streamable-http")]
#[path = "common/agent_http.rs"]
mod agent_http;

#[cfg(feature = "streamable-http")]
async fn http_fixture() -> (axum::Router, &'static str) {
    use memory_mcp::http::{
        registry::RegistryHandle, router::build_router, test_bootstrap::apply_bootstrap_entries,
        test_state::HttpStateTestBuilder,
    };
    let state = HttpStateTestBuilder::new()
        .await
        .with_registry(RegistryHandle::in_memory_with_default_mem_engine().await)
        .build()
        .await
        .expect("state");
    let key = "mem_sk_ak_01234567-89ab-4cde-8f01-23456789abcd_conformancesuite0123456789abcdef";
    apply_bootstrap_entries(&state, &format!("test={key}"))
        .await
        .expect("seed");
    let router = build_router(state, None).expect("router");
    (router, key)
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn http_catalog_matches_the_built_artifact() {
    let (router, key) = http_fixture().await;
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
#[ignore = "requires MEMORY_MCP_AGENT_CATALOG=candidate at build time"]
async fn candidate_http_synchronous_write() {
    assert_eq!(option_env!("MEMORY_MCP_AGENT_CATALOG"), Some("candidate"));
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
    let expected = match option_env!("MEMORY_MCP_AGENT_CATALOG") {
        Some("candidate") => vec!["recall", "remember", "retract"],
        _ if cfg!(feature = "mcp-apps") => vec![
            "app_command",
            "assemble_context",
            "explain",
            "extract",
            "ingest",
            "invalidate",
            "open_app",
            "resolve",
        ],
        _ => vec![
            "assemble_context",
            "explain",
            "extract",
            "ingest",
            "invalidate",
            "resolve",
        ],
    };
    assert_eq!(names, expected);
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
#[ignore = "requires MEMORY_MCP_AGENT_CATALOG=candidate at build time"]
async fn candidate_retract_limit_precedes_first_mutation() {
    assert_eq!(option_env!("MEMORY_MCP_AGENT_CATALOG"), Some("candidate"));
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
#[ignore = "candidate build"]
async fn candidate_discovery_excludes_legacy_surfaces() {
    assert_eq!(option_env!("MEMORY_MCP_AGENT_CATALOG"), Some("candidate"));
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
    assert_eq!(resources["result"]["resources"], json!([]), "{resources}");
    let templates = request(&mut io, "resources/templates/list", json!({})).await;
    assert_eq!(
        templates["result"]["resourceTemplates"],
        json!([]),
        "{templates}"
    );
    let skills = request(&mut io, "skills/list", json!({})).await;
    assert_eq!(skills["error"]["code"], -32601, "{skills}");
    let read = request(
        &mut io,
        "resources/read",
        json!({"uri":"skill://memory-recall/SKILL.md"}),
    )
    .await;
    assert!(read["error"].is_object(), "{read}");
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
#[ignore = "candidate build"]
async fn candidate_discovery_refuses_resource_subscription() {
    assert_eq!(option_env!("MEMORY_MCP_AGENT_CATALOG"), Some("candidate"));
    let (router, key) = http_fixture().await;
    let filter = rmcp::model::SubscriptionFilter::builder()
        .resource_subscription("ui://memory/app/graph/closed-session")
        .build();
    let params = serde_json::to_value(rmcp::model::SubscriptionsListenRequestParams::new(filter))
        .expect("subscription");
    let reply = agent_http::request(&router, key, "subscriptions/listen", "", params).await;
    assert_eq!(reply["error"]["code"], -32602, "{reply}");
    assert_eq!(reply["error"]["message"], "subscription is not authorized");
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
#[ignore = "candidate build"]
async fn candidate_local_task_converges_with_synchronous_keyed_write() {
    assert_eq!(option_env!("MEMORY_MCP_AGENT_CATALOG"), Some("candidate"));
    let service = common::make_service().await;
    let mcp = MemoryMcp::new(service.clone()).with_task_sync_max_bytes(80);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    let args = json!({"items":[{"content":"Atlas uses PostgreSQL in production."},{"content":" "}],"idempotency_key":"probe"});
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion":"2026-07-28",
        "io.modelcontextprotocol/clientInfo":{"name":"task","version":"1"},
        "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
    });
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
