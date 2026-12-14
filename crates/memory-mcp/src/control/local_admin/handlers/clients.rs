use super::{
    Rejection, get_ext, guard_session, json_response, map_error, no_content, no_store, parse_body,
    request_ctx, require_json_content_type,
};
use super::{make_client_service, require_recent_auth};
use crate::control::local_admin::RequireAdmin;
use crate::http::HttpState;
use crate::service::local_admin::contracts::{
    AdminKeyCreate, AdminPrincipal, ClientStateAction, KeyExpiry, LocalAdminError, LocalResult,
    PageRequest,
};
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, request::Parts};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

// ─── Client routes ────────────────────────────────────────

#[derive(Deserialize)]
pub struct PageQuery {
    pub after: Option<String>,
    pub limit: Option<u16>,
}

impl PageQuery {
    fn into_request(self) -> LocalResult<PageRequest> {
        let limit = self.limit.unwrap_or(50);
        if limit == 0 || limit > 100 {
            return Err(LocalAdminError::InvalidInput(
                "limit must be between 1 and 100".into(),
            ));
        }
        Ok(PageRequest {
            after: self.after.filter(|cursor| !cursor.is_empty()),
            limit,
        })
    }
}

fn idempotency_key(headers: &HeaderMap) -> Result<uuid::Uuid, Rejection> {
    let raw = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| {
            Rejection::new(
                StatusCode::BAD_REQUEST,
                "bad_request",
                "Idempotency-Key header is required",
            )
        })?;
    uuid::Uuid::parse_str(raw.trim()).map_err(|_| {
        Rejection::new(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "Idempotency-Key must be a UUID",
        )
    })
}

/// Trim outer whitespace and validate a user-supplied display or key
/// name: 1-100 Unicode scalar values, at most 400 UTF-8 bytes, no
/// control characters.
fn validate_name(raw: &str) -> LocalResult<String> {
    let trimmed = raw.trim();
    let scalars = trimmed.chars().count();
    if scalars == 0 {
        return Err(LocalAdminError::InvalidInput(
            "name must not be empty".into(),
        ));
    }
    if scalars > 100 {
        return Err(LocalAdminError::InvalidInput(
            "name must be at most 100 characters".into(),
        ));
    }
    if trimmed.len() > 400 {
        return Err(LocalAdminError::InvalidInput(
            "name must be at most 400 bytes".into(),
        ));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(LocalAdminError::InvalidInput(
            "name must not contain control characters".into(),
        ));
    }
    Ok(trimmed.to_string())
}

/// `GET /api/v1/admin/clients`
pub async fn list_clients(
    RequireAdmin(principal): RequireAdmin,
    State(state): State<Arc<HttpState>>,
    Query(query): Query<PageQuery>,
    request: axum::extract::Request,
) -> Response {
    let (parts, _body) = request.into_parts();
    let ext = match get_ext(&state) {
        Ok(ext) => ext,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let page = match query.into_request() {
        Ok(page) => page,
        Err(error) => return map_error(error).at(&parts).into_response(),
    };
    let service = make_client_service(ext, &state.config.api_key_pepper);
    match service.list(&principal.fence, page).await {
        Ok(items) => no_store(json_response(StatusCode::OK, &items)),
        Err(error) => map_error(error).at(&parts).into_response(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateClientRequest {
    pub display_name: String,
}

/// `POST /api/v1/admin/clients`
pub async fn create_client(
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
    if let Err(rejection) = require_recent_auth(&principal) {
        return rejection.at(&parts).into_response();
    }
    if let Err(rejection) = require_json_content_type(&parts) {
        return rejection.at(&parts).into_response();
    }
    let operation_id = match idempotency_key(&parts.headers) {
        Ok(id) => id,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let req: CreateClientRequest = match parse_body(body).await {
        Ok(req) => req,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let display_name = match validate_name(&req.display_name) {
        Ok(name) => name,
        Err(error) => return map_error(error).at(&parts).into_response(),
    };

    let ctx = request_ctx(&parts);
    let command = crate::provisioning::api::CreateClientCommand {
        authority: crate::provisioning::api::ClientAuthority {
            admin_id: principal.fence.admin_id.clone(),
            session_verifier: principal.fence.session_id.clone(),
            credential_generation: principal.fence.credential_generation,
            policy_epoch: principal.fence.policy.epoch,
            policy_methods: principal
                .fence
                .policy
                .methods
                .iter()
                .map(|method| match method {
                    crate::http::config::BrowserAuthMethod::Local => {
                        crate::identity::api::AuthMethod::Local
                    }
                    crate::http::config::BrowserAuthMethod::Oidc => {
                        crate::identity::api::AuthMethod::Oidc
                    }
                })
                .collect(),
            request_id: ctx.request_id,
        },
        operation_id,
        display_name,
        plan_version: ext.plan_version,
    };
    match crate::provisioning::api::create_client(
        ext.client_creation.as_ref(),
        command,
        chrono::Utc::now(),
    )
    .await
    .map_err(client_creation_rejection)
    {
        Ok(view) => {
            let mut response = no_store(json_response(StatusCode::ACCEPTED, &view));
            // Root-absolute inside the mount base: a spec-following client
            // follows `Location`, so it must stay under the prefix.
            if let Ok(value) = axum::http::HeaderValue::from_str(&format!(
                "{}/api/v1/admin/clients/{}",
                state.config.base_path, view.account_id
            )) {
                response
                    .headers_mut()
                    .insert(axum::http::header::LOCATION, value);
            }
            response
        }
        Err(rejection) => rejection.at(&parts).into_response(),
    }
}

/// Map a provisioning client-creation refusal onto the single local-admin
/// error table, so the route keeps its documented status/code pairs.
fn client_creation_rejection(error: crate::provisioning::api::ClientCreationError) -> Rejection {
    match error {
        crate::provisioning::api::ClientCreationError::InvalidInput(message) => {
            Rejection::new(StatusCode::BAD_REQUEST, "bad_request", &message)
        }
        crate::provisioning::api::ClientCreationError::ReauthenticationRequired => Rejection::new(
            StatusCode::FORBIDDEN,
            "reauth_required",
            "recent authentication required",
        ),
        crate::provisioning::api::ClientCreationError::Unauthorized => Rejection::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "administrator session required",
        ),
        crate::provisioning::api::ClientCreationError::Forbidden => {
            Rejection::new(StatusCode::FORBIDDEN, "forbidden", "request rejected")
        }
        crate::provisioning::api::ClientCreationError::NotFound => {
            Rejection::new(StatusCode::NOT_FOUND, "not_found", "not found")
        }
        crate::provisioning::api::ClientCreationError::IdempotencyConflict => Rejection::new(
            StatusCode::CONFLICT,
            "idempotency_conflict",
            "a different request already used this idempotency key",
        ),
        crate::provisioning::api::ClientCreationError::Unavailable => Rejection::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "temporarily_unavailable",
            "temporarily unavailable",
        ),
    }
}

/// `POST /api/v1/admin/clients/{account_id}/identity_invitation`
///
/// Issue an identity invitation (ADR-0057): a sealed OIDC provider round trip
/// that attaches the next attested identity to this client's Account. The
/// returned `authorize_url` is the invitation — hand it to whoever owns the
/// identity; the link is created only when they complete the provider
/// attestation. `replace_existing` swaps the Account's single mis-bound
/// identity instead of adding beside it.
pub async fn invite_client_identity(
    RequireAdmin(principal): RequireAdmin,
    State(state): State<Arc<HttpState>>,
    Path(account_id): Path<String>,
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
    if let Err(rejection) = require_recent_auth(&principal) {
        return rejection.at(&parts).into_response();
    }
    if let Err(rejection) = require_json_content_type(&parts) {
        return rejection.at(&parts).into_response();
    }
    let req: InviteIdentityRequest = match parse_body(body).await {
        Ok(req) => req,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    match crate::control::oidc::start_invite_flow(
        &state,
        &account_id,
        &principal.username,
        req.replace_existing,
    )
    .await
    {
        Ok(authorize_url) => no_store(json_response(
            StatusCode::OK,
            &InviteIdentityResponse { authorize_url },
        )),
        Err(error) => error.into_response(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InviteIdentityRequest {
    /// Swap the Account's single mis-bound identity instead of adding beside
    /// it (the remediation for an invitation the wrong person completed).
    #[serde(default)]
    pub replace_existing: bool,
}

#[derive(Serialize)]
pub struct InviteIdentityResponse {
    pub authorize_url: String,
}

/// `GET /api/v1/admin/clients/{account_id}`
pub async fn get_client(
    RequireAdmin(principal): RequireAdmin,
    State(state): State<Arc<HttpState>>,
    Path(account_id): Path<String>,
    request: axum::extract::Request,
) -> Response {
    let (parts, _body) = request.into_parts();
    let ext = match get_ext(&state) {
        Ok(ext) => ext,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let service = make_client_service(ext, &state.config.api_key_pepper);
    match service.get(&principal.fence, &account_id).await {
        Ok(view) => no_store(json_response(StatusCode::OK, &view)),
        Err(error) => map_error(error).at(&parts).into_response(),
    }
}

/// `GET /api/v1/admin/clients/{account_id}/keys`
pub async fn list_keys(
    RequireAdmin(principal): RequireAdmin,
    State(state): State<Arc<HttpState>>,
    Path(account_id): Path<String>,
    Query(query): Query<PageQuery>,
    request: axum::extract::Request,
) -> Response {
    let (parts, _body) = request.into_parts();
    let ext = match get_ext(&state) {
        Ok(ext) => ext,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let page = match query.into_request() {
        Ok(page) => page,
        Err(error) => return map_error(error).at(&parts).into_response(),
    };
    let service = make_client_service(ext, &state.config.api_key_pepper);
    match service.keys(&principal.fence, &account_id, page).await {
        Ok(items) => no_store(json_response(StatusCode::OK, &items)),
        Err(error) => map_error(error).at(&parts).into_response(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssueKeyRequest {
    pub name: String,
    pub expiry: KeyExpiry,
}

#[derive(Serialize)]
pub struct IssuedKeyResponse {
    pub id: String,
    pub name: String,
    pub secret: String,
    pub expires_at: Option<String>,
}

/// `POST /api/v1/admin/clients/{account_id}/keys`
pub async fn issue_key(
    RequireAdmin(principal): RequireAdmin,
    State(state): State<Arc<HttpState>>,
    Path(account_id): Path<String>,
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
    if let Err(rejection) = require_recent_auth(&principal) {
        return rejection.at(&parts).into_response();
    }
    if let Err(rejection) = require_json_content_type(&parts) {
        return rejection.at(&parts).into_response();
    }
    let operation_id = match idempotency_key(&parts.headers) {
        Ok(id) => id,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let req: IssueKeyRequest = match parse_body(body).await {
        Ok(req) => req,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let name = match validate_name(&req.name) {
        Ok(name) => name,
        Err(error) => return map_error(error).at(&parts).into_response(),
    };
    if let KeyExpiry::Days { days } = req.expiry
        && !(1..=3650).contains(&days)
    {
        return map_error(LocalAdminError::InvalidInput(
            "expiry days must be between 1 and 3650".into(),
        ))
        .into_response();
    }

    // The credential is generated and revealed exactly once by the service;
    // only its verifier is persisted.
    let command = AdminKeyCreate {
        name: name.clone(),
        expiry: req.expiry.clone(),
        operation_id,
    };
    let service = make_client_service(ext, &state.config.api_key_pepper);
    match service
        .issue_key(&principal.fence, &request_ctx(&parts), &account_id, command)
        .await
    {
        Ok(issued) => no_store(json_response(
            StatusCode::CREATED,
            &IssuedKeyResponse {
                id: issued.id,
                name: issued.name,
                secret: issued.secret,
                expires_at: issued.expires_at.map(|value| value.to_rfc3339()),
            },
        )),
        Err(error) => map_error(error).at(&parts).into_response(),
    }
}

/// `DELETE /api/v1/admin/clients/{account_id}/keys/{key_id}`
pub async fn revoke_key(
    RequireAdmin(principal): RequireAdmin,
    State(state): State<Arc<HttpState>>,
    Path((account_id, key_id)): Path<(String, String)>,
    request: axum::extract::Request,
) -> Response {
    let (parts, _body) = request.into_parts();
    let ext = match get_ext(&state) {
        Ok(ext) => ext,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    if let Err(rejection) = guard_session(ext, &state, &parts, &principal) {
        return rejection.at(&parts).into_response();
    }
    if let Err(rejection) = require_recent_auth(&principal) {
        return rejection.at(&parts).into_response();
    }
    let service = make_client_service(ext, &state.config.api_key_pepper);
    match service
        .revoke_key(&principal.fence, &request_ctx(&parts), &account_id, &key_id)
        .await
    {
        Ok(()) => no_store(StatusCode::NO_CONTENT.into_response()),
        Err(error) => map_error(error).at(&parts).into_response(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetStateRequest {
    pub expected_version: u64,
}

async fn set_client_state(
    state: Arc<HttpState>,
    principal: AdminPrincipal,
    parts: Parts,
    account_id: String,
    body: Body,
    action: ClientStateAction,
) -> Response {
    let ext = match get_ext(&state) {
        Ok(ext) => ext,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    if let Err(rejection) = guard_session(ext, &state, &parts, &principal) {
        return rejection.at(&parts).into_response();
    }
    if let Err(rejection) = require_recent_auth(&principal) {
        return rejection.at(&parts).into_response();
    }
    if let Err(rejection) = require_json_content_type(&parts) {
        return rejection.at(&parts).into_response();
    }
    let req: SetStateRequest = match parse_body(body).await {
        Ok(req) => req,
        Err(rejection) => return rejection.at(&parts).into_response(),
    };
    let service = make_client_service(ext, &state.config.api_key_pepper);
    match service
        .set_state(
            &principal.fence,
            &request_ctx(&parts),
            &account_id,
            req.expected_version,
            action,
        )
        .await
    {
        Ok(()) => no_content(),
        Err(error) => map_error(error).at(&parts).into_response(),
    }
}

/// `POST /api/v1/admin/clients/{account_id}/suspend`
pub async fn suspend_client(
    RequireAdmin(principal): RequireAdmin,
    State(state): State<Arc<HttpState>>,
    Path(account_id): Path<String>,
    request: axum::extract::Request,
) -> Response {
    let (parts, body) = request.into_parts();
    set_client_state(
        state,
        principal,
        parts,
        account_id,
        body,
        ClientStateAction::Suspend,
    )
    .await
}

/// `POST /api/v1/admin/clients/{account_id}/resume`
pub async fn resume_client(
    RequireAdmin(principal): RequireAdmin,
    State(state): State<Arc<HttpState>>,
    Path(account_id): Path<String>,
    request: axum::extract::Request,
) -> Response {
    let (parts, body) = request.into_parts();
    set_client_state(
        state,
        principal,
        parts,
        account_id,
        body,
        ClientStateAction::Resume,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn omitted_expiry_is_invalid_rather_than_non_expiring() {
        // Spec §8: "missing/null expiry is invalid rather than accidental
        // non-expiring issuance" — the strict DTO has no default.
        assert!(serde_json::from_str::<KeyExpiry>(r#"{"kind":"days","days":30}"#).is_ok());
        assert!(serde_json::from_str::<KeyExpiry>(r#"{"kind":"never"}"#).is_ok());
        assert!(
            serde_json::from_str::<KeyExpiry>(r#"{"kind":"unknown"}"#).is_err(),
            "an unknown expiry kind must be rejected"
        );
        assert!(
            serde_json::from_str::<KeyExpiry>(r#"{"kind":"days"}"#).is_err(),
            "a day-count expiry without days must be rejected"
        );
        assert!(
            serde_json::from_str::<KeyExpiry>(r#"{"kind":"never","bogus":30}"#).is_err(),
            "a stray field must not be silently ignored"
        );
        assert!(
            serde_json::from_str::<KeyExpiry>(r#"{"days":30}"#).is_err(),
            "a missing kind must be rejected"
        );
        assert!(
            serde_json::from_str::<IssueKeyRequest>(
                r#"{"name":"k","expiry":{"kind":"never"},"extra":1}"#,
            )
            .is_err(),
            "unknown request fields must be rejected"
        );
    }

    #[test]
    fn page_limits_match_the_documented_bounds() {
        let too_small = PageQuery {
            after: None,
            limit: Some(0),
        };
        assert!(too_small.into_request().is_err());
        let too_large = PageQuery {
            after: None,
            limit: Some(101),
        };
        assert!(too_large.into_request().is_err());
        let default = PageQuery {
            after: None,
            limit: None,
        }
        .into_request()
        .expect("default page");
        assert_eq!(default.limit, 50);
        let max = PageQuery {
            after: None,
            limit: Some(100),
        }
        .into_request()
        .expect("maximum page");
        assert_eq!(max.limit, 100);
    }
}
