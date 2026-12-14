mod agent_support;
use agent_support::BoundedOutput;
use tokio::process::Command;
#[test]
fn help_runs_without_legacy() {
    let out = Command::new(env!("CARGO_BIN_EXE_memory-agent-eval"))
        .arg("--help")
        .bounded_output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("memory-agent-eval"));
}
use serde_json::{Value, json};
fn profile() -> Value {
    json!({"schema_version":"memory-mcp-eval-profile/v2","profile":"agent-memory","suites":[{"id":"mcp-lifecycle-smoke","config":{}}],"time_budget_seconds":60,"gates":[]})
}
fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_memory-agent-eval"))
}
fn validate(p: Value) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.json");
    std::fs::write(&path, p.to_string()).unwrap();
    cli()
        .arg("validate")
        .arg("--profile")
        .arg(path)
        .bounded_output()
        .unwrap()
}
#[test]
fn lists_builtin_suites() {
    let r = cli().arg("list").bounded_output().unwrap();
    assert!(String::from_utf8_lossy(&r.stdout).contains("mcp-lifecycle-smoke"));
}
#[test]
fn valid_without_server() {
    assert!(validate(profile()).status.success());
}
#[test]
fn rejects_unknown_config() {
    let mut p = profile();
    p["suites"][0]["config"] = json!({"trials":0});
    assert_eq!(validate(p).status.code(), Some(2));
}
#[test]
fn duplicate_suite() {
    let mut p = profile();
    p["suites"] = json!([p["suites"][0], p["suites"][0]]);
    assert_eq!(validate(p).status.code(), Some(2));
}
#[test]
fn unknown_gate() {
    let mut p = profile();
    p["gates"] = json!([{"suite_id":"mcp-lifecycle-smoke","metric":"other","hard_floor":0.2}]);
    assert_eq!(validate(p).status.code(), Some(2));
}
#[test]
fn preflight_without_side_effects() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = profile();
    p["suites"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"unknown","config":{}}));
    let path = dir.path().join("input");
    std::fs::write(&path, p.to_string()).unwrap();
    let output = dir.path().join("output");
    let r = cli()
        .args(["run", "--profile"])
        .arg(path)
        .arg("--output")
        .arg(&output)
        .bounded_output()
        .unwrap();
    assert!(String::from_utf8_lossy(&r.stderr).contains("unknown suite"));
    assert!(!output.exists());
}
#[test]
fn merge_rejects_missing_input() {
    let r = cli()
        .args(["merge", "--input", "missing", "--output", "absent"])
        .bounded_output()
        .unwrap();
    assert!(!String::from_utf8_lossy(&r.stderr).contains("unrecognized subcommand"));
    assert_eq!(r.status.code(), Some(2));
}
#[test]
fn second_suite_with_two_trials() {
    let mut p = profile();
    p["suites"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"agent-memory-smoke","config":{"trials":2}}));
    let r = validate(p);
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../src/agent_eval/suites/synthetic.json")).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&r.stdout).trim(),
        format!("{} trials", 1 + 2 * cases.len())
    );
}
#[test]
fn rejects_empty_suite_selection() {
    let mut p = profile();
    p["suites"] = json!([]);
    assert_eq!(validate(p).status.code(), Some(2));
}
#[test]
fn rejects_zero_budget() {
    let mut p = profile();
    p["time_budget_seconds"] = json!(0);
    assert_eq!(validate(p).status.code(), Some(2));
}
#[test]
fn rejects_zero_trials() {
    let mut p = profile();
    p["suites"] = json!([{"id":"agent-memory-smoke","config":{"trials":0}}]);
    assert_eq!(validate(p).status.code(), Some(2));
}
#[test]
fn rejects_legacy_profile() {
    let mut p = profile();
    p["schema_version"] = json!("memory-mcp-eval-profile/v1");
    assert_eq!(validate(p).status.code(), Some(2));
}
