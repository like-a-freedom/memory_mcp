//! Compatibility framing for the revision that supported JSON-RPC batches.
//! Each member still traverses the ordinary single-request middleware stack.
use axum::body::{Body, to_bytes};
use axum::http::{StatusCode, header, request::Parts};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use serde_json::{Value, json};

use super::{plain_error, request_error, validate_collected};

/// Bound dispatches independently of the byte limit (tiny notifications can
/// otherwise multiply authentication/database work). Dispatch is sequential.
const MAX_MEMBERS: usize = 64;
/// Reply size is independent of upload policy: a tiny tools/list request can
/// legitimately return a much larger catalog. Only one reply is buffered.
const MAX_MEMBER_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

pub(super) async fn legacy_batch(
    parts: Parts,
    members: Vec<Value>,
    next: Next,
    state: std::sync::Arc<crate::http::HttpState>,
    reservation: super::PreflightReservation,
) -> Response {
    let budget =
        crate::platform::request_budget::remaining().unwrap_or(state.config.request_deadline);
    let deadline_at = std::time::Instant::now() + budget;
    let headers = &parts.headers;
    if headers.get_all("mcp-protocol-version").iter().count() > 1
        || headers
            .get("mcp-protocol-version")
            .is_some_and(|version| version != "2025-03-26")
        || members.iter().any(|member| {
            member
                .pointer("/params/_meta/io.modelcontextprotocol~1protocolVersion")
                .is_some()
                || (member.get("method").and_then(Value::as_str) == Some("initialize")
                    && member
                        .pointer("/params/protocolVersion")
                        .and_then(Value::as_str)
                        != Some("2025-03-26"))
        })
    {
        return request_error(
            &Value::Null,
            headers,
            -32600,
            "batches require protocol 2025-03-26",
        );
    }
    if members.is_empty() {
        return request_error(&Value::Null, headers, -32600, "batch must not be empty");
    }
    if members.len() > MAX_MEMBERS {
        return plain_error(StatusCode::PAYLOAD_TOO_LARGE, "too many batch members");
    }

    if members
        .iter()
        .all(|member| member.get("result").is_some() || member.get("error").is_some())
    {
        return request_error(
            &Value::Null,
            headers,
            -32600,
            "JSON-RPC responses are not accepted over MCP POST",
        );
    }
    // Authenticate before committing SSE headers, including when malformed
    // members precede the first ordinary request. Every member reauthenticates.
    let mut envelope = axum::extract::Request::from_parts(parts, Body::empty());
    if let Err(response) = super::super::auth::authenticate_request(&state, &mut envelope).await {
        return response;
    }
    let (parts, _) = envelope.into_parts();
    let notifications_only = members.iter().all(is_notification);
    let mut batch = BatchState {
        parts,
        members: members.into_iter(),
        next,
        deadline_at,
        _reservation: reservation,
    };
    // Notification-only batches must be fully accepted before returning 202.
    // For request batches, consume only the first reply before starting SSE.
    while let Some((member, response)) = batch.dispatch_next().await {
        if notifications_only && !response.status().is_success() {
            return response;
        }
        if let Some(first) = encode_response(member, response).await {
            let body = Body::new(BatchBody {
                first: Some(first),
                state: Some(batch),
                pending: None,
            });
            let remaining = deadline_at.saturating_duration_since(std::time::Instant::now());
            return (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "text/event-stream")],
                Body::new(crate::http::validation::DeadlineBody::new(
                    body,
                    Some(remaining),
                )),
            )
                .into_response();
        }
    }
    StatusCode::ACCEPTED.into_response()
}

struct BatchState {
    parts: Parts,
    members: std::vec::IntoIter<Value>,
    next: Next,
    deadline_at: std::time::Instant,
    // Keep input capacity charged until the response ends or is dropped.
    _reservation: super::PreflightReservation,
}

impl BatchState {
    async fn dispatch_next(&mut self) -> Option<(Value, Response)> {
        let member = self.members.next()?;
        // Value serialization is infallible, but still handle encoding failure.
        let response = match serde_json::to_vec(&member) {
            Ok(bytes) => {
                let mut parts = self.parts.clone();
                parts.headers.remove(header::CONTENT_LENGTH);
                // Legacy batches cannot open a modern subscription stream.
                validate_collected(parts, Bytes::from(bytes), self.next.clone(), false).await
            }
            Err(_) => plain_error(StatusCode::INTERNAL_SERVER_ERROR, "batch encoding failed"),
        };
        Some((member, response))
    }

    async fn next_reply(mut self) -> (Option<Bytes>, Self) {
        crate::platform::request_budget::scope(self.deadline_at, async move {
            while let Some((member, response)) = self.dispatch_next().await {
                if let Some(bytes) = encode_response(member, response).await {
                    return (Some(bytes), self);
                }
            }
            (None, self)
        })
        .await
    }
}

type PendingReply =
    std::pin::Pin<Box<dyn std::future::Future<Output = (Option<Bytes>, BatchState)> + Send>>;

/// One response at a time: do not dispatch another member until the consumer
/// polls again. Dropping the HTTP body drops pending dispatch and reservations.
struct BatchBody {
    first: Option<Bytes>,
    state: Option<BatchState>,
    pending: Option<PendingReply>,
}

impl http_body::Body for BatchBody {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Bytes>, Self::Error>>> {
        if let Some(first) = self.first.take() {
            return std::task::Poll::Ready(Some(Ok(http_body::Frame::data(first))));
        }
        if self.pending.is_none() {
            let Some(state) = self.state.take() else {
                return std::task::Poll::Ready(None);
            };
            self.pending = Some(Box::pin(state.next_reply()));
        }
        let Some(pending) = self.pending.as_mut() else {
            return std::task::Poll::Ready(None);
        };
        match pending.as_mut().poll(cx) {
            std::task::Poll::Pending => std::task::Poll::Pending,
            std::task::Poll::Ready((bytes, state)) => {
                self.pending = None;
                if let Some(bytes) = bytes {
                    self.state = Some(state);
                    std::task::Poll::Ready(Some(Ok(http_body::Frame::data(bytes))))
                } else {
                    std::task::Poll::Ready(None)
                }
            }
        }
    }
}

async fn encode_response(member: Value, response: Response) -> Option<Bytes> {
    let notification = is_notification(&member);
    let id = member.get("id").cloned().unwrap_or(Value::Null);
    let status = response.status();
    let is_sse = response
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|value| value == "text/event-stream");
    let bytes = to_bytes(response.into_body(), MAX_MEMBER_RESPONSE_BYTES).await;
    if notification {
        return None;
    }
    let mut output = Vec::new();
    match bytes {
        Ok(bytes) if status == StatusCode::ACCEPTED && bytes.is_empty() => return None,
        Ok(bytes) if is_sse => {
            output.extend_from_slice(&bytes);
            output.extend_from_slice(b"\n\n");
        }
        Ok(bytes)
            if serde_json::from_slice::<Value>(&bytes)
                .is_ok_and(|value| value.get("jsonrpc").is_some()) =>
        {
            output.extend_from_slice(b"event: message\ndata: ");
            output.extend_from_slice(&bytes);
            output.extend_from_slice(b"\n\n");
        }
        Ok(_) => append_error(&mut output, id, "batch member refused", status),
        Err(error) => {
            use std::error::Error;
            if error
                .source()
                .is_some_and(|source| source.is::<http_body_util::LengthLimitError>())
            {
                append_error(
                    &mut output,
                    id,
                    "batch member response exceeded its limit",
                    StatusCode::PAYLOAD_TOO_LARGE,
                );
            } else {
                append_error(
                    &mut output,
                    id,
                    "batch member response could not be read",
                    StatusCode::BAD_GATEWAY,
                );
            }
        }
    }
    Some(Bytes::from(output))
}

fn is_notification(member: &Value) -> bool {
    member.get("jsonrpc").and_then(Value::as_str) == Some("2.0")
        && member.get("method").is_some_and(Value::is_string)
        && member.get("id").is_none()
        && member.get("result").is_none()
        && member.get("error").is_none()
}

fn append_error(output: &mut Vec<u8>, id: Value, message: &str, status: StatusCode) {
    let error = json!({"jsonrpc":"2.0", "id":id, "error":{
        "code":-32000, "message":message, "data":{"httpStatus":status.as_u16()}
    }});
    output.extend_from_slice(b"event: message\ndata: ");
    output.extend_from_slice(error.to_string().as_bytes());
    output.extend_from_slice(b"\n\n");
}
