#![cfg(feature = "test-fixtures")]
mod common;

use memory_mcp::MemoryMcp;
use rmcp::ServiceExt;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};

async fn request(io: &mut BufReader<DuplexStream>, method: &str, mut params: Value) -> Value {
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion":"2026-07-28",
        "io.modelcontextprotocol/clientInfo":{"name":"wire","version":"1"},
        "io.modelcontextprotocol/clientCapabilities":{}
    });
    let wire = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
    io.get_mut()
        .write_all(format!("{wire}\n").as_bytes())
        .await
        .expect("send");
    let mut line = String::new();
    tokio::time::timeout(std::time::Duration::from_secs(5), io.read_line(&mut line))
        .await
        .expect("deadline")
        .expect("reply");
    serde_json::from_str(&line).expect("json")
}

#[tokio::test]
async fn modern_catalog_matches_the_built_artifact() {
    let mcp = MemoryMcp::new(common::make_service().await);
    let (server, client) = tokio::io::duplex(128 * 1024);
    let worker = tokio::spawn(async move { mcp.serve(server).await });
    let mut io = BufReader::new(client);
    let reply = request(&mut io, "tools/list", json!({})).await;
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
    if option_env!("MEMORY_MCP_AGENT_CATALOG") != Some("candidate") {
        return;
    }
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
    if option_env!("MEMORY_MCP_AGENT_CATALOG") != Some("candidate") {
        return;
    }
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
    worker.abort();
}
