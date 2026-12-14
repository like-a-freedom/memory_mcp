//! Same-origin API client for the local administrator surface.
//!
//! This module is separate from [`crate::api`] on purpose: the local admin
//! routes have their own JSON shapes, their own error envelope and two distinct
//! CSRF families (pre-auth and session bound). The OIDC/account client is left
//! untouched.
//!
//! Rules encoded here:
//!
//! * Every request is a relative, same-origin path. The `fetch` credentials
//!   mode is left at its default (`same-origin`) — gloo-net does not re-export
//!   `RequestCredentials`, and the default is exactly the required mode, so no
//!   `omit`/`include` override is ever applied.
//! * `204 No Content` is never handed to a JSON decoder.
//! * Credential POSTs (`login`, `activate`, `reset`, `reauth`) and key issuance
//!   are never retried automatically; nothing in this module loops on failure.
//! * No password, one-time code, CSRF token or key secret is written to
//!   `localStorage`, `sessionStorage` or `IndexedDB` — this module never touches
//!   those APIs, and secrets are redacted from `Debug`.
//! * Idempotency ids are generated once per deliberate user action, from the
//!   browser CSPRNG only.

use std::fmt;

use gloo_net::http::{Request, RequestBuilder};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

mod browser;
mod dates;
pub use browser::{
    OperationId, browser_now_millis, copy_to_clipboard, fresh_operation_id, sleep_ms,
};
pub use dates::{civil_from_days, parse_rfc3339_millis};

// ─── Routes ───────────────────────────────────────────────

/// `GET` — the enabled browser authentication methods,
/// `{"methods":["local","oidc"]}`.
pub const PATH_AUTH_CONFIG: &str = "/api/v1/auth/config";
/// `GET` — start the OIDC authorization-code flow. The server mounts it at
/// `/auth/oidc/authorize` (`http/router.rs`), **not** under `/api/v1`; a link
/// that guessed the API prefix would 404.
pub const PATH_OIDC_AUTHORIZE: &str = "/auth/oidc/authorize";
/// `GET` — short-lived pre-auth CSRF token.
pub const PATH_PREAUTH_CSRF: &str = "/api/v1/auth/local/csrf";
/// `POST` — validate a challenge code without consuming it.
pub const PATH_CHALLENGE: &str = "/api/v1/auth/local/challenge";
/// `POST` — activate the first administrator.
pub const PATH_ACTIVATE: &str = "/api/v1/auth/local/activate";
/// `POST` — reset an administrator password.
pub const PATH_RESET: &str = "/api/v1/auth/local/reset";
/// `POST` — establish an administrator session.
pub const PATH_LOGIN: &str = "/api/v1/auth/local/login";
/// `GET` — current administrator session.
pub const PATH_SESSION: &str = "/api/v1/admin/session";
/// `POST` — rotate the session after re-entering the password.
pub const PATH_REAUTH: &str = "/api/v1/admin/reauth";
/// `POST` — revoke the presented session.
pub const PATH_LOGOUT: &str = "/api/v1/admin/logout";
/// `GET`/`POST` — client collection.
pub const PATH_CLIENTS: &str = "/api/v1/admin/clients";

/// CSRF header required on every local mutation.
pub const HEADER_CSRF: &str = "X-CSRF-Token";
/// Idempotency header required on client creation and key issuance.
pub const HEADER_IDEMPOTENCY: &str = "Idempotency-Key";

/// Browser authentication method reporting local username/password login.
pub const METHOD_LOCAL: &str = "local";
/// Browser authentication method delegating to an external identity provider.
pub const METHOD_OIDC: &str = "oidc";

/// Default and maximum page size accepted by the backend.
pub const MAX_PAGE_LIMIT: u16 = 100;
/// Smallest page size the UI will request.
pub const MIN_PAGE_LIMIT: u16 = 1;

/// Bounds for an explicit day-count expiry.
pub const MIN_EXPIRY_DAYS: u32 = 1;
/// Bounds for an explicit day-count expiry.
pub const MAX_EXPIRY_DAYS: u32 = 3_650;

/// Maximum length of a display or key name, in Unicode scalar values.
pub const MAX_NAME_SCALARS: usize = 100;
/// Maximum length of a display or key name, in UTF-8 bytes.
pub const MAX_NAME_BYTES: usize = 400;

/// Longest backend-supplied note the UI will render.
const MAX_NOTE_SCALARS: usize = 200;

// ─── Error ────────────────────────────────────────────────

/// Failure from a local admin API call.
///
/// `message` and `key_id` are backend diagnostics: they are kept for debugging
/// and are never rendered. Operator-facing copy comes from
/// [`AdminApiError::user_message`], [`AdminApiError::login_message`] or
/// [`AdminApiError::challenge_message`], which map the stable `code` to fixed
/// strings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminApiError {
    /// HTTP status, or `0` when the request never reached the backend.
    pub status: u16,
    /// Stable backend error code (the local envelope, not the OIDC mapper).
    pub code: String,
    /// Backend diagnostic. Never displayed.
    pub message: String,
    /// Present only for `secret_already_issued`.
    pub key_id: Option<String>,
    /// Backend request correlation id. Never displayed; kept so an operator can
    /// quote it to support when reporting a failure.
    #[serde(default)]
    pub correlation_id: Option<String>,
}

#[derive(Deserialize)]
struct ErrorEnvelope {
    error: ErrorDetail,
    #[serde(default)]
    correlation_id: Option<String>,
}

#[derive(Deserialize)]
struct ErrorDetail {
    code: String,
    message: String,
    #[serde(default)]
    key_id: Option<String>,
}

impl AdminApiError {
    /// Parse the backend envelope
    /// `{"error":{"code":…,"message":…,"key_id"?},"correlation_id":…}`.
    ///
    /// A body that is not that envelope (proxy HTML, truncated JSON, empty)
    /// degrades to a synthetic `unknown_error`; unparsed backend text is never
    /// surfaced to the operator.
    pub fn from_response(status: u16, body: &str) -> Self {
        match serde_json::from_str::<ErrorEnvelope>(body) {
            Ok(envelope) => Self {
                status,
                code: envelope.error.code,
                message: envelope.error.message,
                key_id: envelope.error.key_id,
                correlation_id: envelope.correlation_id,
            },
            Err(_) => Self {
                status,
                code: "unknown_error".to_owned(),
                message: "unparseable error response".to_owned(),
                key_id: None,
                correlation_id: None,
            },
        }
    }

    /// The request could not be sent at all (network, CSP, abort).
    fn transport(detail: &str) -> Self {
        Self {
            status: 0,
            code: "transport_error".to_owned(),
            message: detail.to_owned(),
            key_id: None,
            correlation_id: None,
        }
    }

    #[cfg(test)]
    fn transport_error_for_test() -> Self {
        Self::transport("network failure")
    }

    /// A successful response body was empty where a body was required.
    fn empty_body(status: u16) -> Self {
        Self {
            status,
            code: "empty_response".to_owned(),
            message: "expected a JSON body but the response was empty".to_owned(),
            key_id: None,
            correlation_id: None,
        }
    }

    /// A successful response body was not the expected JSON shape.
    fn malformed_body(status: u16) -> Self {
        Self {
            status,
            code: "malformed_response".to_owned(),
            message: "response body did not match the expected shape".to_owned(),
            key_id: None,
            correlation_id: None,
        }
    }

    /// The response carried a success status the contract does not allow there.
    fn unexpected_status(status: u16) -> Self {
        Self {
            status,
            code: "unexpected_status".to_owned(),
            message: "unexpected success status for this endpoint".to_owned(),
            key_id: None,
            correlation_id: None,
        }
    }

    /// No session CSRF token is held by this client, so a session mutation
    /// cannot be attempted.
    fn missing_session_csrf() -> Self {
        Self {
            status: 0,
            code: "session_missing".to_owned(),
            message: "no session CSRF token is held by this client".to_owned(),
            key_id: None,
            correlation_id: None,
        }
    }

    /// The browser exposed no secure random source.
    fn no_crypto() -> Self {
        Self {
            status: 0,
            code: "no_crypto".to_owned(),
            message: "the browser exposed no cryptography API".to_owned(),
            key_id: None,
            correlation_id: None,
        }
    }

    /// The browser refused or does not provide clipboard access.
    fn clipboard_unavailable() -> Self {
        Self {
            status: 0,
            code: "clipboard_unavailable".to_owned(),
            message: "the clipboard API is unavailable or refused the write".to_owned(),
            key_id: None,
            correlation_id: None,
        }
    }

    /// The session is valid but too old for this operation: the operator must
    /// re-enter the password, and the UI retries only after an explicit click.
    pub fn is_reauth_required(&self) -> bool {
        self.code == "reauth_required"
    }

    /// No usable administrator session is behind this request.
    ///
    /// On the login form the same status means rejected credentials; only the
    /// calling page knows which reading applies.
    pub fn is_unauthenticated(&self) -> bool {
        self.status == 401 || self.code == "session_missing"
    }

    /// Whether a page should ask the operator to sign in again.
    pub fn ends_session(&self) -> bool {
        self.is_unauthenticated() || self.code == "session_expired"
    }

    /// Fixed operator-facing copy for an authenticated admin page.
    ///
    /// Never interpolates `message`, `key_id`, or any other backend string.
    pub fn user_message(&self) -> &'static str {
        match self.code.as_str() {
            "throttled" => "Too many attempts. Wait a few minutes before trying again.",
            "reauth_required" => "Confirm your password to continue.",
            "session_missing" | "session_expired" => "Your session ended. Sign in again.",
            "unauthorized" | "unauthenticated" => "You are signed out. Sign in again to continue.",
            "forbidden" => "That action was refused. Reload the page and try again.",
            "not_found" => "That client or key no longer exists.",
            "conflict" | "idempotency_conflict" => {
                "The client changed since this page was loaded. Reload and try again."
            }
            "secret_already_issued" => {
                "A secret was already issued for this request. Revoke that key and issue a new one."
            }
            "bad_request" => "The request was rejected. Check the values and try again.",
            "temporarily_unavailable" => {
                "The service is temporarily unavailable. Try again shortly."
            }
            "internal_error" => "The service reported an internal error. Try again shortly.",
            "not_implemented" => "This operation is not available in this build.",
            "empty_response" | "malformed_response" | "unexpected_status" => {
                "The service answered in a way this page did not expect. Try again."
            }
            "no_crypto" => {
                "This browser cannot generate a secure operation id. Use a current browser over HTTPS."
            }
            "clipboard_unavailable" => {
                "The secret could not be copied automatically. Select it and copy it manually before closing this panel."
            }
            "transport_error" => {
                "The request could not be sent. Check your connection and try again."
            }
            _ => "The request failed. Try again.",
        }
    }

    /// Copy for the sign-in form. A rejected credential POST and an expired
    /// session share one status code, and only this form is about credentials.
    pub fn login_message(&self) -> &'static str {
        match self.code.as_str() {
            "throttled" => "Too many attempts. Wait a few minutes before trying again.",
            "temporarily_unavailable" | "internal_error" | "transport_error" => self.user_message(),
            _ => "Sign-in failed. Check your username and password.",
        }
    }

    /// Copy for the activation/reset forms: every code failure reads the same
    /// so the form cannot become an oracle for which codes exist.
    pub fn challenge_message(&self) -> &'static str {
        match self.code.as_str() {
            "throttled" => "Too many attempts. Wait a few minutes before trying again.",
            "temporarily_unavailable" | "internal_error" | "transport_error" => self.user_message(),
            _ => {
                "That code could not be used. It may be invalid, expired or already used. Ask an operator to generate a new one with the CLI."
            }
        }
    }
}

impl fmt::Display for AdminApiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // `message` is deliberately excluded: it is backend text and this
        // Display is the only place a caller could accidentally log it.
        write!(formatter, "admin api error {}", self.code)
    }
}

// ─── Wire DTOs ────────────────────────────────────────────

/// `GET /api/v1/auth/config` response: the enabled browser authentication
/// methods (ADR-0057).
///
/// A deployment serves a *set*, so this is a list rather than one value, and the
/// login page renders one form per entry it recognises. An entry it does not
/// recognise is ignored rather than fatal: a newer server may offer a method this
/// build has no form for, and the ones it does know still work.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AuthConfig {
    #[serde(default)]
    pub methods: Vec<String>,
}

impl AuthConfig {
    /// Whether the deployment offers the administrator's password door.
    pub fn has_local(&self) -> bool {
        self.methods.iter().any(|method| method == METHOD_LOCAL)
    }

    /// Whether the deployment offers the identity-provider redirect.
    pub fn has_oidc(&self) -> bool {
        self.methods.iter().any(|method| method == METHOD_OIDC)
    }
}

/// `GET /api/v1/auth/local/csrf` response.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CsrfResponse {
    pub csrf_token: String,
}

/// `POST /api/v1/auth/local/challenge` response: no credential data, and only
/// returned for material that is currently valid.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ChallengeResponse {
    pub username: String,
    pub expires_at: String,
}

/// `GET /api/v1/admin/session` response.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct SessionResponse {
    pub admin_id: String,
    pub username: String,
    pub auth_time: String,
    pub absolute_expiry: String,
    pub csrf_token: String,
}

impl fmt::Debug for SessionResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The session CSRF token is a credential: redacted from Debug.
        formatter
            .debug_struct("SessionResponse")
            .field("admin_id", &self.admin_id)
            .field("username", &self.username)
            .field("auth_time", &self.auth_time)
            .field("absolute_expiry", &self.absolute_expiry)
            .field("csrf_token", &"<redacted>")
            .finish()
    }
}

/// A client as returned by every `/api/v1/admin/clients` route.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ClientView {
    pub account_id: String,
    pub tenant_id: String,
    pub display_name: String,
    pub account_status: String,
    pub tenant_status: String,
    pub plan_version: u32,
    pub schema_version: u32,
    /// Compare-and-set version for suspend/resume.
    pub version: u64,
    /// Safe, bounded reason when provisioning did not complete.
    #[serde(default)]
    pub provisioning_reason: Option<String>,
}

/// Tenant statuses that have not reached a terminal state.
const TENANT_PROVISIONING: [&str; 3] = ["reserved", "namespace_creating", "migrating"];

impl ClientView {
    /// The client finished provisioning and can serve data.
    pub fn is_ready(&self) -> bool {
        self.account_status == "active" && self.tenant_status == "ready"
    }

    /// Provisioning is still in flight, so the row is worth polling.
    pub fn is_provisioning(&self) -> bool {
        TENANT_PROVISIONING.contains(&self.tenant_status.as_str())
    }

    /// Provisioning ended in failure.
    pub fn is_failed(&self) -> bool {
        self.tenant_status == "failed"
    }

    /// The coherent suspended pair created by this admin workflow.
    pub fn is_suspended(&self) -> bool {
        self.account_status == "suspended" && self.tenant_status == "suspended"
    }

    /// Only a ready client can be suspended.
    pub fn can_suspend(&self) -> bool {
        self.is_ready()
    }

    /// Only a coherently suspended client can be resumed; an unfinished
    /// tenant is never offered as resumable.
    pub fn can_resume(&self) -> bool {
        self.is_suspended()
    }

    /// Keys can be issued only while the client is ready.
    pub fn can_issue_keys(&self) -> bool {
        self.is_ready()
    }

    /// Human-readable provisioning state.
    pub fn state_label(&self) -> &str {
        self.tenant_status.as_str()
    }

    /// Whether the row should be polled for further changes.
    pub fn stays_visible_when_polling(&self) -> bool {
        self.is_provisioning()
    }

    /// Bounded, control-character-free rendering of the backend reason.
    pub fn safe_provisioning_reason(&self) -> Option<String> {
        self.provisioning_reason.as_deref().map(sanitize_note)
    }
}

/// `POST /api/v1/admin/clients` response body: the created client's view.
///
/// The backend answers `202 Accepted` with the same shape `GET` returns, so
/// this is an alias rather than a second struct that could drift.
pub type CreateClientResponse = ClientView;

/// A cursor-paginated collection.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    #[serde(default)]
    pub next_cursor: Option<String>,
}

/// Key metadata as returned by `GET /api/v1/admin/clients/{id}/keys`.
///
/// Never includes the secret.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ApiKeyMeta {
    pub id: String,
    pub name: String,
    pub status: String,
    pub created_at: String,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub last_used_at: Option<String>,
}

/// Derived key status. Expiry is computed from the timestamp; the backend
/// stores only `active`/`revoked`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyDisplayStatus {
    Active,
    Revoked,
    Expired,
}

impl KeyDisplayStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Revoked => "revoked",
            Self::Expired => "expired",
        }
    }
}

impl ApiKeyMeta {
    /// Derive the status shown to the operator.
    ///
    /// `now_millis` is the browser clock; when it (or the timestamp) cannot be
    /// read, the server-reported status is used unchanged. Expiry is inclusive:
    /// a key is already invalid at its exact expiry instant.
    pub fn display_status(&self, now_millis: Option<i64>) -> KeyDisplayStatus {
        KeyDisplayStatus::from_key(&self.status, self.expires_at.as_deref(), now_millis)
    }
}

impl KeyDisplayStatus {
    pub fn from_key(status: &str, expires_at: Option<&str>, now_millis: Option<i64>) -> Self {
        if status == "revoked" {
            return KeyDisplayStatus::Revoked;
        }
        match (expires_at.and_then(parse_rfc3339_millis), now_millis) {
            (Some(expires_at), Some(now)) if now >= expires_at => KeyDisplayStatus::Expired,
            _ => KeyDisplayStatus::Active,
        }
    }
}

/// `POST /api/v1/admin/clients/{id}/keys` response: the only occurrence of the
/// key secret.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct CreatedKey {
    pub id: String,
    pub name: String,
    pub secret: String,
    #[serde(default)]
    pub expires_at: Option<String>,
}

impl fmt::Debug for CreatedKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The secret is a credential: redacted from Debug.
        formatter
            .debug_struct("CreatedKey")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("secret", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// Explicit expiry choice for a new key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KeyExpiry {
    Never,
    Days { days: u32 },
}

/// Which challenge a pasted code belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChallengeKind {
    Activate,
    Reset,
}

impl ChallengeKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Activate => "activate",
            Self::Reset => "reset",
        }
    }
}

/// Which coherent state change the operator asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientStateAction {
    Suspend,
    Resume,
}

impl ClientStateAction {
    const fn path_segment(self) -> &'static str {
        match self {
            Self::Suspend => "suspend",
            Self::Resume => "resume",
        }
    }
}

// ─── Validation ───────────────────────────────────────────

/// Why an operator-supplied name was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    Empty,
    ControlCharacters,
    TooManyBytes,
    TooManyScalars,
}

impl NameError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Empty => "Enter a name.",
            Self::ControlCharacters => "The name contains characters that are not allowed.",
            Self::TooManyBytes => "The name is too long (400 bytes maximum).",
            Self::TooManyScalars => "The name is too long (100 characters maximum).",
        }
    }
}

/// Trim outer whitespace and validate an operator-supplied name.
///
/// Returns the exact value to send: the backend applies the same rule, so the
/// UI never submits something it would itself reject.
pub fn validate_name(raw: &str) -> Result<String, NameError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(NameError::Empty);
    }
    if trimmed.chars().any(char::is_control) {
        return Err(NameError::ControlCharacters);
    }
    if trimmed.len() > MAX_NAME_BYTES {
        return Err(NameError::TooManyBytes);
    }
    if trimmed.chars().count() > MAX_NAME_SCALARS {
        return Err(NameError::TooManyScalars);
    }
    Ok(trimmed.to_owned())
}

/// Why an expiry choice was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpiryError {
    Blank,
    BothSupplied,
    NotADayCount,
    OutOfRange,
}

impl ExpiryError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Blank => "Choose how long the key should last.",
            Self::BothSupplied => "Choose either a day count or “never”, not both.",
            Self::NotADayCount => "Enter the number of days as a whole number.",
            Self::OutOfRange => "Enter between 1 and 3650 days, or choose “never”.",
        }
    }
}

/// Validate the explicit expiry selection.
///
/// `never` is the "Never expires" choice; `days` is the raw text of the
/// day-count field. There is no silent default: a blank choice is rejected
/// instead of being read as "never", and supplying both is rejected instead of
/// picking one.
pub fn parse_expiry(never: bool, days: &str) -> Result<KeyExpiry, ExpiryError> {
    let days = days.trim();
    if never {
        if days.is_empty() {
            return Ok(KeyExpiry::Never);
        }
        return Err(ExpiryError::BothSupplied);
    }
    if days.is_empty() {
        return Err(ExpiryError::Blank);
    }
    if !days.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ExpiryError::NotADayCount);
    }
    let parsed = days.parse::<u32>().map_err(|_| ExpiryError::NotADayCount)?;
    if !(MIN_EXPIRY_DAYS..=MAX_EXPIRY_DAYS).contains(&parsed) {
        return Err(ExpiryError::OutOfRange);
    }
    Ok(KeyExpiry::Days { days: parsed })
}

/// Whether an idempotency id must be kept for a manual retry.
///
/// A refusal the backend answered is a definite "nothing was created", so the
/// next attempt is a fresh action with a fresh id. Only an unknown outcome —
/// the request never arrived, or an infrastructure failure that may have
/// committed — keeps the id, because reusing it is what makes the retry safe.
pub fn keeps_operation_id(failure: &AdminApiError) -> bool {
    matches!(
        failure.code.as_str(),
        "transport_error" | "temporarily_unavailable" | "internal_error"
    )
}

/// Clamp a requested page size into the documented range.
pub const fn page_limit(limit: u16) -> u16 {
    if limit < MIN_PAGE_LIMIT {
        MIN_PAGE_LIMIT
    } else if limit > MAX_PAGE_LIMIT {
        MAX_PAGE_LIMIT
    } else {
        limit
    }
}

/// Render a backend-supplied note as bounded plain text.
///
/// Control characters become spaces rather than being dropped, so words from
/// wrapped lines stay separated, and the result never injects a line break or
/// a control sequence into the page.
pub fn sanitize_note(raw: &str) -> String {
    raw.chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .take(MAX_NOTE_SCALARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Percent-encode one path segment.
///
/// Identifiers are opaque and server-generated; encoding them (including `/`,
/// `:`, `..`) keeps a crafted id from addressing a different route.
pub fn encode_path_segment(segment: &str) -> String {
    let mut encoded = String::with_capacity(segment.len());
    for byte in segment.as_bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');
        if unreserved {
            encoded.push(char::from(*byte));
        } else {
            encoded.push('%');
            encoded.push(char::from_digit(u32::from(*byte) >> 4, 16).unwrap_or('0'));
            encoded.push(char::from_digit(u32::from(*byte) & 0x0f, 16).unwrap_or('0'));
        }
    }
    encoded
}

fn client_path(account_id: &str) -> String {
    format!("{PATH_CLIENTS}/{}", encode_path_segment(account_id))
}

fn keys_path(account_id: &str) -> String {
    format!("{}/keys", client_path(account_id))
}

fn key_path(account_id: &str, key_id: &str) -> String {
    format!("{}/{}", keys_path(account_id), encode_path_segment(key_id))
}

fn state_path(account_id: &str, action: ClientStateAction) -> String {
    format!("{}/{}", client_path(account_id), action.path_segment())
}

// ─── Response handling ────────────────────────────────────

/// Accept a successful response that carries no body.
///
/// Takes only the status: a `204 No Content` has nothing to decode, so this
/// helper cannot accidentally hand an empty body to a JSON parser.
pub fn accept_no_content(status: u16) -> Result<(), AdminApiError> {
    (200..300)
        .contains(&status)
        .ok_or_else(|| AdminApiError::from_response(status, ""))
}

/// Require one exact success status.
///
pub fn accept_status(status: u16, expected: u16) -> Result<(), AdminApiError> {
    (status == expected).ok_or_else(|| AdminApiError::unexpected_status(status))
}

/// Decode a successful JSON response body.
///
/// Bodyless endpoints use [`accept_no_content`] instead; an empty body reaching
/// this function is a contract violation and is reported as one rather than
/// being decoded again.
pub fn parse_json_body<T: DeserializeOwned>(status: u16, body: &str) -> Result<T, AdminApiError> {
    if body.is_empty() {
        return Err(AdminApiError::empty_body(status));
    }
    serde_json::from_str(body).map_err(|_| AdminApiError::malformed_body(status))
}

// ─── Session CSRF ─────────────────────────────────────────

/// Session-bound CSRF token from `GET /api/v1/admin/session`.
///
/// Held in component state only: never in `localStorage`, `sessionStorage`,
/// `IndexedDB`, a URL, or a `Debug` rendering.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionCsrf(String);

impl SessionCsrf {
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }

    fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SessionCsrf {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SessionCsrf(<redacted>)")
    }
}

// ─── Client ───────────────────────────────────────────────

/// Same-origin client for the local administrator API.
///
/// The session CSRF token lives in memory only, for as long as this value is
/// alive; components hold it in a signal, so it disappears on unmount and on
/// page reload.
#[derive(Clone)]
pub struct AdminApi {
    session_csrf: Option<SessionCsrf>,
}

impl fmt::Debug for AdminApi {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AdminApi")
            .field(
                "session_csrf",
                &self.session_csrf.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

impl Default for AdminApi {
    fn default() -> Self {
        Self::new()
    }
}

impl AdminApi {
    /// A client with no session token: usable for the public and pre-auth
    /// routes, and it will refuse session mutations until
    /// [`AdminApi::with_session_csrf`] supplies a token.
    pub const fn new() -> Self {
        Self { session_csrf: None }
    }

    /// Adopt the session CSRF token returned by `GET /api/v1/admin/session`.
    pub fn with_session_csrf(mut self, csrf: SessionCsrf) -> Self {
        self.session_csrf = Some(csrf);
        self
    }

    /// Drop the session token (logout, session expiry), whatever the server
    /// answered.
    pub fn forget_session(&mut self) {
        self.session_csrf = None;
    }

    fn session_csrf(&self) -> Result<&str, AdminApiError> {
        self.session_csrf
            .as_ref()
            .map(SessionCsrf::as_str)
            .ok_or_else(AdminApiError::missing_session_csrf)
    }

    async fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T, AdminApiError> {
        let request = Request::get(&crate::base::url(path))
            .build()
            .map_err(|error| AdminApiError::transport(&error.to_string()))?;
        self.send_json(request, None).await
    }

    /// Decode a JSON response body, optionally requiring one exact status.
    async fn send_json<T: DeserializeOwned>(
        &self,
        request: Request,
        expected: Option<u16>,
    ) -> Result<T, AdminApiError> {
        let response = request
            .send()
            .await
            .map_err(|error| AdminApiError::transport(&error.to_string()))?;
        let status = response.status();
        if !response.ok() {
            let body = response.text().await.unwrap_or_default();
            return Err(AdminApiError::from_response(status, &body));
        }
        if let Some(expected) = expected {
            accept_status(status, expected)?;
        }
        let body = response
            .text()
            .await
            .map_err(|error| AdminApiError::transport(&error.to_string()))?;
        parse_json_body::<T>(status, &body)
    }

    async fn send_without_body(&self, request: Request) -> Result<(), AdminApiError> {
        let response = request
            .send()
            .await
            .map_err(|error| AdminApiError::transport(&error.to_string()))?;
        let status = response.status();
        if !response.ok() {
            let body = response.text().await.unwrap_or_default();
            return Err(AdminApiError::from_response(status, &body));
        }
        // Success: the body is deliberately not read.
        accept_no_content(status)
    }

    /// `GET /api/v1/auth/config` — which sign-in methods this deployment
    /// serves.
    pub async fn auth_config(&self) -> Result<AuthConfig, AdminApiError> {
        self.get_json(PATH_AUTH_CONFIG).await
    }

    /// `GET /api/v1/auth/local/csrf` — short-lived pre-auth CSRF token.
    ///
    /// The token is returned to the caller and never retained here.
    pub async fn preauth_csrf(&self) -> Result<CsrfResponse, AdminApiError> {
        self.get_json(PATH_PREAUTH_CSRF).await
    }

    /// `POST /api/v1/auth/local/challenge` — validate a code without consuming
    /// it. Never retried automatically.
    pub async fn inspect(
        &self,
        code: &str,
        kind: ChallengeKind,
    ) -> Result<ChallengeResponse, AdminApiError> {
        let csrf = self.preauth_csrf().await?.csrf_token;
        let request = Request::post(&crate::base::url(PATH_CHALLENGE))
            .header(HEADER_CSRF, &csrf)
            .json(&ChallengeBody {
                code,
                kind: kind.as_str(),
            })
            .map_err(|error| AdminApiError::transport(&error.to_string()))?;
        self.send_json(request, None).await
    }

    /// `POST /api/v1/auth/local/activate` — set the first admin password.
    ///
    /// Never retried automatically.
    pub async fn activate(&self, code: &str, password: &str) -> Result<(), AdminApiError> {
        let csrf = self.preauth_csrf().await?.csrf_token;
        let request = self
            .finish_request(PATH_ACTIVATE, &csrf, code, password)
            .map_err(|error| AdminApiError::transport(&error.to_string()))?;
        self.send_without_body(request).await
    }

    /// `POST /api/v1/auth/local/reset` — replace an admin password.
    ///
    /// Never retried automatically.
    pub async fn reset(&self, code: &str, password: &str) -> Result<(), AdminApiError> {
        let csrf = self.preauth_csrf().await?.csrf_token;
        let request = self
            .finish_request(PATH_RESET, &csrf, code, password)
            .map_err(|error| AdminApiError::transport(&error.to_string()))?;
        self.send_without_body(request).await
    }

    fn finish_request(
        &self,
        path: &str,
        csrf: &str,
        code: &str,
        password: &str,
    ) -> Result<Request, gloo_net::Error> {
        Request::post(&crate::base::url(path))
            .header(HEADER_CSRF, csrf)
            .json(&FinishBody { code, password })
    }

    /// `POST /api/v1/auth/local/login` — establish an admin session.
    ///
    /// Never retried automatically: a rejected credential POST must remain one
    /// deliberate attempt and must not multiply the throttle budget.
    pub async fn login(&self, username: &str, password: &str) -> Result<(), AdminApiError> {
        let csrf = self.preauth_csrf().await?.csrf_token;
        let request = Request::post(&crate::base::url(PATH_LOGIN))
            .header(HEADER_CSRF, &csrf)
            .json(&LoginBody { username, password })
            .map_err(|error| AdminApiError::transport(&error.to_string()))?;
        self.send_without_body(request).await
    }

    /// `GET /api/v1/admin/session` — current session and its CSRF token.
    pub async fn session(&self) -> Result<SessionResponse, AdminApiError> {
        self.get_json(PATH_SESSION).await
    }

    /// `POST /api/v1/admin/reauth` — rotate the session after the operator
    /// re-enters the password. Never retried automatically.
    pub async fn reauth(&self, password: &str) -> Result<(), AdminApiError> {
        let csrf = self.session_csrf()?;
        let request = Request::post(&crate::base::url(PATH_REAUTH))
            .header(HEADER_CSRF, csrf)
            .json(&ReauthBody { password })
            .map_err(|error| AdminApiError::transport(&error.to_string()))?;
        self.send_without_body(request).await
    }

    /// `POST /api/v1/admin/logout` — revoke the presented session.
    ///
    /// With no token held there is no session to protect, so the request is
    /// still sent unauthenticated: the backend documents that a repeat logout
    /// returns `204` without touching another session.
    pub async fn logout(&self) -> Result<(), AdminApiError> {
        let mut request = Request::post(&crate::base::url(PATH_LOGOUT));
        if let Some(csrf) = self.session_csrf.as_ref() {
            request = request.header(HEADER_CSRF, csrf.as_str());
        }
        let request = request
            .build()
            .map_err(|error| AdminApiError::transport(&error.to_string()))?;
        self.send_without_body(request).await
    }

    /// `GET /api/v1/admin/clients?after=&limit=` — one page of clients.
    pub async fn clients(
        &self,
        after: Option<&str>,
        limit: u16,
    ) -> Result<Page<ClientView>, AdminApiError> {
        let request = page_request(Request::get(&crate::base::url(PATH_CLIENTS)), after, limit)?;
        self.send_json(request, None).await
    }

    /// `POST /api/v1/admin/clients` — create one client.
    ///
    /// The caller generates `operation_id` once per deliberate create action and
    /// reuses it for any manual retry, so a lost response cannot create a second
    /// client.
    pub async fn create_client(
        &self,
        display_name: &str,
        operation_id: &OperationId,
    ) -> Result<CreateClientResponse, AdminApiError> {
        let csrf = self.session_csrf()?;
        let request = Request::post(&crate::base::url(PATH_CLIENTS))
            .header(HEADER_CSRF, csrf)
            .header(HEADER_IDEMPOTENCY, operation_id.as_str())
            .json(&CreateClientBody { display_name })
            .map_err(|error| AdminApiError::transport(&error.to_string()))?;
        // The created view arrives as `202 Accepted` with a `Location` header;
        // this client reads the body only.
        self.send_json(request, None).await
    }

    /// `GET /api/v1/admin/clients/{account_id}` — one client's metadata.
    pub async fn client(&self, account_id: &str) -> Result<ClientView, AdminApiError> {
        self.get_json(&client_path(account_id)).await
    }

    /// `GET /api/v1/admin/clients/{account_id}/keys` — one page of key
    /// metadata.
    pub async fn keys(
        &self,
        account_id: &str,
        after: Option<&str>,
        limit: u16,
    ) -> Result<Page<ApiKeyMeta>, AdminApiError> {
        let request = page_request(
            Request::get(&crate::base::url(&keys_path(account_id))),
            after,
            limit,
        )?;
        self.send_json(request, None).await
    }

    /// `POST /api/v1/admin/clients/{account_id}/keys` — issue one key.
    ///
    /// Never retried automatically: a retry is a separate deliberate action that
    /// reuses the same `operation_id`, so the backend answers
    /// `409 secret_already_issued` rather than returning a secret twice.
    pub async fn issue_key(
        &self,
        account_id: &str,
        name: &str,
        expiry: &KeyExpiry,
        operation_id: &OperationId,
    ) -> Result<CreatedKey, AdminApiError> {
        let csrf = self.session_csrf()?;
        let request = Request::post(&crate::base::url(&keys_path(account_id)))
            .header(HEADER_CSRF, csrf)
            .header(HEADER_IDEMPOTENCY, operation_id.as_str())
            .json(&IssueKeyBody { name, expiry })
            .map_err(|error| AdminApiError::transport(&error.to_string()))?;
        // The secret is taken only from an exact `201 Created`: no other success
        // status may be shown to the operator as a credential.
        self.send_json(request, Some(201)).await
    }

    /// `DELETE /api/v1/admin/clients/{account_id}/keys/{key_id}` — scoped
    /// revoke. Explicit operator action only; never retried automatically.
    pub async fn revoke_key(&self, account_id: &str, key_id: &str) -> Result<(), AdminApiError> {
        let csrf = self.session_csrf()?;
        let request = Request::delete(&crate::base::url(&key_path(account_id, key_id)))
            .header(HEADER_CSRF, csrf)
            .build()
            .map_err(|error| AdminApiError::transport(&error.to_string()))?;
        self.send_without_body(request).await
    }

    /// `POST /api/v1/admin/clients/{account_id}/suspend|resume` — coherent,
    /// compare-and-set state change. Never retried automatically.
    pub async fn set_state(
        &self,
        account_id: &str,
        expected_version: u64,
        action: ClientStateAction,
    ) -> Result<(), AdminApiError> {
        let csrf = self.session_csrf()?;
        let request = Request::post(&crate::base::url(&state_path(account_id, action)))
            .header(HEADER_CSRF, csrf)
            .json(&SetStateBody { expected_version })
            .map_err(|error| AdminApiError::transport(&error.to_string()))?;
        self.send_without_body(request).await
    }
}

/// Attach the shared cursor/limit contract to a list request.
fn page_request(
    builder: RequestBuilder,
    after: Option<&str>,
    limit: u16,
) -> Result<Request, AdminApiError> {
    let limit = page_limit(limit).to_string();
    let mut params: Vec<(&str, &str)> = vec![("limit", limit.as_str())];
    if let Some(cursor) = after {
        params.push(("after", cursor));
    }
    builder
        .query(params)
        .build()
        .map_err(|error| AdminApiError::transport(&error.to_string()))
}

#[derive(Serialize)]
struct ChallengeBody<'a> {
    code: &'a str,
    kind: &'a str,
}

#[derive(Serialize)]
struct FinishBody<'a> {
    code: &'a str,
    password: &'a str,
}

#[derive(Serialize)]
struct LoginBody<'a> {
    username: &'a str,
    password: &'a str,
}

#[derive(Serialize)]
struct ReauthBody<'a> {
    password: &'a str,
}

#[derive(Serialize)]
struct CreateClientBody<'a> {
    display_name: &'a str,
}

#[derive(Serialize)]
struct IssueKeyBody<'a> {
    name: &'a str,
    expiry: &'a KeyExpiry,
}

#[derive(Serialize)]
struct SetStateBody {
    expected_version: u64,
}

// ─── Tests ────────────────────────────────────────────────

#[cfg(test)]
mod tests;
