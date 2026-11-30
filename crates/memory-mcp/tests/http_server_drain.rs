#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

use axum::{Router, routing::get};
use memory_mcp::http::server;
use std::time::Duration;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

struct DropNotice(Option<oneshot::Sender<()>>);
impl Drop for DropNotice {
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(());
        }
    }
}

#[tokio::test]
async fn shutdown_deadline_cancels_a_pending_http_handler() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let address = listener.local_addr().expect("address");
    let shutdown = CancellationToken::new();
    let (entered_tx, entered_rx) = oneshot::channel();
    let (dropped_tx, mut dropped_rx) = oneshot::channel();
    let state = std::sync::Arc::new(std::sync::Mutex::new(Some((entered_tx, dropped_tx))));
    let router = Router::new().route(
        "/held",
        get(move || {
            let state = state.clone();
            async move {
                let (entered, dropped) = state.lock().expect("lock").take().expect("one request");
                let _notice = DropNotice(Some(dropped));
                let _ = entered.send(());
                std::future::pending::<()>().await;
                "unreachable"
            }
        }),
    );
    let server_task = tokio::spawn(server::serve(
        listener,
        router,
        shutdown.clone(),
        Duration::from_millis(50),
    ));
    let client = tokio::spawn(async move {
        let client = reqwest::Client::new();
        loop {
            match client.get(format!("http://{address}/held")).send().await {
                Ok(_) => break,
                Err(_) => tokio::task::yield_now().await,
            }
        }
    });
    tokio::time::timeout(Duration::from_secs(5), entered_rx)
        .await
        .expect("request enters")
        .expect("handler started");
    shutdown.cancel();
    let result = tokio::time::timeout(Duration::from_secs(5), server_task)
        .await
        .expect("serve bounded")
        .expect("server task");
    assert_eq!(
        result.expect_err("deadline exceeded").kind(),
        std::io::ErrorKind::TimedOut
    );
    dropped_rx
        .try_recv()
        .expect("handler cancelled before serve returned");
    client.abort();
}

struct PendingBody(Option<oneshot::Sender<()>>);
impl Drop for PendingBody {
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(());
        }
    }
}
impl http_body::Body for PendingBody {
    type Data = axum::body::Bytes;
    type Error = std::convert::Infallible;
    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        std::task::Poll::Pending
    }
}

#[tokio::test]
async fn shutdown_deadline_releases_a_pending_response_body() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let address = listener.local_addr().expect("address");
    let shutdown = CancellationToken::new();
    let (dropped_tx, mut dropped_rx) = oneshot::channel();
    let state = std::sync::Arc::new(std::sync::Mutex::new(Some(dropped_tx)));
    let router = Router::new().route(
        "/body",
        get(move || {
            let state = state.clone();
            async move { axum::body::Body::new(PendingBody(state.lock().expect("lock").take())) }
        }),
    );
    let server_task = tokio::spawn(server::serve(
        listener,
        router,
        shutdown.clone(),
        Duration::from_millis(50),
    ));
    let response = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(response) = reqwest::get(format!("http://{address}/body")).await {
                break response;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("response headers arrive");
    shutdown.cancel();
    let result = tokio::time::timeout(Duration::from_secs(5), server_task)
        .await
        .expect("serve bounded")
        .expect("join");
    assert_eq!(
        result.expect_err("deadline exceeded").kind(),
        std::io::ErrorKind::TimedOut
    );
    dropped_rx
        .try_recv()
        .expect("body released before serve returned");
    drop(response);
}
