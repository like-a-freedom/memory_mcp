use super::{
    PREAUTH_COOKIE_MAX_AGE, attempt_context, csrf, guard_preauth, make_auth_service, require_origin,
};
use super::{
    Rejection, get_ext, guard_session, json_response, map_error, no_content, no_store, parse_body,
    request_ctx, require_json_content_type,
};
use crate::control::local_admin::RequireAdmin;
use crate::http::HttpState;
use crate::service::local_admin::contracts::{ChallengeKind, LocalAdminError};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

// ─── Auth config ──────────────────────────────────────────

#[derive(Serialize)]
struct AuthConfigResponse {
    methods: Vec<&'static str>,
}

/// `GET /api/v1/auth/config` — the only public disclosure of how this deployment
/// authenticates browsers.
///
/// It reports the enabled **set**, not a single mode (ADR-0057), and reads it
/// from the configuration the router mounted, so what the login page offers and
/// what the deployment serves can never disagree. The endpoint is internal to the
/// embedded console, so the field was replaced rather than versioned.
pub async fn auth_config(State(state): State<Arc<HttpState>>) -> Response {
    let methods = state
        .config
        .browser_auth_methods()
        .into_iter()
        .map(crate::http::config::BrowserAuthMethod::as_str)
        .collect();
    json_response(StatusCode::OK, &AuthConfigResponse { methods })
}

// ─── Pre-auth CSRF ────────────────────────────────────────

#[derive(Serialize)]
struct PreauthResponse {
    csrf_token: String,
}

/// `GET /api/v1/auth/local/csrf` — establish the short-lived pre-auth
/// cookie and return the token the client must echo in
/// `X-CSRF-Token` on public POSTs.
pub async fn preauth_csrf(
    State(state): State<Arc<HttpState>>,
    request: axum::extract::Request,
) -> Response {
    let (parts, _body) = request.into_parts();
    let ext = match get_ext(&state) {
        Ok(ext) => ext,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let issued = match csrf::issue_preauth(
        ext.authority.csrf_key(),
        ext.authority.policy().epoch,
        chrono::Utc::now().timestamp(),
        &state.config.base_path,
    ) {
        Ok(issued) => issued,
        Err(error) => return map_error(error).at(&parts).into_response(),
    };
    let cookie = format!(
        "{}; Path={}; Secure; HttpOnly; SameSite=Strict; Max-Age={}",
        issued.cookie,
        crate::control::session::session_cookie_path(&state.config.base_path),
        PREAUTH_COOKIE_MAX_AGE
    );
    let mut response = json_response(
        StatusCode::OK,
        &PreauthResponse {
            csrf_token: issued.token,
        },
    );
    if let Ok(value) = axum::http::HeaderValue::from_str(&cookie) {
        response
            .headers_mut()
            .append(axum::http::header::SET_COOKIE, value);
    }
    response
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChallengeRequest {
    pub code: String,
    pub kind: String,
}

#[derive(Serialize)]
pub struct ChallengeResponse {
    pub username: String,
    pub expires_at: String,
}

fn parse_kind(raw: &str) -> Result<ChallengeKind, Rejection> {
    match raw {
        "activate" => Ok(ChallengeKind::Activate),
        "reset" => Ok(ChallengeKind::Reset),
        // A wrong kind is indistinguishable from an invalid code so the
        // caller cannot probe challenge state.
        _ => Err(map_error(LocalAdminError::InvalidChallenge)),
    }
}

/// `POST /api/v1/auth/local/challenge` — validate a code without
/// consuming it.
pub async fn inspect_challenge(
    State(state): State<Arc<HttpState>>,
    request: axum::extract::Request,
) -> Response {
    let (parts, body) = request.into_parts();
    let ext = match get_ext(&state) {
        Ok(ext) => ext,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    if let Err(rejection) = guard_preauth(ext, &state, &parts) {
        return rejection.at(&parts).into_response();
    }
    if let Err(rejection) = require_json_content_type(&parts) {
        return rejection.at(&parts).into_response();
    }
    let context = match attempt_context(&parts) {
        Ok(context) => context,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let req: ChallengeRequest = match parse_body(body).await {
        Ok(req) => req,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let kind = match parse_kind(&req.kind) {
        Ok(kind) => kind,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let service = make_auth_service(ext);
    match service.inspect_challenge(&context, &req.code, kind).await {
        Ok(view) => json_response(
            StatusCode::OK,
            &ChallengeResponse {
                username: view.username,
                expires_at: view.expires_at.to_rfc3339(),
            },
        ),
        Err(error) => map_error(error).at(&parts).into_response(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChallengePasswordRequest {
    pub code: String,
    pub password: String,
}

async fn finish_challenge(
    state: Arc<HttpState>,
    request: axum::extract::Request,
    kind: ChallengeKind,
) -> Response {
    let (parts, body) = request.into_parts();
    let ext = match get_ext(&state) {
        Ok(ext) => ext,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    if let Err(rejection) = guard_preauth(ext, &state, &parts) {
        return rejection.at(&parts).into_response();
    }
    if let Err(rejection) = require_json_content_type(&parts) {
        return rejection.at(&parts).into_response();
    }
    let context = match attempt_context(&parts) {
        Ok(context) => context,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let req: ChallengePasswordRequest = match parse_body(body).await {
        Ok(req) => req,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let service = make_auth_service(ext);
    match service
        .finish_challenge(&context, &req.code, kind, req.password)
        .await
    {
        Ok(()) => no_content(),
        Err(error) => map_error(error).at(&parts).into_response(),
    }
}

/// `POST /api/v1/auth/local/activate` — atomic activation, no session.
pub async fn activate(
    State(state): State<Arc<HttpState>>,
    request: axum::extract::Request,
) -> Response {
    finish_challenge(state, request, ChallengeKind::Activate).await
}

/// `POST /api/v1/auth/local/reset` — atomic password reset, no session.
pub async fn reset(
    State(state): State<Arc<HttpState>>,
    request: axum::extract::Request,
) -> Response {
    finish_challenge(state, request, ChallengeKind::Reset).await
}

// ─── Login / session ──────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

/// `POST /api/v1/auth/local/login` — 204 with a new admin cookie.
pub async fn login(
    State(state): State<Arc<HttpState>>,
    request: axum::extract::Request,
) -> Response {
    let (parts, body) = request.into_parts();
    let ext = match get_ext(&state) {
        Ok(ext) => ext,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    if let Err(rejection) = guard_preauth(ext, &state, &parts) {
        return rejection.at(&parts).into_response();
    }
    if let Err(rejection) = require_json_content_type(&parts) {
        return rejection.at(&parts).into_response();
    }
    let context = match attempt_context(&parts) {
        Ok(context) => context,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let req: LoginRequest = match parse_body(body).await {
        Ok(req) => req,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let service = make_auth_service(ext);
    match service.login(&context, &req.username, req.password).await {
        Ok(login) => {
            let mut response = no_content();
            append_set_cookie(
                &mut response,
                &session_cookie(&state.config, &login.cookie_value, None),
            );
            // Rotate the pre-auth cookie away on success: it has no
            // further purpose and must not be replayable.
            append_set_cookie(&mut response, &clear_preauth_cookie(&state.config));
            response
        }
        Err(error) => map_error(error).at(&parts).into_response(),
    }
}

#[derive(Serialize)]
struct SessionResponse {
    admin_id: String,
    username: String,
    auth_time: String,
    absolute_expiry: String,
    csrf_token: String,
}

/// `GET /api/v1/admin/session`.
pub async fn session(
    RequireAdmin(principal): RequireAdmin,
    State(state): State<Arc<HttpState>>,
    request: axum::extract::Request,
) -> Response {
    let (parts, _body) = request.into_parts();
    let ext = match get_ext(&state) {
        Ok(ext) => ext,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let csrf_token = match ext.session_token(&principal.fence) {
        Ok(token) => token,
        Err(error) => return map_error(error).at(&parts).into_response(),
    };
    no_store(json_response(
        StatusCode::OK,
        &SessionResponse {
            admin_id: principal.fence.admin_id.clone(),
            username: principal.username.clone(),
            auth_time: principal.auth_time.to_rfc3339(),
            absolute_expiry: principal.absolute_expiry.to_rfc3339(),
            csrf_token,
        },
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReauthRequest {
    pub password: String,
}

/// `POST /api/v1/admin/reauth` — rotate session and CSRF.
pub async fn reauth(
    RequireAdmin(principal): RequireAdmin,
    State(state): State<Arc<HttpState>>,
    request: axum::extract::Request,
) -> Response {
    let (parts, body) = request.into_parts();
    let ext = match get_ext(&state) {
        Ok(ext) => ext,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    if let Err(rejection) = guard_session(ext, &state, &parts, &principal) {
        return rejection.at(&parts).into_response();
    }
    if let Err(rejection) = require_json_content_type(&parts) {
        return rejection.at(&parts).into_response();
    }
    let context = match attempt_context(&parts) {
        Ok(context) => context,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let req: ReauthRequest = match parse_body(body).await {
        Ok(req) => req,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let service = make_auth_service(ext);
    match service
        .reauthenticate(&context, &principal, req.password)
        .await
    {
        Ok(login) => {
            let mut response = no_content();
            // Max-Age reflects the *remaining* absolute lifetime, which
            // rotation preserves; it is never a fresh 24 hours.
            let remaining = login
                .principal
                .absolute_expiry
                .signed_duration_since(chrono::Utc::now())
                .num_seconds()
                .max(0);
            append_set_cookie(
                &mut response,
                &session_cookie(&state.config, &login.cookie_value, Some(remaining)),
            );
            response
        }
        Err(error) => map_error(error).at(&parts).into_response(),
    }
}

/// `POST /api/v1/admin/logout`.
///
/// A request with a valid session must carry CSRF. A request with no
/// session may still return 204, but it must not revoke anything else.
pub async fn logout(
    State(state): State<Arc<HttpState>>,
    request: axum::extract::Request,
) -> Response {
    let (parts, _body) = request.into_parts();
    let ext = match get_ext(&state) {
        Ok(ext) => ext,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    if let Err(rejection) = require_origin(&state, &parts.headers) {
        return rejection.at(&parts).into_response();
    }
    let cookie_header = parts
        .headers
        .get(axum::http::header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let verifier = match crate::control::local_admin::parse_admin_cookie(
        cookie_header,
        &state.config.base_path,
    ) {
        Ok(Some(verifier)) => verifier,
        // No session: 204 with no side effect beyond clearing a cookie
        // the caller may or may not hold.
        Ok(None) => return clear_session_response(&state.config),
        Err(error) => return map_error(error).at(&parts).into_response(),
    };
    let service = make_auth_service(ext);
    let Ok(principal) = service.resolve(&request_ctx(&parts), &verifier).await else {
        return clear_session_response(&state.config);
    };
    if let Err(rejection) = ext
        .verify_session_request(&parts.headers, &principal.fence)
        .map_err(|_| Rejection::new(StatusCode::FORBIDDEN, "forbidden", "request rejected"))
    {
        return rejection.at(&parts).into_response();
    }
    match service.logout(&request_ctx(&parts), &principal).await {
        Ok(()) => clear_session_response(&state.config),
        Err(error) => map_error(error).at(&parts).into_response(),
    }
}

fn clear_session_response(cfg: &crate::http::config::HttpConfig) -> Response {
    let mut response = no_content();
    append_set_cookie(&mut response, &clear_session_cookie(cfg));
    response
}

fn append_set_cookie(response: &mut Response, cookie: &str) {
    if let Ok(value) = axum::http::HeaderValue::from_str(cookie) {
        response
            .headers_mut()
            .append(axum::http::header::SET_COOKIE, value);
    }
}

/// The admin session cookie, composed from the mount base path:
/// `__Host-` with `Path=/` at the origin root, or `__Secure-` with
/// `Path={base}/` under a prefix. `Max-Age` is omitted for a session-scoped
/// cookie; the reauth path passes the remaining absolute lifetime.
fn session_cookie(
    cfg: &crate::http::config::HttpConfig,
    cookie_value: &str,
    max_age: Option<i64>,
) -> String {
    let name = csrf::session_cookie_name(&cfg.base_path);
    let path = crate::control::session::session_cookie_path(&cfg.base_path);
    match max_age {
        Some(seconds) => {
            format!(
                "{name}={cookie_value}; Path={path}; Secure; HttpOnly; SameSite=Strict; Max-Age={seconds}"
            )
        }
        None => format!("{name}={cookie_value}; Path={path}; Secure; HttpOnly; SameSite=Strict"),
    }
}

fn clear_session_cookie(cfg: &crate::http::config::HttpConfig) -> String {
    format!(
        "{}=; Path={}; Secure; HttpOnly; SameSite=Strict; Max-Age=0",
        csrf::session_cookie_name(&cfg.base_path),
        crate::control::session::session_cookie_path(&cfg.base_path)
    )
}

fn clear_preauth_cookie(cfg: &crate::http::config::HttpConfig) -> String {
    format!(
        "{}=; Path={}; Secure; HttpOnly; SameSite=Strict; Max-Age=0",
        csrf::preauth_cookie_name(&cfg.base_path),
        crate::control::session::session_cookie_path(&cfg.base_path)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Task 6 coverage for the admin-cookie `__Secure-` branch: the three
    /// cookie builders are the only place name and path are composed, so
    /// they are pinned for both mount shapes.
    #[test]
    fn admin_cookie_builders_follow_the_mount_base() {
        let mut root = crate::http::config::HttpConfig::default_for_test();
        root.base_path = String::new();
        assert_eq!(
            session_cookie(&root, "v", None),
            "__Host-memory_mcp_admin=v; Path=/; Secure; HttpOnly; SameSite=Strict"
        );
        assert!(
            clear_preauth_cookie(&root).starts_with("__Host-memory_mcp_admin_preauth=; Path=/;")
        );

        let mut base = crate::http::config::HttpConfig::default_for_test();
        base.base_path = "/memory".into();
        let set = session_cookie(&base, "v", Some(42));
        assert!(
            set.starts_with("__Secure-memory_mcp_admin=v; Path=/memory/;"),
            "got: {set}"
        );
        assert!(set.ends_with("Max-Age=42"), "got: {set}");
        assert!(!set.contains("__Host-"), "got: {set}");
        let cleared = clear_session_cookie(&base);
        assert!(
            cleared.starts_with("__Secure-memory_mcp_admin=; Path=/memory/;"),
            "got: {cleared}"
        );
        assert!(cleared.contains("Max-Age=0"), "got: {cleared}");
    }
}
