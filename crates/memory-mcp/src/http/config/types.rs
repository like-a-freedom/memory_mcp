//! [`HttpConfig`] type, [`HmacKeys`] secrets bundle, [`SignupMode`]
//! enum, the env loader, and the test fixtures.
//!
//! The validator lives in `validate.rs`; everything else (struct
//! shape, env loading, defaults) is here.

use std::fmt;
use std::net::SocketAddr;
use std::time::Duration;

use serde::Deserialize;

use crate::error::MemoryError;

use crate::http::registry::models::PlanLimits;
pub use crate::models::auth::{AUTH_METHOD_LOCAL, AUTH_METHOD_OIDC, BrowserAuthMethod};

use super::parse::{
    DEFAULT_BIND, DEFAULT_BODY_LIMIT_BYTES, DEFAULT_GLOBAL_REQUEST_LIMIT,
    DEFAULT_HEAP_DUMP_ENABLED, DEFAULT_MAINTENANCE_CLIENT_CAPACITY,
    DEFAULT_MAINTENANCE_CLIENT_IDLE_TTL, DEFAULT_MAINTENANCE_CLIENT_METADATA_BYTES,
    DEFAULT_MAINTENANCE_PARALLELISM, DEFAULT_OIDC_ALG, DEFAULT_POOL_CAP, DEFAULT_PREFLIGHT_BYTES,
    DEFAULT_PREFLIGHT_REQUEST_LIMIT, DEFAULT_REQUEST_DEADLINE, DEFAULT_RUNTIME_ACTIVATION_TIMEOUT,
    DEFAULT_RUNTIME_CAPACITY_WAIT, DEFAULT_RUNTIME_IDLE_TTL, DEFAULT_SHUTDOWN_GRACE,
    DEFAULT_SUBSCRIPTION_AUTH_RECHECK, DEFAULT_SUBSCRIPTION_LIMIT,
    DEFAULT_SUBSCRIPTION_QUEUE_CAPACITY, DEFAULT_TASK_QUEUE_CAPACITY, DEFAULT_TASK_RETENTION_SECS,
    DEFAULT_TASK_SYNC_MAX_BYTES, TrustedCidr, deserialize_duration_secs, deserialize_hex_32,
    load_signup_plan_limits, optional_env, parse_csv, parse_env_or, parse_hex_32_env, require_env,
};
use super::validate::validate;
pub use crate::config::SurrealTargetConfig;

/// Substituted for a secret field by a hand-written `Debug` (plan Task 1:
/// "Redact Debug of config and keys").
const REDACTED: &str = "<redacted>";

/// The browser authentication methods this deployment enables, each with the
/// configuration it needs (ADR-0057). `None` on `HttpConfig` when the control
/// plane is disabled; otherwise at least one method is enabled.
#[derive(Debug, Clone, Deserialize)]
pub struct BrowserAuthMethods {
    /// Present when `local` is enabled.
    pub local: Option<LocalBrowserConfig>,
    /// Present when `oidc` is enabled.
    pub oidc: Option<OidcBrowserConfig>,
}

impl BrowserAuthMethods {
    /// Whether `method` is enabled.
    ///
    /// The two `Option`s are the source of truth and the enabled set is
    /// derived from them, so the two can never disagree.
    pub fn has(&self, method: BrowserAuthMethod) -> bool {
        match method {
            BrowserAuthMethod::Local => self.local.is_some(),
            BrowserAuthMethod::Oidc => self.oidc.is_some(),
        }
    }

    /// The enabled methods, in canonical order.
    pub fn enabled(&self) -> Vec<BrowserAuthMethod> {
        let mut methods = Vec::new();
        if self.local.is_some() {
            methods.push(BrowserAuthMethod::Local);
        }
        if self.oidc.is_some() {
            methods.push(BrowserAuthMethod::Oidc);
        }
        methods
    }
}

/// Configuration for local administrator browser authentication.
#[derive(Clone, Deserialize)]
pub struct LocalBrowserConfig {
    /// HMAC key for session signing/verification.
    pub session_key: [u8; 32],
    /// HMAC key for CSRF token signing/verification.
    pub csrf_key: [u8; 32],
    /// Default plan version to ensure at startup.
    pub default_plan_version: u32,
    /// Plan limits for the default local plan.
    pub default_plan_limits: PlanLimits,
}

/// Both keys are raw HMAC key material: redacted. The OIDC variant needs no
/// hand-written impl because its only secret is the already-redacted
/// [`HmacKeys`].
impl fmt::Debug for LocalBrowserConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalBrowserConfig")
            .field("session_key", &REDACTED)
            .field("csrf_key", &REDACTED)
            .field("default_plan_version", &self.default_plan_version)
            .field("default_plan_limits", &self.default_plan_limits)
            .finish()
    }
}

/// Configuration for OIDC browser authentication. Owns the existing
/// OIDC fields that were previously flat on `HttpConfig`.
#[derive(Debug, Clone, Deserialize)]
pub struct OidcBrowserConfig {
    pub issuer: String,
    pub client_id: String,
    pub audience: String,
    pub redirect_uri: String,
    pub allowed_alg: String,
    pub operator_identity_allowlist: Vec<String>,
    pub signup_mode: SignupMode,
    pub keys: HmacKeys,
}

#[derive(Clone, Deserialize)]
pub struct HttpConfig {
    pub bind: SocketAddr,
    pub public_base_url: String,
    /// Mount base path derived from the path of `public_base_url`
    /// (`""` = origin root). See `derive_base_path`.
    pub base_path: String,
    pub trusted_proxy_cidrs: Vec<TrustedCidr>,
    pub allowed_hosts: Vec<String>,
    pub allowed_origins: Vec<String>,
    pub body_limit_bytes: usize,
    #[serde(default = "default_preflight_request_limit")]
    pub preflight_request_limit: usize,
    #[serde(default = "default_preflight_bytes")]
    pub preflight_bytes: usize,
    #[serde(deserialize_with = "deserialize_duration_secs")]
    pub request_deadline: Duration,
    #[serde(deserialize_with = "deserialize_duration_secs")]
    pub shutdown_grace: Duration,
    pub pool_cap: usize,
    #[serde(deserialize_with = "deserialize_duration_secs")]
    pub runtime_idle_ttl: Duration,
    #[serde(deserialize_with = "deserialize_duration_secs")]
    pub runtime_capacity_wait: Duration,
    #[serde(deserialize_with = "deserialize_duration_secs")]
    pub runtime_activation_timeout: Duration,
    pub global_request_limit: u32,
    pub subscription_limit: u32,
    pub maintenance_parallelism: usize,
    pub maintenance_client_capacity: usize,
    pub maintenance_client_metadata_bytes: usize,
    #[serde(deserialize_with = "deserialize_duration_secs")]
    pub maintenance_client_idle_ttl: Duration,
    pub subscription_queue_capacity: usize,
    #[serde(deserialize_with = "deserialize_duration_secs")]
    pub subscription_auth_recheck: Duration,
    pub task_retention_secs: u64,
    pub task_queue_capacity: usize,
    pub task_sync_max_bytes: usize,
    /// Dedicated operator instance. None selects the ordinary catalog.
    #[serde(default)]
    pub operator_key_ids: Option<Vec<String>>,
    pub control_db: SurrealTargetConfig,
    pub tenant_db: SurrealTargetConfig,
    /// Acknowledges the remote v4 catalog and index-maintenance window.
    #[serde(default)]
    pub allow_remote_v4_index_rebuild: bool,
    pub api_key_pepper: String,
    /// Legacy flat keys retained for backward compatibility during
    /// incremental migration to `browser_auth`.
    pub keys: HmacKeys,
    pub oidc_issuer: String,
    pub oidc_client_id: String,
    pub oidc_audience: String,
    pub oidc_redirect_uri: String,
    pub oidc_allowed_alg: String,
    pub operator_identity_allowlist: Vec<String>,
    pub signup_mode: SignupMode,
    /// Explicit plan values for open signup. The plan is persisted in the
    /// durable Registry at startup and is never read from request input.
    #[serde(skip)]
    pub signup_plan_limits: Option<PlanLimits>,
    /// Mode-specific browser authentication configuration. `None` when
    /// the control plane is disabled. When `Some`, it owns the mode
    /// selection and all mode-specific secrets/limits.
    #[serde(skip)]
    pub browser_auth: Option<BrowserAuthMethods>,
    /// Whether `GET /api/v1/admin/heap` is mounted. Off unless the deployment
    /// sets `MEMORY_MCP_HTTP_HEAP_DUMP_ENABLED`. Inert unless the `local` browser
    /// method is enabled: the route lives in the local administrator's subtree,
    /// so an OIDC-only deployment has nowhere to mount it.
    #[serde(default)]
    pub heap_dump_enabled: bool,
}

/// `HttpConfig` carries four independent secret classes — the API-key pepper,
/// the five HMAC keys, the local session/CSRF keys (through `browser_auth`) and
/// the two SurrealDB passwords — so its `Debug` is hand-written rather than
/// derived. Add any future secret field here as `&REDACTED`.
impl fmt::Debug for HttpConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpConfig")
            .field("bind", &self.bind)
            .field("public_base_url", &self.public_base_url)
            .field("base_path", &self.base_path)
            .field("trusted_proxy_cidrs", &self.trusted_proxy_cidrs)
            .field("allowed_hosts", &self.allowed_hosts)
            .field("allowed_origins", &self.allowed_origins)
            .field("body_limit_bytes", &self.body_limit_bytes)
            .field("preflight_request_limit", &self.preflight_request_limit)
            .field("preflight_bytes", &self.preflight_bytes)
            .field("request_deadline", &self.request_deadline)
            .field("shutdown_grace", &self.shutdown_grace)
            .field("pool_cap", &self.pool_cap)
            .field("runtime_idle_ttl", &self.runtime_idle_ttl)
            .field("runtime_capacity_wait", &self.runtime_capacity_wait)
            .field(
                "runtime_activation_timeout",
                &self.runtime_activation_timeout,
            )
            .field("global_request_limit", &self.global_request_limit)
            .field("subscription_limit", &self.subscription_limit)
            .field("maintenance_parallelism", &self.maintenance_parallelism)
            .field(
                "maintenance_client_capacity",
                &self.maintenance_client_capacity,
            )
            .field(
                "maintenance_client_metadata_bytes",
                &self.maintenance_client_metadata_bytes,
            )
            .field(
                "maintenance_client_idle_ttl",
                &self.maintenance_client_idle_ttl,
            )
            .field(
                "subscription_queue_capacity",
                &self.subscription_queue_capacity,
            )
            .field("subscription_auth_recheck", &self.subscription_auth_recheck)
            .field("task_retention_secs", &self.task_retention_secs)
            .field("task_queue_capacity", &self.task_queue_capacity)
            .field("task_sync_max_bytes", &self.task_sync_max_bytes)
            .field(
                "allow_remote_v4_index_rebuild",
                &self.allow_remote_v4_index_rebuild,
            )
            .field("control_db", &RedactedTarget(&self.control_db))
            .field("tenant_db", &RedactedTarget(&self.tenant_db))
            .field("api_key_pepper", &REDACTED)
            .field("keys", &self.keys)
            .field("oidc_issuer", &self.oidc_issuer)
            .field("oidc_client_id", &self.oidc_client_id)
            .field("oidc_audience", &self.oidc_audience)
            .field("oidc_redirect_uri", &self.oidc_redirect_uri)
            .field("oidc_allowed_alg", &self.oidc_allowed_alg)
            .field(
                "operator_identity_allowlist",
                &self.operator_identity_allowlist,
            )
            .field("signup_mode", &self.signup_mode)
            .field("signup_plan_limits", &self.signup_plan_limits)
            .field("browser_auth", &self.browser_auth)
            .field("heap_dump_enabled", &self.heap_dump_enabled)
            .finish()
    }
}

/// A [`SurrealTargetConfig`] with its password withheld, for use inside the
/// hand-written [`HttpConfig`] `Debug`. The target type's own `Debug` is left
/// as it was: it predates this feature and is printed from call sites outside
/// the local-admin surface.
struct RedactedTarget<'a>(&'a SurrealTargetConfig);

impl fmt::Debug for RedactedTarget<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SurrealTargetConfig")
            .field("url", &self.0.url)
            .field("username", &self.0.username)
            .field("password", &REDACTED)
            .field("database", &self.0.database)
            .field("namespace", &self.0.namespace)
            .finish()
    }
}

#[derive(Clone, Copy, Deserialize)]
pub struct HmacKeys {
    #[serde(deserialize_with = "deserialize_hex_32")]
    pub identity_index: [u8; 32],
    #[serde(deserialize_with = "deserialize_hex_32")]
    pub control_plane_session: [u8; 32],
    #[serde(deserialize_with = "deserialize_hex_32")]
    pub oidc_state: [u8; 32],
    #[serde(deserialize_with = "deserialize_hex_32")]
    pub oidc_nonce: [u8; 32],
    #[serde(deserialize_with = "deserialize_hex_32")]
    pub csrf: [u8; 32],
}

/// Every field is raw HMAC key material, so a derived `Debug` would publish all
/// five keys to any log that prints the config.
impl fmt::Debug for HmacKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HmacKeys")
            .field("identity_index", &REDACTED)
            .field("control_plane_session", &REDACTED)
            .field("oidc_state", &REDACTED)
            .field("oidc_nonce", &REDACTED)
            .field("csrf", &REDACTED)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SignupMode {
    InviteOnly,
    Open,
}

/// Resolve the enabled browser authentication methods (ADR-0057).
///
/// `MEMORY_MCP_HTTP_AUTH_METHODS` is the contract: a comma-separated set. The
/// deprecated `MEMORY_MCP_HTTP_AUTH_MODE` is still accepted for one release as
/// a one-element set and must not contradict a set that is also supplied.
/// Supplying neither keeps the historical default of `oidc` alone.
///
/// Public within the crate because the admin CLI reads the same contract: one
/// resolver means the CLI and the server can never disagree about which methods
/// a deployment enables.
pub(crate) fn resolve_auth_methods() -> Result<Vec<BrowserAuthMethod>, MemoryError> {
    let set = optional_env("MEMORY_MCP_HTTP_AUTH_METHODS");
    let legacy = optional_env("MEMORY_MCP_HTTP_AUTH_MODE");
    let Some(set) = set else {
        return match legacy.as_deref() {
            None => Ok(vec![BrowserAuthMethod::Oidc]),
            Some(token) => BrowserAuthMethod::parse(token)
                .map(|method| vec![method])
                .ok_or_else(|| auth_method_error(token)),
        };
    };
    let mut methods = Vec::new();
    for token in set.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        let method = BrowserAuthMethod::parse(token).ok_or_else(|| auth_method_error(token))?;
        if !methods.contains(&method) {
            methods.push(method);
        }
    }
    if methods.is_empty() {
        return Err(MemoryError::ConfigInvalid(
            "MEMORY_MCP_HTTP_AUTH_METHODS must name at least one method".into(),
        ));
    }
    if let Some(token) = legacy.as_deref() {
        match BrowserAuthMethod::parse(token) {
            Some(method) if methods.contains(&method) => {}
            Some(_) => {
                return Err(MemoryError::ConfigInvalid(format!(
                    "MEMORY_MCP_HTTP_AUTH_MODE={token} contradicts \
                     MEMORY_MCP_HTTP_AUTH_METHODS={set}; set only one of them"
                )));
            }
            None => return Err(auth_method_error(token)),
        }
    }
    Ok(methods)
}

fn auth_method_error(token: &str) -> MemoryError {
    MemoryError::ConfigInvalid(format!(
        "browser authentication methods must be 'local' or 'oidc', got '{token}'"
    ))
}

/// Build the `local` method's configuration, demanding the plan material that
/// method uses and nothing else.
fn build_local_browser_config(
    session_key: [u8; 32],
    csrf_key: [u8; 32],
) -> Result<LocalBrowserConfig, MemoryError> {
    let default_plan_version: u32 = require_env("MEMORY_MCP_HTTP_LOCAL_DEFAULT_PLAN_VERSION")?
        .parse()
        .map_err(|_| {
            MemoryError::ConfigInvalid(
                "MEMORY_MCP_HTTP_LOCAL_DEFAULT_PLAN_VERSION must be a positive u32".into(),
            )
        })?;
    if default_plan_version == 0 {
        return Err(MemoryError::ConfigInvalid(
            "default plan version must be positive".into(),
        ));
    }
    let default_plan_limits = load_signup_plan_limits()?.ok_or_else(|| {
        MemoryError::ConfigInvalid(
            "the 'local' browser authentication method requires all seven plan limit \
             environment variables"
                .into(),
        )
    })?;
    Ok(LocalBrowserConfig {
        session_key,
        csrf_key,
        default_plan_version,
        default_plan_limits,
    })
}

fn default_preflight_request_limit() -> usize {
    DEFAULT_PREFLIGHT_REQUEST_LIMIT
}

fn default_preflight_bytes() -> usize {
    DEFAULT_PREFLIGHT_BYTES
}

impl HttpConfig {
    /// Loads the HTTP config from process environment variables.
    pub fn from_env() -> Result<Self, MemoryError> {
        let default_bind: SocketAddr = DEFAULT_BIND
            .parse()
            .map_err(|e| MemoryError::ConfigInvalid(format!("DEFAULT_BIND parse failed: {e}")))?;
        let bind = parse_env_or("MEMORY_MCP_HTTP_BIND", default_bind)?;
        let public_base_url = require_env("MEMORY_MCP_HTTP_PUBLIC_BASE_URL")?;
        let base_path = super::parse::derive_base_path(&public_base_url)?;
        let allowed_hosts = parse_csv("ALLOWED_HOSTS")?;
        let allowed_origins = parse_csv("ALLOWED_ORIGINS")?;
        let body_limit_bytes: usize =
            parse_env_or("MEMORY_MCP_HTTP_BODY_LIMIT", DEFAULT_BODY_LIMIT_BYTES)?;
        let preflight_request_limit = parse_env_or(
            "MEMORY_MCP_HTTP_PREFLIGHT_REQUEST_LIMIT",
            DEFAULT_PREFLIGHT_REQUEST_LIMIT,
        )?;
        let preflight_bytes =
            parse_env_or("MEMORY_MCP_HTTP_PREFLIGHT_BYTES", DEFAULT_PREFLIGHT_BYTES)?;
        let request_deadline = Duration::from_secs(parse_env_or(
            "MEMORY_MCP_HTTP_REQUEST_DEADLINE_SECS",
            DEFAULT_REQUEST_DEADLINE.as_secs(),
        )?);
        let shutdown_grace = Duration::from_secs(parse_env_or(
            "MEMORY_MCP_HTTP_SHUTDOWN_GRACE_SECS",
            DEFAULT_SHUTDOWN_GRACE.as_secs(),
        )?);
        let pool_cap = parse_env_or("MEMORY_MCP_HTTP_POOL_CAP", DEFAULT_POOL_CAP)?;
        let runtime_idle_ttl = Duration::from_secs(parse_env_or(
            "MEMORY_MCP_HTTP_RUNTIME_IDLE_TTL_SECS",
            DEFAULT_RUNTIME_IDLE_TTL.as_secs(),
        )?);
        let runtime_capacity_wait = Duration::from_millis(parse_env_or(
            "MEMORY_MCP_HTTP_RUNTIME_CAPACITY_WAIT_MS",
            DEFAULT_RUNTIME_CAPACITY_WAIT.as_millis() as u64,
        )?);
        let runtime_activation_timeout = Duration::from_secs(parse_env_or(
            "MEMORY_MCP_HTTP_RUNTIME_ACTIVATION_TIMEOUT_SECS",
            DEFAULT_RUNTIME_ACTIVATION_TIMEOUT.as_secs(),
        )?);
        let global_request_limit = parse_env_or(
            "MEMORY_MCP_HTTP_GLOBAL_REQUEST_LIMIT",
            DEFAULT_GLOBAL_REQUEST_LIMIT,
        )?;
        let subscription_limit = parse_env_or(
            "MEMORY_MCP_HTTP_SUBSCRIPTION_LIMIT",
            DEFAULT_SUBSCRIPTION_LIMIT,
        )?;
        let maintenance_parallelism = parse_env_or(
            "MEMORY_MCP_HTTP_MAINTENANCE_PARALLELISM",
            DEFAULT_MAINTENANCE_PARALLELISM,
        )?;
        let maintenance_client_capacity = parse_env_or(
            "MEMORY_MCP_HTTP_MAINTENANCE_CLIENT_CAPACITY",
            DEFAULT_MAINTENANCE_CLIENT_CAPACITY,
        )?;
        let maintenance_client_metadata_bytes = parse_env_or(
            "MEMORY_MCP_HTTP_MAINTENANCE_CLIENT_METADATA_BYTES",
            DEFAULT_MAINTENANCE_CLIENT_METADATA_BYTES,
        )?;
        let maintenance_client_idle_ttl = Duration::from_secs(parse_env_or(
            "MEMORY_MCP_HTTP_MAINTENANCE_CLIENT_IDLE_TTL_SECS",
            DEFAULT_MAINTENANCE_CLIENT_IDLE_TTL.as_secs(),
        )?);
        let subscription_queue_capacity = parse_env_or(
            "MEMORY_MCP_HTTP_SUBSCRIPTION_QUEUE_CAPACITY",
            DEFAULT_SUBSCRIPTION_QUEUE_CAPACITY,
        )?;
        let subscription_auth_recheck = Duration::from_secs(parse_env_or(
            "MEMORY_MCP_HTTP_SUBSCRIPTION_AUTH_RECHECK_SECS",
            DEFAULT_SUBSCRIPTION_AUTH_RECHECK.as_secs(),
        )?);
        let task_retention_secs = parse_env_or(
            "MEMORY_MCP_HTTP_TASK_RETENTION_SECS",
            DEFAULT_TASK_RETENTION_SECS,
        )?;
        let task_queue_capacity = parse_env_or(
            "MEMORY_MCP_HTTP_TASK_QUEUE_CAPACITY",
            DEFAULT_TASK_QUEUE_CAPACITY,
        )?;
        let task_sync_max_bytes = parse_env_or(
            "MEMORY_MCP_HTTP_TASK_SYNC_MAX_BYTES",
            DEFAULT_TASK_SYNC_MAX_BYTES,
        )?;
        let heap_dump_enabled = parse_env_or(
            "MEMORY_MCP_HTTP_HEAP_DUMP_ENABLED",
            DEFAULT_HEAP_DUMP_ENABLED,
        )?;
        let trusted_proxy_cidrs = parse_csv("MEMORY_MCP_HTTP_TRUSTED_PROXY_CIDRS")?
            .into_iter()
            .map(|s| TrustedCidr::parse(&s))
            .collect::<Result<Vec<_>, _>>()?;
        // One root secret can derive every secret slot (the five HMAC keys and
        // the API-key pepper). An explicit variable always wins over the root
        // derivation for its slot, and without either form the original
        // `ConfigMissing` contract stands: secret material is never invented.
        let root_secret = crate::config::secrets::read_root_secret()?;
        let api_key_pepper = match optional_env("MEMORY_MCP_API_KEY_PEPPER") {
            Some(supplied) => supplied,
            None => match root_secret.as_deref() {
                Some(root) => hex::encode(crate::config::secrets::derive_key_from_root_secret(
                    root,
                    "MEMORY_MCP_API_KEY_PEPPER",
                )?),
                None => require_env("MEMORY_MCP_API_KEY_PEPPER")?,
            },
        };
        // The configured method set is authoritative for browser auth. A
        // deployment never selects product shape through an enable flag; the
        // supported `streamable-http` profile always carries its configured
        // control-plane methods.
        let configured_methods = resolve_auth_methods()?;
        // `local` derives the three key slots it cannot use from the session
        // key, which is only coherent while it is the *whole* set: with `oidc`
        // enabled those slots are real material for a real provider.
        let derives_local_keys = configured_methods == [BrowserAuthMethod::Local];

        // Slot resolution: an explicit variable wins, then the root-secret
        // derivation, then (for the three OIDC-typed slots under a `local`-
        // only set) the local-mode derivation from the session key.
        let control_plane_session = crate::config::secrets::resolve_key_slot(
            optional_env("MEMORY_MCP_HTTP_SESSION_KEY"),
            "MEMORY_MCP_HTTP_SESSION_KEY",
            root_secret.as_deref(),
            || parse_hex_32_env("MEMORY_MCP_HTTP_SESSION_KEY"),
        )?;
        let local_slot = |label: &str| {
            if derives_local_keys {
                derive_local_key(&control_plane_session, label)
            } else {
                parse_hex_32_env(label)
            }
        };
        let identity_index = crate::config::secrets::resolve_key_slot(
            optional_env("MEMORY_MCP_HTTP_IDENTITY_INDEX_KEY"),
            "MEMORY_MCP_HTTP_IDENTITY_INDEX_KEY",
            root_secret.as_deref(),
            || local_slot("MEMORY_MCP_HTTP_IDENTITY_INDEX_KEY"),
        )?;
        let oidc_state = crate::config::secrets::resolve_key_slot(
            optional_env("MEMORY_MCP_HTTP_OIDC_STATE_KEY"),
            "MEMORY_MCP_HTTP_OIDC_STATE_KEY",
            root_secret.as_deref(),
            || local_slot("MEMORY_MCP_HTTP_OIDC_STATE_KEY"),
        )?;
        let oidc_nonce = crate::config::secrets::resolve_key_slot(
            optional_env("MEMORY_MCP_HTTP_OIDC_NONCE_KEY"),
            "MEMORY_MCP_HTTP_OIDC_NONCE_KEY",
            root_secret.as_deref(),
            || local_slot("MEMORY_MCP_HTTP_OIDC_NONCE_KEY"),
        )?;
        let csrf = crate::config::secrets::resolve_key_slot(
            optional_env("MEMORY_MCP_HTTP_CSRF_KEY"),
            "MEMORY_MCP_HTTP_CSRF_KEY",
            root_secret.as_deref(),
            || parse_hex_32_env("MEMORY_MCP_HTTP_CSRF_KEY"),
        )?;
        let keys = HmacKeys {
            identity_index,
            control_plane_session,
            oidc_state,
            oidc_nonce,
            csrf,
        };
        // Signup policy: only the `oidc` method has an identity provider to
        // sign up with, so a set without it is invite-only and rejects an
        // explicit `open` rather than silently ignoring it. Defaulting the
        // variable keeps a local environment from carrying an OIDC-only key.
        let signup_mode = if configured_methods.contains(&BrowserAuthMethod::Oidc) {
            // Zero-config default: `invite_only` is the safe policy; `open` is
            // always an explicit choice.
            match optional_env("MEMORY_MCP_HTTP_SIGNUP_MODE").as_deref() {
                None | Some("invite_only") => SignupMode::InviteOnly,
                Some("open") => SignupMode::Open,
                Some(other) => {
                    return Err(MemoryError::ConfigInvalid(format!("signup mode: {other}")));
                }
            }
        } else {
            match optional_env("MEMORY_MCP_HTTP_SIGNUP_MODE").as_deref() {
                None | Some("invite_only") => SignupMode::InviteOnly,
                Some("open") => {
                    return Err(MemoryError::ConfigInvalid(
                        "signup mode 'open' requires the 'oidc' authentication method".into(),
                    ));
                }
                Some(other) => {
                    return Err(MemoryError::ConfigInvalid(format!("signup mode: {other}")));
                }
            }
        };
        let signup_plan_limits = load_signup_plan_limits()?;
        let oidc_issuer = optional_env("MEMORY_MCP_HTTP_OIDC_ISSUER").unwrap_or_default();
        let oidc_client_id = optional_env("MEMORY_MCP_HTTP_OIDC_CLIENT_ID").unwrap_or_default();
        let oidc_audience = optional_env("MEMORY_MCP_HTTP_OIDC_AUDIENCE").unwrap_or_default();
        let oidc_redirect_uri =
            optional_env("MEMORY_MCP_HTTP_OIDC_REDIRECT_URI").unwrap_or_default();
        let oidc_allowed_alg = optional_env("MEMORY_MCP_HTTP_OIDC_ALLOWED_ALG")
            .unwrap_or_else(|| DEFAULT_OIDC_ALG.into());
        let operator_identity_allowlist = parse_csv("MEMORY_MCP_HTTP_OPERATOR_IDENTITIES")?;

        // Material for a method this deployment does not enable is a
        // configuration error rather than something to ignore: a provider that
        // is configured but not enabled is a deployment that believes it has
        // SSO when it does not. The algorithm allowlist is absent from this
        // set on purpose: it is inert policy rather than provider material
        // (the Compose file injects one), and its value is validated
        // regardless in `config::validate`.
        if !configured_methods.contains(&BrowserAuthMethod::Oidc) {
            let stray = [
                ("MEMORY_MCP_HTTP_OIDC_ISSUER", &oidc_issuer),
                ("MEMORY_MCP_HTTP_OIDC_CLIENT_ID", &oidc_client_id),
                ("MEMORY_MCP_HTTP_OIDC_AUDIENCE", &oidc_audience),
                ("MEMORY_MCP_HTTP_OIDC_REDIRECT_URI", &oidc_redirect_uri),
            ]
            .into_iter()
            .find_map(|(name, value)| (!value.is_empty()).then_some(name))
            .or_else(|| {
                (!operator_identity_allowlist.is_empty())
                    .then_some("MEMORY_MCP_HTTP_OPERATOR_IDENTITIES")
            });
            if let Some(name) = stray {
                return Err(MemoryError::ConfigInvalid(format!(
                    "{name} is set but the 'oidc' browser authentication method is not enabled; \
                     add 'oidc' to MEMORY_MCP_HTTP_AUTH_METHODS"
                )));
            }
        }
        // Zero-config derivation: only the issuer and the client id are
        // vitally necessary. The audience defaults to the client id (OIDC
        // Core: `aud` is the RP's client id), the redirect URI to this
        // deployment's own callback under the public base URL, and the
        // algorithm allowlist to `auto`. A supplied value always wins.
        let (oidc_audience, oidc_redirect_uri, oidc_allowed_alg) =
            if configured_methods.contains(&BrowserAuthMethod::Oidc) {
                let audience = if oidc_audience.is_empty() {
                    oidc_client_id.clone()
                } else {
                    oidc_audience
                };
                let redirect_uri = if oidc_redirect_uri.is_empty() {
                    super::parse::derive_oidc_redirect_uri(&public_base_url)
                } else {
                    oidc_redirect_uri
                };
                (audience, redirect_uri, oidc_allowed_alg)
            } else {
                (oidc_audience, oidc_redirect_uri, oidc_allowed_alg)
            };
        // The three OIDC-typed HMAC slots are real key material in every set
        // that enables `oidc`, and are derived from the session key only while
        // `local` is the *whole* set. A deployment that supplies one there is
        // ambiguous about which key it means, so it is refused rather than
        // silently overridden. Only the parser can tell a supplied value from
        // the derived one.
        if derives_local_keys
            && let Some(name) = [
                "MEMORY_MCP_HTTP_IDENTITY_INDEX_KEY",
                "MEMORY_MCP_HTTP_OIDC_STATE_KEY",
                "MEMORY_MCP_HTTP_OIDC_NONCE_KEY",
            ]
            .into_iter()
            .find(|name| optional_env(name).is_some())
        {
            return Err(MemoryError::ConfigInvalid(format!(
                "{name} is set but the 'oidc' browser authentication method is not enabled; \
                 add 'oidc' to MEMORY_MCP_HTTP_AUTH_METHODS"
            )));
        }

        // One configuration per enabled method, so each method demands exactly
        // the material it uses (ADR-0057).
        let browser_auth = Some(BrowserAuthMethods {
            local: configured_methods
                .contains(&BrowserAuthMethod::Local)
                .then(|| build_local_browser_config(keys.control_plane_session, keys.csrf))
                .transpose()?,
            oidc: configured_methods
                .contains(&BrowserAuthMethod::Oidc)
                .then(|| OidcBrowserConfig {
                    issuer: oidc_issuer.clone(),
                    client_id: oidc_client_id.clone(),
                    audience: oidc_audience.clone(),
                    redirect_uri: oidc_redirect_uri.clone(),
                    allowed_alg: oidc_allowed_alg.clone(),
                    operator_identity_allowlist: operator_identity_allowlist.clone(),
                    signup_mode,
                    keys,
                }),
        });
        let control_db = SurrealTargetConfig {
            url: require_env("SURREALDB_CONTROL_URL")?,
            username: require_env("SURREALDB_CONTROL_USERNAME")?,
            password: require_env("SURREALDB_CONTROL_PASSWORD")?,
            database: require_env("SURREALDB_CONTROL_DB")?,
            namespace: require_env("SURREALDB_CONTROL_NAMESPACE")?,
        };
        let allow_remote_v4_index_rebuild =
            crate::config::parse_bool_env("SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD")
                .unwrap_or(false);
        let tenant_db = SurrealTargetConfig {
            url: require_env("SURREALDB_TENANT_URL")?,
            username: require_env("SURREALDB_TENANT_USERNAME")?,
            password: require_env("SURREALDB_TENANT_PASSWORD")?,
            database: require_env("SURREALDB_TENANT_DB")?,
            namespace: require_env("SURREALDB_TENANT_NAMESPACE")?,
        };

        let cfg = Self {
            bind,
            public_base_url,
            base_path,
            trusted_proxy_cidrs,
            allowed_hosts,
            allowed_origins,
            body_limit_bytes,
            preflight_request_limit,
            preflight_bytes,
            request_deadline,
            shutdown_grace,
            pool_cap,
            runtime_idle_ttl,
            runtime_capacity_wait,
            runtime_activation_timeout,
            global_request_limit,
            subscription_limit,
            maintenance_parallelism,
            maintenance_client_capacity,
            maintenance_client_metadata_bytes,
            maintenance_client_idle_ttl,
            subscription_queue_capacity,
            subscription_auth_recheck,
            task_retention_secs,
            task_queue_capacity,
            task_sync_max_bytes,
            operator_key_ids: if std::env::var_os("MEMORY_MCP_HTTP_OPERATOR_KEY_IDS").is_some() {
                Some(parse_csv("MEMORY_MCP_HTTP_OPERATOR_KEY_IDS")?)
            } else {
                None
            },
            control_db,
            tenant_db,
            allow_remote_v4_index_rebuild,
            api_key_pepper,
            keys,
            oidc_issuer,
            oidc_client_id,
            oidc_audience,
            oidc_redirect_uri,
            oidc_allowed_alg,
            operator_identity_allowlist,
            signup_mode,
            signup_plan_limits,
            browser_auth,
            heap_dump_enabled,
        };
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<(), MemoryError> {
        validate(self)
    }

    /// Whether `method` is enabled on this deployment.
    ///
    /// Every consumer that used to ask "is this deployment OIDC?" now asks
    /// about one method, so enabling a second method never changes the answer
    /// for the first.
    pub fn has_method(&self, method: BrowserAuthMethod) -> bool {
        self.browser_auth
            .as_ref()
            .is_some_and(|methods| methods.has(method))
    }

    /// The enabled browser authentication methods, empty when the control plane
    /// is disabled.
    pub fn browser_auth_methods(&self) -> Vec<BrowserAuthMethod> {
        self.browser_auth
            .as_ref()
            .map_or_default(BrowserAuthMethods::enabled)
    }
}

#[cfg(any(test, feature = "test-fixtures"))]
impl HttpConfig {
    pub fn default_for_test() -> Self {
        let control_db = SurrealTargetConfig::default_for_test();
        let mut tenant_db = SurrealTargetConfig::default_for_test();
        tenant_db.database = "memory_tenant_test".into();
        tenant_db.namespace = "tenant_test".into();
        Self {
            bind: "127.0.0.1:0".parse().expect("test bind"),
            public_base_url: "http://localhost".into(),
            base_path: String::new(),
            trusted_proxy_cidrs: Vec::new(),
            allowed_hosts: vec!["localhost".into(), "127.0.0.1".into()],
            allowed_origins: vec!["http://localhost".into()],
            body_limit_bytes: DEFAULT_BODY_LIMIT_BYTES,
            preflight_request_limit: DEFAULT_PREFLIGHT_REQUEST_LIMIT,
            preflight_bytes: DEFAULT_PREFLIGHT_BYTES,
            request_deadline: DEFAULT_REQUEST_DEADLINE,
            shutdown_grace: DEFAULT_SHUTDOWN_GRACE,
            pool_cap: DEFAULT_POOL_CAP,
            runtime_idle_ttl: DEFAULT_RUNTIME_IDLE_TTL,
            runtime_capacity_wait: DEFAULT_RUNTIME_CAPACITY_WAIT,
            runtime_activation_timeout: DEFAULT_RUNTIME_ACTIVATION_TIMEOUT,
            global_request_limit: DEFAULT_GLOBAL_REQUEST_LIMIT,
            subscription_limit: DEFAULT_SUBSCRIPTION_LIMIT,
            maintenance_parallelism: DEFAULT_MAINTENANCE_PARALLELISM,
            maintenance_client_capacity: DEFAULT_MAINTENANCE_CLIENT_CAPACITY,
            maintenance_client_metadata_bytes: DEFAULT_MAINTENANCE_CLIENT_METADATA_BYTES,
            maintenance_client_idle_ttl: DEFAULT_MAINTENANCE_CLIENT_IDLE_TTL,
            subscription_queue_capacity: DEFAULT_SUBSCRIPTION_QUEUE_CAPACITY,
            subscription_auth_recheck: DEFAULT_SUBSCRIPTION_AUTH_RECHECK,
            task_retention_secs: DEFAULT_TASK_RETENTION_SECS,
            task_queue_capacity: DEFAULT_TASK_QUEUE_CAPACITY,
            task_sync_max_bytes: DEFAULT_TASK_SYNC_MAX_BYTES,
            operator_key_ids: None,
            control_db,
            tenant_db,
            allow_remote_v4_index_rebuild: false,
            api_key_pepper: "x".repeat(40),
            keys: HmacKeys {
                identity_index: [0; 32],
                control_plane_session: [0; 32],
                oidc_state: [0; 32],
                oidc_nonce: [0; 32],
                csrf: [0; 32],
            },
            oidc_issuer: "https://issuer.invalid".into(),
            oidc_client_id: "test-client".into(),
            oidc_audience: "memory-mcp".into(),
            oidc_redirect_uri: "http://localhost/auth/oidc/callback".into(),
            oidc_allowed_alg: DEFAULT_OIDC_ALG.into(),
            operator_identity_allowlist: Vec::new(),
            signup_mode: SignupMode::InviteOnly,
            signup_plan_limits: None,
            browser_auth: Some(BrowserAuthMethods {
                local: None,
                oidc: Some(OidcBrowserConfig {
                    issuer: "https://issuer.invalid".into(),
                    client_id: "test-client".into(),
                    audience: "memory-mcp".into(),
                    redirect_uri: "http://localhost/auth/oidc/callback".into(),
                    allowed_alg: DEFAULT_OIDC_ALG.into(),
                    operator_identity_allowlist: Vec::new(),
                    signup_mode: SignupMode::InviteOnly,
                    keys: HmacKeys {
                        identity_index: [0; 32],
                        control_plane_session: [0; 32],
                        oidc_state: [0; 32],
                        oidc_nonce: [0; 32],
                        csrf: [0; 32],
                    },
                }),
            }),
            heap_dump_enabled: DEFAULT_HEAP_DUMP_ENABLED,
        }
    }
}

/// Derive a key for an OIDC-typed slot that local mode does not use.
///
/// `label` names the absent environment variable. The derived value comes
/// from the local session key under a purpose-separated label, so it is
/// never a zero key (which would make an accidental use trivially
/// forgeable) and never equal to another slot's value.
fn derive_local_key(session: &[u8; 32], label: &str) -> Result<[u8; 32], MemoryError> {
    use hmac::{Hmac, KeyInit, Mac};
    use sha2::Sha256;

    let mut mac = Hmac::<Sha256>::new_from_slice(session)
        .map_err(|_| MemoryError::ConfigInvalid("invalid session key".into()))?;
    mac.update(b"local_mode_derived_key\0");
    mac.update(label.as_bytes());
    Ok(mac.finalize().into_bytes().into())
}

#[cfg(test)]
mod tests;
