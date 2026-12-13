#![cfg(feature = "test-fixtures")]
#[path = "common/agent_stdio.rs"]
mod agent_stdio;
mod common;
use agent_stdio::request;
use memory_mcp::MemoryMcp;
use rmcp::ServiceExt;
use serde_json::{Value, json};
use tokio::io::{BufReader, DuplexStream};

struct Client {
    io: BufReader<DuplexStream>,
    worker: tokio::task::JoinHandle<()>,
}
impl Drop for Client {
    fn drop(&mut self) {
        self.worker.abort()
    }
}
impl Client {
    async fn new() -> Self {
        assert_eq!(option_env!("MEMORY_MCP_AGENT_CATALOG"), Some("candidate"));
        let mcp = MemoryMcp::new(common::make_service().await);
        let (server, client) = tokio::io::duplex(128 * 1024);
        let worker = tokio::spawn(async move {
            let service = mcp.serve(server).await.expect("serve");
            let _ = service.waiting().await;
        });
        Self {
            io: BufReader::new(client),
            worker,
        }
    }
    async fn tool(&mut self, name: &str) -> Value {
        let list = request(&mut self.io, "tools/list", json!({})).await;
        list["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .find(|t| t["name"] == name)
            .expect("tool")
            .clone()
    }
    async fn call(&mut self, name: &str, args: Value) -> Value {
        let reply = request(
            &mut self.io,
            "tools/call",
            json!({"name":name,"arguments":args}),
        )
        .await;
        assert!(reply["result"]["structuredContent"].is_object(), "{reply}");
        reply["result"].clone()
    }
}
#[tokio::test]
#[ignore = "candidate build"]
async fn selector_contract() {
    let mut client = Client::new().await;
    let invalid = client
        .call(
            "recall",
            json!({"query":"Atlas","window":{"axis":null,"from":"2026-01-01"}}),
        )
        .await;
    assert_eq!(invalid["isError"], true, "{invalid}");
    let schema = &client.tool("recall").await["inputSchema"];
    assert_eq!(schema["properties"]["query"]["type"], "string", "{schema}");
    assert_eq!(
        schema["oneOf"]
            .as_array()
            .expect("exclusive selectors")
            .len(),
        3
    );
    assert_eq!(schema["properties"]["ids"]["minItems"], 1);
    assert_eq!(schema["dependentSchemas"]["cursor"]["maxProperties"], 1);
    let conflict = client
        .call("recall", json!({"query":"Atlas","ids":["source_123"]}))
        .await;
    assert_eq!(conflict["structuredContent"]["code"], "invalid_arguments");
    assert_eq!(conflict["structuredContent"]["retryable"], false);
}
