#![cfg(feature = "streamable-http")]

use axum::{Router, routing::get};
use memory_mcp::http::server;
use std::time::Duration;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

/// Abort the spawned server on assertion failure as well as on normal teardown.
struct ServerTask(tokio::task::JoinHandle<std::io::Result<()>>);

impl Drop for ServerTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn wait_for_http(address: std::net::SocketAddr) {
    tokio::time::timeout(Duration::from_secs(5), async move {
        let client = reqwest::Client::new();
        loop {
            if client
                .get(format!("http://{address}/healthz"))
                .send()
                .await
                .is_ok()
            {
                return;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("HTTP startup is bounded");
}

#[tokio::test]
async fn server_serves_requests_after_grace_without_a_shutdown_signal() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let address = listener.local_addr().expect("address");
    let shutdown = CancellationToken::new();
    let router = Router::new().route("/healthz", get(|| async { "alive" }));
    let mut task = ServerTask(tokio::spawn(server::serve(
        listener,
        router,
        shutdown.clone(),
        Duration::from_millis(25),
    )));
    wait_for_http(address).await;

    // Startup is established above; elapsed time here is the contract under test.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let body = reqwest::get(format!("http://{address}/healthz"))
        .await
        .expect("server remains available after grace")
        .text()
        .await
        .expect("complete response");
    assert_eq!(body, "alive");

    shutdown.cancel();
    tokio::time::timeout(Duration::from_secs(5), &mut task.0)
        .await
        .expect("shutdown is bounded")
        .expect("server task")
        .expect("empty drain succeeds");
}

#[tokio::test]
async fn shutdown_allows_an_active_handler_to_finish_within_grace() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let address = listener.local_addr().expect("address");
    let shutdown = CancellationToken::new();
    let (entered_tx, entered_rx) = oneshot::channel();
    let (release_tx, release_rx) = oneshot::channel();
    let state = std::sync::Arc::new(std::sync::Mutex::new(Some((entered_tx, release_rx))));
    let router = Router::new()
        .route("/healthz", get(|| async { "ready" }))
        .route(
            "/held",
            get(move || {
                let state = state.clone();
                async move {
                    let (entered, release) =
                        state.lock().expect("lock").take().expect("one request");
                    let _ = entered.send(());
                    release.await.expect("test releases handler");
                    "completed"
                }
            }),
        );
    let mut task = ServerTask(tokio::spawn(server::serve(
        listener,
        router,
        shutdown.clone(),
        Duration::from_secs(5),
    )));
    wait_for_http(address).await;
    let client = tokio::spawn(async move {
        reqwest::get(format!("http://{address}/held"))
            .await
            .expect("held response")
            .text()
            .await
            .expect("body")
    });
    tokio::time::timeout(Duration::from_secs(5), entered_rx)
        .await
        .expect("handler enters")
        .expect("entered signal");

    shutdown.cancel();
    release_tx
        .send(())
        .expect("handler is still awaiting release");
    let body = tokio::time::timeout(Duration::from_secs(5), client)
        .await
        .expect("request finishes")
        .expect("client task");
    assert_eq!(body, "completed");
    tokio::time::timeout(Duration::from_secs(5), &mut task.0)
        .await
        .expect("drain bounded")
        .expect("server task")
        .expect("graceful drain succeeds");
}

#[tokio::test]
async fn precancelled_shutdown_closes_the_listener() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let address = listener.local_addr().expect("address");
    let shutdown = CancellationToken::new();
    shutdown.cancel();
    tokio::time::timeout(
        Duration::from_secs(5),
        server::serve(listener, Router::new(), shutdown, Duration::from_secs(5)),
    )
    .await
    .expect("pre-cancelled serve is bounded")
    .expect("empty drain succeeds");
    let rebound = tokio::net::TcpListener::bind(address)
        .await
        .expect("listener released");
    drop(rebound);
}
