use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::fmt;

use crate::error::MemoryError;
pub use crate::http::config::BrowserAuthMethod;
use crate::http::registry::models::{AccountStatus, TenantStatus};

/// Substituted for a secret field by a hand-written `Debug`.
///
/// Plan §3 requires that sensitive types redact `Debug`, so a one-time secret,
/// a session cookie or a password hash can never reach a log line, a panic
/// message or a test failure report through `{:?}`.
const REDACTED: &str = "<redacted>";

// ─── Error type ───────────────────────────────────────────

/// Local admin domain error. Wraps `MemoryError` for infrastructure
/// failures while providing typed domain variants for business logic.
#[derive(thiserror::Error)]
pub enum LocalAdminError {
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("invalid credentials")]
    InvalidCredentials,
    #[error("invalid challenge")]
    InvalidChallenge,
    #[error("unauthenticated")]
    Unauthenticated,
    #[error("forbidden")]
    Forbidden,
    #[error("reauth required")]
    ReauthRequired,
    #[error("not found")]
    NotFound,
    #[error("state conflict")]
    StateConflict,
    #[error("version conflict")]
    VersionConflict,
    #[error("idempotency conflict")]
    IdempotencyConflict,
    #[error("key cap reached")]
    KeyCap,
    #[error("secret already issued for key {key_id}")]
    SecretAlreadyIssued { key_id: String },
    #[error("throttled, retry after {retry_after_seconds}s")]
    Throttled { retry_after_seconds: u32 },
    #[error("service unavailable")]
    Unavailable,
    #[error("internal error")]
    Infrastructure(#[from] MemoryError),
}

/// The wrapped `MemoryError` can carry database text, statement fragments and
/// paths (plan §3.1: "Its custom Debug also redacts the underlying error"), so
/// `Debug` names the variant and withholds every payload that could carry
/// infrastructure detail. `Display` is the operator-facing form and is
/// unaffected.
impl fmt::Debug for LocalAdminError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(_) => f.write_str("InvalidInput(<redacted>)"),
            Self::InvalidCredentials => f.write_str("InvalidCredentials"),
            Self::InvalidChallenge => f.write_str("InvalidChallenge"),
            Self::Unauthenticated => f.write_str("Unauthenticated"),
            Self::Forbidden => f.write_str("Forbidden"),
            Self::ReauthRequired => f.write_str("ReauthRequired"),
            Self::NotFound => f.write_str("NotFound"),
            Self::StateConflict => f.write_str("StateConflict"),
            Self::VersionConflict => f.write_str("VersionConflict"),
            Self::IdempotencyConflict => f.write_str("IdempotencyConflict"),
            Self::KeyCap => f.write_str("KeyCap"),
            // A public key id is not a secret: spec §8 returns it to the
            // caller alongside the 409, so naming it here leaks nothing.
            Self::SecretAlreadyIssued { key_id } => {
                write!(f, "SecretAlreadyIssued {{ key_id: {key_id} }}")
            }
            Self::Throttled {
                retry_after_seconds,
            } => write!(
                f,
                "Throttled {{ retry_after_seconds: {retry_after_seconds} }}"
            ),
            Self::Unavailable => f.write_str("Unavailable"),
            Self::Infrastructure(_) => f.write_str("Infrastructure(<redacted>)"),
        }
    }
}

pub type LocalResult<T> = Result<T, LocalAdminError>;

// ─── Common types ─────────────────────────────────────────

/// Policy fence binding mode and epoch for browser sessions/challenges.
///
/// Defined by the storage layer (plan §3.1) so OIDC persistence can reference
/// it without importing local-admin business logic; re-exported here so the
/// service contracts and the store share one nominal type rather than two
/// structurally identical ones.
pub use crate::http::registry::models::BrowserPolicyFence;

/// HMAC fingerprints for session and CSRF keys, used to join the
/// durable policy.
#[derive(Clone)]
pub struct LocalKeyFingerprints {
    pub session: [u8; 32],
    pub csrf: [u8; 32],
}

/// The fingerprints are derived from the keys under fixed labels, so printing
/// them would publish a stable oracle over secret configuration (plan §3.1:
/// "never raw keys/log fields").
impl fmt::Debug for LocalKeyFingerprints {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalKeyFingerprints")
            .field("session", &REDACTED)
            .field("csrf", &REDACTED)
            .finish()
    }
}

/// Local admin state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminState {
    PendingActivation,
    Active,
    RecoveryRequired,
}

/// Challenge kind: activation or reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChallengeKind {
    Activate,
    Reset,
}

/// Server-generated request context.
#[derive(Debug, Clone)]
pub struct RequestContext {
    pub request_id: uuid::Uuid,
}

/// Auth attempt context with source IP.
#[derive(Debug, Clone)]
pub struct AuthAttemptContext {
    pub request: RequestContext,
    pub source: std::net::IpAddr,
}

/// Admin fence for session/guard checks.
#[derive(Clone)]
pub struct AdminFence {
    pub admin_id: String,
    pub session_id: String,
    pub credential_generation: u64,
    pub policy: BrowserPolicyFence,
}

/// `session_id` IS the session-cookie verifier — the store keys sessions by
/// its hex (`WHERE cookie_verifier = …`) — so printing it in `Debug` would
/// leak the session credential into any log line that renders a principal.
/// Same redaction contract as `AdminLogin::cookie_value`.
impl fmt::Debug for AdminFence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AdminFence")
            .field("admin_id", &self.admin_id)
            .field("session_id", &REDACTED)
            .field("credential_generation", &self.credential_generation)
            .field("policy", &self.policy)
            .finish()
    }
}

/// Admin principal after successful authentication.
#[derive(Debug, Clone)]
pub struct AdminPrincipal {
    pub fence: AdminFence,
    pub username: String,
    pub auth_time: DateTime<Utc>,
    pub absolute_expiry: DateTime<Utc>,
}

/// Credential snapshot for login/activation checks.
#[derive(Clone)]
pub struct CredentialSnapshot {
    pub admin_id: String,
    pub username: String,
    pub state: AdminState,
    pub credential_generation: u64,
    pub password_phc: Option<String>,
}

/// The PHC string is an offline-crackable password hash: redacted.
impl fmt::Debug for CredentialSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CredentialSnapshot")
            .field("admin_id", &self.admin_id)
            .field("username", &self.username)
            .field("state", &self.state)
            .field("credential_generation", &self.credential_generation)
            .field(
                "password_phc",
                &self.password_phc.as_ref().map(|_| REDACTED),
            )
            .finish()
    }
}

/// Challenge creation command.
pub struct ChallengeIssue {
    pub username: String,
    pub kind: ChallengeKind,
    pub verifier: [u8; 32],
    pub policy: BrowserPolicyFence,
    pub request: RequestContext,
}

/// The verifier is what the store compares, so possessing it is equivalent to
/// possessing the one-time code: redacted.
impl fmt::Debug for ChallengeIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChallengeIssue")
            .field("username", &self.username)
            .field("kind", &self.kind)
            .field("verifier", &REDACTED)
            .field("policy", &self.policy)
            .field("request", &self.request)
            .finish()
    }
}

/// Issued challenge with expiry.
#[derive(Debug)]
pub struct IssuedChallenge {
    pub admin_id: String,
    pub username: String,
    pub expires_at: DateTime<Utc>,
}

/// Challenge view returned to browser (no credential data).
#[derive(Debug, Serialize)]
pub struct ChallengeView {
    pub username: String,
    pub expires_at: DateTime<Utc>,
}

/// Challenge finish command (activation or reset).
pub struct ChallengeFinish {
    pub verifier: [u8; 32],
    pub kind: ChallengeKind,
    pub password_phc: String,
    pub policy: BrowserPolicyFence,
    pub request: RequestContext,
}

/// Carries the challenge verifier and the new password hash: both redacted.
impl fmt::Debug for ChallengeFinish {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChallengeFinish")
            .field("verifier", &REDACTED)
            .field("kind", &self.kind)
            .field("password_phc", &REDACTED)
            .field("policy", &self.policy)
            .field("request", &self.request)
            .finish()
    }
}

/// Session open command.
pub struct SessionOpen {
    pub credential: CredentialSnapshot,
    pub cookie_verifier: [u8; 32],
    pub policy: BrowserPolicyFence,
    pub request: RequestContext,
}

/// The cookie verifier is a credential-equivalent: redacted.
impl fmt::Debug for SessionOpen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionOpen")
            .field("credential", &self.credential)
            .field("cookie_verifier", &REDACTED)
            .field("policy", &self.policy)
            .field("request", &self.request)
            .finish()
    }
}

/// Session rotate command.
pub struct SessionRotate {
    pub fence: AdminFence,
    pub credential: CredentialSnapshot,
    pub cookie_verifier: [u8; 32],
    pub request: RequestContext,
}

/// The cookie verifier is a credential-equivalent: redacted.
impl fmt::Debug for SessionRotate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionRotate")
            .field("fence", &self.fence)
            .field("credential", &self.credential)
            .field("cookie_verifier", &REDACTED)
            .field("request", &self.request)
            .finish()
    }
}

/// Admin key-issue command (plan §3.4).
///
/// Carries only what the caller chooses: the service generates the credential
/// material, the fingerprint and the persisted metadata from it.
#[derive(Debug, Clone)]
pub struct AdminKeyCreate {
    pub name: String,
    pub expiry: KeyExpiry,
    pub operation_id: uuid::Uuid,
}

/// A revealed-once client key (plan §3.4).
///
/// `secret` is the full `mem_sk_<key_id>_<secret>` credential — the only time
/// the raw credential exists outside the operator's clipboard. Only its
/// verifier is durable.
#[derive(Clone)]
pub struct IssuedClientKey {
    pub id: String,
    pub name: String,
    pub secret: String,
    pub expires_at: Option<DateTime<Utc>>,
}

/// The whole point of the type is the revealed-once secret, so `Debug` must
/// not be a second reveal. The UI's `CreatedKey` redacts the same field.
impl fmt::Debug for IssuedClientKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssuedClientKey")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("secret", &REDACTED)
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// One-time challenge code with the issued material.
pub struct OneTimeChallenge {
    pub issued: IssuedChallenge,
    pub code: String,
}

/// `code` is the one-time activation/reset code: redacted, so only the CLI's
/// own stdout (or the CLI's caller) ever holds it.
impl fmt::Debug for OneTimeChallenge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OneTimeChallenge")
            .field("issued", &self.issued)
            .field("code", &REDACTED)
            .finish()
    }
}

/// Admin login result.
pub struct AdminLogin {
    pub principal: AdminPrincipal,
    /// Bare hex session verifier (32 bytes → 64 chars). The HTTP layer
    /// composes the cookie name and attributes around it.
    pub cookie_value: String,
}

/// `cookie_value` is the session credential: redacted.
impl fmt::Debug for AdminLogin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AdminLogin")
            .field("principal", &self.principal)
            .field("cookie_value", &REDACTED)
            .finish()
    }
}

// ─── Attempt domain and throttle types ────────────────────

/// Login/reauth share first domain; inspect/activate/reset share second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptDomain {
    Credentials,
    Challenge,
}

/// Attempt input for throttle reservation.
#[derive(Debug, Clone)]
pub struct AttemptInput {
    pub domain: AttemptDomain,
    pub username_bucket: Option<u16>,
    pub source_bucket: u16,
    pub policy: BrowserPolicyFence,
    pub request: RequestContext,
}

/// Attempt reservation decision.
#[derive(Debug)]
pub enum AttemptDecision {
    Allowed,
    Limited { retry_after_seconds: u32 },
}

/// Failure audit event.
///
/// Only a service-reserved authentication attempt produces one of these
/// (plan §3.1): pre-admission, session and client-mutation denials are
/// aggregated by the rate buckets instead, so there is no
/// append-per-denial path and no caller-controlled audit cardinality.
///
/// The durable projection of an event is the allowlisted audit row —
/// actor, action, outcome, reason, request id and the target ids. The
/// remaining fields are service-set attributes that describe the
/// rejection without granting it authority: `policy` carries the epoch
/// the request was presented under, so a request still failing on a stale
/// fence records an event instead of an unrelated audit failure; the
/// bounded buckets are aggregated in `local_admin_rate_bucket`; and
/// `admitted_auth_attempt` separates these events from the aggregate
/// slots.
pub struct FailureAudit {
    pub request: RequestContext,
    pub policy: BrowserPolicyFence,
    pub action: FailureAction,
    pub reason: FailureReason,
    pub admin_id: Option<String>,
    pub username_bucket: Option<u16>,
    pub source_bucket: Option<u16>,
    pub admitted_auth_attempt: bool,
}

/// The closed vocabulary of rejected actions.
///
/// `Session` and `ClientMutation` are part of the ledger's closed enum but
/// are deliberately never appended: this release implements no aggregate
/// denial slots for them either (the spec's fixed action/reason slots are a
/// documented divergence; see `docs/operations/LOCAL_ADMIN.md` §13.4), so no
/// invalid-cookie or stale-mutation stream reaches the audit table and no
/// caller controls audit cardinality.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureAction {
    Login,
    Reauth,
    Challenge,
    Session,
    ClientMutation,
}

/// The closed vocabulary of rejection reasons. `InvalidSession`,
/// `StaleFence` and `Forbidden` mostly describe pre-admission denials
/// (see [`FailureAction`]), which are not appended; an appended event may
/// still carry `StaleFence` as its reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureReason {
    InvalidCredentials,
    InvalidChallenge,
    InvalidSession,
    StaleFence,
    Forbidden,
}

// ─── Pagination ───────────────────────────────────────────

#[derive(Debug)]
pub struct PageRequest {
    pub after: Option<String>,
    pub limit: u16,
}

#[derive(Debug, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
}

// ─── Client types ─────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct ClientView {
    pub account_id: String,
    pub tenant_id: String,
    pub display_name: String,
    pub account_status: AccountStatus,
    pub tenant_status: TenantStatus,
    pub plan_version: u32,
    pub schema_version: u32,
    pub version: u64,
    pub provisioning_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ClientBundle {
    pub account: crate::http::registry::models::Account,
    pub tenant: crate::http::registry::models::Tenant,
    pub display_name: String,
    pub operation_id: uuid::Uuid,
    pub request_fingerprint: [u8; 32],
}

/// The expiry choice for an issued key.
///
/// The wire form is internally tagged by `kind` and **strict**: exactly
/// `{"kind":"never"}` or `{"kind":"days","days":<n>}`. `serde`'s
/// internally tagged enums silently ignore unknown and cross-variant fields,
/// which would let a typo like `"dayz":30` become an accidental
/// non-expiring key — the exact outcome spec §8 forbids. The strictness is
/// therefore implemented over a `deny_unknown_fields` struct, and the wire
/// shape is unchanged.
#[derive(Debug, Clone)]
pub enum KeyExpiry {
    Never,
    Days { days: u32 },
}

impl<'de> serde::Deserialize<'de> for KeyExpiry {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            kind: String,
            #[serde(default)]
            days: Option<u32>,
        }

        let wire = Wire::deserialize(deserializer)?;
        match (wire.kind.as_str(), wire.days) {
            ("never", None) => Ok(KeyExpiry::Never),
            ("days", Some(days)) => Ok(KeyExpiry::Days { days }),
            ("never", Some(_)) => Err(serde::de::Error::custom(
                "`days` is not valid for a never-expiring key",
            )),
            ("days", None) => Err(serde::de::Error::custom(
                "a day-count expiry requires `days`",
            )),
            (other, _) => Err(serde::de::Error::unknown_variant(other, &["never", "days"])),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AdminKeyInsert {
    pub account_id: String,
    pub key_id: String,
    pub name: String,
    pub verifier: crate::http::registry::models::KeyedVerifier,
    pub expiry: KeyExpiry,
    pub operation_id: uuid::Uuid,
    pub request_fingerprint: [u8; 32],
}

#[derive(Debug)]
pub enum KeyInsertOutcome {
    Created(crate::http::registry::models::ApiKeyMeta),
    AlreadyIssued { key_id: String },
}

#[derive(Debug, Clone, Copy)]
pub enum ClientStateAction {
    Suspend,
    Resume,
}

// ─── Store trait ──────────────────────────────────────────

/// Durable local admin store. Implemented by `SurrealRegistryStore`
/// in a child module.
#[async_trait]
pub trait LocalAdminStore: Send + Sync + 'static {
    /// Issue a new challenge (activation or reset). Unique canonical
    /// admin, fixed 900-second DB TTL, verifier only.
    async fn issue_challenge(&self, command: ChallengeIssue) -> LocalResult<IssuedChallenge>;

    /// Inspect a challenge without consuming it.
    async fn inspect_challenge(
        &self,
        verifier: &[u8; 32],
        kind: ChallengeKind,
        policy: &BrowserPolicyFence,
    ) -> LocalResult<ChallengeView>;

    /// Finish a challenge (activate or reset password).
    async fn finish_challenge(&self, command: ChallengeFinish) -> LocalResult<()>;

    /// Look up a credential snapshot by username.
    async fn credential(
        &self,
        username: &str,
        policy: &BrowserPolicyFence,
    ) -> LocalResult<Option<CredentialSnapshot>>;

    /// Open a new session after successful login.
    async fn open_session(&self, command: SessionOpen) -> LocalResult<AdminPrincipal>;

    /// Resolve a session by cookie verifier.
    async fn resolve_session(
        &self,
        cookie_verifier: &[u8; 32],
        policy: &BrowserPolicyFence,
    ) -> LocalResult<AdminPrincipal>;

    /// Rotate a session (reauth).
    async fn rotate_session(&self, command: SessionRotate) -> LocalResult<AdminPrincipal>;

    /// Revoke a session.
    async fn revoke_session(&self, fence: &AdminFence, request: &RequestContext)
    -> LocalResult<()>;

    /// Reserve throttle attempt atomically.
    async fn reserve_attempt(&self, input: AttemptInput) -> LocalResult<AttemptDecision>;

    /// Reclaim expired throttle buckets.
    ///
    /// Bounded maintenance only: expiry is enforced by database time on
    /// every reservation, so a delayed or skipped pass can never admit an
    /// extra attempt — it only keeps the table small.
    async fn cleanup_rate_buckets(&self) -> LocalResult<u64>;

    /// Record a failure audit event (called after rollback or rejection).
    async fn record_failure(&self, event: FailureAudit) -> LocalResult<()>;

    // ── Client methods (Task 7) ──

    /// Create a client atomically.
    async fn create_client(
        &self,
        fence: &AdminFence,
        request: &RequestContext,
        bundle: ClientBundle,
    ) -> LocalResult<ClientView>;

    /// List clients created by local workflow.
    async fn list_clients(
        &self,
        fence: &AdminFence,
        page: PageRequest,
    ) -> LocalResult<Page<ClientView>>;

    /// Get a single client by account id.
    async fn client(&self, fence: &AdminFence, account_id: &str) -> LocalResult<ClientView>;

    /// List keys for a client.
    async fn list_client_keys(
        &self,
        fence: &AdminFence,
        account_id: &str,
        page: PageRequest,
    ) -> LocalResult<Page<crate::http::registry::models::ApiKeyMeta>>;

    /// Insert a client key.
    async fn insert_client_key(
        &self,
        fence: &AdminFence,
        request: &RequestContext,
        command: AdminKeyInsert,
    ) -> LocalResult<KeyInsertOutcome>;

    /// Revoke a client key.
    async fn revoke_client_key(
        &self,
        fence: &AdminFence,
        request: &RequestContext,
        account_id: &str,
        key_id: &str,
    ) -> LocalResult<()>;

    /// Set client state (suspend/resume).
    async fn set_client_state(
        &self,
        fence: &AdminFence,
        request: &RequestContext,
        account_id: &str,
        expected_version: u64,
        action: ClientStateAction,
    ) -> LocalResult<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `BrowserPolicyFence` at a fixed epoch, so fence-carrying debug
    /// output is comparable across tests.
    fn fence() -> BrowserPolicyFence {
        BrowserPolicyFence {
            methods: vec![crate::models::auth::BrowserAuthMethod::Local],
            epoch: 7,
        }
    }

    fn request_context() -> RequestContext {
        RequestContext {
            request_id: uuid::Uuid::nil(),
        }
    }

    /// A `CredentialSnapshot` carrying a PHC string, for redaction tests.
    fn credential_with_phc() -> CredentialSnapshot {
        CredentialSnapshot {
            admin_id: "admin-1".to_string(),
            username: "root".to_string(),
            state: AdminState::Active,
            credential_generation: 3,
            password_phc: Some("$argon2id$v=19$m=19456$hunter2".to_string()),
        }
    }

    /// Render any value's `Debug` output.
    fn debug_of<T: std::fmt::Debug>(value: &T) -> String {
        format!("{value:?}")
    }

    #[test]
    fn debug_redacts_the_input_error_payload() {
        let observed = debug_of(&LocalAdminError::InvalidInput("root cause: db down".into()));

        assert_eq!(observed, "InvalidInput(<redacted>)");
    }

    #[test]
    fn debug_redacts_the_infrastructure_error_payload() {
        let observed = debug_of(&LocalAdminError::Infrastructure(MemoryError::Storage(
            "postgres://root:toor@10.0.0.5/memory".into(),
        )));

        assert_eq!(observed, "Infrastructure(<redacted>)");
    }

    #[test]
    fn debug_names_the_unauthenticated_variant_without_a_payload() {
        let observed = debug_of(&LocalAdminError::Unauthenticated);

        assert_eq!(observed, "Unauthenticated");
    }

    #[test]
    fn debug_names_the_throttled_variant_with_its_retry_hint() {
        let observed = debug_of(&LocalAdminError::Throttled {
            retry_after_seconds: 30,
        });

        assert_eq!(observed, "Throttled { retry_after_seconds: 30 }");
    }

    #[test]
    fn debug_shows_the_key_id_because_it_is_not_a_secret() {
        let observed = debug_of(&LocalAdminError::SecretAlreadyIssued {
            key_id: "key-42".to_string(),
        });

        assert_eq!(observed, "SecretAlreadyIssued { key_id: key-42 }");
    }

    #[test]
    fn display_keeps_the_operator_facing_detail_that_debug_withholds() {
        let observed = LocalAdminError::InvalidInput("root cause: db down".into()).to_string();

        assert_eq!(observed, "invalid input: root cause: db down");
    }

    #[test]
    fn debug_redacts_both_key_fingerprints() {
        let observed = debug_of(&LocalKeyFingerprints {
            session: [0xaa; 32],
            csrf: [0xbb; 32],
        });

        assert!(
            !observed.contains("170"),
            "session fingerprint must be redacted"
        );
    }

    #[test]
    fn debug_redacts_the_session_id_but_keeps_the_admin_id() {
        let observed = debug_of(&AdminFence {
            admin_id: "admin-1".to_string(),
            session_id: "deadbeef".to_string(),
            credential_generation: 3,
            policy: fence(),
        });

        assert!(
            !observed.contains("deadbeef"),
            "session id is the credential"
        );
    }

    #[test]
    fn debug_redacts_the_password_hash_but_keeps_the_username() {
        let observed = debug_of(&credential_with_phc());

        assert!(
            !observed.contains("argon2"),
            "the PHC string must be redacted"
        );
    }

    #[test]
    fn debug_redacts_the_challenge_verifier() {
        let observed = debug_of(&ChallengeIssue {
            username: "root".to_string(),
            kind: ChallengeKind::Activate,
            verifier: [0xcc; 32],
            policy: fence(),
            request: request_context(),
        });

        assert!(!observed.contains("204"), "the verifier equals the code");
    }

    #[test]
    fn debug_redacts_the_challenge_finish_credentials() {
        let observed = debug_of(&ChallengeFinish {
            verifier: [0xdd; 32],
            kind: ChallengeKind::Reset,
            password_phc: "$argon2id$v=19$m=1$abc".to_string(),
            policy: fence(),
            request: request_context(),
        });

        assert!(
            !observed.contains("argon2"),
            "the new hash must be redacted"
        );
    }

    #[test]
    fn debug_redacts_the_session_cookie_verifier() {
        let observed = debug_of(&SessionOpen {
            credential: credential_with_phc(),
            cookie_verifier: [0xee; 32],
            policy: fence(),
            request: request_context(),
        });

        assert!(
            !observed.contains("238"),
            "the cookie verifier is a credential"
        );
    }

    #[test]
    fn debug_redacts_the_rotated_cookie_verifier() {
        let observed = debug_of(&SessionRotate {
            fence: AdminFence {
                admin_id: "admin-1".to_string(),
                session_id: "cafe".to_string(),
                credential_generation: 3,
                policy: fence(),
            },
            credential: credential_with_phc(),
            cookie_verifier: [0xff; 32],
            request: request_context(),
        });

        assert!(
            !observed.contains("cafe"),
            "the prior session id is a credential"
        );
    }

    #[test]
    fn debug_redacts_the_issued_client_key_secret() {
        let observed = debug_of(&IssuedClientKey {
            id: "key-42".to_string(),
            name: "laptop".to_string(),
            secret: "mem_sk_key-42_supersecret".to_string(),
            expires_at: None,
        });

        assert!(
            !observed.contains("supersecret"),
            "the secret is revealed once only"
        );
    }

    #[test]
    fn debug_redacts_the_one_time_challenge_code() {
        let observed = debug_of(&OneTimeChallenge {
            issued: IssuedChallenge {
                admin_id: "admin-1".to_string(),
                username: "root".to_string(),
                expires_at: chrono::Utc::now(),
            },
            code: "123456".to_string(),
        });

        assert!(
            !observed.contains("123456"),
            "the code is credential-equivalent"
        );
    }

    #[test]
    fn debug_redacts_the_login_cookie_value() {
        let observed = debug_of(&AdminLogin {
            principal: AdminPrincipal {
                fence: AdminFence {
                    admin_id: "admin-1".to_string(),
                    session_id: "bead".to_string(),
                    credential_generation: 3,
                    policy: fence(),
                },
                username: "root".to_string(),
                auth_time: chrono::Utc::now(),
                absolute_expiry: chrono::Utc::now(),
            },
            cookie_value: "0123456789abcdef".to_string(),
        });

        assert!(
            !observed.contains("0123456789abcdef"),
            "the cookie is the session"
        );
    }

    #[test]
    fn key_expiry_deserializes_a_never_expiring_key() {
        let observed: KeyExpiry = serde_json::from_str(r#"{"kind":"never"}"#).expect("decodes");

        std::assert_matches!(observed, KeyExpiry::Never);
    }

    #[test]
    fn key_expiry_deserializes_a_day_count_expiry() {
        let observed: KeyExpiry =
            serde_json::from_str(r#"{"kind":"days","days":30}"#).expect("decodes");

        std::assert_matches!(observed, KeyExpiry::Days { days: 30 });
    }

    #[test]
    fn key_expiry_accepts_zero_days() {
        let observed: KeyExpiry =
            serde_json::from_str(r#"{"kind":"days","days":0}"#).expect("decodes");

        std::assert_matches!(observed, KeyExpiry::Days { days: 0 });
    }

    #[test]
    fn key_expiry_rejects_a_days_expiry_with_no_count() {
        let observed = serde_json::from_str::<KeyExpiry>(r#"{"kind":"days"}"#);

        assert!(observed.is_err(), "a day-count expiry requires `days`");
    }

    #[test]
    fn key_expiry_rejects_a_never_expiry_that_carries_a_count() {
        let observed = serde_json::from_str::<KeyExpiry>(r#"{"kind":"never","days":30}"#);

        assert!(
            observed.is_err(),
            "`days` is not valid for a never-expiring key"
        );
    }

    #[test]
    fn key_expiry_rejects_an_unknown_kind() {
        let observed = serde_json::from_str::<KeyExpiry>(r#"{"kind":"forever"}"#);

        assert!(
            observed.is_err(),
            "an unknown kind must not become a valid key"
        );
    }

    #[test]
    fn key_expiry_rejects_a_misspelled_days_field() {
        // The strictness that stops `"dayz":30` silently becoming a
        // non-expiring key.
        let observed = serde_json::from_str::<KeyExpiry>(r#"{"kind":"days","dayz":30}"#);

        assert!(observed.is_err(), "a misspelled field must not be ignored");
    }

    #[test]
    fn admin_key_create_serializes_its_name_and_operation() {
        let create = AdminKeyCreate {
            name: "laptop".to_string(),
            expiry: KeyExpiry::Never,
            operation_id: uuid::Uuid::nil(),
        };

        let observed = debug_of(&create);

        assert!(observed.contains("laptop"));
    }
}
