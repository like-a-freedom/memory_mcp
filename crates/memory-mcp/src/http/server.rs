//! HTTP server bind + serve loop.

use axum::serve as axum_serve;

use std::time::Duration;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

mod request_lifetime;
pub(crate) use request_lifetime::RequestWork;
pub mod startup;

/// Serve a bound listener until shutdown, allowing active requests to drain.
///
/// # Errors
/// Returns an I/O error if the server fails or the shutdown drain expires.
pub async fn serve(
    listener: TcpListener,
    router: axum::Router,
    token: CancellationToken,
    grace: Duration,
) -> std::io::Result<()> {
    let lifetime = request_lifetime::RequestLifetime::new();
    let router = lifetime.wrap(router);
    let drain = token.clone();
    let serving = axum_serve(
        listener,
        router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async move { token.cancelled().await });

    // Race the serve loop against the drain deadline, but arm the
    // deadline only once the shutdown signal has actually fired.
    let shutdown_armed = async move {
        drain.cancelled().await;
        tokio::time::sleep(grace).await;
    };
    tokio::select! {
        result = serving => {
            lifetime.cancel_and_wait().await;
            result
        },
        _ = shutdown_armed => {
            lifetime.cancel_and_wait().await;
            Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "HTTP graceful shutdown exceeded configured deadline",
            ))
        },
    }
}
