#![cfg(not(feature = "legacy"))]
mod agent_support;
use agent_support::BoundedOutput;
use serde_json::Value;
use std::path::Path;
use tokio::process::Command;
#[test]
fn live_lifecycle() {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("capture");
    let profile =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../evals/profiles/agent-lifecycle.json");
    let result = Command::new(env!("CARGO_BIN_EXE_memory-agent-eval"))
        .env("SURREALDB_URL", "invalid://do-not-inherit")
        .args(["run", "--profile"])
        .arg(profile)
        .arg("--output")
        .arg(&dest)
        .bounded_output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let report: Value =
        serde_json::from_slice(&std::fs::read(dest.join("result.json")).unwrap()).unwrap();
    assert_eq!(report["verdict"], "passed");
    assert_eq!(report["summaries"][0]["passed"], 1);
    assert!(!dest.join("store").exists());
}
#[test]
fn broken_pipe_invalidates_and_cleans_up() {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("capture");
    let result = Command::new(env!("CARGO_BIN_EXE_memory-agent-eval"))
        .env("MEMORY_MCP_BINARY", "/usr/bin/false")
        .args([
            "run",
            "--profile",
            "../../evals/profiles/agent-lifecycle.json",
            "--output",
        ])
        .arg(&dest)
        .bounded_output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
    let report: Value =
        serde_json::from_slice(&std::fs::read(dest.join("result.json")).unwrap()).unwrap();
    assert_eq!(report["verdict"], "invalid");
    assert!(!dest.join("store").exists());
}
