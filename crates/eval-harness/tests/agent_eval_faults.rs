//! A controlled stdio peer. Each read is a barrier on an actual client request.
#![cfg(unix)]
mod agent_support;
use agent_support::BoundedOutput;
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt};
use tokio::process::Command;
fn exercise(tail: &str) -> (i32, Value, String) {
    peer(tail, "page2")
}
fn peer(tail: &str, cursor: &str) -> (i32, Value, String) {
    discovery(tail, cursor, "{}", "{}")
}
fn discovery(tail: &str, cursor: &str, old: &str, new: &str) -> (i32, Value, String) {
    let temp = tempfile::tempdir().unwrap();
    let binary = temp.path().join("peer");
    let profile = temp.path().join("profile.json");
    let output = temp.path().join("out");
    let mut config: Value = serde_json::from_str(include_str!(
        "../../../evals/profiles/agent-memory-smoke.json"
    ))
    .unwrap();
    config["suites"][0]["config"]["trials"] = json!(1);
    config["time_budget_seconds"] = json!(2);
    fs::write(&profile, config.to_string()).unwrap();
    let script = r#"#!/bin/sh
set -eu
check_frame() {
    case "$1" in *'"io.modelcontextprotocol/protocolVersion":"2026-07-28"'*) ;; *) exit 8;; esac
    case "$1" in *'"io.modelcontextprotocol/clientInfo":{'*) ;; *) exit 8;; esac
    case "$1" in *'"io.modelcontextprotocol/clientCapabilities":{}'*) ;; *) exit 8;; esac
    case "$1" in *"\"method\":\"$2\""*) ;; *) exit 8;; esac
}
read -r request
check_frame "$request" server/discover
echo '{"jsonrpc":"2.0","id":1,"result":{"supportedVersions":["2026-07-28"],"resultType":"complete","cacheScope":"private","ttlMs":0,"capabilities":{"tools":{}}}}'
read -r list
check_frame "$list" tools/list
echo '{"jsonrpc":"2.0","id":2,"result":{"resultType":"complete","cacheScope":"private","ttlMs":0,"tools":[{"name":"remember","inputSchema":{"type":"object","properties":{"items":{"type":"array"}},"required":["items"]}}],"nextCursor":"page2"}}'
read -r list
check_frame "$list" tools/list
echo '{"jsonrpc":"2.0","id":3,"result":{"resultType":"complete","cacheScope":"private","ttlMs":0,"tools":[{"name":"recall","inputSchema":{"type":"object","properties":{"query":{"type":"string"},"ids":{"type":"array"},"cursor":{"type":"string"}}}}]}}'
read -r write
check_frame "$write" tools/call
echo '{"jsonrpc":"2.0","id":4,"result":{"resultType":"complete","content":[],"structuredContent":{"results":[{"status":"stored","id":"src_example","index":0}]}}}'
read -r query
check_frame "$query" tools/call
case "$query" in *src_example*|*SQLite*) exit 7;; esac
"#;
    let script = script.replace("page2", cursor).replace(old, new);
    fs::write(&binary, format!("{script}{tail}\n")).unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    let r = Command::new(env!("CARGO_BIN_EXE_memory-agent-eval"))
        .env("MEMORY_MCP_BINARY", binary)
        .args(["run", "--profile"])
        .arg(profile)
        .arg("--output")
        .arg(&output)
        .bounded_output()
        .unwrap();
    assert!(!output.join("store").exists());
    let report = serde_json::from_slice(&fs::read(output.join("result.json")).unwrap()).unwrap();
    let events = fs::read_to_string(output.join("events.jsonl")).unwrap();
    (r.status.code().unwrap(), report, events)
}
#[test]
fn missing_fact_after_completed_search_fails_quality() {
    let (code, r, _) = exercise(
        r#"echo '{"jsonrpc":"2.0","id":5,"result":{"resultType":"complete","content":[],"structuredContent":{"coverage":"complete","items":[]}}}'"#,
    );
    assert_eq!(code, 1);
    assert_eq!(r["verdict"], "quality_failed");
}
#[test]
fn invalid_coverage_is_not_a_quality_measurement() {
    let (code, _, _) = exercise(
        r#"echo '{"jsonrpc":"2.0","id":5,"result":{"resultType":"complete","content":[],"structuredContent":{"coverage":"bogus","items":[]}}}'"#,
    );
    assert_eq!(code, 2);
}
#[test]
fn timeout_after_write_preserves_evidence_and_removes_store() {
    let (code, r, events) = exercise("read -r never");
    assert_eq!(code, 2);
    assert!(events.contains("src_example"));
    assert_eq!(r["verdict"], "invalid");
    assert!(events.contains("trial deadline"));
}

#[test]
fn empty_cursor_invalidates_catalog_before_writes() {
    let (code, _, events) = peer("exit 7", "");
    assert_eq!(code, 2);
    assert!(events.contains("invalid discovery pagination"));
    assert!(!events.contains("src_example"));
}

#[test]
fn incompatible_protocol_stops_before_writes() {
    let (code, _, events) = discovery(
        "exit 7",
        "page2",
        r#""supportedVersions":["2026-07-28"]"#,
        r#""supportedVersions":["2025-11-25"]"#,
    );
    assert_eq!(code, 2);
    assert!(events.contains("unsupported MCP discovery"));
    assert!(!events.contains("src_example"));
}

#[test]
fn discovery_rejects_numeric_query() {
    let (code, _, events) = discovery(
        "exit 7",
        "page2",
        r#""query":{"type":"string"}"#,
        r#""query":{"type":"number"}"#,
    );
    assert_eq!(code, 2);
    assert!(events.contains("incompatible input schema"));
}

#[test]
fn discovery_rejects_required_query_for_id_reads() {
    let (code, _, events) = discovery(
        "exit 7",
        "page2",
        r#""properties":{"query""#,
        r#""required":["query"],"properties":{"query""#,
    );
    assert_eq!(code, 2);
    assert!(events.contains("incompatible input schema"));
}
