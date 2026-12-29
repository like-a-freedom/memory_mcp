#![cfg(all(
    unix,
    feature = "mcp-apps",
    feature = "streamable-http",
    feature = "test-fixtures"
))]

mod common;
use common::http_server::{HttpServerConfig, HttpServerFixture, TestTenant, modern_meta};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const KEY: &str = "mem_sk_ak_01234567-89ab-4cde-8f01-23456789abcd_conformancesuite0123456789abcdef";

fn session_data(reply: &Value) -> Value {
    let html = reply["result"]["contents"][0]["text"]
        .as_str()
        .expect("resource HTML");
    let data = html
        .split_once("<script type=\"application/json\" id=\"app-data\">")
        .expect("app data")
        .1
        .split_once("</script>")
        .expect("script end")
        .0;
    serde_json::from_str(data).expect("session JSON")
}
fn verify_initial(reply: &Value) -> (String, String) {
    let result = &reply["result"]["structuredContent"]["result"];
    (
        result["session_id"].as_str().expect("session").into(),
        result["resource_uri"].as_str().expect("uri").into(),
    )
}
fn verify_error(reply: &Value) {
    assert_eq!(reply["result"]["isError"], true, "{reply}");
}
fn verify_update(reply: &Value, id: &str) {
    assert_ne!(reply["result"]["isError"], true, "{reply}");
    let result = &reply["result"]["structuredContent"]["result"];
    assert_eq!(
        result["details"]["updated_item_ids"],
        json!([id]),
        "{reply}"
    );
    assert!(
        result["message"]
            .as_str()
            .unwrap_or_default()
            .contains("1 ingestion review item"),
        "{reply}"
    );
}

struct StdioServer {
    child: Child,
    input: ChildStdin,
    output: mpsc::Receiver<String>,
    _tmp: tempfile::TempDir,
}
impl Drop for StdioServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl StdioServer {
    fn start() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_memory_mcp"))
            .env_clear()
            .env("MEMORY_MCP_STDIO_CATALOG", "operator")
            .env("SURREALDB_EMBEDDED", "true")
            .env("SURREALDB_DATA_DIR", tmp.path().join("db"))
            .env("SURREALDB_DB_NAME", "review_receipts")
            .env("SURREALDB_NAMESPACE", "org")
            .env("SURREALDB_USERNAME", "root")
            .env("SURREALDB_PASSWORD", "root")
            .env("EMBEDDINGS_ENABLED", "false")
            .env("NER_EXTRACTOR", "regex")
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (send, output) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = send.send(line);
            }
        });
        Self {
            child,
            input,
            output,
            _tmp: tmp,
        }
    }
    fn request(&mut self, id: u64, method: &str, params: Value) -> Value {
        writeln!(
            self.input,
            "{}",
            json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
        )
        .unwrap();
        self.input.flush().unwrap();
        loop {
            let line = self
                .output
                .recv_timeout(Duration::from_secs(30))
                .expect("response deadline");
            let value: Value = serde_json::from_str(&line).unwrap();
            if value["id"] == id {
                return value;
            }
        }
    }
}

#[test]
fn stdio_review_selection_is_atomic_and_receipts_are_unique() {
    let mut server = StdioServer::start();
    let meta = modern_meta();
    let open = server.request(1, "tools/call", json!({"name":"open_app","arguments":{"app":"ingestion_review","source_text":"Review this draft."},"_meta":meta}));
    let (session, uri) = verify_initial(&open);
    let read = server.request(2, "resources/read", json!({"uri":uri,"_meta":meta}));
    let item = session_data(&read)["items"][0]["item_id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (n, action) in [(3, "approve_items"), (4, "reject_items")] {
        let response = server.request(n, "tools/call", json!({"name":"app_command","arguments":{"session_id":session,"action":action,"item_ids":[item,"missing"]},"_meta":meta}));
        verify_error(&response);
        let read = server.request(n + 10, "resources/read", json!({"uri":uri,"_meta":meta}));
        assert_eq!(session_data(&read)["items"][0]["status"], "pending");
    }
    for (n, action, status) in [
        (5, "approve_items", "approved"),
        (6, "reject_items", "rejected"),
    ] {
        let response = server.request(n, "tools/call", json!({"name":"app_command","arguments":{"session_id":session,"action":action,"item_ids":[item,item]},"_meta":meta}));
        verify_update(&response, &item);
        let read = server.request(n + 10, "resources/read", json!({"uri":uri,"_meta":meta}));
        assert_eq!(session_data(&read)["items"][0]["status"], status);
    }
    let approval = server.request(20, "tools/call", json!({"name":"app_command","arguments":{"session_id":session,"action":"approve_items","item_ids":[item,item]},"_meta":meta}));
    verify_update(&approval, &item);
    let commit = server.request(21, "tools/call", json!({"name":"app_command","arguments":{"session_id":session,"action":"commit_review"},"_meta":meta}));
    assert_eq!(
        commit["result"]["structuredContent"]["result"]["details"]["committed_count"], 1,
        "{commit}"
    );
    assert_eq!(
        commit["result"]["structuredContent"]["result"]["details"]["fact_ids"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

async fn http_request(
    f: &HttpServerFixture,
    id: u64,
    method: &str,
    name: &str,
    params: Value,
) -> Value {
    let response = f
        .client()
        .post(format!("{}/mcp", f.base_url))
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", method)
        .header("Mcp-Name", name)
        .header("authorization", format!("Bearer {KEY}"))
        .json(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
        .send()
        .await
        .unwrap();
    let text = response.text().await.unwrap();
    let data = text
        .lines()
        .find_map(|line| line.strip_prefix("data: "))
        .unwrap_or(&text);
    serde_json::from_str(data).unwrap_or_else(|_| panic!("invalid response: {text}"))
}

#[tokio::test]
async fn http_review_selection_is_atomic_and_receipts_are_unique() {
    let f = HttpServerFixture::spawn(
        HttpServerConfig::default()
            .with_tenant(TestTenant::new("review", KEY))
            .with_env(
                "MEMORY_MCP_HTTP_OPERATOR_KEY_IDS",
                "ak_01234567-89ab-4cde-8f01-23456789abcd",
            ),
    )
    .await;
    let meta = modern_meta();
    let open = http_request(&f, 1, "tools/call", "open_app", json!({"name":"open_app","arguments":{"app":"ingestion_review","source_text":"Review this draft."},"_meta":meta})).await;
    let (session, uri) = verify_initial(&open);
    let read = http_request(
        &f,
        2,
        "resources/read",
        &uri,
        json!({"uri":uri,"_meta":meta}),
    )
    .await;
    let item = session_data(&read)["items"][0]["item_id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (n, action) in [(3, "approve_items"), (4, "reject_items")] {
        let response = http_request(&f, n, "tools/call", "app_command", json!({"name":"app_command","arguments":{"session_id":session,"action":action,"item_ids":[item,"missing"]},"_meta":meta})).await;
        verify_error(&response);
        let read = http_request(
            &f,
            n + 10,
            "resources/read",
            &uri,
            json!({"uri":uri,"_meta":meta}),
        )
        .await;
        assert_eq!(session_data(&read)["items"][0]["status"], "pending");
    }
    for (n, action, status) in [
        (5, "approve_items", "approved"),
        (6, "reject_items", "rejected"),
    ] {
        let response = http_request(&f, n, "tools/call", "app_command", json!({"name":"app_command","arguments":{"session_id":session,"action":action,"item_ids":[item,item]},"_meta":meta})).await;
        verify_update(&response, &item);
        let read = http_request(
            &f,
            n + 10,
            "resources/read",
            &uri,
            json!({"uri":uri,"_meta":meta}),
        )
        .await;
        assert_eq!(session_data(&read)["items"][0]["status"], status);
    }
    let approval = http_request(&f, 20, "tools/call", "app_command", json!({"name":"app_command","arguments":{"session_id":session,"action":"approve_items","item_ids":[item,item]},"_meta":meta})).await;
    verify_update(&approval, &item);
    let commit = http_request(&f, 21, "tools/call", "app_command", json!({"name":"app_command","arguments":{"session_id":session,"action":"commit_review"},"_meta":meta})).await;
    assert_eq!(
        commit["result"]["structuredContent"]["result"]["details"]["committed_count"], 1,
        "{commit}"
    );
    assert_eq!(
        commit["result"]["structuredContent"]["result"]["details"]["fact_ids"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}
