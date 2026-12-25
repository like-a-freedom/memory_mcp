pub async fn request(
    router: &axum::Router,
    key: &str,
    method: &str,
    name: &str,
    params: serde_json::Value,
) -> serde_json::Value {
    let (status, result) = response(router, key, method, name, params).await;
    assert!(status.is_success(), "{method} failed with {status}");
    result
}
pub async fn response(
    router: &axum::Router,
    key: &str,
    method: &str,
    name: &str,
    mut params: serde_json::Value,
) -> (axum::http::StatusCode, serde_json::Value) {
    use serde_json::json;

    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion":"2026-07-28",
        "io.modelcontextprotocol/clientInfo":{"name":"task-owner","version":"1"},
        "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
    });
    exchange(router, key, method, name, params, "2026-07-28").await
}
#[allow(dead_code)]
pub async fn legacy(
    router: &axum::Router,
    key: &str,
    method: &str,
    params: serde_json::Value,
) -> serde_json::Value {
    exchange(router, key, method, "", params, "2025-11-25")
        .await
        .1
}
async fn exchange(
    router: &axum::Router,
    key: &str,
    method: &str,
    name: &str,
    params: serde_json::Value,
    version: &str,
) -> (axum::http::StatusCode, serde_json::Value) {
    use serde_json::json;
    use tower_service::Service;
    let mut request = axum::http::Request::builder()
        .method("POST")
        .uri("/mcp")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", version)
        .header("Mcp-Method", method)
        .header("authorization", format!("Bearer {key}"));
    if !name.is_empty() {
        request = request.header("Mcp-Name", name);
    }
    let request = request
        .body(axum::body::Body::from(
            json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string(),
        ))
        .expect("request");
    let response = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        router.clone().call(request),
    )
    .await
    .expect("HTTP deadline")
    .expect("response");
    let status = response.status();
    // A withdrawal echoes 64 IDs of 128 bytes each. A control byte takes
    // six bytes in structured JSON and seven in the escaped text mirror.
    let response_budget = if method == "tools/call" && name == "retract" {
        128 * 1024
    } else {
        64 * 1024
    };
    let body = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        axum::body::to_bytes(response.into_body(), response_budget),
    )
    .await
    .expect("HTTP body deadline")
    .expect("body");
    let text = std::str::from_utf8(&body).expect("utf8");
    if !status.is_success() {
        return (status, serde_json::Value::String(text.to_owned()));
    }
    let json = text
        .lines()
        .find_map(|line| line.strip_prefix("data: "))
        .unwrap_or(text);
    (
        status,
        serde_json::from_str(json).unwrap_or_else(|_| panic!("invalid response {status}: {text}")),
    )
}

pub const SCOPED_ID: &str = "ak_21234567-89ab-4cde-8f01-23456789abcd";

pub async fn candidate_key(grants: &[&str]) -> (axum::Router, String) {
    let (state, _, scoped) = key_pair(grants, None).await;
    (
        memory_mcp::http::router::build_router(state, None).unwrap(),
        scoped,
    )
}

pub async fn key_pair(
    grants: &[&str],
    limit: Option<usize>,
) -> (std::sync::Arc<memory_mcp::http::HttpState>, String, String) {
    let mut config = memory_mcp::http::config::HttpConfig::default_for_test();
    if let Some(limit) = limit {
        config.task_sync_max_bytes = limit;
    }
    configured_keys(grants, config).await
}

pub async fn configured_keys(
    grants: &[&str],
    config: memory_mcp::http::config::HttpConfig,
) -> (std::sync::Arc<memory_mcp::http::HttpState>, String, String) {
    use memory_mcp::http::{
        test_bootstrap::apply_bootstrap_entries, test_state::HttpStateTestBuilder,
    };
    let state = HttpStateTestBuilder::new()
        .await
        .with_config(config)
        .build()
        .await
        .unwrap();
    let id = "ak_01234567-89ab-4cde-8f01-23456789abcd";
    let secret = "conformancesuite0123456789abcdef";
    apply_bootstrap_entries(&state, &format!("test=mem_sk_{id}_{secret}"))
        .await
        .unwrap();
    let keys = state.registry.api_keys();
    let mut scoped = keys.find_api_key(id).await.unwrap().unwrap();
    scoped.id = SCOPED_ID.into();
    scoped.grants = grants.iter().map(|grant| grant.to_string()).collect();
    keys.write_api_key(&scoped).await.unwrap();
    (
        state,
        format!("mem_sk_{id}_{secret}"),
        format!("mem_sk_{}_{secret}", scoped.id),
    )
}

pub async fn task_tenant(
    registry: &memory_mcp::http::registry::RegistryHandle,
    account_id: &str,
) -> (
    std::sync::Arc<memory_mcp::storage::SurrealDbClient>,
    memory_mcp::http::registry::models::Tenant,
) {
    let account = registry
        .accounts()
        .find_account_by_id(account_id)
        .await
        .unwrap()
        .unwrap();
    let tenant = registry
        .tenants()
        .find_tenant_by_id(&account.tenant_id)
        .await
        .unwrap()
        .unwrap();
    let db = registry
        .tenant_engine()
        .unwrap()
        .bind(&tenant)
        .await
        .unwrap();
    (db, tenant)
}
