#![cfg(not(feature = "legacy"))]
mod agent_support;
use agent_support::BoundedOutput;
use serde_json::Value;
use std::{fs, path::Path};
use tokio::process::Command;
fn cli() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_memory-agent-eval"));
    cmd.env_remove("MEMORY_MCP_BINARY");
    cmd
}
fn result(dir: &Path) -> Value {
    serde_json::from_slice(&fs::read(dir.join("result.json")).unwrap()).unwrap()
}
#[test]
fn offline_round_trip_and_integrity() {
    let root = tempfile::tempdir().unwrap();
    let input = root.path().join("input");
    let output = root.path().join("output");
    let r = Command::new(env!("CARGO_BIN_EXE_memory-agent-eval"))
        .args([
            "run",
            "--profile",
            "../../evals/profiles/agent-lifecycle.json",
            "--output",
        ])
        .arg(&input)
        .bounded_output()
        .unwrap();
    assert!(r.status.success(), "{r:?}");
    let r = cli()
        .args(["rescore", "--input"])
        .arg(&input)
        .arg("--output")
        .arg(&output)
        .bounded_output()
        .unwrap();
    assert!(r.status.success(), "{r:?}");
    assert_eq!(result(&input)["summaries"], result(&output)["summaries"]);
    assert_eq!(
        result(&output)["parents"][0],
        result(&input)["trace_sha256"]
    );
    let path = input.join("trace.json");
    let mut trace: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    trace["traces"][0]["events"][0]["reply"] = Value::Null;
    fs::write(&path, trace.to_string()).unwrap();
    let r = cli()
        .args(["rescore", "--input"])
        .arg(input)
        .arg("--output")
        .arg(root.path().join("bad"))
        .bounded_output()
        .unwrap();
    assert_eq!(r.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&r.stderr).contains("digest"));
}
