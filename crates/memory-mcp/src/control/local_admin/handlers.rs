//! Local admin HTTP handlers.
//!
//! Implements spec §8 exactly: pre-auth and session routes under
//! `/api/v1/auth/local/*`, `/api/v1/auth/config` and
//! `/api/v1/admin/*`.
//!
//! Every handler obeys the same transport contract:
//!
//! * the direct socket peer must be present (fail closed otherwise);
//! * every state-changing request carries an exact allowed `Origin`;
//! * public POSTs carry a pre-auth CSRF token, authenticated mutations
//!   carry a session CSRF token;
//! * bodies are bounded at 16 KiB and must be `application/json`;
//! * response bodies never echo storage errors, hashes or secrets;
//! * auth/session/client/key payloads are `Cache-Control: no-store`.

use axum::body::Body;
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use std::sync::Arc;

use super::{
    LocalAdminExtension, RECENT_AUTH_WINDOW_SECONDS, REQUEST_ID_HEADER, auth_context_from_parts,
    csrf,
};
use crate::http::HttpState;
use crate::service::local_admin::auth::LocalAdminService;
use crate::service::local_admin::client::ClientAdminService;
use crate::service::local_admin::contracts::{
    AdminPrincipal, AuthAttemptContext, LocalAdminError, RequestContext,
};

mod auth;
mod clients;
pub use auth::{
    ChallengePasswordRequest, ChallengeRequest, ChallengeResponse, LoginRequest, ReauthRequest,
    activate, auth_config, inspect_challenge, login, logout, preauth_csrf, reauth, reset, session,
};
pub use clients::{
    CreateClientRequest, InviteIdentityRequest, InviteIdentityResponse, IssueKeyRequest,
    IssuedKeyResponse, PageQuery, SetStateRequest, create_client, get_client,
    invite_client_identity, issue_key, list_clients, list_keys, resume_client, revoke_key,
    suspend_client,
};

const MAX_BODY_BYTES: usize = 16 * 1024; // 16KiB

/// Pre-auth cookie lifetime. Kept in step with `csrf::PREAUTH_TTL_SECONDS`.
const PREAUTH_COOKIE_MAX_AGE: i64 = csrf::PREAUTH_TTL_SECONDS;

// ─── Response plumbing ────────────────────────────────────

/// HTTP error response body.
#[derive(Serialize)]
struct ErrorBody {
    error: ErrorDetail,
    correlation_id: String,
}

#[derive(Serialize)]
struct ErrorDetail {
    code: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    key_id: Option<String>,
}

/// A local-admin rejection that renders the spec §8 error envelope.
/// A rejection that has already been classified against the spec §8 table.
///
/// Guards return this rather than a whole `Response` so the error arm stays
/// small enough to pass by value (`clippy::result_large_err`) while still
/// carrying everything the renderer needs. It is also the extractor
/// (`RequireAdmin`) rejection type, so handler errors and extractor errors are
/// rendered by exactly one table.
pub struct Rejection {
    status: StatusCode,
    code: &'static str,
    message: String,
    key_id: Option<String>,
    /// `Retry-After` in seconds, emitted only on `429`.
    retry_after_seconds: Option<u32>,
    /// The request's id, so the envelope's `correlation_id`, the
    /// `x-request-id` header and the audit `RequestContext` name one value.
    request_id: Option<uuid::Uuid>,
}

impl Rejection {
    /// A rejection whose body omits `key_id`.
    fn new(status: StatusCode, code: &'static str, message: &str) -> Self {
        Self {
            status,
            code,
            message: message.to_string(),
            key_id: None,
            retry_after_seconds: None,
            request_id: None,
        }
    }

    /// A rejection whose body carries the offending key id.
    fn with_key_id(status: StatusCode, code: &'static str, message: &str, key_id: String) -> Self {
        Self {
            status,
            code,
            message: message.to_string(),
            key_id: Some(key_id),
            retry_after_seconds: None,
            request_id: None,
        }
    }

    /// A `429` that also tells the caller when to retry. Spec §7 requires
    /// the header, not only a sentence in the body.
    fn throttled(retry_after_seconds: u32) -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            code: "throttled",
            message: format!("retry after {retry_after_seconds}s"),
            key_id: None,
            retry_after_seconds: Some(retry_after_seconds),
            request_id: None,
        }
    }

    /// Stamp the request's id (minted once per request by
    /// [`super::attach_request_id`]) before rendering.
    ///
    /// Reads the deployment-wide [`crate::http::logging::RequestId`] rather
    /// than a second request-id type of this module's own: two extensions
    /// holding the same value under different types is how a reader ends up
    /// asking for one that nothing inserts, which axum answers by refusing
    /// the extractor.
    pub(crate) fn at(mut self, parts: &Parts) -> Self {
        self.request_id = parts
            .extensions
            .get::<crate::http::logging::RequestId>()
            .map(crate::http::logging::RequestId::as_uuid);
        self
    }
}

impl IntoResponse for Rejection {
    fn into_response(self) -> Response {
        error_response_with_key(
            self.status,
            self.code,
            &self.message,
            self.key_id,
            self.retry_after_seconds,
            self.request_id,
        )
    }
}

impl From<LocalAdminError> for Rejection {
    fn from(error: LocalAdminError) -> Self {
        map_error(error)
    }
}

/// The single renderer of the spec §8 error envelope: every rejected
/// local-admin request funnels through here. Spec §8 also requires a
/// server-generated request id, emitted both as the `x-request-id`
/// response header and as `correlation_id` in the body; when the request
/// already carries one (minted by `attach_request_id`), the same value is
/// used in both places and in the audit trail.
fn error_response_with_key(
    status: StatusCode,
    code: &'static str,
    message: &str,
    key_id: Option<String>,
    retry_after_seconds: Option<u32>,
    request_id: Option<uuid::Uuid>,
) -> Response {
    let request_id = request_id.unwrap_or_else(uuid::Uuid::new_v4).to_string();
    let body = ErrorBody {
        error: ErrorDetail {
            code,
            message: message.to_string(),
            key_id,
        },
        correlation_id: request_id.clone(),
    };
    let mut response = (
        status,
        [
            (axum::http::header::CONTENT_TYPE, "application/json"),
            (axum::http::header::CACHE_CONTROL, "no-store"),
        ],
        serde_json::to_string(&body).unwrap_or_default(),
    )
        .into_response();
    if let Ok(value) = axum::http::HeaderValue::from_str(&request_id) {
        response.headers_mut().insert(REQUEST_ID_HEADER, value);
    }
    if let Some(seconds) = retry_after_seconds
        && let Ok(value) = axum::http::HeaderValue::from_str(&seconds.to_string())
    {
        response
            .headers_mut()
            .insert(axum::http::header::RETRY_AFTER, value);
    }
    response
}

/// Map a domain error onto the spec §8 status/body table. Underlying
/// storage errors are never rendered.
pub fn map_error(e: LocalAdminError) -> Rejection {
    match e {
        LocalAdminError::InvalidInput(msg) => {
            Rejection::new(StatusCode::BAD_REQUEST, "bad_request", &msg)
        }
        LocalAdminError::InvalidCredentials => Rejection::new(
            StatusCode::UNAUTHORIZED,
            "invalid_credentials",
            "invalid credentials",
        ),
        LocalAdminError::InvalidChallenge => Rejection::new(
            StatusCode::BAD_REQUEST,
            "invalid_challenge",
            "the code is invalid, expired or already used",
        ),
        LocalAdminError::Unauthenticated => Rejection::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "administrator session required",
        ),
        LocalAdminError::Forbidden => {
            Rejection::new(StatusCode::FORBIDDEN, "forbidden", "request rejected")
        }
        LocalAdminError::ReauthRequired => Rejection::new(
            StatusCode::FORBIDDEN,
            "reauth_required",
            "recent authentication required",
        ),
        LocalAdminError::NotFound => {
            Rejection::new(StatusCode::NOT_FOUND, "not_found", "not found")
        }
        LocalAdminError::StateConflict => Rejection::new(
            StatusCode::CONFLICT,
            "conflict",
            "the client is not in a state that allows this operation",
        ),
        LocalAdminError::VersionConflict => Rejection::new(
            StatusCode::CONFLICT,
            "conflict",
            "the client changed; refresh and retry",
        ),
        LocalAdminError::IdempotencyConflict => Rejection::new(
            StatusCode::CONFLICT,
            "idempotency_conflict",
            "a different request already used this idempotency key",
        ),
        LocalAdminError::KeyCap => Rejection::new(
            StatusCode::CONFLICT,
            "key_cap_reached",
            "the client has reached its active key limit",
        ),
        LocalAdminError::SecretAlreadyIssued { key_id } => Rejection::with_key_id(
            StatusCode::CONFLICT,
            "secret_already_issued",
            "this key was already created; the secret cannot be shown again",
            key_id,
        ),
        LocalAdminError::Throttled {
            retry_after_seconds,
        } => Rejection::throttled(retry_after_seconds),
        LocalAdminError::Unavailable | LocalAdminError::Infrastructure(_) => Rejection::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "temporarily_unavailable",
            "temporarily unavailable",
        ),
    }
}

/// Add `Cache-Control: no-store` to a successful response.
fn no_store(mut response: Response) -> Response {
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

fn json_response<T: Serialize>(status: StatusCode, value: &T) -> Response {
    match serde_json::to_string(value) {
        Ok(body) => (
            status,
            [
                (axum::http::header::CONTENT_TYPE, "application/json"),
                (axum::http::header::CACHE_CONTROL, "no-store"),
            ],
            body,
        )
            .into_response(),
        // No reachable value of these DTOs fails to serialize. If one ever
        // did, fail closed with the sanitized outage answer instead of a
        // success status carrying an empty body.
        Err(_) => error_response_with_key(
            StatusCode::SERVICE_UNAVAILABLE,
            "temporarily_unavailable",
            "temporarily unavailable",
            None,
            None,
            None,
        ),
    }
}

fn no_content() -> Response {
    (
        StatusCode::NO_CONTENT,
        [(axum::http::header::CACHE_CONTROL, "no-store")],
    )
        .into_response()
}

// ─── Request plumbing ─────────────────────────────────────

/// Parse a bounded JSON body from the request.
async fn parse_body<T: serde::de::DeserializeOwned>(body: Body) -> Result<T, Rejection> {
    let bytes = axum::body::to_bytes(body, MAX_BODY_BYTES)
        .await
        .map_err(|_| {
            Rejection::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                "payload_too_large",
                "body exceeds the 16KiB limit",
            )
        })?;
    serde_json::from_slice(&bytes).map_err(|_| {
        Rejection::new(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "the request body is not valid JSON for this endpoint",
        )
    })
}

/// Enforce `Content-Type: application/json` on requests that carry a
/// body. Parameters such as `; charset=utf-8` are accepted.
fn require_json_content_type(parts: &Parts) -> Result<(), Rejection> {
    let value = parts
        .headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok());
    let is_json = value
        .and_then(|value| value.split(';').next())
        .is_some_and(|media| media.trim().eq_ignore_ascii_case("application/json"));
    is_json.ok_or_else(|| {
        Rejection::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported_media_type",
            "Content-Type must be application/json",
        )
    })
}

/// Exact allowed `Origin` on every state-changing local request.
fn require_origin(state: &Arc<HttpState>, headers: &HeaderMap) -> Result<(), Rejection> {
    csrf::require_allowed_origin(headers, &state.config.allowed_origins)
        .map_err(|_| Rejection::new(StatusCode::FORBIDDEN, "forbidden", "origin not allowed"))
}

/// Build the attempt context, failing closed when no direct peer is
/// attached (the server was started without connect-info).
fn attempt_context(parts: &Parts) -> Result<AuthAttemptContext, Rejection> {
    auth_context_from_parts(parts).ok_or_else(|| {
        Rejection::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "temporarily_unavailable",
            "the server cannot determine the request source",
        )
    })
}

/// Rejection used when no local-admin extension is installed at all, which
/// the router prevents by mounting these routes only in local mode. Reported
/// as an outage rather than an internal error (spec §8).
pub fn not_configured() -> Rejection {
    Rejection::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "temporarily_unavailable",
        "local administrator authentication is not configured",
    )
}

fn get_ext(state: &Arc<HttpState>) -> Result<&LocalAdminExtension, Rejection> {
    state.local_admin.as_ref().ok_or_else(not_configured)
}

fn make_auth_service(ext: &LocalAdminExtension) -> LocalAdminService {
    LocalAdminService::new(ext.authority.clone(), ext.hasher.clone())
}

fn make_client_service(ext: &LocalAdminExtension, pepper: &str) -> ClientAdminService {
    ClientAdminService::new(ext.authority.clone(), pepper.to_owned())
}

/// Guard a public (pre-session) state-changing request.
fn guard_preauth(
    ext: &LocalAdminExtension,
    state: &Arc<HttpState>,
    parts: &Parts,
) -> Result<(), Rejection> {
    require_origin(state, &parts.headers)?;
    ext.verify_preauth_request(&parts.headers, &state.config.base_path)
        .map_err(|_| Rejection::new(StatusCode::FORBIDDEN, "forbidden", "request rejected"))
}

/// Guard an authenticated state-changing request.
fn guard_session(
    ext: &LocalAdminExtension,
    state: &Arc<HttpState>,
    parts: &Parts,
    principal: &AdminPrincipal,
) -> Result<(), Rejection> {
    require_origin(state, &parts.headers)?;
    ext.verify_session_request(&parts.headers, &principal.fence)
        .map_err(|_| Rejection::new(StatusCode::FORBIDDEN, "forbidden", "request rejected"))
}

/// Reject a mutation when the current session did not authenticate
/// within the recent-auth window.
fn require_recent_auth(principal: &AdminPrincipal) -> Result<(), Rejection> {
    let age = chrono::Utc::now().signed_duration_since(principal.auth_time);
    if age.num_seconds() > RECENT_AUTH_WINDOW_SECONDS {
        Err(map_error(LocalAdminError::ReauthRequired))
    } else {
        Ok(())
    }
}

fn request_ctx(parts: &Parts) -> RequestContext {
    crate::control::local_admin::request_context_from_parts(parts)
}

#[cfg(test)]
mod tests;
