//! Forced cancellation of request futures and response bodies after HTTP drain.

use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use http_body::{Body as HttpBody, Frame, SizeHint};
use tokio_util::sync::CancellationToken;
use tokio_util::task::{TaskTracker, task_tracker::TaskTrackerToken};

/// Ownership carried into rmcp's detached handler task via HTTP request parts.
#[derive(Clone)]
pub(crate) struct RequestWork {
    force: CancellationToken,
    _owner: Arc<TaskTrackerToken>,
}

impl RequestWork {
    pub(crate) async fn cancelled(&self) {
        self.force.cancelled().await;
    }
}

#[derive(Clone)]
pub(super) struct RequestLifetime {
    force: CancellationToken,
    owners: TaskTracker,
}

impl RequestLifetime {
    pub(super) fn new() -> Self {
        Self {
            force: CancellationToken::new(),
            owners: TaskTracker::new(),
        }
    }

    pub(super) fn wrap(&self, router: axum::Router) -> axum::Router {
        router.layer(axum::middleware::from_fn_with_state(self.clone(), run))
    }

    /// Stop request work and wait until its futures and bodies have released ownership.
    pub(super) async fn cancel_and_wait(&self) {
        self.owners.close();
        self.force.cancel();
        self.owners.wait().await;
    }
}

async fn run(
    State(lifetime): State<RequestLifetime>,
    mut request: Request,
    next: Next,
) -> Response {
    let _owner = lifetime.owners.token();
    request.extensions_mut().insert(RequestWork {
        force: lifetime.force.clone(),
        _owner: Arc::new(lifetime.owners.token()),
    });
    let response = tokio::select! {
        biased;
        _ = lifetime.force.cancelled() => return axum::http::StatusCode::SERVICE_UNAVAILABLE.into_response(),
        response = next.run(request) => response,
    };
    let (parts, body) = response.into_parts();
    let shared = Arc::new(Mutex::new(BodyState {
        body: Some(body),
        waker: None,
    }));
    let done = CancellationToken::new();
    let watch_body = shared.clone();
    let watch_done = done.clone();
    lifetime.owners.spawn(async move {
        tokio::select! {
            biased;
            _ = lifetime.force.cancelled() => {
                let (body, waker) = {
                    let mut state = watch_body.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    (state.body.take(), state.waker.take())
                };
                // Release request-owned resources even when the client is not reading.
                drop(body);
                if let Some(waker) = waker { waker.wake(); }
            }
            _ = watch_done.cancelled() => {}
        }
    });
    Response::from_parts(parts, Body::new(CancellableBody { shared, done }))
}

struct BodyState {
    body: Option<Body>,
    waker: Option<Waker>,
}

struct CancellableBody {
    shared: Arc<Mutex<BodyState>>,
    done: CancellationToken,
}

impl Drop for CancellableBody {
    fn drop(&mut self) {
        let body = self
            .shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .body
            .take();
        drop(body);
        self.done.cancel();
    }
}

impl HttpBody for CancellableBody {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        let (result, released) = {
            let mut state = self
                .shared
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.waker = Some(cx.waker().clone());
            let Some(body) = state.body.as_mut() else {
                return Poll::Ready(None);
            };
            let result = Pin::new(body).poll_frame(cx);
            let finished = matches!(result, Poll::Ready(None | Some(Err(_))));
            let released = if finished { state.body.take() } else { None };
            (result, released)
        };
        if released.is_some() {
            drop(released);
            self.done.cancel();
        }
        result
    }

    fn is_end_stream(&self) -> bool {
        self.shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .body
            .as_ref()
            .is_none_or(HttpBody::is_end_stream)
    }

    fn size_hint(&self) -> SizeHint {
        self.shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .body
            .as_ref()
            .map_or_else(|| SizeHint::with_exact(0), HttpBody::size_hint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::oneshot;
    use tower_service::Service;

    struct HeldBody(Option<oneshot::Sender<()>>);
    impl Drop for HeldBody {
        fn drop(&mut self) {
            if let Some(sender) = self.0.take() {
                let _ = sender.send(());
            }
        }
    }
    impl HttpBody for HeldBody {
        type Data = Bytes;
        type Error = std::convert::Infallible;
        fn poll_frame(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
        ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
            panic!("the consumer deliberately never polls this body")
        }
    }

    #[tokio::test]
    async fn forced_shutdown_releases_body_without_consumer_polling() {
        let lifetime = RequestLifetime::new();
        let (released_tx, mut released_rx) = oneshot::channel();
        let source = Arc::new(Mutex::new(Some(released_tx)));
        let mut router = lifetime.wrap(axum::Router::new().route(
            "/",
            axum::routing::get(move || {
                let source = source.clone();
                async move { Body::new(HeldBody(source.lock().expect("lock").take())) }
            }),
        ));
        let response = router
            .call(Request::new(Body::empty()))
            .await
            .expect("response");
        tokio::time::timeout(
            std::time::Duration::from_secs(1),
            lifetime.cancel_and_wait(),
        )
        .await
        .expect("cancellation bounded");
        released_rx
            .try_recv()
            .expect("body owner released while response still held");
        drop(response);
    }
}
