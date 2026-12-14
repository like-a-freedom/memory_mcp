mod agent_support;
use agent_support::BoundedOutput;
use tokio::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_memory-agent-eval"))
}

#[test]
fn discovery_distinguishes_execution_modes() {
    let output = cli().arg("list").bounded_output().unwrap();
    let list = String::from_utf8(output.stdout).unwrap();
    assert!(list.contains("dolphinbench\texternal"));
    assert!(list.contains("mcp-lifecycle-smoke\tnative"));
}

#[test]
fn native_suite_cannot_import() {
    let output = cli()
        .args([
            "import",
            "--suite",
            "mcp-lifecycle-smoke",
            "--input",
            "missing",
            "--output",
            "unused",
        ])
        .bounded_output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("native suite"));
}

#[test]
fn external_suite_cannot_start_capture() {
    let root = tempfile::tempdir().unwrap();
    let profile = root.path().join("profile.json");
    std::fs::write(&profile,r#"{"schema_version":"memory-mcp-eval-profile/v2","profile":"agent-memory","suites":[{"id":"mcp-lifecycle-smoke","config":{}},{"id":"dolphinbench","config":{}}],"time_budget_seconds":60,"gates":[]}"#).unwrap();
    let out = root.path().join("output");
    let output = cli()
        .env_remove("MEMORY_MCP_BINARY")
        .args(["run", "--profile"])
        .arg(profile)
        .arg("--output")
        .arg(&out)
        .bounded_output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("external suite"));
    assert!(!out.exists());
}

#[test]
fn archive_cannot_supply_its_own_trust_anchor() {
    let dir = tempfile::tempdir().unwrap();
    let result = dir.path().join("result");
    std::fs::write(dir.path().join("receipt.json"), b"{}").unwrap();
    let output = cli()
        .env_remove("DOLPHINBENCH_RECEIPT_SHA256")
        .args(["import", "--suite", "dolphinbench", "--input"])
        .arg(dir.path())
        .arg("--output")
        .arg(&result)
        .bounded_output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("DOLPHINBENCH_RECEIPT_SHA256"));
    assert!(!result.exists());
}
