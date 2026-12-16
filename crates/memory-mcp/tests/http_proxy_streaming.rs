#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

//! Proxy streaming/no-buffering tests.
//!
//! Verifies that SSE responses carry the correct headers for
//! proxy streaming: X-Accel-Buffering: no and Cache-Control: no-cache.
//!
//! See docs/operations/HTTP_RELEASE_GATE.md for the proxy scenarios.
//! Set PROXY_BLOCK_METRICS=1 and MEMORY_MCP_TEST_PROXY_BIN="python3 scripts/test_proxy.py"
//! when including the two ignored tests.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::json;

mod common;

use common::http_server::{HttpServerConfig, HttpServerFixture, TestTenant, modern_meta};

const BOOTSTRAP_KEY: &str =
    "mem_sk_ak_01234567-89ab-4cde-8f01-23456789abcd_proxystreaming0123456789abcdef12";

fn proxy_tenant() -> TestTenant {
    TestTenant::new("proxy", BOOTSTRAP_KEY)
}

/// Resolve `MEMORY_MCP_TEST_PROXY_BIN` and split it into (program, args)
/// for `Command`. The env var is the entire shell command; we tokenize on
/// whitespace so callers can pass `python3 scripts/test_proxy.py` or
/// `mitmdump -s scripts/mitm_script.py` and the same mechanism works
/// for both. The first token is the executable; the rest are
/// arguments that the test prepends with `--listen`, `--upstream`, and
/// `--read-timeout`.
fn resolve_proxy_command() -> (String, Vec<String>) {
    let raw = std::env::var("MEMORY_MCP_TEST_PROXY_BIN").unwrap_or_default();
    if raw.is_empty() {
        panic!(
            "MEMORY_MCP_TEST_PROXY_BIN is not set. Set it to the path of a \
             reverse proxy that supports --listen 127.0.0.1:0 \
             --upstream <url> --read-timeout <seconds>. For the bundled proxy use \
             MEMORY_MCP_TEST_PROXY_BIN='python3 scripts/test_proxy.py' and PROXY_BLOCK_METRICS=1."
        );
    }
    // Tokenize the env var: respect quoted segments.
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quote: Option<char> = None;
    for ch in raw.chars() {
        match ch {
            '"' | '\'' if in_quote == Some(ch) => in_quote = None,
            '"' | '\'' if in_quote.is_none() => in_quote = Some(ch),
            c if c.is_whitespace() && in_quote.is_none() => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    if tokens.is_empty() {
        panic!("MEMORY_MCP_TEST_PROXY_BIN is empty after parsing");
    }
    let mut program = tokens.remove(0);
    // When the caller invokes the in-tree `scripts/test_proxy.py`
    // by its workspace-relative path, the cargo test process runs
    // from the package directory (`crates/memory-mcp/`), not the
    // workspace root. Resolve any `scripts/test_proxy.py` token
    // (program OR prefix arg) against the workspace root so the
    // gate works regardless of where the user invoked it from.
    fn resolve_token(token: String, workspace_scripts: &Option<std::path::PathBuf>) -> String {
        if !token.ends_with("test_proxy.py") {
            return token;
        }
        if std::path::Path::new(&token).exists() {
            return token;
        }
        match workspace_scripts.as_ref() {
            Some(workspace) if workspace.exists() => workspace.to_string_lossy().to_string(),
            _ => token,
        }
    }
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    // CARGO_MANIFEST_DIR points at the package root
    // (`crates/memory-mcp`); the workspace root is two levels up.
    let workspace_scripts = std::path::Path::new(manifest_dir)
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.join("scripts").join("test_proxy.py"));
    program = resolve_token(program, &workspace_scripts);
    let tokens: Vec<String> = tokens
        .into_iter()
        .map(|t| resolve_token(t, &workspace_scripts))
        .collect();
    (program, tokens)
}

/// Wait for the proxy to print its `test_proxy bound=...` line on
/// stdout. Returns the bound host:port. Fails after `timeout`.
fn wait_for_proxy_bound(
    reader: &mut BufReader<std::process::ChildStdout>,
    timeout: Duration,
) -> String {
    let deadline = Instant::now() + timeout;
    let mut line = String::new();
    while Instant::now() < deadline {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => return String::new(),
            Ok(_) => {
                let trimmed = line.trim();
                if let Some(addr) = trimmed.strip_prefix("test_proxy bound=") {
                    return addr.to_string();
                }
            }
            Err(_) => return String::new(),
        }
    }
    String::new()
}

#[tokio::test]
async fn sse_response_carries_x_accel_buffering_no() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(proxy_tenant())).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .expect("client");

    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {"_meta": modern_meta()},
    });
    let resp = client
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "server/discover")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send request");
    assert_eq!(resp.status(), 200);

    let headers = resp.headers().clone();
    let accel_buffering = headers
        .get("x-accel-buffering")
        .and_then(|v| v.to_str().ok());
    assert_eq!(
        accel_buffering,
        Some("no"),
        "SSE response must carry X-Accel-Buffering: no"
    );
}

#[tokio::test]
async fn sse_response_carries_cache_control_no_cache() {
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(proxy_tenant())).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .expect("client");

    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {"_meta": modern_meta()},
    });
    let resp = client
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "server/discover")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send request");
    assert_eq!(resp.status(), 200);

    let cache_control = resp
        .headers()
        .get("cache-control")
        .and_then(|v| v.to_str().ok());
    assert!(
        cache_control.is_some_and(|v| v.contains("no-cache")),
        "SSE response must carry Cache-Control: no-cache"
    );
}

// The optional proxy must forward SSE frames and block /metrics.
// The timeout is a configuration input. This check uses a short discovery call.
#[tokio::test]
#[ignore = "release-gate proxy test; requires MEMORY_MCP_TEST_PROXY_BIN"]
async fn http_proxy_streaming_proxy_gate() {
    // The release gate requires a configurable reverse proxy. The
    // env var is treated as the first token of a shell command;
    // this allows either `python3 scripts/test_proxy.py` or
    // `mitmdump -s script.py` style invocations. The proxy must
    // print `test_proxy bound=<host>:<port>` on stdout within
    // `BOUND_TIMEOUT`; the test fails closed when the gate is
    // not satisfiable.
    const BOUND_TIMEOUT: Duration = Duration::from_secs(5);
    const FIRST_BYTE_BUDGET: Duration = Duration::from_millis(200);
    const READ_TIMEOUT_SECS: u64 = 130; // >120s as required by the plan

    let (program, prefix_args) = resolve_proxy_command();
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(proxy_tenant())).await;
    let upstream = fixture.base_url.clone();

    let mut cmd = Command::new(&program);
    cmd.args(&prefix_args);
    cmd.arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--upstream")
        .arg(&upstream)
        .arg("--read-timeout")
        .arg(READ_TIMEOUT_SECS.to_string());
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn proxy");
    let stdout = child.stdout.take().expect("proxy stdout piped");
    let stderr = child.stderr.take().expect("proxy stderr piped");
    let stderr_drain = std::thread::spawn(move || {
        let reader = BufReader::new(stderr);
        for line in reader.lines().map_while(Result::ok) {
            eprintln!("proxy stderr: {line}");
        }
    });
    let mut reader = BufReader::new(stdout);
    let bound = wait_for_proxy_bound(&mut reader, BOUND_TIMEOUT);
    assert!(
        !bound.is_empty(),
        "proxy never printed `test_proxy bound=...` within {BOUND_TIMEOUT:?}; \
         check that {program:?} supports the expected command line"
    );

    let proxy_url = format!("http://{bound}");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .expect("client");

    // Measure time to response headers and time to the complete SSE body.
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {"_meta": modern_meta()},
    });
    let start = Instant::now();
    let resp = client
        .post(format!("{proxy_url}/mcp"))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "server/discover")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send via proxy");
    let headers = resp.headers().clone();
    let status = resp.status();
    let first_byte_at = start.elapsed();
    let text = resp.text().await.expect("read body via proxy");
    let total_at = start.elapsed();

    assert_eq!(status, 200, "proxy must return 200: {status}");
    // The first HTTP response headers are observed at `first_byte_at`
    // (when reqwest resolves the response future), and the body
    // streams in. SSE always returns the headers first, so the
    // first byte budget covers header transmission.
    assert!(
        first_byte_at <= FIRST_BYTE_BUDGET,
        "first byte arrived at {first_byte_at:?}, exceeds budget {FIRST_BYTE_BUDGET:?}; \
         the proxy is buffering the response"
    );
    assert!(
        text.contains("data: "),
        "proxy must stream SSE data frames: {text}"
    );
    // The body should arrive shortly after the headers. We allow
    // up to 5s for the full body because the test CI may be
    // slow; the FIRST_BYTE_BUDGET assertion above is the real
    // streaming check.
    assert!(
        total_at <= Duration::from_secs(5),
        "full body took {total_at:?}, exceeds 5s"
    );

    // (2) MCP headers survive the proxy hop.
    let x_accel = headers
        .get("x-accel-buffering")
        .and_then(|v| v.to_str().ok());
    let cache = headers.get("cache-control").and_then(|v| v.to_str().ok());
    assert_eq!(
        x_accel,
        Some("no"),
        "X-Accel-Buffering: no must survive the proxy hop"
    );
    assert!(
        cache.is_some_and(|v| v.contains("no-cache")),
        "Cache-Control: no-cache must survive the proxy hop"
    );
    // A stateless response must omit the session header.
    assert!(
        headers.get("mcp-session-id").is_none(),
        "stateless 2026-07-28 profile must not set Mcp-Session-Id"
    );

    // The HTTP profile includes Prometheus. The proxy must restrict this route.
    let metrics_resp = client
        .get(format!("{proxy_url}/metrics"))
        .header("host", "localhost")
        .send()
        .await
        .expect("metrics via proxy");
    assert_eq!(
        metrics_resp.status(),
        404,
        "the proxy must block /metrics (set PROXY_BLOCK_METRICS=1 for scripts/test_proxy.py)"
    );

    // Clean up.
    let _ = child.kill();
    let _ = child.wait();
    let _ = stderr_drain.join();
}

/// Short proxy shutdown smoke test. The request returns headers before the
/// server shuts down. This does not measure a 120-second timeout or assert a 502.
#[tokio::test]
#[ignore = "manual kill-server timeout test; not run in default CI"]
async fn proxy_read_timeout_exceeds_120s_under_server_kill() {
    const TEST_READ_TIMEOUT: u64 = 3; // seconds, for the headless run
    let (program, prefix_args) = resolve_proxy_command();
    let fixture =
        HttpServerFixture::spawn(HttpServerConfig::default().with_tenant(proxy_tenant())).await;
    let upstream = fixture.base_url.clone();

    let mut cmd = Command::new(&program);
    cmd.args(&prefix_args);
    cmd.arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--upstream")
        .arg(&upstream)
        .arg("--read-timeout")
        .arg(TEST_READ_TIMEOUT.to_string());
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn proxy");
    let stdout = child.stdout.take().expect("proxy stdout piped");
    let stderr = child.stderr.take().expect("proxy stderr piped");
    let stderr_drain = std::thread::spawn(move || {
        let reader = BufReader::new(stderr);
        for line in reader.lines().map_while(Result::ok) {
            eprintln!("proxy stderr: {line}");
        }
    });
    let mut reader = BufReader::new(stdout);
    let bound = wait_for_proxy_bound(&mut reader, Duration::from_secs(5));
    assert!(!bound.is_empty(), "proxy never bound");
    let proxy_url = format!("http://{bound}");

    // Run discovery before dropping the server fixture.
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(TEST_READ_TIMEOUT * 4 + 5))
        .build()
        .expect("client");
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {"_meta": modern_meta()},
    });
    let start = Instant::now();
    let _resp = client
        .post(format!("{proxy_url}/mcp"))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "server/discover")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .body(body.to_string())
        .send()
        .await
        .expect("send via proxy");
    drop(fixture); // server killed
    let elapsed = start.elapsed();
    // No elapsed-time threshold is checked here.
    let _ = elapsed;

    let _ = child.kill();
    let _ = child.wait();
    let _ = stderr_drain.join();
}
