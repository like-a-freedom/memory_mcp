pub async fn request(
    router: &axum::Router,
    key: &str,
    method: &str,
    name: &str,
    mut params: serde_json::Value,
) -> serde_json::Value {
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
    exchange(router, key, method, "", params, "2025-11-25").await
}
async fn exchange(
    router: &axum::Router,
    key: &str,
    method: &str,
    name: &str,
    params: serde_json::Value,
    version: &str,
) -> serde_json::Value {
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
    let body = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .expect("body");
    let text = std::str::from_utf8(&body).expect("utf8");
    let json = text
        .lines()
        .find_map(|line| line.strip_prefix("data: "))
        .unwrap_or(text);
    serde_json::from_str(json).unwrap_or_else(|_| panic!("invalid response {status}: {text}"))
}
