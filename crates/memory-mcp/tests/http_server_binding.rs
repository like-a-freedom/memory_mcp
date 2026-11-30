#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct LogOutput(Arc<Mutex<Vec<u8>>>);
impl Write for LogOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("log buffer").extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

use memory_mcp::http::server;

#[tokio::test]
async fn bound_listener_is_reported_through_the_structured_log_sink() {
    let output = LogOutput::default();
    let writer = output.clone();
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _subscriber = tracing::subscriber::set_default(subscriber);
    let mut handshake = Vec::new();
    let listener =
        server::startup::bind_and_report("127.0.0.1:0".parse().expect("bind"), &mut handshake)
            .await
            .expect("bind and report");
    drop(listener);

    let bytes = output.0.lock().expect("log buffer").clone();
    let log = String::from_utf8(bytes).expect("UTF-8 log");
    assert!(
        log.contains("http.listener_bound"),
        "successful binding must reach the structured log sink: {log}"
    );
}

#[tokio::test]
async fn supervisor_handshake_contains_the_actual_ephemeral_address() {
    let mut output = Vec::new();
    let listener =
        server::startup::bind_and_report("127.0.0.1:0".parse().expect("bind address"), &mut output)
            .await
            .expect("bind and report");
    let address = listener.local_addr().expect("listener address");
    assert_ne!(address.port(), 0);
    assert_eq!(
        output,
        format!("memory_mcp_http bound={address}\n").as_bytes()
    );
}

#[tokio::test]
async fn occupied_bind_does_not_emit_a_success_handshake() {
    let occupied = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("occupied listener");
    let mut output = Vec::new();
    let result =
        server::startup::bind_and_report(occupied.local_addr().expect("address"), &mut output)
            .await;
    assert_eq!(
        result.expect_err("binding must fail").kind(),
        io::ErrorKind::AddrInUse
    );
    assert!(output.is_empty());
}

struct BrokenOutput;
impl Write for BrokenOutput {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "supervisor disconnected",
        ))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn supervisor_write_failure_returns_an_error_and_releases_the_listener() {
    let reserved = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("reserved listener");
    let address = reserved.local_addr().expect("address");
    drop(reserved);
    let result = server::startup::bind_and_report(address, BrokenOutput).await;
    assert_eq!(
        result.expect_err("failed handshake").kind(),
        io::ErrorKind::BrokenPipe
    );
    let _rebound = tokio::net::TcpListener::bind(address)
        .await
        .expect("failed startup releases listener");
}
