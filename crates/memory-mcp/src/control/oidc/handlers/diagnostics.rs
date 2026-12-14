//! Callback telemetry and mapping of authentication failures to HTTP responses.
use crate::control::error::ApiError;

/// The single line every callback refusal is recorded as.
///
/// A failed login used to be indistinguishable from any other 401: the request
/// logger records only bounded labels, `request_id` and `tenant_fingerprint`
/// are empty for an unauthenticated callback, and the `correlation_id` in the
/// error envelope is never logged — so narrowing a bad login down to one of
/// these branches took latency measurements against a live provider instead of
/// a log line.
///
/// Build the structured event for one refusal on this path.
///
/// An event rather than a rendered line, so it carries what every other log
/// line in the process carries: a timestamp, a level, and the request id. The
/// id is what makes a refusal joinable to its access-log entry, which is the
/// only way to tell one refused sign-in from another.
///
/// Bounded by construction: callers pass a static branch tag and a detail built
/// from labels, lengths and `AuthError`'s display. Never the ID token, the
/// authorization code, the code verifier, the nonce value, or `sub`.
pub(super) fn rejection_event(
    branch: &'static str,
    detail: &str,
    request_id: Option<uuid::Uuid>,
) -> std::collections::HashMap<String, serde_json::Value> {
    // Every refusal on this path builds its event here, so counting it here
    // counts sign-in failures as a rate. A failed login has no status code an
    // operator watches for — it is a 401 or 403 among thousands of legitimate
    // ones — and without this the only way to see a sign-in loop is to read
    // logs. The branch is the label because it is already a closed set of
    // static words, which is what keeps the series bounded.
    crate::observability::record_auth_refusal("oidc", branch);
    let mut event = std::collections::HashMap::new();
    event.insert("op".into(), "oidc.callback_rejected".into());
    event.insert("branch".into(), branch.into());
    if let Some(id) = request_id {
        event.insert("request_id".into(), id.to_string().into());
    }
    for field in detail.split_whitespace() {
        if let Some((key, value)) = field.split_once('=') {
            // A detail cannot relabel the event: the keys the event already
            // sets are not overwritten, so `branch=` inside a detail is ignored
            // rather than shadowing the real branch.
            event
                .entry(key.to_string())
                .or_insert_with(|| value.to_string().into());
        }
    }
    // `kind` quotes an `AuthError`, whose display is prose, so it runs past the
    // space the loop splits on. It is taken whole: cutting it at the first
    // space would report `kind=token` for a refusal that was actually about an
    // algorithm, which is the diagnosis this field exists to give.
    if let Some((_, prose)) = detail.split_once("kind=") {
        event.insert("kind".into(), prose.trim().to_string().into());
    }
    event
}

/// Build the event for one measured stage of the callback.
///
/// A stage is a name and an elapsed time, nothing else. The stages are what
/// make a slow sign-in explicable — which step took the time — and they are
/// recorded at `debug` so they cost nothing until an operator turns the
/// subsystem up to investigate.
pub(super) fn stage_event(
    stage: &'static str,
    elapsed_ms: f64,
    request_id: Option<uuid::Uuid>,
) -> std::collections::HashMap<String, serde_json::Value> {
    let mut event = std::collections::HashMap::new();
    event.insert("op".into(), "oidc.callback_stage".into());
    event.insert("stage".into(), stage.into());
    event.insert("duration_ms".into(), elapsed_ms.into());
    if let Some(id) = request_id {
        event.insert("request_id".into(), id.to_string().into());
    }
    event
}

/// Measure one stage of the callback and record how long it took.
///
/// Sub-millisecond steps are kept: a stage that reports `0ms` is
/// indistinguishable from one that was never measured, and telling a cache
/// hit from a query is the reason to measure at all.
pub(super) async fn timed<T, F, Fut>(
    stage: &'static str,
    request_id: Option<uuid::Uuid>,
    body: F,
) -> T
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = T>,
{
    let started = std::time::Instant::now();
    let outcome = body().await;
    log_stage(stage, started.elapsed().as_secs_f64() * 1000.0, request_id);
    outcome
}

pub(super) fn log_stage(stage: &'static str, elapsed_ms: f64, request_id: Option<uuid::Uuid>) {
    crate::logging::emit(
        stage_event(stage, elapsed_ms, request_id),
        crate::logging::LogLevel::Debug,
    );
}

/// Record one refusal through the deployment's logger.
///
/// The logger is the process-wide one configured from `RUST_LOG`, so a refused
/// sign-in is filtered by the same level as everything else and reaches
/// `MEMORY_LOG_FILE` when one is installed.
fn log_rejection(branch: &'static str, detail: &str, request_id: Option<uuid::Uuid>) {
    crate::logging::emit(
        rejection_event(branch, detail, request_id),
        crate::logging::LogLevel::Warn,
    );
}

/// Refuse the callback and say why.
///
/// Only for refusals that really are the caller's fault. An error that must
/// keep its own status — a JWKS or provider outage is 503, not 401 — goes
/// through [`reject_erroring`] instead, so the log and the HTTP status agree.
pub(super) fn reject(branch: &'static str) -> ApiError {
    log_rejection(branch, "", None);
    ApiError::Unauthorized
}

/// Record a refusal that carries a bounded detail, and answer 401.
///
/// For refusals that really are the caller's fault. An error that must keep its
/// own status — a JWKS or provider outage is 503, not 401 — goes through
/// [`reject_erroring`] instead, so the log and the HTTP status agree.
pub(super) fn reject_with(branch: &'static str, detail: impl std::fmt::Display) -> ApiError {
    log_rejection(branch, &detail.to_string(), None);
    ApiError::Unauthorized
}

/// Record a refusal that carries a bounded detail, then return `error`
/// unchanged.
///
/// The status stays whatever `error` already maps to. Collapsing every failure
/// here into `Unauthorized` would relabel a server-side identity-provider
/// outage as a client credential fault — the same masquerade the JWKS
/// algorithm fix removed, reintroduced on the other side.
pub(super) fn reject_erroring(
    branch: &'static str,
    detail: impl std::fmt::Display,
    error: ApiError,
) -> ApiError {
    log_rejection(branch, &detail.to_string(), error.request_id());
    error
}

/// A stable token for each way ID-token validation can fail.
///
/// The `thiserror` display strings are prose that a rename would silently
/// change; these are what a log query or an alert rule should match on. The
/// `jwks`/`provider` pair is a server-side fault and keeps its 503 — the split
/// an operator acts on.
pub(super) fn id_token_reason(
    error: &crate::control::oidc::flow_material::AuthError,
) -> &'static str {
    use crate::control::oidc::flow_material::AuthError;
    match error {
        AuthError::InvalidGrant => "invalid_grant",
        AuthError::UnknownKeyId => "unknown_key",
        AuthError::Unavailable { .. } => "unavailable",
        AuthError::MalformedToken => "malformed",
        AuthError::MissingKeyId => "missing_kid",
        AuthError::DisallowedAlgorithm { .. } => "disallowed_alg",
        AuthError::Jwt(_) => "jwt",
        AuthError::Jwks(_) => "jwks",
        AuthError::Provider(_) => "provider",
        AuthError::Sealing => "sealing",
    }
}
