#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

use std::convert::Infallible;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::{Router, routing::get};
use http_body::Frame;
use memory_mcp::http::server;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpSocket};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

struct BackpressuredBody {
    frame: Option<Bytes>,
    started: Option<oneshot::Sender<()>>,
    dropped: Option<oneshot::Sender<()>>,
    polls: Arc<AtomicUsize>,
}

impl http_body::Body for BackpressuredBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        self.polls.fetch_add(1, Ordering::Relaxed);
        if let Some(frame) = self.frame.take() {
            let _ = self.started.take().expect("first frame").send(());
            Poll::Ready(Some(Ok(Frame::data(frame))))
        } else {
            Poll::Pending
        }
    }
}

impl Drop for BackpressuredBody {
    fn drop(&mut self) {
        if let Some(dropped) = self.dropped.take() {
            let _ = dropped.send(());
        }
    }
}

struct AbortOnDrop(tokio::task::AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn shutdown_releases_body_while_tcp_client_backpressure_prevents_polling() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address = listener.local_addr().expect("address");
    let shutdown = CancellationToken::new();
    let (started_tx, started_rx) = oneshot::channel();
    let (dropped_tx, mut dropped_rx) = oneshot::channel();
    let polls = Arc::new(AtomicUsize::new(0));
    let body = Arc::new(Mutex::new(Some(BackpressuredBody {
        // Far larger than the TCP receive window and Hyper's write buffer.
        frame: Some(Bytes::from(vec![0; 32 * 1024 * 1024])),
        started: Some(started_tx),
        dropped: Some(dropped_tx),
        polls: polls.clone(),
    })));
    let router = Router::new().route(
        "/stream",
        get(move || {
            let body = body.clone();
            async move { Body::new(body.lock().expect("lock").take().expect("one request")) }
        }),
    );
    let mut server_task = tokio::spawn(server::serve(
        listener,
        router,
        shutdown.clone(),
        Duration::from_millis(50),
    ));
    let _abort_server = AbortOnDrop(server_task.abort_handle());
    let socket = TcpSocket::new_v4().expect("client socket");
    socket.set_recv_buffer_size(1024).expect("receive buffer");
    let mut client = tokio::time::timeout(Duration::from_secs(5), socket.connect(address))
        .await
        .expect("connect bounded")
        .expect("connect");
    tokio::time::timeout(
        Duration::from_secs(5),
        client.write_all(b"GET /stream HTTP/1.1\r\nHost: localhost\r\n\r\n"),
    )
    .await
    .expect("request bounded")
    .expect("request");
    // Keep this actual TCP peer open without reading any response bytes.
    // On this single-thread runtime, Hyper yields after trying to write the
    // oversized frame, before the first-frame signal wakes the test.
    tokio::time::timeout(Duration::from_secs(5), started_rx)
        .await
        .expect("body starts bounded")
        .expect("first frame produced");
    tokio::time::timeout(Duration::from_secs(5), client.readable())
        .await
        .expect("response reaches TCP peer bounded")
        .expect("response reaches TCP peer");

    shutdown.cancel();
    let result = tokio::time::timeout(Duration::from_secs(5), &mut server_task)
        .await
        .expect("serve bounded")
        .expect("server task");

    assert_eq!(
        result.expect_err("drain deadline exceeded").kind(),
        std::io::ErrorKind::TimedOut
    );
    assert_eq!(
        polls.load(Ordering::Relaxed),
        1,
        "TCP backpressure must prevent a second body poll"
    );
    dropped_rx
        .try_recv()
        .expect("body released before serve returned while client remains open");
    drop(client);
}
