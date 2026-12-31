//! NER model-progress channel tests: MCP stdio stdout stays JSON-RPC-only
//! while stderr carries schema-version-1 JSON progress; the CLI uses
//! human-readable progress lines; `init` performs no model lookup.
//!
//! The model-backed tests require the local classic GLiNER fixture under
//! `tests/models/ner/urchade--gliner_multi-v2.1` and are `#[ignore]`d; the
//! `init` test runs everywhere.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use memory_mcp::service::model_artifacts::ArtifactRole;
use serde_json::{Value, json};
use tempfile::TempDir;

#[path = "common/gliner_fixture.rs"]
mod gliner_fixture;
use gliner_fixture::seed_gliner_store;

fn command(temp: &TempDir) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_memory_mcp"));
    command.env_clear().current_dir(temp.path());
    command
}

struct OwnedChild(std::process::Child);

impl OwnedChild {
    fn wait_for_exit(&mut self, timeout: Duration) -> std::process::ExitStatus {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.0.try_wait().expect("poll child exit") {
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "process {} did not exit within {timeout:?}",
                self.0.id()
            );
            std::thread::park_timeout(Duration::from_millis(10));
        }
    }
}

impl Drop for OwnedChild {
    fn drop(&mut self) {
        // Best effort during unwinding. The child may already have exited,
        // and cleanup must not mask the original assertion or panic twice.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `memory_mcp init` must print the host snippet without ever touching a model
/// store — even when a model-backed extractor is configured.
#[test]
fn init_performs_no_model_lookup() {
    let temp = TempDir::new().expect("temp dir");
    let (status, stdout, stderr) = run_cli(
        command(&temp)
            .args(["init", "--target", "vscode"])
            .env("NER_EXTRACTOR", "urchade/gliner_multi-v2.1")
            .env("NER_CACHE_DIR", temp.path().join("absent-cache")),
        &temp,
    );
    assert!(status.success(), "init must succeed: {stderr}");
    let payload: Value =
        serde_json::from_str(&stdout).expect("init stdout must be a JSON result object");
    assert_eq!(payload["target"], "vscode");
    assert_eq!(payload["mutates_files"], false);
    assert!(
        !stderr.contains("[ner]"),
        "init must not emit model progress: {stderr}"
    );
    assert!(
        !stderr.contains("resolve"),
        "init must not resolve model revisions: {stderr}"
    );
}

// These tests need a real subprocess and separate access to the two streams.
struct GlinerServer {
    child: OwnedChild,
    responses: mpsc::Receiver<std::io::Result<String>>,
    stderr: PathBuf,
}

impl GlinerServer {
    fn initialize(temp: &TempDir, cache: PathBuf, endpoint: &str, timeout: Duration) -> Self {
        let stderr = temp.path().join("stderr");
        let child = command(temp)
            .arg("serve")
            .env("RUST_LOG", "info")
            .env("SURREALDB_EMBEDDED", "true")
            .env("SURREALDB_DATA_DIR", temp.path().join("db"))
            .env("EMBEDDINGS_ENABLED", "false")
            .env("NER_EXTRACTOR", "urchade/gliner_multi-v2.1")
            .env("NER_CACHE_DIR", cache)
            .env("MEMORY_EVAL_NER_ARTIFACT_BASE_URL", endpoint)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(&stderr).expect("stderr file"))
            .spawn()
            .expect("start stdio MCP server");
        let mut child = OwnedChild(child);
        let stdout = child.0.stdout.take().expect("server stdout");
        let (sender, responses) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let mut server = Self {
            child,
            responses,
            stderr,
        };
        let result = server.request(
            1,
            "initialize",
            json!({
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "progress-channels-test", "version": "1.0.0"}
            }),
            timeout,
        );
        assert!(result["protocolVersion"].is_string(), "{result}");
        server.send(json!({"jsonrpc":"2.0", "method":"notifications/initialized"}));
        server
    }

    fn send(&mut self, message: Value) {
        let stdin = self.child.0.stdin.as_mut().expect("server stdin");
        writeln!(stdin, "{message}").expect("write MCP message");
        stdin.flush().expect("flush MCP message");
    }

    fn read_message(&self, deadline: Instant) -> Option<Value> {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .expect("MCP response deadline");
        let line = match self.responses.recv_timeout(remaining) {
            Ok(line) => line.expect("server stdout"),
            Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            Err(mpsc::RecvTimeoutError::Timeout) => panic!("MCP response deadline"),
        };
        let message: Value = serde_json::from_str(&line).expect("JSON-RPC on stdout");
        assert_eq!(message["jsonrpc"], "2.0", "{line}");
        Some(message)
    }

    fn request(&mut self, id: u64, method: &str, params: Value, timeout: Duration) -> Value {
        let deadline = Instant::now() + timeout;
        self.send(json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params}));
        while let Some(mut response) = self.read_message(deadline) {
            if response["id"] == id {
                assert!(
                    response.get("error").is_none(),
                    "{method} failed: {response}"
                );
                return response["result"].take();
            }
        }
        panic!("server exited before answering {method}");
    }

    fn stop(mut self) -> String {
        drop(self.child.0.stdin.take());
        assert!(self.child.wait_for_exit(Duration::from_secs(10)).success());
        // Check lines emitted after the last reply, including shutdown.
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.read_message(deadline).is_some() {}
        std::fs::read_to_string(self.stderr).expect("server stderr")
    }
}

/// MCP stdio: every stdout line must be valid JSON-RPC, and model progress must
/// arrive as schema-version-1 JSON lines on stderr. Requires the local GLiNER
/// fixture (1.1 GB) so the model-backed store actually activates.
#[ignore = "requires the local GLiNER fixture under tests/models/ner/urchade--gliner_multi-v2.1"]
#[test]
fn stdio_mcp_stdout_stays_json_rpc_while_stderr_carries_progress() {
    let temp = TempDir::new().expect("temp dir");
    let mut server = GlinerServer::initialize(
        &temp,
        seed_gliner_store(&temp, ArtifactRole::KnownGood),
        "offline://fixture",
        Duration::from_mins(2),
    );
    let saved = server.request(
        2,
        "tools/call",
        json!({
            "name":"remember","arguments":{"items":[{"content":"Alice Smith from OpenAI presented Project Atlas in Moscow."}]}
        }),
        Duration::from_mins(2),
    );
    assert_eq!(
        saved["structuredContent"]["results"][0]["status"], "stored",
        "{saved}"
    );
    let stderr_lines = server.stop();
    let progress = stderr_lines
        .lines()
        .filter(|line| line.contains("schema_version"))
        .collect::<Vec<_>>();
    assert!(
        !progress.is_empty(),
        "stderr must carry schema-version JSON progress, got: {stderr_lines:?}"
    );
    for line in &progress {
        let event: Value = serde_json::from_str(line).expect("progress line must be valid JSON");
        assert_eq!(
            event["schema_version"], 1,
            "progress events must carry schema_version 1: {line}"
        );
    }
}

fn cli_ingest(temp: &TempDir) -> Command {
    let mut command = command(temp);
    command
        .args([
            "ingest",
            "--source-type",
            "test",
            "--source-id",
            "cli-progress-1",
        ])
        .args([
            "--content",
            "Alice Smith presented Project Atlas in Moscow.",
        ])
        .args(["--t-ref", "2026-02-05T00:00:00Z"])
        .env("SURREALDB_EMBEDDED", "true")
        .env("SURREALDB_DATA_DIR", temp.path().join("db"))
        .env("EMBEDDINGS_ENABLED", "false")
        .env("RUST_LOG", "warn");
    command
}

fn run_cli(command: &mut Command, temp: &TempDir) -> (std::process::ExitStatus, String, String) {
    let out = temp.path().join("stdout");
    let err = temp.path().join("stderr");
    let child = command
        .stdout(std::fs::File::create(&out).expect("stdout file"))
        .stderr(std::fs::File::create(&err).expect("stderr file"))
        .spawn()
        .expect("start memory CLI");
    let status = OwnedChild(child).wait_for_exit(Duration::from_mins(2));
    (
        status,
        std::fs::read_to_string(out).expect("stdout"),
        std::fs::read_to_string(err).expect("stderr"),
    )
}

// ADR-0051 keeps Classic GLiNER startup local. A ready store requires no resolution.
#[ignore = "requires the local GLiNER fixture under tests/models/ner/urchade--gliner_multi-v2.1"]
#[test]
fn cli_ingest_reuses_the_local_gliner_revision_without_resolving_it() {
    let temp = TempDir::new().expect("temp dir");
    let (status, stdout, stderr) = run_cli(
        cli_ingest(&temp)
            .env("NER_EXTRACTOR", "urchade/gliner_multi-v2.1")
            .env(
                "NER_CACHE_DIR",
                seed_gliner_store(&temp, ArtifactRole::KnownGood),
            ),
        &temp,
    );
    assert!(status.success(), "CLI ingest failed: {stderr}");
    let receipt: Value = serde_json::from_str(&stdout).expect("CLI JSON receipt");
    assert_eq!(receipt["status"], "success");
    assert!(
        !stderr.contains("ner.local_checkpoint.unavailable"),
        "{stderr}"
    );
    assert!(!stderr.contains("[ner] gliner resolve"), "{stderr}");
    assert!(!stderr.contains("[ner] gliner download"), "{stderr}");
    assert!(!stderr.contains("\"schema_version\""), "{stderr}");
}

#[cfg(feature = "eval-support")]
#[test]
fn cli_ner_progress_uses_human_readable_lines() {
    // Anno ONNX resolves its checkpoint during CLI startup. A non-HTTP URL
    // exercises the resolution error without connecting to a provider.
    let temp = TempDir::new().expect("temp dir");
    let (status, _, stderr) = run_cli(
        cli_ingest(&temp)
            .env("NER_EXTRACTOR", "anno-onnx")
            .env("MEMORY_EVAL_NER_ARTIFACT_BASE_URL", "offline://fixture"),
        &temp,
    );
    assert_eq!(status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("cannot resolve latest revision"),
        "{stderr}"
    );
    assert!(
        stderr.lines().any(|line| line == "[ner] anno-onnx resolve"),
        "{stderr}"
    );
    assert!(!stderr.contains("[ner] anno-onnx download"), "{stderr}");
    assert!(!stderr.contains("\"schema_version\""), "{stderr}");
}

// ── Post-readiness refresh: blocked HTTP must not delay initialize ───────
//
// The listening socket queues the resolver request. No response is
// possible until after the MCP client has received a successful reply.

#[cfg(all(feature = "eval-support", unix))]
#[test]
fn blocked_gliner_refresh_does_not_delay_initialize() {
    use std::io::Read;
    use std::net::TcpListener;
    use std::thread;

    // Withhold headers so both HEAD and GET requests remain blocked. Sending
    // headers with a long body would not block a HEAD resolver request.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    listener
        .set_nonblocking(true)
        .expect("nonblocking listener");
    let addr = listener.local_addr().expect("addr");
    let temp = TempDir::new().expect("temp");
    let server = GlinerServer::initialize(
        &temp,
        temp.path().join("absent-cache"),
        &format!("http://{addr}"),
        Duration::from_secs(10),
    );
    // Refresh can start on either side of initialize. Check that the request
    // really arrived, then release the socket without ever serving headers.
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(
                    Instant::now() < deadline,
                    "resolver never reached the listener"
                );
                thread::park_timeout(Duration::from_millis(10));
            }
            Err(error) => panic!("accept resolver request: {error}"),
        }
    };
    stream
        .set_nonblocking(false)
        .expect("blocking resolver socket");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("read timeout");
    let mut buf = [0u8; 1024];
    assert!(stream.read(&mut buf).expect("resolver request") > 0);
    drop(stream);
    drop(listener);
    let stderr_lines = server.stop();
    let saw_started = stderr_lines
        .lines()
        .any(|line| line.contains("ner.artifact_refresh.started") && line.contains("INFO"));
    assert!(
        saw_started,
        "expected ner.artifact_refresh.started at info on stderr; got: {stderr_lines:?}"
    );
}
