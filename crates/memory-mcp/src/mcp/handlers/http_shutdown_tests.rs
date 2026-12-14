#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

use super::MemoryMcp;
use crate::http::{config::HttpConfig, server, transport};
use crate::knowledge::entity_extraction::{EntityExtractor, NerScheduling};
use crate::service::{DisabledEmbeddingProvider, MemoryService};
use crate::storage::{DbClient, SurrealDbClient};
use axum::{Router, routing::post};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

struct DropNotice(Option<oneshot::Sender<()>>);
impl Drop for DropNotice {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.send(());
        }
    }
}

type CallControl = (
    oneshot::Sender<()>,
    oneshot::Receiver<()>,
    oneshot::Sender<()>,
);
struct HeldExtractor(Arc<Mutex<Option<CallControl>>>);
#[async_trait::async_trait]
impl EntityExtractor for HeldExtractor {
    fn scheduling(&self) -> NerScheduling {
        NerScheduling::Inline
    }
    async fn extract_candidates(
        &self,
        _: &str,
    ) -> Result<Vec<crate::models::EntityCandidate>, crate::error::MemoryError> {
        let (entered, release, dropped) = self
            .0
            .lock()
            .expect("control lock")
            .take()
            .expect("one call");
        let _notice = DropNotice(Some(dropped));
        let _ = entered.send(());
        let _ = release.await;
        Ok(Vec::new())
    }
}

struct ServerTask(tokio::task::JoinHandle<std::io::Result<()>>);
impl Drop for ServerTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct Fixture {
    address: std::net::SocketAddr,
    shutdown: CancellationToken,
    task: ServerTask,
    entered: oneshot::Receiver<()>,
    release: oneshot::Sender<()>,
    dropped: oneshot::Receiver<()>,
}
impl Fixture {
    async fn start(grace: Duration) -> Self {
        let shutdown = CancellationToken::new();
        let (entered_tx, entered) = oneshot::channel();
        let (release, release_rx) = oneshot::channel();
        let (dropped_tx, dropped) = oneshot::channel();
        let extractor = HeldExtractor(Arc::new(Mutex::new(Some((
            entered_tx, release_rx, dropped_tx,
        )))));
        let db = Arc::new(
            SurrealDbClient::connect_in_memory_with_namespaces(
                "http_mcp_shutdown",
                &["org".to_string()],
                "warn",
            )
            .await
            .expect("test database"),
        );
        db.apply_migrations("org").await.expect("migrations");
        let service = MemoryService::new_with_embedding_provider(
            db,
            "org".to_string(),
            "warn".to_string(),
            50,
            100,
            Arc::new(DisabledEmbeddingProvider::new(
                crate::config::DEFAULT_EMBEDDING_DIMENSION,
            )),
            crate::config::DEFAULT_EMBEDDING_SIMILARITY_THRESHOLD,
            Arc::new(extractor),
        )
        .expect("memory service");
        let handler = MemoryMcp::new(service).with_extractor_probe();
        let config = transport::build_server_config(&HttpConfig::default_for_test());
        let service = transport::build_mcp_service(move || Ok(handler.clone()), config);
        let router = Router::new().route(
            "/mcp",
            post(move |request| transport::forward(service.clone(), request)),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let address = listener.local_addr().expect("address");
        let task = ServerTask(tokio::spawn(server::serve(
            listener,
            router,
            shutdown.clone(),
            grace,
        )));
        Self {
            address,
            shutdown,
            task,
            entered,
            release,
            dropped,
        }
    }
    fn request(&self) -> tokio::task::JoinHandle<Result<reqwest::Response, reqwest::Error>> {
        let address = self.address;
        tokio::spawn(async move {
            reqwest::Client::new().post(format!("http://{address}/mcp"))
                .header("host", "localhost")
                .header("accept", "application/json, text/event-stream")
                .header("mcp-protocol-version", "2026-07-28")
                .header("mcp-method", "tools/call")
                .header("mcp-name", "extract")
                .json(&serde_json::json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params": {"name":"extract", "arguments":{"content":"Alice met Bob."}, "_meta": {"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"shutdown-test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}}}}))
                .send().await
        })
    }
}

#[tokio::test]
async fn mcp_call_completes_during_shutdown_grace() {
    let mut fixture = Fixture::start(Duration::from_secs(2)).await;
    let mut request = fixture.request();
    tokio::time::timeout(Duration::from_secs(5), &mut fixture.entered)
        .await
        .expect("call starts")
        .expect("entered signal");
    fixture.shutdown.cancel();
    // Absence of an early cancellation response is the timed contract under test.
    assert!(
        tokio::time::timeout(Duration::from_millis(100), &mut request)
            .await
            .is_err(),
        "MCP call must remain active during grace"
    );
    fixture.release.send(()).expect("tool still active");
    let response = tokio::time::timeout(Duration::from_secs(5), request)
        .await
        .expect("call bounded")
        .expect("client task")
        .expect("HTTP response");
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    assert!(response.text().await.expect("MCP body").contains("result"));
    tokio::time::timeout(Duration::from_secs(5), &mut fixture.task.0)
        .await
        .expect("server bounded")
        .expect("server task")
        .expect("graceful drain");
    fixture.dropped.try_recv().expect("tool ownership released");
}

#[tokio::test]
async fn shutdown_deadline_cancels_the_running_mcp_tool_and_releases_its_resources() {
    let mut fixture = Fixture::start(Duration::from_millis(100)).await;
    let mut request = fixture.request();
    tokio::time::timeout(Duration::from_secs(5), &mut fixture.entered)
        .await
        .expect("call starts")
        .expect("entered signal");
    fixture.shutdown.cancel();
    let result = tokio::time::timeout(Duration::from_secs(5), &mut fixture.task.0)
        .await
        .expect("server deadline bounded")
        .expect("server task");
    assert_eq!(
        result
            .expect_err("unfinished call reaches grace deadline")
            .kind(),
        std::io::ErrorKind::TimedOut
    );
    fixture
        .dropped
        .try_recv()
        .expect("tool resource released before serve returned");
    assert!(
        fixture.release.send(()).is_err(),
        "tool future was dropped rather than left running"
    );
    let response = tokio::time::timeout(Duration::from_secs(5), &mut request)
        .await
        .expect("HTTP client unblocked")
        .expect("client task");
    assert!(
        response.is_err()
            || response.expect("HTTP response").status()
                == reqwest::StatusCode::SERVICE_UNAVAILABLE
    );
}

/// A transport-owned detached operation can outlive a completed response.
/// Successful Axum drain still has to stop and join that tracked ownership.
#[tokio::test]
async fn successful_http_drain_releases_detached_request_work_before_returning() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let address = listener.local_addr().expect("address");
    let shutdown = CancellationToken::new();
    let (entered_tx, entered_rx) = oneshot::channel();
    let (dropped_tx, mut dropped_rx) = oneshot::channel();
    let control = Arc::new(Mutex::new(Some((entered_tx, dropped_tx))));
    let router = Router::new().route(
        "/work",
        post(move |request: axum::extract::Request| {
            let control = control.clone();
            async move {
                let work = request
                    .extensions()
                    .get::<crate::http::server::RequestWork>()
                    .expect("production server injects tracked ownership")
                    .clone();
                let (entered, dropped) = control
                    .lock()
                    .expect("control lock")
                    .take()
                    .expect("one request");
                tokio::spawn(async move {
                    let _notice = DropNotice(Some(dropped));
                    let _ = entered.send(());
                    work.cancelled().await;
                });
                "completed"
            }
        }),
    );
    let mut task = ServerTask(tokio::spawn(server::serve(
        listener,
        router,
        shutdown.clone(),
        Duration::from_secs(2),
    )));
    let response = reqwest::Client::new()
        .post(format!("http://{address}/work"))
        .send()
        .await
        .expect("response")
        .text()
        .await
        .expect("body");
    assert_eq!(response, "completed");
    tokio::time::timeout(Duration::from_secs(5), entered_rx)
        .await
        .expect("work starts")
        .expect("entered signal");
    shutdown.cancel();
    tokio::time::timeout(Duration::from_secs(5), &mut task.0)
        .await
        .expect("drain bounded")
        .expect("server task")
        .expect("successful drain result preserved");
    dropped_rx
        .try_recv()
        .expect("detached request work released before successful serve return");
}
