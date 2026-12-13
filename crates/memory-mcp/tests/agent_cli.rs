#![cfg(feature = "test-fixtures")]

use serde_json::{Value, json};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tempfile::TempDir;

fn invoke(store: &TempDir, verb: &str, input: Value, file: bool, success: bool) -> Value {
    let request = store.path().join("input.json");
    std::fs::write(&request, input.to_string()).unwrap();
    let mut command = local_command(store, verb);
    if file {
        command.arg("--file").arg(&request).stdin(Stdio::null());
    } else {
        command.stdin(std::fs::File::open(request).unwrap());
    }
    run(store, command, success)
}

fn local_command(store: &TempDir, verb: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_memory_mcp"));
    command
        .env_clear()
        .current_dir(store.path())
        .env("SURREALDB_EMBEDDED", "true")
        .env("SURREALDB_DATA_DIR", store.path().join("db"))
        .env("SURREALDB_NAMESPACE", "local_cli")
        .env("SURREALDB_DB_NAME", "memory")
        .env("EMBEDDINGS_ENABLED", "false")
        .env("NER_EXTRACTOR", "regex")
        .arg(verb);
    command
}

fn run(store: &TempDir, command: Command, success: bool) -> Value {
    serde_json::from_slice(&capture(store, command, success)).expect("CLI JSON")
}

fn capture(store: &TempDir, mut command: Command, success: bool) -> Vec<u8> {
    let verb = command
        .get_args()
        .next()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let out = store.path().join("stdout");
    let err = store.path().join("stderr");
    let mut child = command
        .stdout(std::fs::File::create(&out).unwrap())
        .stderr(std::fs::File::create(&err).unwrap())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(45);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{verb} exceeded its deadline");
        }
        std::thread::park_timeout(Duration::from_millis(20));
    };
    let diagnostics = std::fs::read_to_string(err).unwrap();
    assert!(!diagnostics.contains("private-marker"));
    assert_eq!(status.success(), success, "{diagnostics}");
    std::fs::read(out).unwrap()
}

#[test]
#[ignore = "candidate build"]
fn remember_stdin_reports_partial_failure_and_preserves_receipt() {
    let store = tempfile::tempdir().unwrap();
    let saved = invoke(
        &store,
        "remember",
        json!({"items":[{"content":"private-marker"},{"content":" "}]}),
        false,
        false,
    );
    let results = &saved["results"];
    assert_eq!(results[0]["status"], "stored");
    assert_eq!(results[1]["error"]["code"], "invalid_content");
    let id = results[0]["id"].as_str().expect("public id");
    let read = invoke(&store, "recall", json!({"ids":[id]}), true, true);
    assert_eq!(read["items"][0]["content"], "private-marker");
    let result = invoke(
        &store,
        "retract",
        json!({"ids":[id],"reason":"obsolete"}),
        false,
        true,
    );
    assert_eq!(result, json!({"results":[{"id":id,"status":"retracted"}]}));
}

#[test]
#[ignore = "candidate build"]
fn recall_continues_across_processes_only_in_the_original_store() {
    let store = tempfile::tempdir().unwrap();
    let content = "private-marker Atlas production database ".repeat(120);
    let saved = invoke(
        &store,
        "remember",
        json!({"items":[{"content":content}]}),
        false,
        true,
    );
    let id = saved["results"][0]["id"].as_str().expect("public id");
    let page = invoke(&store, "recall", json!({"ids":[id]}), false, true);
    let cursor = page["cursor"].as_str().expect("continuation");
    let request = json!({"cursor":cursor});
    let next = invoke(&store, "recall", request.clone(), false, true);
    assert_eq!(next["items"][0]["id"], id);
    assert_eq!(
        next["source_offset"],
        page["items"][0]["content"]
            .as_str()
            .unwrap()
            .chars()
            .count()
    );
    let other = tempfile::tempdir().unwrap();
    let denied = invoke(&other, "recall", request, false, false);
    assert_eq!(denied["code"], "cursor_invalidated");
    assert!(!denied.to_string().contains(cursor));
}

#[test]
#[ignore = "candidate build"]
fn imported_file_is_recallable_once_after_retry() {
    let store = tempfile::tempdir().unwrap();
    let content = "Zephyr calibration private-marker";
    std::fs::write(store.path().join("note.txt"), content).unwrap();
    let import = || {
        let mut command = local_command(&store, "import");
        command
            .args(["file", "--root"])
            .arg(store.path())
            .args([
                "--path",
                "note.txt",
                "--source-type",
                "doc",
                "--t-ref",
                "2026-10-10T00:00:00Z",
            ])
            .stdin(Stdio::null());
        run(&store, command, true)
    };
    let initial = import();
    assert_eq!(initial["status"], "success");
    assert_eq!(import()["result"], initial["result"]);
    let page = invoke(
        &store,
        "recall",
        json!({"query":"Zephyr calibration"}),
        false,
        true,
    );
    assert_eq!(page["items"].as_array().unwrap().len(), 1, "{page}");
    assert_eq!(page["items"][0]["content"], format!("Chunk 1/1\n{content}"));
    assert!(page["items"][0]["id"].as_str().unwrap().starts_with("src_"));
}

#[cfg(unix)]
#[test]
#[ignore = "candidate build"]
fn precompact_hook_imports_a_recallable_literal() {
    let store = tempfile::tempdir().unwrap();
    let mut command = Command::new("bash");
    command
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../hooks/memory_precompact_hook.sh"
        ))
        .env_clear()
        .current_dir(store.path())
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("SURREALDB_EMBEDDED", "true")
        .env("SURREALDB_DATA_DIR", store.path().join("db"))
        .env("SURREALDB_NAMESPACE", "local_cli")
        .env("EMBEDDINGS_ENABLED", "false")
        .env("NER_EXTRACTOR", "regex")
        .env("MEMORY_MCP_SERVER_CMD", env!("CARGO_BIN_EXE_memory_mcp"))
        .env("MEMORY_MCP_SERVER_CWD", store.path())
        .env("MEMORY_HOOK_CONTENT", "Zephyr private-marker")
        .env("MEMORY_HOOK_POLICY_TAGS", "")
        .stdin(Stdio::null());
    assert!(capture(&store, command, true).is_empty());
    let page = invoke(&store, "recall", json!({"query":"Zephyr"}), false, true);
    assert_eq!(page["items"].as_array().unwrap().len(), 1, "{page}");
    let body = page["items"][0]["content"].as_str().unwrap();
    assert!(body.starts_with("Hook event: precompact"));
    assert!(body.ends_with("Zephyr private-marker"));
}

#[test]
#[ignore = "candidate build"]
fn remember_offline_does_not_resolve_an_extraction_backend() {
    let store = tempfile::tempdir().unwrap();
    let request = store.path().join("offline.json");
    std::fs::write(&request, r#"{"items":[{"content":"private-marker"}]}"#).unwrap();
    let mut command = local_command(&store, "remember");
    // A sentinel catches even parsing the worker's model selector.
    command
        .env("NER_EXTRACTOR", "unavailable-offline")
        .arg("--file")
        .arg(request);
    let response = run(&store, command, true);
    assert_eq!(response["results"][0]["status"], "stored");
}
