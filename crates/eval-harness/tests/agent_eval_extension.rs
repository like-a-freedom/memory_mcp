#![cfg(not(feature = "legacy"))]
mod agent_support;
use agent_support::BoundedOutput;
use serde_json::Value;
use std::{fs, path::Path};
use tokio::process::Command;
fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_memory-agent-eval"))
}
fn read(dir: &Path, name: &str) -> Value {
    serde_json::from_slice(&fs::read(dir.join(name)).unwrap()).unwrap()
}
#[test]
fn separate_trials_merge_offline() {
    let root = tempfile::tempdir().unwrap();
    let capture = |index: &str| {
        let dir = root.path().join(index);
        let r = cli()
            .args([
                "run",
                "--profile",
                "../../evals/profiles/agent-memory-smoke.json",
                "--shard",
                &format!("{index}/2"),
                "--output",
            ])
            .arg(&dir)
            .bounded_output()
            .unwrap();
        assert!(r.status.success(), "{r:?} {:?}", read(&dir, "result.json"));
        assert!(read(&dir, "result.json")["verdict"].is_null());
        dir
    };
    let a = capture("0");
    let b = capture("1");
    let merged = root.path().join("merged");
    let r = cli()
        .env_remove("MEMORY_MCP_BINARY")
        .arg("merge")
        .arg("--input")
        .arg(&b)
        .arg("--input")
        .arg(&a)
        .arg("--output")
        .arg(&merged)
        .bounded_output()
        .unwrap();
    assert!(r.status.success(), "{r:?}");
    let result = read(&merged, "result.json");
    assert_eq!(result["verdict"], "passed");
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../src/agent_eval/suites/synthetic.json")).unwrap();
    assert_eq!(result["summaries"][0]["passed"], 2 * cases.len());
    let t = read(&merged, "trace.json");
    assert_ne!(
        t["traces"][0]["events"][0]["reply"]["results"][0]["id"],
        t["traces"][1]["events"][0]["reply"]["results"][0]["id"]
    );
    assert_eq!(
        t["traces"][0]["events"][2]["request"],
        serde_json::json!({"query":cases.iter().find(|c|c["id"]==t["traces"][0]["key"]["case"]).unwrap()["query"]})
    );
    let missing = cli()
        .arg("merge")
        .arg("--input")
        .arg(&a)
        .arg("--output")
        .arg(root.path().join("missing"))
        .bounded_output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(2));
    let r = cli()
        .arg("merge")
        .arg("--input")
        .arg(&a)
        .arg("--input")
        .arg(&a)
        .arg("--output")
        .arg(root.path().join("dup"))
        .bounded_output()
        .unwrap();
    assert_eq!(r.status.code(), Some(2));
}
