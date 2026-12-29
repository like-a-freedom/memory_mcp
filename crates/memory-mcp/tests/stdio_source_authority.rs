//! Process-level source-authority contract for the real stdio MCP binary.

#![cfg(unix)]

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;

#[path = "common/mcp_contract.rs"]
mod contract;

struct ServerProcess {
    child: Child,
}

impl Drop for ServerProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct StdioServer {
    process: ServerProcess,
    stdin: ChildStdin,
    responses: mpsc::Receiver<String>,
    temp: TempDir,
    log_path: std::path::PathBuf,
}

impl StdioServer {
    fn start() -> Self {
        Self::with_grants(None)
    }

    fn with_grants(grants: Option<&str>) -> Self {
        Self::in_store(grants, "org", None)
    }

    fn in_store(grants: Option<&str>, namespace: &str, store: Option<&std::path::Path>) -> Self {
        Self::configured(grants, namespace, store, None)
    }

    fn configured(
        grants: Option<&str>,
        namespace: &str,
        store: Option<&std::path::Path>,
        catalog: Option<&str>,
    ) -> Self {
        let temp = tempfile::tempdir().expect("temporary server directory");
        let log_path = temp.path().join("server.log");
        let binary = env!("CARGO_BIN_EXE_memory_mcp");
        let mut command = Command::new(binary);
        command.env_clear();
        if let Some(catalog) = catalog {
            command.env("MEMORY_MCP_STDIO_CATALOG", catalog);
        }
        if let Some(grants) = grants {
            command.env("MEMORY_MCP_STDIO_GRANTS", grants);
        }
        let child = command
            .arg("serve")
            .env("SURREALDB_EMBEDDED", "true")
            .env(
                "SURREALDB_DATA_DIR",
                store.unwrap_or(temp.path()).join("db"),
            )
            .env("SURREALDB_DB_NAME", "stdio_source_authority")
            .env("SURREALDB_NAMESPACE", namespace)
            .env("SURREALDB_USERNAME", "root")
            .env("SURREALDB_PASSWORD", "root")
            .env("EMBEDDINGS_ENABLED", "false")
            .env("NER_EXTRACTOR", "regex")
            .env("MEMORY_LOG_FILE", &log_path)
            .env("RUST_LOG", "trace")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start stdio MCP server");
        let mut process = ServerProcess { child };
        let stdin = process.child.stdin.take().expect("child stdin");
        let stdout = process.child.stdout.take().expect("child stdout");
        let (sender, responses) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = sender.send(line);
            }
        });

        Self {
            process,
            stdin,
            responses,
            temp,
            log_path,
        }
    }

    fn request(&mut self, id: i64, method: &str, params: Value) -> Value {
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        writeln!(self.stdin, "{request}").expect("write JSON-RPC request");
        self.stdin.flush().expect("flush JSON-RPC request");

        loop {
            let line = self
                .responses
                .recv_timeout(Duration::from_secs(30))
                .unwrap_or_else(|error| {
                    let status = self.process.child.try_wait().ok().flatten();
                    panic!("waiting for MCP response {id}: {error}; child={status:?}");
                });
            let response: Value = serde_json::from_str(&line).expect("valid JSON-RPC response");
            if response.get("id").and_then(Value::as_i64) == Some(id) {
                return response;
            }
        }
    }

    fn call_tool(&mut self, id: i64, name: &str, arguments: Value) -> Value {
        self.request(
            id,
            "tools/call",
            json!({"name": name, "arguments": arguments}),
        )
    }

    fn initialize(&mut self) {
        let response = self.request(
            1,
            "initialize",
            json!({
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "source-authority-test", "version": "1"}
            }),
        );
        assert!(response.get("error").is_none(), "initialize: {response}");
    }

    fn close(mut self) -> String {
        drop(self.stdin);
        let deadline = std::time::Instant::now() + Duration::from_secs(35);
        loop {
            match self.process.child.try_wait() {
                Ok(Some(status)) => {
                    assert!(status.success(), "stdio server exited with {status}");
                    break;
                }
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                Ok(None) => {
                    panic!("stdio server did not exit in the bounded shutdown window");
                }
                Err(error) => panic!("poll stdio server exit: {error}"),
            }
        }
        std::fs::read_to_string(&self.log_path).expect("read captured server log")
    }
}

#[test]
fn stdio_recall_correlates_database_stages_per_call() {
    let mut server = StdioServer::with_grants(Some("memory:read"));
    server.initialize();
    let args = json!({"query":"private-canary"});
    let first = server.call_tool(2, "recall", args.clone());
    let second = server.call_tool(3, "recall", args);
    let log = server.close();
    assert!(first["result"]["structuredContent"].is_object());
    assert!(second["result"]["structuredContent"].is_object());
    let ids = |stage: &str| {
        log.lines()
            .filter(|line| {
                (line.contains("op=db.execute_query.done")
                    || line.contains("op=db.execute_query.slow"))
                    && line.contains(stage)
            })
            .map(|line| {
                line.split_whitespace()
                    .find_map(|field| field.strip_prefix("req=req_"))
                    .expect("database event carries the stdio correlation id")
            })
            .collect::<std::collections::BTreeSet<_>>()
    };
    let searches = ids("recall_stage=strict_search");
    assert_eq!(searches.len(), 2);
    assert_eq!(searches, ids("recall_stage=snapshot"));
    assert!(!log.contains("private-canary"));
}

#[test]
fn legacy_stdio_missing_resource_reports_not_found() {
    let mut server = StdioServer::start();
    server.initialize();
    let response = server.request(
        2,
        "resources/read",
        json!({"uri":"skill://missing/SKILL.md"}),
    );
    assert_eq!(response["error"]["code"], -32002, "{response}");
    assert_eq!(response["error"]["data"]["uri"], "skill://missing/SKILL.md");
    server.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn legacy_stdio_missing_app_session_reports_not_found() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    server.initialize();
    let uri = "ui://memory/app/inspector/missing-session";
    let response = server.request(2, "resources/read", json!({"uri": uri}));
    assert_eq!(response["error"]["code"], -32002, "{response}");
    assert_eq!(response["error"]["data"]["uri"], uri);
    server.close();
}

#[test]
fn modern_stdio_missing_resource_reports_invalid_params() {
    let mut server = StdioServer::start();
    let response = server.request(
        2,
        "resources/read",
        json!({"uri":"skill://missing/SKILL.md", "_meta":{
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"stdio-test","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{}
        }}),
    );
    assert_eq!(response["error"]["code"], -32602, "{response}");
    assert_eq!(response["error"]["data"]["uri"], "skill://missing/SKILL.md");
    server.close();
}

#[test]
fn modern_stdio_ignores_malformed_cancellation() {
    let mut server = StdioServer::start();
    let notification =
        json!({"jsonrpc":"2.0", "method":"notifications/cancelled", "params":{"requestId":{}}});
    writeln!(server.stdin, "{notification}").unwrap();
    let request = json!({"jsonrpc":"2.0", "id":2, "method":"server/discover", "params":{"_meta":{
        "io.modelcontextprotocol/protocolVersion":"2026-07-28",
        "io.modelcontextprotocol/clientCapabilities":{}
    }}});
    writeln!(server.stdin, "{request}").unwrap();
    server.stdin.flush().unwrap();
    let line = server
        .responses
        .recv_timeout(Duration::from_secs(30))
        .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["id"], 2, "{response}");
    assert!(response.get("result").is_some(), "{response}");
    server.close();
}

#[test]
fn modern_stdio_ignores_cancellation_of_unknown_request() {
    let mut server = StdioServer::start();
    let notification =
        json!({"jsonrpc":"2.0", "method":"notifications/cancelled", "params":{"requestId":999}});
    writeln!(server.stdin, "{notification}").unwrap();
    let request = json!({"jsonrpc":"2.0", "id":2, "method":"server/discover", "params":{"_meta":{
        "io.modelcontextprotocol/protocolVersion":"2026-07-28",
        "io.modelcontextprotocol/clientInfo":{"name":"stdio-test","version":"1"},
        "io.modelcontextprotocol/clientCapabilities":{}
    }}});
    writeln!(server.stdin, "{request}").unwrap();
    server.stdin.flush().unwrap();
    let line = server
        .responses
        .recv_timeout(Duration::from_secs(30))
        .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["id"], 2, "{response}");
    assert!(response.get("result").is_some(), "{response}");
    std::assert_matches!(
        server.responses.recv_timeout(Duration::from_millis(100)),
        Err(mpsc::RecvTimeoutError::Timeout)
    );
    let logs = server.close();
    assert!(!logs.contains("op=main.serve_failed"));
}

#[test]
fn modern_stdio_accepts_omitted_client_info() {
    let mut server = StdioServer::start();
    let response = server.request(
        1,
        "tools/list",
        json!({"_meta": {
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientCapabilities":{}
        }}),
    );
    assert!(response["result"]["tools"].is_array(), "{response}");
    server.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn modern_stdio_app_session_resource_lifecycle() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    let opened = server.request(
        1,
        "tools/call",
        json!({
            "name": "open_app",
            "arguments": {"app": "ingestion_review", "source_text": "Review this draft."},
            "_meta": meta
        }),
    );
    let session = &contract::tool_payload(&opened, false)["result"];
    let listing = server.request(5, "resources/templates/list", json!({"_meta":meta}));
    let uri = contract::session_uri(&listing, session);
    let session_id = session["session_id"].as_str().expect("session ID");
    let resource = server.request(2, "resources/read", json!({"uri": uri, "_meta": meta}));
    assert_eq!(resource["result"]["contents"][0]["uri"], uri, "{resource}");
    assert_eq!(
        resource["result"]["contents"][0]["mimeType"], "text/html",
        "{resource}"
    );
    assert!(
        resource["result"]["contents"][0]["text"]
            .as_str()
            .is_some_and(|text| text.contains("Review this draft.")),
        "{resource}"
    );
    assert_eq!(resource["result"]["ttlMs"], 0, "{resource}");
    assert_eq!(resource["result"]["cacheScope"], "private", "{resource}");
    let closed = server.request(
        3,
        "tools/call",
        json!({
            "name": "app_command",
            "arguments": {"session_id": session_id, "action": "close_session"},
            "_meta": meta
        }),
    );
    assert!(
        closed["result"]["structuredContent"].is_object(),
        "{closed}"
    );
    assert_ne!(closed["result"]["isError"], true, "{closed}");
    let missing = server.request(4, "resources/read", json!({"uri": uri, "_meta": meta}));
    assert_eq!(missing["error"]["code"], -32602, "{missing}");
    server.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn modern_stdio_missing_app_session_reports_tool_error() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    let response = server.request(
        1,
        "tools/call",
        json!({
            "name": "app_command",
            "arguments": {"session_id": "missing", "action": "close_session"},
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
                "io.modelcontextprotocol/clientCapabilities": {}
            }
        }),
    );
    assert_eq!(response["result"]["isError"], true, "{response}");
    assert!(response.get("error").is_none(), "{response}");
    let structured = &response["result"]["structuredContent"];
    assert!(structured.is_object(), "{response}");
    let text: Value =
        serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(structured, &text);
    server.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn operator_stdio_malformed_arguments_have_structured_error() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    server.initialize();
    let response = server.call_tool(2, "resolve", json!({"name": 42}));
    assert_eq!(response["result"]["isError"], true, "{response}");
    let structured = &response["result"]["structuredContent"];
    assert!(structured.is_object(), "{response}");
    let text: Value =
        serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(structured, &text);
    server.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn modern_stdio_unknown_app_reports_tool_error() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    let response = server.request(
        1,
        "tools/call",
        json!({
            "name": "open_app",
            "arguments": {"app": "unknown-app"},
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
                "io.modelcontextprotocol/clientCapabilities": {}
            }
        }),
    );
    assert_eq!(response["result"]["isError"], true, "{response}");
    assert!(
        response["result"]["content"][0]["text"]
            .as_str()
            .is_some_and(|text| text.contains("Unknown app")),
        "{response}"
    );
    server.close();
}

#[test]
#[cfg(not(feature = "mcp-apps"))]
fn modern_stdio_disabled_app_reports_tool_error() {
    let mut server = StdioServer::start();
    let response = server.request(
        1,
        "tools/call",
        json!({
            "name": "open_app",
            "arguments": {"app": "inspector"},
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
                "io.modelcontextprotocol/clientCapabilities": {}
            }
        }),
    );
    assert_eq!(response["error"]["code"], -32602, "{response}");
    server.close();
}

#[test]
fn modern_stdio_read_resource_without_uri_reports_invalid_params() {
    let mut server = StdioServer::start();
    let response = server.request(
        1,
        "resources/read",
        json!({
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientCapabilities": {}
            }
        }),
    );
    assert_eq!(response["error"]["code"], -32602, "{response}");
    server.close();
}

#[test]
fn modern_stdio_malformed_tool_call_remains_a_protocol_error() {
    let mut server = StdioServer::start();
    let response = server.request(1, "tools/call", json!({
        "name":"remember", "arguments":"not an object", "_meta":{
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
        }
    }));
    assert_eq!(response["error"]["code"], -32602, "{response}");
    server.close();
}

#[test]
fn modern_stdio_invalid_remember_argument_matches_with_and_without_tasks() {
    let mut server = StdioServer::start();
    let mut meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name":"test", "version":"1"},
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    let direct = server.request(
        1,
        "tools/call",
        json!({"name":"remember", "arguments":{"items":5}, "_meta":meta}),
    );
    meta["io.modelcontextprotocol/clientCapabilities"] =
        json!({"extensions":{"io.modelcontextprotocol/tasks":{}}});
    let task_capable = server.request(
        2,
        "tools/call",
        json!({"name":"remember", "arguments":{"items":5}, "_meta":meta}),
    );
    assert_eq!(direct["result"]["isError"], true, "{direct}");
    assert_eq!(task_capable["result"]["isError"], true, "{task_capable}");
    assert_eq!(
        task_capable["result"]["content"],
        direct["result"]["content"]
    );
    server.close();
}

#[test]
fn modern_stdio_remember_validation_is_a_tool_error() {
    let mut server = StdioServer::start();
    let response = server.request(
        1,
        "tools/call",
        json!({
            "name": "remember", "arguments": {}, "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientInfo": {"name":"test", "version":"1"},
                "io.modelcontextprotocol/clientCapabilities": {}
            }
        }),
    );
    contract::tool_payload(&response, true);
    server.close();
}

#[test]
fn modern_stdio_remember_validation_precedes_task_admission() {
    let mut server = StdioServer::start();
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name":"test", "version":"1"},
        "io.modelcontextprotocol/clientCapabilities": {"extensions":{"io.modelcontextprotocol/tasks":{}}}
    });
    let started = server.request(
        1,
        "tools/call",
        json!({"name":"remember", "arguments":{}, "_meta":meta}),
    );
    assert_eq!(started["result"]["isError"], true, "{started}");
    assert!(started["result"].get("taskId").is_none());
    server.close();
}

#[test]
fn modern_stdio_tool_validation_error_is_a_tool_result() {
    let mut server = StdioServer::start();
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    let response = server.request(
        1,
        "tools/call",
        json!({
            "name": "recall",
            "arguments": {"query": ""},
            "_meta": meta
        }),
    );
    assert_eq!(response["result"]["isError"], true, "{response}");
    assert!(response.get("error").is_none(), "{response}");
    assert!(response["result"]["content"][0]["text"].as_str().is_some());
    server.close();
}

#[test]
fn modern_stdio_rejects_unsupported_version_after_first_request() {
    let mut server = StdioServer::start();
    let mut meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    let first = server.request(1, "tools/list", json!({"_meta": meta}));
    assert!(first.get("result").is_some(), "{first}");
    meta["io.modelcontextprotocol/protocolVersion"] = json!("1900-01-01");
    let response = server.request(2, "tools/list", json!({"_meta": meta}));
    assert_eq!(response["error"]["code"], -32022, "{response}");
    assert_eq!(response["error"]["data"]["requested"], "1900-01-01");
    assert!(
        response["error"]["data"]["supported"]
            .as_array()
            .is_some_and(|versions| versions.contains(&json!("2026-07-28"))),
        "{response}"
    );
    server.close();
}

#[test]
fn modern_stdio_rejects_missing_metadata_after_first_request() {
    let mut server = StdioServer::start();
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    let first = server.request(1, "tools/list", json!({"_meta": meta}));
    assert!(first.get("result").is_some(), "{first}");
    let response = server.request(2, "tools/list", json!({}));
    assert_eq!(response["error"]["code"], -32602, "{response}");
    server.close();
}

#[test]
fn modern_stdio_discovers_and_reads_skills_without_a_handshake() {
    let mut server = StdioServer::start();
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    let discovery = server.request(1, "server/discover", json!({"_meta": meta}));
    assert!(
        discovery["result"]["supportedVersions"]
            .as_array()
            .is_some_and(|versions| versions.contains(&json!("2026-07-28"))),
        "{discovery}"
    );
    contract::private_result(&discovery);
    let tools = server.request(4, "tools/list", json!({"_meta":meta}));
    contract::private_result(&tools);
    let resources = server.request(5, "resources/list", json!({"_meta":meta}));
    let listed = contract::private_result(&resources)["resources"]
        .as_array()
        .expect("resources");
    let uri = listed
        .iter()
        .find_map(|r| {
            r["uri"]
                .as_str()
                .filter(|uri| *uri == "skill://memory-recall/SKILL.md")
        })
        .expect("listed recall skill");
    let templates = server.request(6, "resources/templates/list", json!({"_meta":meta}));
    assert_eq!(
        contract::private_result(&templates)["resourceTemplates"],
        json!([])
    );
    let list = server.request(2, "skills/list", json!({"_meta": meta}));
    assert_eq!(list["result"]["skills"].as_array().map(Vec::len), Some(3));
    let read = server.request(3, "resources/read", json!({"_meta": meta, "uri": uri}));
    assert!(
        read["result"]["contents"][0]["text"]
            .as_str()
            .is_some_and(|text| text.contains("# Recall memory")),
        "{read}"
    );
    assert_eq!(contract::private_result(&read)["contents"][0]["uri"], uri);
    server.close();
}

#[test]
fn agent_stdio_does_not_offer_subscriptions() {
    let mut server = StdioServer::start();
    let reply = server.request(
        7,
        "subscriptions/listen",
        json!({
            "notifications":{"toolsListChanged":true},
            "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientCapabilities":{}}
        }),
    );
    assert_eq!(reply["error"]["code"], -32601, "{reply}");
    server.close();
}

#[test]
fn modern_stdio_tool_list_rejects_unissued_empty_cursor() {
    let mut server = StdioServer::start();
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    let response = server.request(7, "tools/list", json!({"_meta": meta, "cursor": ""}));
    assert_eq!(response["error"]["code"], -32602, "{response}");
    server.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn modern_stdio_accepts_and_cancels_an_empty_subscription() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    let listen = json!({"jsonrpc":"2.0", "id":7, "method":"subscriptions/listen", "params":{
        "_meta":meta, "notifications":{"toolsListChanged":true}
    }});
    writeln!(server.stdin, "{listen}").unwrap();
    server.stdin.flush().unwrap();
    let frame = server
        .responses
        .recv_timeout(Duration::from_secs(30))
        .expect("subscription acknowledgement");
    let message: Value = serde_json::from_str(&frame).unwrap();
    assert_eq!(
        message["method"], "notifications/subscriptions/acknowledged",
        "{message}"
    );
    assert_eq!(message["params"]["notifications"], json!({}));
    assert_eq!(
        message["params"]["_meta"]["io.modelcontextprotocol/subscriptionId"],
        7
    );
    let cancel =
        json!({"jsonrpc":"2.0", "method":"notifications/cancelled", "params":{"requestId":7}});
    writeln!(server.stdin, "{cancel}").unwrap();
    server.stdin.flush().unwrap();
    let discovery = server.request(8, "server/discover", json!({"_meta":meta}));
    assert_eq!(discovery["result"]["resultType"], "complete", "{discovery}");
    server.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn modern_stdio_correlates_concurrent_subscription_acknowledgements() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    let first = json!({"jsonrpc":"2.0", "id":7, "method":"subscriptions/listen", "params":{
        "_meta":meta, "notifications":{"toolsListChanged":true}
    }});
    let second = json!({"jsonrpc":"2.0", "id":"second", "method":"subscriptions/listen", "params":{
        "_meta":meta, "notifications":{"resourcesListChanged":true}
    }});
    writeln!(server.stdin, "{first}\n{second}").unwrap();
    server.stdin.flush().unwrap();
    let frame_a = server
        .responses
        .recv_timeout(Duration::from_secs(30))
        .expect("first acknowledgement");
    let frame_b = server
        .responses
        .recv_timeout(Duration::from_secs(30))
        .expect("second acknowledgement");
    let a: Value = serde_json::from_str(&frame_a).expect("first JSON-RPC message");
    let b: Value = serde_json::from_str(&frame_b).expect("second JSON-RPC message");
    assert_eq!(
        a["method"], "notifications/subscriptions/acknowledged",
        "{a}"
    );
    assert_eq!(
        b["method"], "notifications/subscriptions/acknowledged",
        "{b}"
    );
    let id_a = &a["params"]["_meta"]["io.modelcontextprotocol/subscriptionId"];
    let id_b = &b["params"]["_meta"]["io.modelcontextprotocol/subscriptionId"];
    assert!(
        (id_a == 7 && id_b == "second") || (id_a == "second" && id_b == 7),
        "{a} {b}"
    );
    server.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn modern_stdio_eof_closes_an_active_subscription() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    let listen = json!({"jsonrpc":"2.0", "id":7, "method":"subscriptions/listen", "params":{
        "_meta": {
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
            "io.modelcontextprotocol/clientCapabilities": {}
        },
        "notifications": {"toolsListChanged": true}
    }});
    writeln!(server.stdin, "{listen}").unwrap();
    server.stdin.flush().unwrap();
    let frame = server
        .responses
        .recv_timeout(Duration::from_secs(30))
        .unwrap();
    let message: Value = serde_json::from_str(&frame).unwrap();
    assert_eq!(
        message["method"],
        "notifications/subscriptions/acknowledged"
    );

    server.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn modern_stdio_does_not_acknowledge_unavailable_resource_notifications() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    let request = json!({"jsonrpc":"2.0", "id":7, "method":"subscriptions/listen", "params":{
        "_meta":{
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientCapabilities":{}
        },
        "notifications":{"resourceSubscriptions":["skill://memory-recall/SKILL.md"]}
    }});
    writeln!(server.stdin, "{request}").unwrap();
    server.stdin.flush().unwrap();
    let frame = server
        .responses
        .recv_timeout(Duration::from_secs(30))
        .expect("acknowledgement");
    let response: Value = serde_json::from_str(&frame).expect("JSON-RPC notification");
    assert_eq!(
        response["method"], "notifications/subscriptions/acknowledged",
        "{response}"
    );
    assert_eq!(
        response["params"]["_meta"]["io.modelcontextprotocol/subscriptionId"],
        7
    );
    assert_eq!(response["params"]["notifications"], json!({}), "{response}");
    server.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn modern_stdio_does_not_acknowledge_unsupported_task_notifications() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {
            "extensions": {"io.modelcontextprotocol/tasks": {}}
        }
    });
    let request = json!({"jsonrpc": "2.0", "id": 7, "method": "subscriptions/listen",
        "params": {"_meta": meta, "notifications": {"taskIds": ["task-1"], "toolsListChanged": true}}});
    writeln!(server.stdin, "{request}").unwrap();
    server.stdin.flush().unwrap();
    let frame = server
        .responses
        .recv_timeout(Duration::from_secs(30))
        .unwrap();
    let response: Value = serde_json::from_str(&frame).unwrap();
    assert_eq!(
        response["method"], "notifications/subscriptions/acknowledged",
        "{response}"
    );
    assert_eq!(response["params"]["notifications"], json!({}), "{response}");
    let cancel =
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 7}});
    writeln!(server.stdin, "{cancel}").unwrap();
    server.stdin.flush().unwrap();
    server.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn modern_stdio_task_subscription_requires_client_capability() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    let request = json!({"jsonrpc": "2.0", "id": 7, "method": "subscriptions/listen",
        "params": {"_meta": meta, "notifications": {"taskIds": ["task-1"]}}});
    writeln!(server.stdin, "{request}").unwrap();
    server.stdin.flush().unwrap();
    let frame = server
        .responses
        .recv_timeout(Duration::from_secs(30))
        .unwrap();
    let response: Value = serde_json::from_str(&frame).unwrap();
    assert_eq!(response["error"]["code"], -32021, "{response}");
    assert_eq!(
        response["error"]["data"]["requiredCapabilities"]["extensions"]["io.modelcontextprotocol/tasks"],
        json!({}),
        "{response}"
    );
    server.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn modern_stdio_invalid_task_subscription_reports_invalid_params() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {
            "extensions": {"io.modelcontextprotocol/tasks": {}}
        }
    });
    let request = json!({"jsonrpc": "2.0", "id": 7, "method": "subscriptions/listen",
        "params": {"_meta": meta, "notifications": {"taskIds": [7]}}});
    writeln!(server.stdin, "{request}").unwrap();
    server.stdin.flush().unwrap();
    let frame = server
        .responses
        .recv_timeout(Duration::from_secs(30))
        .unwrap();
    let response: Value = serde_json::from_str(&frame).unwrap();
    server.close();
    assert_eq!(response["id"], 7, "{response}");
    assert_eq!(response["error"]["code"], -32602, "{response}");
}

#[test]
fn modern_stdio_skill_manifests_match_served_resources() {
    let mut server = StdioServer::start();
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    let listing = server.request(1, "skills/list", json!({"_meta": meta}));
    assert_eq!(listing["result"]["resultType"], "complete");
    assert!(listing["result"]["ttlMs"].as_u64().is_some(), "{listing}");
    assert_eq!(listing["result"]["cacheScope"], "private");
    let skills = listing["result"]["skills"]
        .as_array()
        .expect("skill catalog");
    assert!(!skills.is_empty());
    let mut id = 2;
    for skill in skills {
        let response = server.request(
            id,
            "skills/get",
            json!({"_meta": meta, "uri": skill["uri"]}),
        );
        id += 1;
        assert_eq!(response["result"]["resultType"], "complete");
        assert!(response["result"]["ttlMs"].as_u64().is_some(), "{response}");
        assert_eq!(response["result"]["cacheScope"], "private");
        assert_eq!(response["result"]["skill"], *skill);
        for file in skill["resources"].as_array().expect("static manifest") {
            let resource: rmcp::model::SkillResource =
                serde_json::from_value(file.clone()).expect("valid manifest entry");
            let response = server.request(
                id,
                "resources/read",
                json!({"_meta": meta, "uri": resource.uri}),
            );
            id += 1;
            let contents = &response["result"]["contents"][0];
            assert_eq!(contents["uri"], resource.uri);
            let text = contents["text"].as_str().expect("text resource");
            resource
                .verify(text.as_bytes())
                .expect("matching digest and size");
        }
    }
    server.close();
}

#[test]
fn legacy_stdio_2025_03_batch_requests_are_served() {
    let mut server = StdioServer::start();
    let initialized = server.request(
        1,
        "initialize",
        json!({
            "protocolVersion":"2025-03-26", "capabilities":{},
            "clientInfo":{"name":"legacy-batch-test", "version":"1"}
        }),
    );
    assert_eq!(initialized["result"]["protocolVersion"], "2025-03-26");
    let batch = json!([
        {"jsonrpc":"2.0", "id":2, "method":"ping"},
        {"jsonrpc":"2.0", "id":3, "method":"ping"}
    ]);
    writeln!(server.stdin, "{batch}").unwrap();
    server.stdin.flush().unwrap();
    let response = server.responses.recv_timeout(Duration::from_secs(5));
    drop(server);
    let line = response.expect("batch response");
    let value: Value = serde_json::from_str(&line).expect("JSON-RPC response");
    let results = value
        .as_array()
        .unwrap_or_else(|| panic!("expected batch response: {value}"));
    assert!(
        results
            .iter()
            .any(|result| result["id"] == 2 && result.get("result").is_some())
    );
    assert!(
        results
            .iter()
            .any(|result| result["id"] == 3 && result.get("result").is_some())
    );
}

#[test]
fn stdio_serves_skill_metadata_and_referenced_resources() {
    let mut server = StdioServer::start();
    server.initialize();
    let listing = server.request(2, "skills/list", json!({}));
    let skills = listing["result"]["skills"]
        .as_array()
        .expect("skill catalog");
    assert_eq!(skills.len(), 3);
    let skill = skills
        .iter()
        .find(|item| item["frontmatter"]["name"] == "memory-recall")
        .expect("recall skill");
    assert_eq!(skill["uri"], "skill://memory-recall/SKILL.md");
    let manifest = server.request(3, "skills/get", json!({"uri": skill["uri"]}));
    assert_eq!(manifest["result"]["skill"], *skill);
    let instructions = server.request(6, "resources/read", json!({"uri": skill["uri"]}));
    assert!(
        instructions["result"]["contents"][0]["text"]
            .as_str()
            .is_some_and(|text| text.contains("# Recall memory"))
    );
    let reference = server.request(
        4,
        "resources/read",
        json!({"uri": "skill://memory-recall/references/temporal.md"}),
    );
    assert!(
        reference["result"]["contents"][0]["text"]
            .as_str()
            .is_some_and(|text| text.contains("Temporal recall")),
        "{reference}"
    );
    let missing = server.request(
        5,
        "resources/read",
        json!({"uri": "skill://memory-recall/../SKILL.md"}),
    );
    assert!(missing.get("error").is_some());
    server.close();
}

#[test]
fn stdio_remember_preserves_path_and_url_without_reading_or_fetching_them() {
    let mut server = StdioServer::start();
    server.initialize();

    let private_file = server.temp.path().join("private-source-canary.txt");
    let private_contents = "local file data must not replace the caller's reference";
    std::fs::write(&private_file, private_contents).expect("write controlled file");
    let literal_path = private_file.to_string_lossy().into_owned();

    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind URL canary");
    listener
        .set_nonblocking(true)
        .expect("set URL canary nonblocking");
    let literal_url = format!(
        "http://{}/stdio-reference",
        listener.local_addr().expect("URL canary address")
    );

    let saved = server.call_tool(
        2,
        "remember",
        json!({"items":[
            {"content":literal_path}, {"content":literal_url}
        ]}),
    );
    let results = &saved["result"]["structuredContent"]["results"];
    let reply = server.call_tool(
        3,
        "recall",
        json!({"ids":[results[0]["id"],results[1]["id"]]}),
    );
    let items = &reply["result"]["structuredContent"]["items"];
    assert_eq!(items[0]["content"], literal_path, "{reply}");
    assert_eq!(items[1]["content"], literal_url, "{reply}");
    assert!(!reply.to_string().contains(private_contents));
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    let withdrawn = server.call_tool(
        4,
        "retract",
        json!({"ids":[results[0]["id"]],"reason":"private-reason-canary"}),
    );
    assert_eq!(
        withdrawn["result"]["structuredContent"]["results"][0]["status"],
        "retracted"
    );
    let logs = server.close();
    assert!(!logs.contains(&literal_path));
    assert!(!logs.contains(&literal_url));
    assert!(!logs.contains("private-reason-canary"));
}

#[test]
fn stdio_grants_read_only_filters_discovery_and_refuses_direct_mutation() {
    let mut server = StdioServer::with_grants(Some("memory:read"));
    server.initialize();
    let list = server.request(2, "tools/list", json!({}));
    let mut names = list["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, ["recall"]);
    let denied = server.call_tool(3, "remember", json!({"items":[{"content":"blocked"}]}));
    assert!(denied.get("error").is_some(), "{denied}");
    server.close();
}

#[test]
fn stdio_grants_read_only_cannot_submit_task_outside_router() {
    let mut server = StdioServer::with_grants(Some("memory:read"));
    let denied=server.request(1,"tools/call",json!({
        "name":"remember","arguments":{"items":[{"content":"blocked"}]},"_meta":{
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
        }
    }));
    assert!(denied.get("error").is_some(), "{denied}");
    server.close();
}

#[path = "common/grant_cases.rs"]
mod grant_cases;
macro_rules! stdio_case {
    ($name:ident,$grants:expr,$expected:expr) => {
        #[test]
        fn $name() {
            check_stdio_grants($grants, $expected);
        }
    };
}
grant_cases::grant_cases!(stdio_case);

fn check_stdio_grants(grants: &[&str], expected: &[&str]) {
    let mut server = StdioServer::with_grants(Some(&grants.join(",")));
    server.initialize();
    let list = server.request(2, "tools/list", json!({}));
    let read = server.call_tool(3, "recall", json!({"query":"Atlas"}));
    let write = server.call_tool(4, "remember", json!({"items":[{"content":"Atlas"}]}));
    let withdraw = server.call_tool(
        5,
        "retract",
        json!({"ids":["src_absent"],"reason":"retired"}),
    );
    server.close();
    let tools = list["result"]["tools"].as_array().expect("tools");
    assert_eq!(
        tools
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        expected
    );
    let verify = |name: &str, reply: &Value| {
        assert_eq!(
            reply["error"].is_object(),
            !expected.contains(&name),
            "{reply}"
        );
        assert_eq!(
            reply["result"]["structuredContent"].is_object(),
            expected.contains(&name),
            "{reply}"
        );
        assert_ne!(reply["result"]["isError"], true, "{reply}");
    };
    verify("recall", &read);
    verify("remember", &write);
    verify("retract", &withdraw);
}

fn scoped_process(store: &TempDir, namespace: &str) -> StdioServer {
    let mut server = StdioServer::in_store(
        Some("memory:read,memory:write"),
        namespace,
        Some(store.path()),
    );
    server.initialize();
    server
}

fn write_marker(server: &mut StdioServer, content: &str) -> String {
    let reply = server.call_tool(
        2,
        "remember",
        json!({"items":[{"content":content}],"idempotency_key":"same"}),
    );
    reply["result"]["structuredContent"]["results"][0]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"))
        .to_owned()
}

fn read_marker(server: &mut StdioServer, id: &str) -> Value {
    let reply = server.call_tool(3, "recall", json!({"ids":[id]}));
    reply["result"]["structuredContent"]["items"][0].clone()
}

#[test]
fn candidate_local_store_shared_path_distinct_namespaces() {
    // Reopen sequentially. The embedded engine has one file owner at a time.
    let store = tempfile::tempdir().unwrap();
    let mut alpha = scoped_process(&store, "alpha");
    let id = write_marker(&mut alpha, "alpha observation");
    alpha.close();
    let mut beta = scoped_process(&store, "beta");
    let other = write_marker(&mut beta, "beta observation");
    assert_ne!(other, id);
    assert_eq!(read_marker(&mut beta, &id)["status"], "unavailable");
    beta.close();
    let mut reopened = scoped_process(&store, "alpha");
    assert_eq!(
        read_marker(&mut reopened, &id)["content"],
        "alpha observation"
    );
    reopened.close();
}

#[test]
fn candidate_local_store_same_namespace_distinct_paths() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let mut alpha = scoped_process(&first, "org");
    let mut beta = scoped_process(&second, "org");
    let id = write_marker(&mut alpha, "alpha observation");
    assert_eq!(read_marker(&mut alpha, &id)["content"], "alpha observation");
    assert_eq!(read_marker(&mut beta, &id)["status"], "unavailable");
    alpha.close();
    beta.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn operator_stdio_is_separate_from_agent_routes() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    server.initialize();
    let list = server.request(2, "tools/list", json!({}));
    let names = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(names, ["app_command", "open_app", "resolve"]);
    let denied = server.call_tool(3, "remember", json!({"items":[{"content":"blocked"}]}));
    assert!(denied.get("error").is_some(), "{denied}");
    let opened = server.call_tool(
        4,
        "open_app",
        json!({"app":"ingestion_review","source_text":"Atlas session draft."}),
    );
    assert!(
        opened["result"]["structuredContent"]["result"]["session_id"].is_string(),
        "{opened}"
    );
    server.close();
}

#[test]
fn candidate_read_only_guidance_hides_mutations() {
    let mut server = StdioServer::with_grants(Some("memory:read"));
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "stdio-test", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    let listing = server.request(1, "skills/list", json!({"_meta": meta}));
    let hidden = server.request(
        2,
        "resources/read",
        json!({"_meta": meta,"uri":"skill://memory-capture/SKILL.md"}),
    );
    server.close();
    let skills = listing["result"]["skills"]
        .as_array()
        .expect("skill catalog");
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0]["uri"], "skill://memory-recall/SKILL.md");
    assert!(hidden["error"].is_object());
}

#[test]
#[cfg(feature = "mcp-apps")]
fn operator_stdio_advertises_success_and_error_output_variants() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    server.initialize();
    let list = server.request(2, "tools/list", json!({}));
    for tool in list["result"]["tools"].as_array().unwrap() {
        let variants = tool["outputSchema"]["anyOf"]
            .as_array()
            .expect("success and error variants");
        assert_eq!(variants.len(), 2, "{tool}");
        assert!(
            variants.iter().any(|variant| {
                let schema = variant["$ref"]
                    .as_str()
                    .and_then(|path| path.strip_prefix("#/"))
                    .and_then(|path| tool["outputSchema"].pointer(&format!("/{path}")))
                    .unwrap_or(variant);
                schema["required"]
                    .as_array()
                    .is_some_and(|fields| fields.contains(&json!("message")))
            }),
            "{tool}"
        );
    }
    server.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn operator_catalog_describes_session_effects_and_arguments() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    server.initialize();
    let list = server.request(2, "tools/list", json!({}));
    server.close();
    let tools = list["result"]["tools"].as_array().expect("tools");
    let tool = |name: &str| {
        tools
            .iter()
            .find(|t| t["name"] == name)
            .expect("operator tool")
    };
    let command = tool("app_command");
    let open = tool("open_app");
    let resolve = tool("resolve");
    let additive = json!({"readOnlyHint":false,"destructiveHint":false,"idempotentHint":false,"openWorldHint":false});
    assert_eq!(open["annotations"], additive);
    assert_eq!(
        command["annotations"],
        json!({"readOnlyHint":false,"destructiveHint":true,"idempotentHint":false,"openWorldHint":false})
    );
    assert_eq!(resolve["annotations"]["destructiveHint"], false);
    assert_eq!(resolve["annotations"]["openWorldHint"], false);
    assert!(
        open["inputSchema"]["properties"]["app"]["enum"]
            .as_array()
            .expect("apps")
            .contains(&json!("inspector"))
    );
    assert!(
        command["inputSchema"]["properties"]["action"]["enum"]
            .as_array()
            .expect("actions")
            .contains(&json!("close_session"))
    );
}

#[test]
fn legacy_stdio_batch_dispatches_mixed_members_through_grants() {
    let mut server = StdioServer::with_grants(Some("memory:read"));
    let initialized = server.request(
        1,
        "initialize",
        json!({
            "protocolVersion":"2025-03-26", "capabilities":{},
            "clientInfo":{"name":"batch-test", "version":"1"}
        }),
    );
    assert_eq!(initialized["result"]["protocolVersion"], "2025-03-26");
    let batch = json!([
        {"jsonrpc":"2.0", "method":"notifications/initialized"},
        {"jsonrpc":"2.0", "id":2, "method":"tools/list", "params":{}},
        {"jsonrpc":"2.0", "id":3, "method":"tools/call", "params":{
            "name":"remember", "arguments":{"items":[{"content":"blocked"}]}
        }},
        42,
        {"jsonrpc":"2.0", "id":4, "method":"ping"}
    ]);
    writeln!(server.stdin, "{batch}").unwrap();
    server.stdin.flush().unwrap();
    let line = server
        .responses
        .recv_timeout(Duration::from_secs(30))
        .expect("batch response");
    let response: Value = serde_json::from_str(&line).unwrap();
    let members = response.as_array().unwrap_or_else(|| panic!("{response}"));
    assert_eq!(members.len(), 4, "{response}");
    let listing = members.iter().find(|r| r["id"] == 2).unwrap();
    assert_eq!(listing["result"]["tools"].as_array().unwrap().len(), 1);
    assert_eq!(listing["result"]["tools"][0]["name"], "recall");
    assert!(members.iter().find(|r| r["id"] == 3).unwrap()["error"].is_object());
    assert_eq!(
        members.iter().find(|r| r["id"].is_null()).unwrap()["error"]["code"],
        -32600
    );
    assert!(members.iter().find(|r| r["id"] == 4).unwrap()["result"].is_object());
    let notifications = json!([
        {"jsonrpc":"2.0", "method":"notifications/initialized"},
        {"jsonrpc":"2.0", "method":"notifications/cancelled", "params":{"requestId":999}}
    ]);
    writeln!(server.stdin, "{notifications}").unwrap();
    writeln!(
        server.stdin,
        "{}",
        json!({"jsonrpc":"2.0", "id":5, "method":"ping"})
    )
    .unwrap();
    server.stdin.flush().unwrap();
    let line = server
        .responses
        .recv_timeout(Duration::from_secs(30))
        .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(
        response["id"], 5,
        "notification-only batch emitted a response: {response}"
    );
    server.close();
}

#[test]
fn legacy_stdio_rejects_empty_and_oversized_batches_and_keeps_serving() {
    let mut server = StdioServer::start();
    let initialized = server.request(
        1,
        "initialize",
        json!({
            "protocolVersion":"2025-03-26", "capabilities":{},
            "clientInfo":{"name":"batch-limit-test", "version":"1"}
        }),
    );
    assert_eq!(initialized["result"]["protocolVersion"], "2025-03-26");
    writeln!(server.stdin, "[]").unwrap();
    server.stdin.flush().unwrap();
    let empty: Value = serde_json::from_str(
        &server
            .responses
            .recv_timeout(Duration::from_secs(30))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(empty["error"]["code"], -32600, "{empty}");
    let oversized: Vec<_> = (2..67)
        .map(|id| json!({"jsonrpc":"2.0", "id":id, "method":"ping"}))
        .collect();
    writeln!(server.stdin, "{}", json!(oversized)).unwrap();
    server.stdin.flush().unwrap();
    let rejected: Value = serde_json::from_str(
        &server
            .responses
            .recv_timeout(Duration::from_secs(30))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(rejected["error"]["code"], -32600, "{rejected}");
    let next = server.request(68, "ping", json!({}));
    assert!(next["result"].is_object(), "{next}");
    server.close();
}

#[test]
fn legacy_stdio_initial_batch_negotiates_and_dispatches_requests() {
    let mut server = StdioServer::start();
    let batch = json!([
        {"jsonrpc":"2.0", "id":1, "method":"initialize", "params":{
            "protocolVersion":"2025-03-26", "capabilities":{},
            "clientInfo":{"name":"initial-batch-test", "version":"1"}
        }},
        {"jsonrpc":"2.0", "method":"notifications/initialized"},
        {"jsonrpc":"2.0", "id":2, "method":"ping"}
    ]);
    writeln!(server.stdin, "{batch}").unwrap();
    server.stdin.flush().unwrap();
    let line = server
        .responses
        .recv_timeout(Duration::from_secs(30))
        .unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    let replies = response.as_array().unwrap_or_else(|| panic!("{response}"));
    assert_eq!(replies.len(), 2, "{response}");
    assert_eq!(
        replies.iter().find(|r| r["id"] == 1).unwrap()["result"]["protocolVersion"],
        "2025-03-26"
    );
    assert!(replies.iter().find(|r| r["id"] == 2).unwrap()["result"].is_object());
    server.close();
}

#[test]
#[cfg(feature = "mcp-apps")]
fn modern_stdio_empty_task_subscription_does_not_require_task_capability() {
    let mut server = StdioServer::configured(None, "org", None, Some("operator"));
    let request = json!({"jsonrpc":"2.0","id":7,"method":"subscriptions/listen","params":{
        "_meta":{
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientCapabilities":{}
        },
        "notifications":{"taskIds":[]}
    }});
    writeln!(server.stdin, "{request}").unwrap();
    server.stdin.flush().unwrap();
    let frame = server
        .responses
        .recv_timeout(Duration::from_secs(30))
        .unwrap();
    let response: Value = serde_json::from_str(&frame).unwrap();
    assert_eq!(
        response["method"], "notifications/subscriptions/acknowledged",
        "{response}"
    );
    assert_eq!(response["params"]["notifications"], json!({}));
    writeln!(
        server.stdin,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}})
    )
    .unwrap();
    server.stdin.flush().unwrap();
    server.close();
}
