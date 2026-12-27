//! Authentication and CSRF middleware.
//!
//! Three independent authenticators cover the three trust paths:
//! - `authenticate` is the Bearer-API-key path used by `/mcp`.
//! - `authenticate_control_plane_session` is the Secure-cookie path
//!   used by `/api/v1/account/*` and `/api/v1/operator/*`.
//! - `authenticate_control_plane_operator` is the operator allowlist
//!   path layered on top of the session authenticator.
//!
//! `require_control_plane_csrf` is the cross-cutting CSRF check that
//! sits behind the session authenticator on state-changing API calls.

use axum::http::StatusCode;
#[allow(unused_imports)]
use axum::http::{Method, header};
use axum::middleware::Next;
#[allow(unused_imports)]
use axum::response::IntoResponse;
use axum::response::Response;
use std::sync::Arc;

use crate::http::HttpState;
use crate::http::principal::auth::AuthDecision;

/// Build a 401 response with the `WWW-Authenticate: Bearer`
/// challenge. Used by `authenticate` (and any other auth
/// middleware that needs the same shape). The body is empty so
/// the response carries no information about why the request
/// was rejected.
fn unauthorized_response(
    state: &HttpState,
    request: Option<&super::ValidatedMcpRequest>,
) -> Response {
    let mut response = Response::new(axum::body::Body::empty());
    *response.status_mut() = StatusCode::UNAUTHORIZED;
    #[cfg(feature = "control-plane")]
    if state
        .config
        .has_method(crate::http::config::BrowserAuthMethod::Oidc)
    {
        let metadata = format!(
            "{}/.well-known/oauth-protected-resource",
            state.config.public_base_url.trim_end_matches('/')
        );
        let scope = request
            .and_then(required_scope)
            .and_then(|requirement| match requirement {
                ScopeRequirement::Specific(scope) => Some(scope),
                ScopeRequirement::AnyMemory => None,
                ScopeRequirement::AllMemory => Some("memory:read memory:write memory:retract"),
            })
            .map_or_default(|scope| format!(", scope=\"{scope}\""));
        if let Ok(value) = axum::http::HeaderValue::from_str(&format!(
            "Bearer realm=\"memory-mcp\", resource_metadata=\"{metadata}\"{scope}"
        )) {
            response
                .headers_mut()
                .insert(axum::http::header::WWW_AUTHENTICATE, value);
            return response;
        }
    }
    #[cfg(not(feature = "control-plane"))]
    let _ = (state, request);
    response.headers_mut().insert(
        axum::http::header::WWW_AUTHENTICATE,
        axum::http::HeaderValue::from_static("Bearer realm=\"memory-mcp\""),
    );
    response
}

/// Bearer-token authenticator. Wired only
/// on `/mcp`. Returns 401 (with `WWW-Authenticate: Bearer
/// realm="memory-mcp"`) without distinguishing missing,
/// unknown, expired, revoked, or malformed keys. The raw
/// `Authorization` value is never logged or surfaced.
pub async fn authenticate(
    axum::extract::State(state): axum::extract::State<Arc<HttpState>>,
    mut req: axum::extract::Request,
    next: Next,
) -> Response {
    if let Err(response) = authenticate_request(&state, &mut req).await {
        return response;
    }
    next.run(req).await
}

/// Shared credential check for ordinary requests and the outer batch stream.
/// Batch members additionally recheck credentials through the normal stack.
pub(super) async fn authenticate_request(
    state: &HttpState,
    req: &mut axum::extract::Request,
) -> Result<(), Response> {
    let header = req
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let request_id = req
        .extensions()
        .get::<crate::http::logging::RequestId>()
        .map(|id| id.as_uuid().to_string());
    let decision = match header.as_deref() {
        Some(value) => {
            let mut parts = value.split_ascii_whitespace();
            match (parts.next(), parts.next(), parts.next()) {
                (Some(scheme), Some(credentials), None)
                    if scheme.eq_ignore_ascii_case("Bearer") =>
                {
                    let api_key = state.authenticator.authenticate_bearer(credentials).await;
                    match api_key {
                        AuthDecision::Allow(principal) => AuthDecision::Allow(principal),
                        // Not a valid API key. An access token issued by the
                        // deployment's OIDC provider may still be valid, so the
                        // refusal is not final until the OAuth path also
                        // declines. `Deny` logged and counted its bounded reason
                        // inside the authenticator; `NotApplicable` did not, so
                        // it is logged and counted here — once — on the final
                        // denial, never on a request OAuth goes on to accept.
                        other => {
                            let not_an_api_key = matches!(other, AuthDecision::NotApplicable);
                            match oauth_bearer(state, credentials).await {
                                Ok(Some(principal)) => AuthDecision::Allow(principal),
                                Err(crate::http::oauth::TokenError::ProviderUnavailable {
                                    retry_after,
                                }) => {
                                    let error = crate::control::error::ApiError::OidcUnavailable {
                                        retry_after,
                                    };
                                    return Err(
                                        match req
                                            .extensions()
                                            .get::<crate::http::logging::RequestId>()
                                        {
                                            Some(id) => {
                                                error.at_request(id.as_uuid()).into_response()
                                            }
                                            None => error.into_response(),
                                        },
                                    );
                                }
                                Ok(None) | Err(_) => {
                                    if not_an_api_key {
                                        crate::http::logging::log_auth_rejection(
                                            crate::http::logging::AuthRejection::Parse,
                                            request_id.as_deref(),
                                        );
                                    }
                                    AuthDecision::Deny
                                }
                            }
                        }
                    }
                }
                _ => {
                    crate::http::logging::log_auth_rejection(
                        crate::http::logging::AuthRejection::BadScheme,
                        request_id.as_deref(),
                    );
                    AuthDecision::Deny
                }
            }
        }
        None => {
            crate::http::logging::log_auth_rejection(
                crate::http::logging::AuthRejection::Missing,
                request_id.as_deref(),
            );
            AuthDecision::Deny
        }
    };
    let AuthDecision::Allow(principal) = decision else {
        return Err(unauthorized_response(
            state,
            req.extensions().get::<super::ValidatedMcpRequest>(),
        ));
    };
    req.extensions_mut().insert(principal);
    Ok(())
}

/// Enforce the authenticated credential's grants against the validated operation.
pub async fn authorize_scope(
    axum::extract::State(state): axum::extract::State<Arc<HttpState>>,
    req: axum::extract::Request,
    next: Next,
) -> Response {
    #[cfg(feature = "control-plane")]
    if let Some(principal) = req
        .extensions()
        .get::<crate::http::principal::AuthenticatedPrincipal>()
    {
        let Some(request) = req.extensions().get::<super::ValidatedMcpRequest>() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        if let Some(keys) = &state.config.operator_key_ids {
            use crate::http::principal::{
                AuthenticatedPrincipal, MEMORY_READ_SCOPE, MEMORY_WRITE_SCOPE,
            };
            if !matches!(principal,AuthenticatedPrincipal::ApiKey{key_id,..} if keys.contains(key_id))
                || !principal.permits(MEMORY_READ_SCOPE)
                || !principal.permits(MEMORY_WRITE_SCOPE)
            {
                return StatusCode::FORBIDDEN.into_response();
            }
        }
        let required = if crate::mcp::method::unimplemented_method(&request.method) {
            Some(ScopeRequirement::AnyMemory)
        } else {
            required_scope(request)
        };
        let Some(required) = required.or_else(|| {
            // A decoded protocol error still needs an authenticated credential
            // with a memory grant. Known operations retain their specific scope.
            super::preflight::has_prevalidated_error(&req).then_some(ScopeRequirement::AnyMemory)
        }) else {
            return StatusCode::FORBIDDEN.into_response();
        };
        let permitted = match required {
            ScopeRequirement::Specific(required) => principal.permits(required),
            ScopeRequirement::AnyMemory => crate::http::principal::MEMORY_SCOPES
                .iter()
                .any(|grant| principal.permits(grant)),
            ScopeRequirement::AllMemory => crate::http::principal::MEMORY_SCOPES
                .iter()
                .all(|grant| principal.permits(grant)),
        };
        if !permitted {
            if request.method == "tools/call"
                && let Some(tool) = request
                    .name
                    .as_deref()
                    .and_then(crate::shared::observability::agent_tool)
            {
                metrics::counter!(crate::shared::observability::METRIC_AGENT_DENIALS,"tool"=>tool)
                    .increment(1);
            }
            if matches!(
                principal,
                crate::http::principal::AuthenticatedPrincipal::ApiKey { .. }
            ) {
                return StatusCode::FORBIDDEN.into_response();
            }
            let metadata = format!(
                "{}/.well-known/oauth-protected-resource",
                state.config.public_base_url.trim_end_matches('/')
            );
            let scope_parameter = match required {
                ScopeRequirement::Specific(scope) => format!(", scope=\"{scope}\""),
                ScopeRequirement::AnyMemory => String::new(),
                ScopeRequirement::AllMemory => {
                    ", scope=\"memory:read memory:write memory:retract\"".to_owned()
                }
            };
            let challenge = format!(
                "Bearer error=\"insufficient_scope\"{scope_parameter}, resource_metadata=\"{metadata}\""
            );
            let mut response = StatusCode::FORBIDDEN.into_response();
            if let Ok(value) = axum::http::HeaderValue::from_str(&challenge) {
                response
                    .headers_mut()
                    .insert(header::WWW_AUTHENTICATE, value);
            }
            return response;
        }
    }
    #[cfg(not(feature = "control-plane"))]
    let _ = state;
    next.run(req).await
}

#[cfg(feature = "control-plane")]
#[derive(Clone, Copy)]
enum ScopeRequirement {
    AnyMemory,
    AllMemory,
    Specific(&'static str),
}

#[cfg(feature = "control-plane")]
fn required_scope(request: &super::ValidatedMcpRequest) -> Option<ScopeRequirement> {
    use crate::http::principal::{MEMORY_READ_SCOPE, MEMORY_RETRACT_SCOPE, MEMORY_WRITE_SCOPE};
    use ScopeRequirement::{AllMemory, AnyMemory, Specific};
    match (request.method.as_str(), request.name.as_deref()) {
        (
            "initialize" | "notifications/initialized" | "ping" | "tools/list" | "server/discover",
            _,
        ) => Some(AnyMemory),
        ("tools/call", Some("app_command")) => match request.app_action.as_deref() {
            Some("recompute_decay" | "archive_candidates") => Some(Specific(MEMORY_RETRACT_SCOPE)),
            Some(
                "approve_items"
                | "approve_ingestion_items"
                | "reject_items"
                | "reject_ingestion_items"
                | "edit_item"
                | "commit_review"
                | "commit_ingestion_review"
                | "cancel_review"
                | "cancel_ingestion_review"
                | "restore_archived"
                | "rebuild_communities"
                | "export_diff"
                | "expand_neighbors"
                | "open_edge_details"
                | "use_path_as_context"
                | "close_session",
            ) => Some(Specific(MEMORY_WRITE_SCOPE)),
            // Unknown/missing actions reach tool validation only with the full
            // operator grant set. A malformed action must never weaken access.
            _ => Some(AllMemory),
        },
        ("tools/call", Some(name)) => crate::mcp::access::tool_scope(name).map(Specific),
        ("tasks/cancel" | "tasks/get" | "tasks/update" | "tasks/list" | "tasks/result", _) => {
            Some(Specific(MEMORY_WRITE_SCOPE))
        }
        (
            "resources/list"
            | "resources/templates/list"
            | "resources/read"
            | "skills/list"
            | "skills/get"
            | "prompts/list"
            | "prompts/get"
            | "subscriptions/listen",
            _,
        ) => Some(Specific(MEMORY_READ_SCOPE)),
        _ => None,
    }
}

/// Authenticate an OAuth 2.0 access token as a fallback for a credential that
/// is not an API key.
///
/// Only meaningful where the deployment serves an OIDC authorization server
/// (`MEMORY_MCP_HTTP_AUTH_METHODS` includes `oidc`) and therefore publishes
/// protected-resource metadata; a deployment without one accepts no access
/// tokens, so the fallback is inert rather than rejecting what the API-key
/// path already denied.
#[cfg(feature = "control-plane")]
async fn oauth_bearer(
    state: &HttpState,
    token: &str,
) -> Result<Option<crate::http::principal::AuthenticatedPrincipal>, crate::http::oauth::TokenError>
{
    if !state
        .config
        .has_method(crate::http::config::BrowserAuthMethod::Oidc)
    {
        return Ok(None);
    }
    let header = crate::http::oauth::credential_header(token)?;
    if header.kid.as_deref().is_none_or(str::is_empty) {
        return Err(crate::http::oauth::TokenError::MissingKeyId);
    }
    if !matches!(
        header.alg,
        jsonwebtoken::Algorithm::RS256
            | jsonwebtoken::Algorithm::RS384
            | jsonwebtoken::Algorithm::RS512
            | jsonwebtoken::Algorithm::ES256
            | jsonwebtoken::Algorithm::EdDSA
    ) {
        return Err(crate::http::oauth::TokenError::DisallowedAlgorithm);
    }
    let Some(runtime) = state.oidc.as_ref() else {
        return Ok(None);
    };
    let client =
        runtime.client().map_err(
            |error| crate::http::oauth::TokenError::ProviderUnavailable {
                retry_after: error.retry_after,
            },
        )?;
    crate::http::oauth::resolve_bearer_principal(
        &state.config,
        &*state.registry.accounts(),
        &client,
        token,
    )
    .await
}

/// Without a control plane there is no OIDC provider, so no access token can
/// be resolved and the fallback stays inert.
#[cfg(not(feature = "control-plane"))]
async fn oauth_bearer(
    _state: &HttpState,
    _token: &str,
) -> Result<Option<crate::http::principal::AuthenticatedPrincipal>, crate::http::oauth::TokenError>
{
    Ok(None)
}

/// Authenticate the control-plane Secure cookie and attach the server-side
/// session. This middleware is mounted only on `/api/v1/account/*` and never
/// participates in MCP Bearer authentication.
#[cfg(feature = "control-plane")]
pub async fn authenticate_control_plane_session(
    axum::extract::State(state): axum::extract::State<Arc<HttpState>>,
    mut req: axum::extract::Request,
    next: Next,
) -> Response {
    let cookie = req
        .headers()
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|cookies| {
            crate::control::session::parse_session_cookie(cookies, &state.config.base_path)
                .map(str::to_owned)
        });
    let Some(cookie) = cookie else {
        return (StatusCode::UNAUTHORIZED, "control-plane session required").into_response();
    };
    let session = match crate::control::session::resolve_session_record(&state, &cookie).await {
        Ok(session) => session,
        Err(error) => return error.into_response(),
    };
    req.extensions_mut().insert(session);
    next.run(req).await
}

/// Authenticate a control-plane session as an operator by matching one of its
/// durable external identity blind indexes against the immutable deployment
/// allowlist. Account data cannot grant itself this role.
#[cfg(feature = "control-plane")]
pub async fn authenticate_control_plane_operator(
    axum::extract::State(state): axum::extract::State<Arc<HttpState>>,
    req: axum::extract::Request,
    next: Next,
) -> Response {
    let Some(session) = req
        .extensions()
        .get::<crate::control::session::ControlPlaneSession>()
        .cloned()
    else {
        return (StatusCode::UNAUTHORIZED, "control-plane session required").into_response();
    };
    let Ok(identities) = state
        .registry
        .identities()
        .find_external_identities(&session.account_id)
        .await
    else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "operator registry unavailable",
        )
            .into_response();
    };
    let is_operator = identities.iter().any(|identity| {
        let entry = format!(
            "{}|{}",
            identity.issuer,
            hex::encode(identity.subject_verifier.0)
        );
        state
            .config
            .operator_identity_allowlist
            .iter()
            .any(|allowed| allowed == &entry)
    });
    if !is_operator {
        return (StatusCode::FORBIDDEN, "operator access required").into_response();
    }
    let mut req = req;
    req.extensions_mut()
        .insert(crate::control::operator::OperatorPrincipal {
            authenticated_at: session.auth_time,
        });
    next.run(req).await
}

/// Require a valid CSRF header for a cookie-authenticated state-changing API
/// request. The token is bound to the Account and server-side session id.
#[cfg(feature = "control-plane")]
pub async fn require_control_plane_csrf(
    axum::extract::State(state): axum::extract::State<Arc<HttpState>>,
    req: axum::extract::Request,
    next: Next,
) -> Response {
    if matches!(
        req.method(),
        &Method::GET | &Method::HEAD | &Method::OPTIONS
    ) {
        return next.run(req).await;
    }
    let Some(session) = req
        .extensions()
        .get::<crate::control::session::ControlPlaneSession>()
    else {
        return (StatusCode::UNAUTHORIZED, "control-plane session required").into_response();
    };
    let token = req
        .headers()
        .get("x-csrf-token")
        .and_then(|value| value.to_str().ok());
    let valid = token.is_some_and(|token| {
        crate::control::csrf::verify_csrf(
            &state.config.keys.csrf,
            &session.account_id,
            &session.id,
            token,
        )
        .unwrap_or(false)
    });
    if !valid {
        return (StatusCode::FORBIDDEN, "csrf validation failed").into_response();
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::routing::post;
    use tower_service::Service;

    async fn accept_any(_: axum::extract::Request) -> Response {
        Response::new(axum::body::Body::empty())
    }

    #[cfg(feature = "control-plane")]
    async fn scoped_request(scope: &str, name: &str) -> Response {
        scoped_method(scope, "tools/call", Some(name)).await
    }

    #[cfg(feature = "control-plane")]
    async fn scoped_method(scope: &str, method: &str, name: Option<&str>) -> Response {
        scoped_method_with_action(scope, method, name, None).await
    }

    #[cfg(feature = "control-plane")]
    async fn scoped_method_with_action(
        scope: &str,
        method: &str,
        name: Option<&str>,
        action: Option<&str>,
    ) -> Response {
        use crate::http::registry::models::{Account, AccountStatus};
        let principal = crate::http::principal::AuthenticatedPrincipal::Oidc {
            account: Arc::new(Account {
                id: "account".into(),
                tenant_id: "tenant".into(),
                status: AccountStatus::Active,
                created_at: chrono::Utc::now(),
                display_name: None,
            }),
            issuer: "issuer".into(),
            subject: "subject".into(),
            scope: scope.into(),
            expires_at: 4_102_444_800,
        };
        let mut req = axum::http::Request::builder()
            .method("POST")
            .uri("/")
            .body(axum::body::Body::empty())
            .unwrap();
        req.extensions_mut().insert(principal);
        req.extensions_mut()
            .insert(super::super::ValidatedMcpRequest {
                method: method.into(),
                name: name.map(str::to_owned),
                app_action: action.map(str::to_owned),
                subscription: false,
                ingest_cost: None,
            });
        let state = crate::http::HttpState::default_for_test().await;
        Router::new()
            .route("/", post(accept_any))
            .layer(axum::middleware::from_fn_with_state(state, authorize_scope))
            .call(req)
            .await
            .unwrap()
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn oauth_challenge_names_required_scope_for_read_request() {
        let state = crate::http::HttpState::default_for_test().await;
        let mut req = axum::http::Request::builder()
            .method("POST")
            .uri("/")
            .body(axum::body::Body::empty())
            .unwrap();
        req.extensions_mut()
            .insert(super::super::ValidatedMcpRequest {
                method: "tools/call".into(),
                name: Some("assemble_context".into()),
                app_action: None,
                subscription: false,
                ingest_cost: None,
            });
        let response = Router::new()
            .route("/", post(accept_any))
            .layer(axum::middleware::from_fn_with_state(state, authenticate))
            .call(req)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(
            response.headers()[header::WWW_AUTHENTICATE]
                .to_str()
                .unwrap()
                .contains("scope=\"memory:read\"")
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn oauth_challenge_names_required_scope_for_write_request() {
        let state = crate::http::HttpState::default_for_test().await;
        let mut req = axum::http::Request::builder()
            .method("POST")
            .uri("/")
            .body(axum::body::Body::empty())
            .unwrap();
        req.extensions_mut()
            .insert(super::super::ValidatedMcpRequest {
                method: "tools/call".into(),
                name: Some("ingest".into()),
                app_action: None,
                subscription: false,
                ingest_cost: None,
            });
        let response = Router::new()
            .route("/", post(accept_any))
            .layer(axum::middleware::from_fn_with_state(state, authenticate))
            .call(req)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(
            response.headers()[header::WWW_AUTHENTICATE]
                .to_str()
                .unwrap()
                .contains("scope=\"memory:write\"")
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn read_only_oauth_token_cannot_ingest() {
        let response = scoped_request("memory:read", "ingest").await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(
            response.headers()[header::WWW_AUTHENTICATE]
                .to_str()
                .unwrap()
                .contains("insufficient_scope")
        );
        assert!(
            response.headers()[header::WWW_AUTHENTICATE]
                .to_str()
                .unwrap()
                .contains(
                    "resource_metadata=\"http://localhost/.well-known/oauth-protected-resource\""
                )
        );
    }

    #[cfg(feature = "control-plane")]
    async fn api_key_request(grants: Vec<String>, name: &str) -> Response {
        use crate::http::registry::models::{Account, AccountStatus};
        let principal = crate::http::principal::AuthenticatedPrincipal::ApiKey {
            account: Arc::new(Account {
                id: "account".into(),
                tenant_id: "tenant".into(),
                status: AccountStatus::Active,
                created_at: chrono::Utc::now(),
                display_name: None,
            }),
            key_id: "key".into(),
            verifier_binding: crate::http::principal::KeyVerifierBinding::from(
                &crate::models::registry::KeyedVerifier([0; 32]),
            ),
            grants,
        };
        let mut req = axum::http::Request::builder()
            .method("POST")
            .uri("/")
            .body(axum::body::Body::empty())
            .unwrap();
        req.extensions_mut().insert(principal);
        req.extensions_mut()
            .insert(super::super::ValidatedMcpRequest {
                method: "tools/call".into(),
                name: Some(name.into()),
                app_action: None,
                subscription: false,
                ingest_cost: None,
            });
        let state = crate::http::HttpState::default_for_test().await;
        Router::new()
            .route("/", post(accept_any))
            .layer(axum::middleware::from_fn_with_state(state, authorize_scope))
            .call(req)
            .await
            .unwrap()
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn api_key_with_write_grant_cannot_retract() {
        assert_eq!(
            api_key_request(vec!["memory:write".into()], "retract")
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn api_key_without_grants_cannot_read() {
        assert_eq!(
            api_key_request(Vec::new(), "recall").await.status(),
            StatusCode::FORBIDDEN
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn api_key_with_retract_grant_can_retract() {
        assert_eq!(
            api_key_request(vec!["memory:retract".into()], "retract")
                .await
                .status(),
            StatusCode::OK
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn write_only_oauth_token_can_initialize() {
        assert_eq!(
            scoped_method("memory:write", "initialize", None)
                .await
                .status(),
            StatusCode::OK
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn task_scope_read_only_cannot_fetch_write_results() {
        assert_eq!(
            scoped_method("memory:read", "tasks/get", Some("task"))
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn task_scope_writer_can_poll_write_results() {
        assert_eq!(
            scoped_method("memory:write", "tasks/get", Some("task"))
                .await
                .status(),
            StatusCode::OK
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn write_only_oauth_can_discover_the_modern_server() {
        assert_eq!(
            scoped_method("memory:write", "server/discover", None)
                .await
                .status(),
            StatusCode::OK
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn retract_only_oauth_token_can_discover_tools() {
        assert_eq!(
            scoped_method("memory:retract", "tools/list", None)
                .await
                .status(),
            StatusCode::OK
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn oauth_token_without_memory_scope_cannot_initialize() {
        assert_eq!(
            scoped_method("unrelated", "initialize", None)
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn oauth_rejects_unknown_tool_even_with_all_memory_scopes() {
        let response =
            scoped_request("memory:read memory:write memory:retract", "unknown_tool").await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn candidate_recall_requires_read_scope() {
        assert_eq!(
            scoped_request("memory:read", "recall").await.status(),
            StatusCode::OK
        );
        assert_eq!(
            scoped_request("memory:write", "recall").await.status(),
            StatusCode::FORBIDDEN
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn write_only_oauth_cannot_invalidate_via_app_decay() {
        let response = scoped_method_with_action(
            "memory:write",
            "tools/call",
            Some("app_command"),
            Some("recompute_decay"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn write_only_oauth_can_close_an_app_session() {
        let response = scoped_method_with_action(
            "memory:write",
            "tools/call",
            Some("app_command"),
            Some("close_session"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn unknown_app_action_is_not_authorized() {
        let response = scoped_method_with_action(
            "memory:write memory:retract",
            "tools/call",
            Some("app_command"),
            Some("unregistered"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn legacy_invalidate_requires_retract_scope() {
        assert_eq!(
            scoped_request("memory:write", "invalidate").await.status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            scoped_request("memory:retract", "invalidate")
                .await
                .status(),
            StatusCode::OK
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn candidate_retract_requires_its_own_scope() {
        assert_eq!(
            scoped_request("memory:write", "retract").await.status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            scoped_request("memory:retract", "retract").await.status(),
            StatusCode::OK
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn candidate_remember_requires_write_scope() {
        assert_eq!(
            scoped_request("memory:read", "remember").await.status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            scoped_request("memory:write", "remember").await.status(),
            StatusCode::OK
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn read_only_oauth_token_can_recall() {
        assert_eq!(
            scoped_request("memory:read", "assemble_context")
                .await
                .status(),
            StatusCode::OK
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn write_oauth_token_can_ingest() {
        assert_eq!(
            scoped_request("memory:write", "ingest").await.status(),
            StatusCode::OK
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn read_only_oauth_token_cannot_create_or_update_entities() {
        assert_eq!(
            scoped_request("memory:read", "resolve").await.status(),
            StatusCode::FORBIDDEN
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn oauth_token_without_memory_scopes_cannot_recall() {
        assert_eq!(
            scoped_request("openid", "assemble_context").await.status(),
            StatusCode::FORBIDDEN
        );
    }

    #[tokio::test]
    async fn missing_bearer_returns_401_with_www_authenticate() {
        let state = crate::http::HttpState::default_for_test().await;
        let mut svc = Router::new()
            .route("/", post(accept_any))
            .layer(axum::middleware::from_fn_with_state(state, authenticate));
        let req = axum::http::Request::builder()
            .method("POST")
            .uri("/")
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = svc.call(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
        assert!(
            resp.headers()[axum::http::header::WWW_AUTHENTICATE]
                .to_str()
                .unwrap()
                .starts_with("Bearer realm=\"memory-mcp\"")
        );
    }

    #[tokio::test]
    async fn non_bearer_scheme_returns_401_with_www_authenticate() {
        let state = crate::http::HttpState::default_for_test().await;
        let mut svc = Router::new()
            .route("/", post(accept_any))
            .layer(axum::middleware::from_fn_with_state(state, authenticate));
        let req = axum::http::Request::builder()
            .method("POST")
            .uri("/")
            .header("authorization", "Basic abc")
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = svc.call(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
        assert!(
            resp.headers()
                .contains_key(axum::http::header::WWW_AUTHENTICATE)
        );
    }

    /// A missing or malformed bearer is logged with a bounded reason, so an
    /// operator can see refusals as a rate instead of reading the raw header.
    #[tokio::test]
    async fn a_missing_bearer_is_logged_with_reason_missing() {
        let state = crate::http::HttpState::default_for_test().await;
        let mut svc = Router::new()
            .route("/", post(accept_any))
            .layer(axum::middleware::from_fn_with_state(state, authenticate));
        let req = axum::http::Request::builder()
            .method("POST")
            .uri("/")
            .body(axum::body::Body::empty())
            .unwrap();
        let sink = crate::logging::capture::install();

        let resp = svc.call(req).await.unwrap();

        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
        let recorded = sink.lines();
        assert!(
            recorded
                .iter()
                .any(|line| line.contains("op=http.auth.rejected")
                    && line.contains("reason=missing")
                    && line.contains("WARN")),
            "the refusal must be recorded with its reason: {recorded:?}"
        );
    }

    #[tokio::test]
    async fn router_level_wiring_validates_before_auth_and_keeps_health_public() {
        // Proves the spec-mandated ordering: malformed MCP requests fail
        // before auth, while a valid modern envelope reaches auth. The
        // health endpoint remains unauthenticated.
        use crate::http::router as build_router;
        let state = crate::http::HttpState::default_for_test().await;
        let router = build_router::build_router(state, None).expect("router builds in tests");
        let mut svc = router;

        let malformed = axum::http::Request::builder()
            .method("POST")
            .uri("/mcp")
            .header("host", "localhost")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = svc.call(malformed).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

        let valid_body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "server/discover",
            "params": {
                "_meta": {
                    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                    "io.modelcontextprotocol/clientInfo": {
                        "name": "middleware-test",
                        "version": "0.0.0"
                    },
                    "io.modelcontextprotocol/clientCapabilities": {}
                }
            }
        });
        let valid = axum::http::Request::builder()
            .method("POST")
            .uri("/mcp")
            .header("host", "localhost")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2026-07-28")
            .header("mcp-method", "server/discover")
            .body(axum::body::Body::from(valid_body.to_string()))
            .unwrap();
        let resp = svc.call(valid).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
        assert!(
            resp.headers()
                .contains_key(axum::http::header::WWW_AUTHENTICATE)
        );

        // /health/live is unauthenticated; rebuild a fresh
        // router to drive the second request.
        let state2 = crate::http::HttpState::default_for_test().await;
        let router2 = build_router::build_router(state2, None).expect("router builds in tests");
        let req = axum::http::Request::builder()
            .method("GET")
            .uri("/health/live")
            .header("host", "localhost")
            .body(axum::body::Body::empty())
            .unwrap();
        let mut svc = router2;
        let resp = svc.call(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    // --- OAuth resource-server fallback -----------------------------------

    #[cfg(feature = "control-plane")]
    use crate::control::oidc::test_provider::{MockProvider, MockProviderConfig, sign_id_token};

    /// The audience the token fixtures below carry, and a far-future expiry so
    /// the assertions never race the wall clock.
    #[cfg(feature = "control-plane")]
    const OAUTH_AUDIENCE: &str = "http://localhost";
    #[cfg(feature = "control-plane")]
    const OAUTH_EXPIRY: u64 = 4_102_444_800; // 2100-01-01T00:00:00Z

    /// Compose a state whose resource-server path trusts `provider`, and seed
    /// the Account its `(issuer, subject)` blind index names.
    #[cfg(feature = "control-plane")]
    async fn state_with_oauth_account(
        provider: &MockProvider,
        sub: &str,
    ) -> std::sync::Arc<HttpState> {
        use crate::http::registry::models::{
            Account, AccountStatus, ExternalIdentity, NamespaceBinding, SubjectVerifier, Tenant,
            TenantStatus,
        };
        use crate::http::test_state::HttpStateTestBuilder;

        let client = crate::control::oidc::OidcClient::new(
            provider.base_url(),
            "memory-mcp",
            OAUTH_AUDIENCE,
            "https://app.example/callback",
            "auto",
        )
        .await
        .expect("OIDC discovery against the mock provider");

        let mut config = crate::http::config::HttpConfig::default_for_test();
        config.oidc_issuer = provider.base_url().to_string();
        config.oidc_audience = OAUTH_AUDIENCE.to_string();
        // The resource-server path maps an explicit algorithm pin, so the test
        // names the one the provider advertises rather than the `auto` default.
        config.oidc_allowed_alg = "RS256".to_string();

        let state = HttpStateTestBuilder::new()
            .await
            .with_config(config)
            .with_oidc_client(std::sync::Arc::new(client))
            .build()
            .await
            .expect("composed OAuth-shaped state");

        let now = chrono::Utc::now();
        let verifier = crate::control::oidc::identity_subject_verifier(
            &state.config.keys.identity_index,
            provider.base_url(),
            sub,
        )
        .expect("identity index");
        state
            .registry
            .accounts()
            .create_account_bundle(
                &Account {
                    id: "acct_oauth".into(),
                    status: AccountStatus::Active,
                    tenant_id: "ten_oauth".into(),
                    created_at: now,
                    display_name: None,
                },
                &Tenant {
                    id: "ten_oauth".into(),
                    status: TenantStatus::Ready,
                    namespace_binding: NamespaceBinding {
                        namespace: "tns_oauth".into(),
                        database: "memory".into(),
                    },
                    plan_version: 1,
                    schema_version: 0,
                    retry_stage: None,
                    provisioning_lease: None,
                    created_at: now,
                    version: 0,
                },
                Some(&ExternalIdentity {
                    id: "idn_oauth".into(),
                    issuer: provider.base_url().into(),
                    subject_verifier: SubjectVerifier(verifier),
                    account_id: "acct_oauth".into(),
                    created_at: now,
                }),
            )
            .await
            .expect("seed Account with identity");

        state
    }

    /// POST a valid MCP envelope to `/mcp` with `token` as the bearer, exactly
    /// as a client sends it (host, origin and peer included).
    #[cfg(feature = "control-plane")]
    async fn post_mcp_with_bearer(router: axum::Router, token: &str) -> Response {
        post_mcp_with_bearer_and_tool(router, token, None).await
    }

    #[cfg(feature = "control-plane")]
    async fn post_mcp_with_bearer_and_tool(
        router: axum::Router,
        token: &str,
        tool: Option<&str>,
    ) -> Response {
        use axum::extract::connect_info::ConnectInfo;
        use std::net::SocketAddr;
        use tower_service::Service;

        let method = if tool.is_some() {
            "tools/call"
        } else {
            "server/discover"
        };
        let mut body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": {
                "_meta": {
                    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                    "io.modelcontextprotocol/clientInfo": { "name": "oauth-test", "version": "0.0.0" },
                    "io.modelcontextprotocol/clientCapabilities": {}
                }
            }
        });
        if let Some(name) = tool {
            body["params"]["name"] = serde_json::json!(name);
            body["params"]["arguments"] = serde_json::json!({"content": "sensitive write"});
        }
        let peer: SocketAddr = "127.0.0.1:54321".parse().expect("peer address");
        let mut request = axum::http::Request::builder()
            .method("POST")
            .uri("/mcp")
            .header("host", "localhost")
            .header("origin", "http://localhost")
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2026-07-28")
            .header("mcp-method", method);
        if let Some(name) = tool {
            request = request.header("mcp-name", name);
        }
        let request = request
            .extension(ConnectInfo(peer))
            .body(axum::body::Body::from(body.to_string()))
            .expect("request");
        let mut router = router;
        router.call(request).await.expect("dispatch")
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn oauth_challenge_uses_validated_tool_scope_through_router() {
        let state = HttpState::default_for_test().await;
        let router = crate::http::router::build_router(state, None).expect("router builds");
        let response = post_mcp_with_bearer_and_tool(router, "invalid", Some("ingest")).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let challenge = response.headers()[header::WWW_AUTHENTICATE]
            .to_str()
            .unwrap();
        assert!(challenge.contains("scope=\"memory:write\""), "{challenge}");
        assert!(challenge.contains("resource_metadata="), "{challenge}");
    }

    /// An access token the OIDC provider issued for a linked Account clears the
    /// `/mcp` authenticator, exactly where an API key does.
    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn an_oidc_access_token_authenticates_on_mcp() {
        let provider = MockProvider::spawn(MockProviderConfig::default()).await;
        let state = state_with_oauth_account(&provider, "user-1").await;
        let token = sign_id_token(&serde_json::json!({
            "sub": "user-1",
            "iss": provider.base_url(),
            "aud": OAUTH_AUDIENCE,
            "exp": OAUTH_EXPIRY,
            "scope": "memory:read",
        }));
        let router = crate::http::router::build_router(state, None).expect("router builds");

        let sink = crate::logging::capture::install();
        let response = post_mcp_with_bearer(router, &token).await;

        assert_ne!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "an OIDC access token must clear the `/mcp` authenticator"
        );
        assert!(
            !response
                .headers()
                .contains_key(axum::http::header::WWW_AUTHENTICATE),
            "an authenticated request must not carry the bearer challenge"
        );
        // A credential the API-key path cannot parse is not a refusal: it may
        // be an access token, and this one is. Counting it as a refusal would
        // make every successful OAuth request look like an authentication
        // failure. The check is tied to this request's own id, so a parallel
        // test's refusal line cannot satisfy or break it.
        let request_id = response
            .headers()
            .get("x-request-id")
            .and_then(|value| value.to_str().ok())
            .expect("the response carries the request id")
            .to_string();
        assert!(
            !sink.lines().iter().any(|line| {
                line.contains("op=http.auth.rejected")
                    && line.contains(&format!("req={request_id}"))
            }),
            "an accepted OAuth token must not be logged as a refusal for its own \
             request {request_id}: {:?}",
            sink.lines()
        );
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn signed_oauth_token_without_memory_scope_is_forbidden() {
        let provider = MockProvider::spawn(MockProviderConfig::default()).await;
        let state = state_with_oauth_account(&provider, "user-1").await;
        let token = sign_id_token(&serde_json::json!({
            "sub": "user-1", "iss": provider.base_url(), "aud": OAUTH_AUDIENCE,
            "exp": OAUTH_EXPIRY, "scope": "openid",
        }));
        let router = crate::http::router::build_router(state, None).expect("router builds");
        let response = post_mcp_with_bearer(router, &token).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn signed_read_only_token_cannot_call_ingest() {
        let provider = MockProvider::spawn(MockProviderConfig::default()).await;
        let state = state_with_oauth_account(&provider, "user-1").await;
        let token = sign_id_token(&serde_json::json!({
            "sub": "user-1", "iss": provider.base_url(), "aud": OAUTH_AUDIENCE,
            "exp": OAUTH_EXPIRY, "scope": "memory:read",
        }));
        let router = crate::http::router::build_router(state, None).expect("router builds");
        let response = post_mcp_with_bearer_and_tool(router, &token, Some("ingest")).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn oidc_challenge_identifies_protected_resource_metadata() {
        let provider = MockProvider::spawn(MockProviderConfig::default()).await;
        let state = state_with_oauth_account(&provider, "user-1").await;
        let router = crate::http::router::build_router(state, None).expect("router builds");
        let response = post_mcp_with_bearer(router, "invalid").await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(
            response.headers()[header::WWW_AUTHENTICATE]
                .to_str()
                .unwrap()
                .contains(
                    "resource_metadata=\"http://localhost/.well-known/oauth-protected-resource\""
                )
        );
    }

    /// A well-formed access token whose subject no Account owns is refused: the
    /// fallback must not become an open door.
    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn an_access_token_for_an_unlinked_subject_is_denied_on_mcp() {
        let provider = MockProvider::spawn(MockProviderConfig::default()).await;
        let state = state_with_oauth_account(&provider, "user-1").await;
        let token = sign_id_token(&serde_json::json!({
            "sub": "nobody",
            "iss": provider.base_url(),
            "aud": OAUTH_AUDIENCE,
            "exp": OAUTH_EXPIRY,
        }));
        let router = crate::http::router::build_router(state, None).expect("router builds");

        let response = post_mcp_with_bearer(router, &token).await;

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(
            response
                .headers()
                .contains_key(axum::http::header::WWW_AUTHENTICATE),
            "a refused request must carry the bearer challenge"
        );
    }

    /// Where no OIDC method is configured the fallback is inert: a token that
    /// is not an API key is refused outright, whatever it claims.
    #[cfg(feature = "control-plane")]
    #[tokio::test]
    async fn the_access_token_fallback_is_inert_without_the_oidc_method() {
        let (builder, _store) = crate::http::test_state::HttpStateTestBuilder::local_admin().await;
        let state = builder.build().await.expect("composed local-admin state");
        let token = sign_id_token(&serde_json::json!({
            "sub": "user-1",
            "iss": "https://issuer.invalid",
            "aud": OAUTH_AUDIENCE,
            "exp": OAUTH_EXPIRY,
        }));
        let router = crate::http::router::build_router(state, None).expect("router builds");

        let sink = crate::logging::capture::install();
        let response = post_mcp_with_bearer(router, &token).await;

        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "a deployment with no OIDC method must accept no access token"
        );
        // With the OAuth path inert, the denial is final, so the refusal is
        // logged and counted here — once — with its bounded reason.
        assert!(
            sink.lines()
                .iter()
                .any(|line| line.contains("op=http.auth.rejected")
                    && line.contains("reason=parse")
                    && line.contains("WARN")),
            "a final denial of a non-API-key credential must be a logged refusal: {:?}",
            sink.lines()
        );
    }
}
