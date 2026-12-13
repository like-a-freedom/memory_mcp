#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use tempfile::TempDir;

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn fake_cli(temp: &TempDir) -> PathBuf {
    let script = temp.path().join("fake-memory-server.py");
    std::fs::write(
        &script,
        r##"#!/usr/bin/env python3
import json
import os
import sys

assert sys.argv[1:3] == ["import", "session"]
assert "--source-id" not in sys.argv
with open(os.environ["MEMORY_SOURCE_AUTHORITY_CAPTURE"], "x", encoding="utf-8") as handle:
    json.dump({"content":sys.stdin.read(), "source_type":sys.argv[sys.argv.index("--source-type")+1]}, handle)
print(json.dumps({"status":"success","result":"episode:test"}))
"##,
    )
    .expect("write fake stdio server");
    let mut permissions = std::fs::metadata(&script)
        .expect("server metadata")
        .permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("make fake server executable");
    script
}

fn run_stop_hook(content: &str) -> Value {
    let temp = TempDir::new().expect("create hook test directory");
    let capture = temp.path().join("session-arguments.json");
    let fake_server = fake_cli(&temp);
    let server_command = format!("python3 '{}'", fake_server.display());
    let hook = repository_root().join("hooks/memory_stop_hook.sh");

    let output = Command::new("bash")
        .arg(hook)
        .current_dir(repository_root())
        .env("MEMORY_MCP_SERVER_CMD", server_command)
        .env("MEMORY_MCP_SERVER_CWD", repository_root())
        .env("MEMORY_SOURCE_AUTHORITY_CAPTURE", &capture)
        .stdin(std::process::Stdio::null())
        .env("MEMORY_HOOK_CONTENT", content)
        .output()
        .expect("run actual stop hook script");
    assert!(
        output.status.success(),
        "stop hook failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&std::fs::read(capture).expect("captured session arguments"))
        .expect("captured arguments are JSON")
}

#[test]
fn stop_hook_sends_an_existing_path_as_literal_session_content() {
    let source = TempDir::new().expect("create source directory");
    let path = source.path().join("private-source-canary.txt");
    let secret_file_contents = "the hook must not read this local file";
    std::fs::write(&path, secret_file_contents).expect("write local source file");
    let literal_path = path.to_string_lossy().into_owned();

    let arguments = run_stop_hook(&literal_path);

    let captured_content = arguments["content"].as_str().expect("content field");
    assert!(captured_content.ends_with(&literal_path));
    assert!(!captured_content.contains(secret_file_contents));
    assert_eq!(arguments["source_type"], "session_summary");
}

#[test]
fn stop_hook_sends_a_loopback_url_as_literal_session_content() {
    let literal_url = "http://127.0.0.1:9/agent-hook-reference";

    let arguments = run_stop_hook(literal_url);

    let captured_content = arguments["content"].as_str().expect("content field");
    assert!(captured_content.ends_with(literal_url));
    assert_eq!(arguments["source_type"], "session_summary");
}
