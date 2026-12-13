//! `HttpConfig` validator.
//!
//! The body is large because every startup-time invariant the
//! HTTP SaaS profile enforces lives here: env-gated feature flags,
//! positive numeric limits, allowlist shape, OIDC completeness,
//! storage target separation, and the stdio-only env rejection
//! rules documented in the operations runbooks.

use std::time::Duration;

use crate::error::MemoryError;

use super::types::{HttpConfig, SignupMode};

/// Whether a public base URL points at a development loopback host.
///
/// Local mode allows plain HTTP as a development convenience, but the
/// exception has to key off the URL's **host**: a substring test would accept
/// `http://evil.example/?localhost` and let a deployment run these Secure
/// cookies over public plain HTTP.
fn is_loopback_public_url(url: &str) -> bool {
    let authority = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"));
    let Some(authority) = authority else {
        return false;
    };
    // Drop any path, query or fragment, then any port.
    let host_port = authority.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host_port
        .rsplit_once(':')
        .map_or(host_port, |(host, _port)| host);
    matches!(host, "localhost" | "127.0.0.1" | "[::1]" | "::1")
}

pub(super) fn validate(cfg: &HttpConfig) -> Result<(), MemoryError> {
    if let Some(keys) = &cfg.operator_key_ids
        && (!cfg!(feature = "mcp-apps")
            || !crate::mcp::MemoryMcp::candidate()
            || keys.is_empty()
            || keys.iter().any(|id| {
                !id.strip_prefix("ak_")
                    .is_some_and(crate::http::principal::api_keys::is_canonical_uuid)
            }))
    {
        return Err(MemoryError::ConfigInvalid("MEMORY_MCP_HTTP_OPERATOR_KEY_IDS requires public key IDs and an apps-enabled candidate".into()));
    }
    super::super::storage_inventory::preflight(&cfg.control_db, &cfg.tenant_db)?;

    let has_remote_target = [&cfg.control_db, &cfg.tenant_db].into_iter().any(|target| {
        let url = target.url.trim();
        url.starts_with("ws://") || url.starts_with("wss://")
    });
    if cfg.allow_remote_v4_index_rebuild && !has_remote_target {
        return Err(MemoryError::ConfigInvalid(
            "SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD requires at least one remote HTTP storage target".into(),
        ));
    }

    // Reject the test-only bootstrap env var unless the
    // `test-fixtures` feature is enabled (Task 5.8).
    // The literal is intentional: a production build
    // cannot accidentally gain the bootstrap impl by
    // name resolution.
    #[cfg(not(feature = "test-fixtures"))]
    if std::env::var("MEMORY_MCP_HTTP_TEST_BOOTSTRAP")
        .ok()
        .is_some()
    {
        return Err(MemoryError::ConfigInvalid(
            "MEMORY_MCP_HTTP_TEST_BOOTSTRAP is only valid with the test-fixtures feature".into(),
        ));
    }
    // A test-fixtures binary must identify itself explicitly.
    // This prevents an accidentally released build compiled
    // with the fixture feature from silently selecting the
    // in-memory registry instead of a durable backend.
    #[cfg(all(feature = "test-fixtures", not(test)))]
    if std::env::var("MEMORY_MCP_HTTP_TEST_BOOTSTRAP")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .is_none()
    {
        return Err(MemoryError::ConfigInvalid(
            "test-fixtures HTTP builds require MEMORY_MCP_HTTP_TEST_BOOTSTRAP".into(),
        ));
    }
    // The fault-injection test env var is gated on the
    // test-fixtures feature too, but it is independent
    // of MEMORY_MCP_HTTP_TEST_BOOTSTRAP — a recovery test
    // may set MEMORY_MCP_HTTP_TEST_SEED_RESERVED (or the
    // bootstrap var) and the fault var separately.
    #[cfg(not(feature = "test-fixtures"))]
    if std::env::var("MEMORY_MCP_HTTP_TEST_FAULT_POINT")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .is_some()
    {
        return Err(MemoryError::ConfigInvalid(
            "MEMORY_MCP_HTTP_TEST_FAULT_POINT is only valid with the test-fixtures feature".into(),
        ));
    }
    if cfg.bind.ip().is_unspecified() && !cfg.public_base_url.contains("localhost") {
        // A warning, not an error: binding wide is legitimate in a container
        // behind a reverse proxy, which is how this deployment is meant to run.
        // It reached stderr as free text, so `RUST_LOG=error` could not silence
        // a startup that is in fact correct, and a log query could not select
        // it.
        crate::http::logging::log_warn(
            "http.config.bind_unspecified",
            "binding to an unspecified address; production must run behind a reverse proxy",
        );
    }
    if cfg.body_limit_bytes == 0 {
        return Err(MemoryError::ConfigInvalid(
            "MEMORY_MCP_HTTP_BODY_LIMIT must be positive".into(),
        ));
    }
    if cfg.maintenance_client_capacity == 0
        || cfg.maintenance_client_metadata_bytes == 0
        || cfg.maintenance_client_idle_ttl.is_zero()
    {
        return Err(MemoryError::ConfigInvalid(
            "maintenance client capacity, metadata budget, and idle TTL must be positive".into(),
        ));
    }
    if cfg.preflight_request_limit == 0
        || cfg.preflight_request_limit > tokio::sync::Semaphore::MAX_PERMITS
        || cfg.preflight_bytes == 0
        || cfg.preflight_bytes < cfg.body_limit_bytes
    {
        return Err(MemoryError::ConfigInvalid(
            "HTTP preflight request limit must be within Tokio's semaphore maximum and preflight bytes must be at least the body limit".into(),
        ));
    }
    if cfg.request_deadline.is_zero()
        || cfg.shutdown_grace.is_zero()
        || cfg.pool_cap == 0
        || cfg.runtime_idle_ttl.is_zero()
        || cfg.runtime_capacity_wait.is_zero()
        || cfg.runtime_activation_timeout.is_zero()
        || cfg.global_request_limit == 0
        || cfg.subscription_limit == 0
        || cfg.maintenance_parallelism == 0
        || cfg.subscription_queue_capacity == 0
        || cfg.subscription_auth_recheck.is_zero()
        || cfg.task_retention_secs == 0
        || cfg.task_queue_capacity == 0
        || cfg.task_sync_max_bytes == 0
    {
        return Err(MemoryError::ConfigInvalid(
            "HTTP request deadline, shutdown grace, runtime, and admission limits must be positive"
                .into(),
        ));
    }
    if cfg.subscription_auth_recheck > Duration::from_mins(1) {
        return Err(MemoryError::ConfigInvalid(
            "subscription authorization recheck must be no more than 60 seconds".into(),
        ));
    }
    if cfg.allowed_hosts.is_empty() {
        return Err(MemoryError::ConfigInvalid(
            "ALLOWED_HOSTS must be explicit in HTTP SaaS profile".into(),
        ));
    }
    if cfg.allowed_origins.is_empty() {
        return Err(MemoryError::ConfigInvalid(
            "ALLOWED_ORIGINS must be explicit in HTTP SaaS profile".into(),
        ));
    }
    if cfg.allowed_origins.iter().any(|o| o == "*") {
        return Err(MemoryError::ConfigInvalid(
            "wildcard ALLOWED_ORIGINS is rejected (spec §3.3)".into(),
        ));
    }
    if cfg.api_key_pepper.len() < 32 {
        return Err(MemoryError::ConfigInvalid(
            "MEMORY_MCP_API_KEY_PEPPER must be ≥32 bytes".into(),
        ));
    }
    if cfg.signup_mode == SignupMode::Open && !open_signup_quotas_set(cfg) {
        return Err(MemoryError::ConfigInvalid(
            "open signup requires explicit quota values (spec §12)".into(),
        ));
    }
    if cfg.task_retention_secs > i64::MAX as u64 {
        return Err(MemoryError::ConfigInvalid(
            "HTTP task retention must fit a signed duration".into(),
        ));
    }
    if let Some(limits) = &cfg.signup_plan_limits {
        if limits.max_ingested_bytes > i64::MAX as u64 || limits.max_episode_count > i64::MAX as u64
        {
            return Err(MemoryError::ConfigInvalid(
                "HTTP quota counters must fit SurrealDB signed integers".into(),
            ));
        }
        if limits.per_tenant_request_concurrency == 0 || limits.extraction_concurrency == 0 {
            return Err(MemoryError::ConfigInvalid(
                "HTTP request and extraction concurrency limits must be positive".into(),
            ));
        }
    }
    // OIDC completeness and algorithm checks apply only when the
    // deployment actually authenticates browsers through OIDC. A set without
    // `oidc` has no identity provider and must not be forced to configure
    // one; a disabled control plane mounts neither surface. Material for a
    // method the deployment does not enable is rejected in `from_env`, which
    // alone can tell a supplied key from a derived one.
    let uses_oidc = cfg.has_method(super::types::BrowserAuthMethod::Oidc);
    if uses_oidc
        && (cfg.oidc_issuer.is_empty()
            || cfg.oidc_client_id.is_empty()
            || cfg.oidc_audience.is_empty()
            || cfg.oidc_redirect_uri.is_empty())
    {
        return Err(MemoryError::ConfigInvalid(
            "control plane requires OIDC issuer and client id (audience and redirect URI are \
             derived from the client id and the public base URL when unset)"
                .into(),
        ));
    }
    // An explicit pin must name an algorithm the whole OIDC path accepts, which
    // `SUPPORTED_ID_TOKEN_ALGORITHMS` is the single definition of — the JWKS
    // cache filters its keys through the same list, so a pin the validator
    // accepts but the cache rejects would resolve no key and fail as 503.
    // Checked unconditionally: the pin is inert policy without the `oidc`
    // method (the Compose file injects one by default), but a garbage value
    // is refused early either way.
    if cfg.oidc_allowed_alg != super::parse::AUTO_OIDC_ALG
        && !crate::control::oidc::SUPPORTED_ID_TOKEN_ALGORITHMS
            .contains(&cfg.oidc_allowed_alg.as_str())
    {
        return Err(MemoryError::ConfigInvalid(format!(
            "OIDC allowed algorithm must be '{}' or one of {}",
            super::parse::AUTO_OIDC_ALG,
            crate::control::oidc::SUPPORTED_ID_TOKEN_ALGORITHMS.join(", ")
        )));
    }
    if cfg.control_db.url == cfg.tenant_db.url
        && cfg.control_db.namespace == cfg.tenant_db.namespace
        && cfg.control_db.database == cfg.tenant_db.database
    {
        return Err(MemoryError::ConfigInvalid(
            "control and tenant storage must use different namespace/database bindings".into(),
        ));
    }

    // ─── Browser auth method validation ────────────────────
    if !cfg.has_method(super::types::BrowserAuthMethod::Oidc) {
        // Material for a disabled method is an ambiguous deployment rather
        // than a harmless extra: a provider that is configured but not enabled
        // is a deployment that believes it has SSO when it does not. The three
        // HMAC keys are absent from this list because only the env loader can
        // tell a supplied key from the one local mode derives.
        for (variable, value) in [
            ("MEMORY_MCP_HTTP_OIDC_ISSUER", &cfg.oidc_issuer),
            ("MEMORY_MCP_HTTP_OIDC_CLIENT_ID", &cfg.oidc_client_id),
            ("MEMORY_MCP_HTTP_OIDC_AUDIENCE", &cfg.oidc_audience),
            ("MEMORY_MCP_HTTP_OIDC_REDIRECT_URI", &cfg.oidc_redirect_uri),
        ] {
            if !value.is_empty() {
                return Err(MemoryError::ConfigInvalid(format!(
                    "{variable} is set but the 'oidc' browser authentication method is not \
                     enabled; add 'oidc' to MEMORY_MCP_HTTP_AUTH_METHODS"
                )));
            }
        }
        // Open signup is meaningless without an identity provider and would
        // advertise accounts nobody can create. Invite-only is the only
        // coherent setting for a deployment with no OIDC method.
        if cfg.signup_mode != SignupMode::InviteOnly {
            return Err(MemoryError::ConfigInvalid(
                "signup mode 'open' requires the 'oidc' authentication method".into(),
            ));
        }
        if !cfg.operator_identity_allowlist.is_empty() {
            return Err(MemoryError::ConfigInvalid(
                "the operator identity allowlist requires the 'oidc' authentication method".into(),
            ));
        }
    }
    if cfg.has_method(super::types::BrowserAuthMethod::Local) {
        // The local method serves a single-tenant administrator console over a
        // password, so it needs an HTTPS origin (or loopback) and the plan it
        // publishes for the clients it provisions.
        if !cfg.public_base_url.starts_with("https://")
            && !is_loopback_public_url(&cfg.public_base_url)
        {
            return Err(MemoryError::ConfigInvalid(
                "the 'local' authentication method requires HTTPS public_base_url (or localhost for development)"
                    .into(),
            ));
        }
        if cfg.signup_plan_limits.is_none() {
            return Err(MemoryError::ConfigInvalid(
                "the 'local' authentication method requires explicit signup plan limits".into(),
            ));
        }
    }
    #[cfg(not(any(test, feature = "test-fixtures")))]
    if cfg.control_db.url.starts_with("mem://") || cfg.tenant_db.url.starts_with("mem://") {
        return Err(MemoryError::ConfigInvalid(
            "mem:// is test-only; production HTTP SaaS requires remote SurrealDB or embedded SurrealKV"
                .into(),
        ));
    }
    // fs-watch is the stdio-only ingestion path, and the HTTP binary never
    // wires it: `start_fs_watch` is reached only from the stdio `serve`
    // runtime. A deployment that sets the inbox while running the HTTP binary
    // believes ingestion is automatic when nothing reads the directory, so it
    // is refused at startup rather than discovered when knowledge stops
    // arriving.
    //
    // The name is the one `config::fs_watch` reads, taken from its constant
    // rather than spelled out. This guard used to reject
    // `SURREALDB_FS_WATCH_INBOX`, which nothing in the crate reads — it
    // refused a dead name and let the live one through, which is the shape of
    // guard that passes its own test and enforces nothing.
    if std::env::var(crate::config::fs_watch::ENV_INGESTION_INBOX).is_ok() {
        return Err(MemoryError::ConfigInvalid(format!(
            "{} must not be set in the HTTP SaaS profile: filesystem ingestion \
             is stdio-only, and the HTTP binary does not read it",
            crate::config::fs_watch::ENV_INGESTION_INBOX
        )));
    }
    Ok(())
}

fn open_signup_quotas_set(cfg: &HttpConfig) -> bool {
    cfg.signup_plan_limits.is_some()
}
