//! Browser control plane for account, local administrator and operator routes.
//! The HTTP router mounts the routes enabled by the deployment's authentication
//! methods. The handlers delegate workflows to the owning application modules.

pub mod account_api;
pub mod application;
#[cfg(feature = "control-plane")]
pub mod csrf;
#[cfg(feature = "control-plane")]
pub mod deletion;
pub mod error;
#[cfg(feature = "control-plane")]
pub mod local_admin;
#[cfg(feature = "control-plane")]
pub mod oidc;
pub mod operator;
#[cfg(feature = "control-plane")]
pub mod recent_auth;
pub(crate) mod secret;
#[cfg(feature = "control-plane")]
pub mod session;

/// The control plane uses Axum without its optional JSON extractor.
fn json_response(
    status: axum::http::StatusCode,
    data: &impl serde::Serialize,
) -> Result<axum::response::Response, error::ApiError> {
    use axum::response::IntoResponse;
    let body = serde_json::to_vec(data).map_err(|error| {
        error::ApiError::Internal(crate::MemoryError::Transient(format!(
            "serialize JSON response: {error}"
        )))
    })?;
    Ok((
        status,
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        body,
    )
        .into_response())
}
