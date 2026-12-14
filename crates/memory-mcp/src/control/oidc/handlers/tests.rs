use super::super::flow_material::AuthError;
use super::diagnostics::{rejection_event, stage_event};
use super::*;
use crate::logging::{LogLevel, StdoutLogger};

/// Render an event the way the process would, so a test asserts the line an
/// operator reads rather than the structure behind it.
fn render(event: &std::collections::HashMap<String, serde_json::Value>) -> String {
    StdoutLogger::format_event_line(event, LogLevel::Warn)
}

use crate::http::registry::models::{Account, AccountStatus};
use crate::http::registry::storage::{AccountStore, InMemoryStore};
use std::sync::Arc;

/// Every post-flow redirect lands on the console root *inside the
/// mount base* — dumping a signed-in browser at the origin root of a
/// shared host would hand it to a sibling service or a 404.
#[test]
fn console_home_lands_inside_the_mount_base() {
    assert_eq!(console_home(""), "/");
    assert_eq!(console_home("/memory"), "/memory");
}

/// The refusal line is the only signal a failed login leaves, so it has to
/// be greppable and stable, and it has to carry nothing secret. Both
/// halves matter: a branch tag that drifts makes the log useless, and a
/// detail that leaks the token or the nonce would turn a diagnostic into a
/// disclosure.
#[test]
fn a_refusal_line_names_its_branch_and_leaks_nothing() {
    let minimal = render(&rejection_event("state_mismatch", "", None));
    assert!(
        minimal.contains("op=oidc.callback_rejected"),
        "every refusal is one greppable operation: {minimal}"
    );
    assert!(minimal.contains("branch=state_mismatch"), "{minimal}");
    assert!(
        render(&rejection_event(
            "id_token",
            "kind=token algorithm is not allowed",
            None
        ))
        .contains(r#"token algorithm is not allowed"#),
        "the prose must not be cut at the first space"
    );
    // Every branch the callback can refuse on. A new refusal without a
    // tag here is a refusal an operator cannot tell apart from the rest.
    for branch in [
        "provider_error",
        "take_oidc_request",
        "state_mismatch",
        "rfc9207_issuer_mismatch",
        "missing_code",
        "id_token",
        "nonce",
    ] {
        let event = rejection_event(branch, "", None);
        assert_eq!(
            event.get("branch").and_then(|v| v.as_str()),
            Some(branch),
            "the branch must survive into the event"
        );
    }
}

/// The nonce detail is the one place a real value exists, so it reports
/// shape and never content: `present` separates "the provider sent no
/// nonce" from "the provider sent a different one", and the lengths are
/// enough to tell them apart without ever recording the nonce itself.
#[test]
fn a_nonce_detail_reports_shape_rather_than_value() {
    let line = render(&rejection_event(
        "nonce",
        &format!(
            "token_present={} token_len={} stored_len={}",
            true,
            OidcNonce::new().as_str().len(),
            OidcNonce::new().as_str().len()
        ),
        None,
    ));

    assert!(line.contains("token_present=true"), "{line}");
    assert!(!line.contains("nonce="), "must not echo a nonce: {line}");
    // `branch=nonce` is the tag; a `nonce=<value>` field would be the leak.
    assert_eq!(line.matches("nonce=").count(), 0, "{line}");
}

/// A refused sign-in is the one incident with no alert: it is a 401 or a
/// 403 among thousands of legitimate ones, so nothing in the request
/// metrics moves, and a deployment in a sign-in loop looks exactly like a
/// quiet one. Every refusal on this path builds its event in one function,
/// so counting there covers the whole surface rather than the branches
/// somebody remembered to instrument.
#[tokio::test]
#[cfg(feature = "prometheus")]
async fn a_refused_sign_in_is_counted_for_the_exporter() {
    let exposition = crate::observability::tests::exposed(|| async {
        let _ = reject("state_mismatch");
        let _ = reject("nonce");
        crate::observability::tests::render()
    })
    .await;

    assert!(
        exposition.contains(crate::observability::METRIC_AUTH_REFUSALS_TOTAL),
        "a sign-in failure must be countable: {exposition}"
    );
    assert!(
        exposition.contains(r#"branch="state_mismatch""#),
        "and attributed to the reason it failed: {exposition}"
    );
    assert!(
        exposition.contains(r#"branch="nonce""#),
        "every refusal branch must count, not only the first: {exposition}"
    );
}

/// Every refusal on this path records a branch tag, and the sign-up gate is
/// the one that used to be missing: it answered 403 with nothing in the
/// logs, so a deployment that looked broken and a deployment that was
/// working under `invite_only` were indistinguishable from the browser.
#[test]
fn the_signup_gate_records_its_own_branch() {
    let event = rejection_event("signup_invite_only", "mode=invite_only", None);
    assert_eq!(
        event.get("branch").and_then(|v| v.as_str()),
        Some("signup_invite_only")
    );
}

/// The gate refuses with 403, not 401: the provider authenticated the
/// caller, so a 401 would tell them to retry with credentials that are
/// already good.
#[test]
fn the_signup_gate_keeps_its_403() {
    let refused = reject_erroring(
        "signup_invite_only",
        format_args!("mode=invite_only"),
        ApiError::Forbidden,
    );
    let response = axum::response::IntoResponse::into_response(refused);
    assert_eq!(
        response.status(),
        axum::http::StatusCode::FORBIDDEN,
        "the gate must not relabel a policy refusal as a credential one"
    );
}

/// A refusal has to be findable the way every other log line is. These used
/// to go to stderr as free text with no timestamp, no level and no request
/// id, so the one class of event an operator most needs — a sign-in that
/// was refused — was the one that could not be joined to the access log or
/// filtered by level.
///
/// The rendered line is the observable: it is what an operator greps.
#[test]
fn a_refusal_renders_as_a_structured_event() {
    let line = StdoutLogger::format_event_line(
        &rejection_event(
            "take_oidc_request",
            "reason=expired",
            Some(uuid::Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap()),
        ),
        crate::logging::LogLevel::Warn,
    );

    assert!(line.contains("WARN"), "the line must carry a level: {line}");
    assert!(
        line.contains("req=11111111"),
        "the line must carry the request id: {line}"
    );
    assert!(
        line.contains("op=oidc.callback_rejected"),
        "the line must be greppable by operation: {line}"
    );
    assert!(line.contains("branch=take_oidc_request"), "{line}");
    assert!(line.contains("reason=expired"), "{line}");
    // A timestamp is what makes the line sortable against every other. The
    // format is unbracketed RFC 3339 with a `Z` suffix.
    assert!(
        line.as_bytes().first().is_some_and(u8::is_ascii_digit) && line.contains('T'),
        "the line must start with a timestamp: {line}"
    );
}

/// The event must never carry the values the module documents as secret —
/// the token, the code, the nonce, the subject. A refusal line is the most
/// read line in a deployment, so it is the one most worth asserting.
#[test]
fn a_refusal_event_carries_no_secret() {
    let event = rejection_event(
        "id_token",
        "token_present=1 token_len=0 stored_len=64",
        None,
    );
    let line = StdoutLogger::format_event_line(&event, crate::logging::LogLevel::Warn);
    assert!(!line.contains("token="), "{line}");
    assert!(!line.contains("nonce="), "{line}");
    assert!(!line.contains("code="), "{line}");
}

/// The ID-token detail is the provider's error string. `AuthError` is
/// already a bounded `thiserror` display — a variant label plus two public
/// header values, never the token — so it can be logged verbatim.
///
/// The algorithm and key id the token arrived with are the point: a refusal
/// that does not name them has to be diagnosed from configuration alone.
#[test]
fn an_id_token_detail_names_the_algorithm_and_key_id() {
    let line = render(&rejection_event(
        "id_token",
        &format!(
            "kind={}",
            AuthError::DisallowedAlgorithm {
                alg: "RS384".into(),
                kid: "key-7".into(),
            }
        ),
        None,
    ));

    assert!(
        line.contains(r#"kind="token algorithm is not allowed: alg=RS384 kid=key-7""#),
        "the prose must survive whole, quoted as one value: {line}"
    );
    assert!(line.contains("alg=RS384"), "{line}");
    assert!(line.contains("kid=key-7"), "{line}");
}

/// Each variant gets a token that does not move when the `thiserror` prose
/// is reworded — a log rule or an alert has to survive that.
#[test]
fn every_id_token_failure_has_a_stable_reason_token() {
    assert_eq!(id_token_reason(&AuthError::MalformedToken), "malformed");
    assert_eq!(id_token_reason(&AuthError::MissingKeyId), "missing_kid");
    assert_eq!(
        id_token_reason(&AuthError::DisallowedAlgorithm {
            alg: "RS384".into(),
            kid: "k".into(),
        }),
        "disallowed_alg"
    );
    assert_eq!(
        id_token_reason(&AuthError::Jwks("unknown key id".into())),
        "jwks"
    );
    assert_eq!(
        id_token_reason(&AuthError::Provider("boom".into())),
        "provider"
    );
}

/// A JWKS or provider outage is server-side and must keep its 503. Logging
/// a rejection must not flatten it into a 401: that would relabel an
/// identity-provider failure as a bad credential and send an operator
/// hunting the wrong thing — the exact masquerade unifying the algorithm
/// lists was meant to remove.
#[test]
fn a_logged_rejection_keeps_the_status_its_error_maps_to() {
    let outage = reject_erroring(
        "id_token",
        "reason=jwks",
        ApiError::from(AuthError::Jwks("unknown key id".into())),
    );
    let refused = reject_erroring(
        "id_token",
        "reason=jwt",
        ApiError::from(AuthError::Jwt(
            jsonwebtoken::errors::ErrorKind::InvalidToken.into(),
        )),
    );

    assert!(
        matches!(outage, ApiError::OidcUnavailable { .. }),
        "a JWKS outage must stay 503, not become 401"
    );
    assert!(
        matches!(refused, ApiError::Unauthorized),
        "an invalid token is still 401"
    );
    // And a plain caller-fault refusal is still 401.
    assert!(matches!(reject("state_mismatch"), ApiError::Unauthorized));
}

const ISSUER: &str = "https://idp.example.com";

async fn store_with_two_accounts() -> (
    crate::http::registry::RegistryHandle,
    crate::http::registry::RegistryStores,
) {
    let store = Arc::new(InMemoryStore::default());
    for id in ["acct_one", "acct_two"] {
        store
            .write_account(&Account {
                id: id.to_owned(),
                status: AccountStatus::Active,
                tenant_id: format!("ten_{id}"),
                created_at: Utc::now(),
                display_name: None,
            })
            .await
            .expect("write account");
    }
    let handle = crate::http::registry::RegistryHandle::in_memory().with_inner_store(store.clone());
    (
        handle,
        crate::http::registry::RegistryStores::from_backend(store),
    )
}

fn verifier(byte: u8) -> SubjectVerifier {
    SubjectVerifier([byte; 32])
}

#[tokio::test]
async fn a_verified_identity_is_linked_to_the_account_that_started_the_flow() {
    let (_registry, stores) = store_with_two_accounts().await;
    link_verified_identity(
        &stores.accounts(),
        &stores.identities(),
        "acct_one",
        ISSUER,
        verifier(0xA1),
    )
    .await
    .expect("link");

    let identities = stores
        .identities()
        .find_external_identities("acct_one")
        .await
        .expect("list");
    assert_eq!(identities.len(), 1);
    assert_eq!(identities[0].issuer, ISSUER);
    assert_eq!(identities[0].subject_verifier, verifier(0xA1));
}

/// Re-running the flow for an identity this Account already holds is a
/// no-op, not a duplicate row: a browser that re-completes the flow must not
/// accumulate links to the same identity.
#[tokio::test]
async fn linking_the_same_identity_twice_is_idempotent() {
    let (_registry, stores) = store_with_two_accounts().await;
    for _ in 0..2 {
        link_verified_identity(
            &stores.accounts(),
            &stores.identities(),
            "acct_one",
            ISSUER,
            verifier(0xA1),
        )
        .await
        .expect("link");
    }
    assert_eq!(
        stores
            .identities()
            .find_external_identities("acct_one")
            .await
            .expect("list")
            .len(),
        1
    );
}

/// The identity belongs to whoever the provider says it belongs to, so a
/// second Account cannot attach an identity the first already holds. This is
/// the case the body-supplied route could not distinguish from the first.
#[tokio::test]
async fn an_invitation_for_an_unknown_account_is_refused() {
    let (registry, stores) = store_with_two_accounts().await;
    let policy = stores
        .browser_policy()
        .reconcile_browser_policy(&[crate::http::config::BrowserAuthMethod::Oidc], None)
        .await
        .expect("reconcile browser policy");
    let state = crate::http::test_state::HttpStateTestBuilder::new()
        .await
        .with_registry(registry)
        .with_browser_policy(policy)
        .build()
        .await
        .expect("test HTTP state");

    let refused = start_invite_flow(&state, "acct_missing", "admin_root", false).await;
    assert!(matches!(refused, Err(ApiError::NotFound)));
}

/// Invitation acceptance (R2): a browser with no control-plane session is
/// signed in as the bound Account — the provider just attested ownership,
/// so the acceptance is the first login (ADR-0057 invitations).
#[tokio::test]
async fn an_invitation_acceptance_signs_the_browser_in_when_it_has_no_session() {
    let (registry, stores) = store_with_two_accounts().await;
    let policy = stores
        .browser_policy()
        .reconcile_browser_policy(&[crate::http::config::BrowserAuthMethod::Oidc], None)
        .await
        .expect("reconcile browser policy");
    let state = crate::http::test_state::HttpStateTestBuilder::new()
        .await
        .with_registry(registry)
        .with_browser_policy(policy.clone())
        .build()
        .await
        .expect("test HTTP state");

    let provider_auth_time = chrono::Utc::now() - chrono::Duration::minutes(2);
    let (headers, redirect) = accept_invitation(
        &state,
        "acct_one",
        "admin_root",
        false,
        VerifiedInvitationIdentity {
            issuer: "https://idp.example.com",
            subject_verifier: verifier(0xA7),
            auth_time: provider_auth_time,
        },
        &axum::http::HeaderMap::new(),
    )
    .await
    .ok()
    .expect("invitation acceptance");

    assert!(
        headers.get(axum::http::header::SET_COOKIE).is_some(),
        "an acceptance without a session must sign the browser in"
    );
    let cookie = headers
        .get(axum::http::header::SET_COOKIE)
        .expect("session cookie")
        .to_str()
        .expect("ASCII");
    let cookie = crate::control::session::parse_session_cookie(cookie, "").expect("cookie value");
    let session = crate::control::session::resolve_session_record(&state, cookie)
        .await
        .ok()
        .expect("stored invitation session");
    assert_eq!(session.account_id, "acct_one");
    assert_eq!(session.auth_time, provider_auth_time);
    let redirect_response = axum::response::IntoResponse::into_response(redirect);
    assert_eq!(
        redirect_response.status(),
        axum::http::StatusCode::SEE_OTHER
    );
}

#[tokio::test]
async fn an_invitation_acceptance_leaves_an_existing_session_alone() {
    let (registry, stores) = store_with_two_accounts().await;
    let policy = stores
        .browser_policy()
        .reconcile_browser_policy(&[crate::http::config::BrowserAuthMethod::Oidc], None)
        .await
        .expect("reconcile browser policy");
    let config = crate::http::config::HttpConfig::default_for_test();
    let state = crate::http::test_state::HttpStateTestBuilder::new()
        .await
        .with_config(config.clone())
        .with_registry(registry)
        .with_browser_policy(policy.clone())
        .build()
        .await
        .expect("test HTTP state");

    let cookie_value = "existing-session-cookie-value";
    let cookie_hash = hex::encode(
        crate::control::session::keyed_session_hash(
            &config.keys.control_plane_session,
            cookie_value.as_bytes(),
        )
        .expect("session hash"),
    );
    let now = Utc::now();
    stores
        .sessions()
        .store_session(
            &policy,
            &ControlPlaneSession {
                id: "ses_existing".into(),
                cookie_hash,
                account_id: "acct_one".into(),
                browser_policy_epoch: Some(policy.epoch),
                auth_time: now,
                idle_expiry: now + chrono::Duration::minutes(30),
                absolute_expiry: now + chrono::Duration::hours(1),
            },
        )
        .await
        .expect("store session");
    let mut request_headers = axum::http::HeaderMap::new();
    request_headers.insert(
        axum::http::header::COOKIE,
        format!(
            "{}={cookie_value}",
            crate::control::session::session_cookie_name(&config.base_path)
        )
        .parse()
        .expect("cookie header"),
    );

    let (headers, _redirect) = accept_invitation(
        &state,
        "acct_one",
        "admin_root",
        false,
        VerifiedInvitationIdentity {
            issuer: "https://idp.example.com",
            subject_verifier: verifier(0xA8),
            auth_time: chrono::Utc::now(),
        },
        &request_headers,
    )
    .await
    .ok()
    .expect("invitation acceptance");

    assert!(
        headers.get(axum::http::header::SET_COOKIE).is_none(),
        "an already-signed-in browser keeps its session"
    );
}

/// Q1 remediation: a replacing acceptance swaps the mis-bound identity.
#[tokio::test]
async fn a_replacing_invitation_swaps_the_misbound_identity() {
    let (registry, stores) = store_with_two_accounts().await;
    let policy = stores
        .browser_policy()
        .reconcile_browser_policy(&[crate::http::config::BrowserAuthMethod::Oidc], None)
        .await
        .expect("reconcile browser policy");
    let state = crate::http::test_state::HttpStateTestBuilder::new()
        .await
        .with_registry(registry)
        .with_browser_policy(policy)
        .build()
        .await
        .expect("test HTTP state");

    // The account is mis-bound to somebody else's identity.
    link_verified_identity(
        &state.registry.accounts(),
        &state.registry.identities(),
        "acct_one",
        "https://idp.example.com",
        verifier(0xB1),
    )
    .await
    .expect("mis-bound link");

    let (_headers, _redirect) = accept_invitation(
        &state,
        "acct_one",
        "admin_root",
        true,
        VerifiedInvitationIdentity {
            issuer: "https://idp.example.com",
            subject_verifier: verifier(0xB2),
            auth_time: chrono::Utc::now(),
        },
        &axum::http::HeaderMap::new(),
    )
    .await
    .ok()
    .expect("replacing acceptance");

    let identities = stores
        .identities()
        .find_external_identities("acct_one")
        .await
        .expect("list");
    assert_eq!(identities.len(), 1, "replace swaps, never accumulates");
    assert_eq!(identities[0].subject_verifier, verifier(0xB2));
}

#[tokio::test]
async fn an_identity_held_by_another_account_is_refused() {
    let (_registry, stores) = store_with_two_accounts().await;
    link_verified_identity(
        &stores.accounts(),
        &stores.identities(),
        "acct_one",
        ISSUER,
        verifier(0xA1),
    )
    .await
    .expect("first link");

    let refused = link_verified_identity(
        &stores.accounts(),
        &stores.identities(),
        "acct_two",
        ISSUER,
        verifier(0xA1),
    )
    .await;
    assert!(
        matches!(refused, Err(MemoryError::Conflict(_))),
        "a second account must be refused"
    );
    assert!(
        stores
            .identities()
            .find_external_identities("acct_two")
            .await
            .expect("list")
            .is_empty(),
        "the refusal must not leave a partial link"
    );
}

/// A stage's duration has to reach the log under the same request id as
/// the refusal it might explain. Without it, narrowing a sign-in failure
/// means timing requests against a live provider — which is what the
/// refusal branches exist to avoid — and a stage measured under a
/// different id cannot be joined to the request that took that long.
#[test]
fn a_stage_duration_is_recorded_under_the_requests_own_id() {
    let request_id = uuid::Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap();

    let line = render(&stage_event("exchange", 189.4, Some(request_id)));

    assert!(line.contains("op=oidc.callback_stage"), "{line}");
    assert!(line.contains("stage=exchange"), "{line}");
    assert!(line.contains("duration_ms=189.4"), "{line}");
    assert!(line.contains("req=11111111"), "{line}");
}

/// A stage is measured, not narrated: only its name and the elapsed time
/// are recorded. Anything a stage touches — the code, the token, the
/// provider's response — must not reach the log through this path.
#[test]
fn a_stage_event_carries_only_its_name_and_elapsed() {
    let line = render(&stage_event("exchange", 189.4, None));

    assert!(!line.contains("code="), "{line}");
    assert!(!line.contains("token="), "{line}");
    assert!(!line.contains("sub="), "{line}");
}

/// `timed` is the only thing that measures, so it is what the callback uses
/// and what the test drives: an event built by hand proves the shape but
/// not that a stage is ever recorded. Here the stage is measured and the
/// body still runs, so a change that stopped measuring — or stopped
/// running the body — fails here.
#[tokio::test]
async fn measuring_a_stage_returns_its_result_and_records_the_stage() {
    let request_id = uuid::Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap();
    let sink = crate::logging::capture::install();
    // A stage is recorded at `debug`, so it reaches the log only when its
    // subsystem is turned up — the same thing an operator does to
    // investigate. The test turns it up for them.
    crate::logging::capture::with_level("oidc=debug", || async {
        let outcome = timed("exchange", Some(request_id), || async { 7usize }).await;
        assert_eq!(outcome, 7, "measuring must not change the result");
    })
    .await;

    let recorded = sink.lines();
    assert!(
        recorded.iter().any(|line| {
            line.contains("op=oidc.callback_stage")
                && line.contains("stage=exchange")
                && line.contains("req=11111111")
        }),
        "the measured stage must reach the log: {recorded:?}"
    );
}

/// A stage that fails is still measured. The stage that failed is the one
/// an operator needs the duration of — a refused exchange is exactly when
/// knowing it took four seconds matters — so measuring only successes
/// would drop the half of the log that gets read.
#[tokio::test]
async fn a_failing_stage_is_measured_too() {
    let sink = crate::logging::capture::install();

    let outcome: Result<(), &str> = crate::logging::capture::with_level("oidc=debug", || async {
        timed("exchange", None, || async { Err("refused") }).await
    })
    .await;

    assert_eq!(outcome, Err("refused"), "the failure must still propagate");
    assert!(
        sink.lines()
            .iter()
            .any(|line| line.contains("stage=exchange")),
        "a failed stage must still be measured: {:?}",
        sink.lines()
    );
}

/// Stages are what an operator turns up to investigate, so they must not
/// appear at the default level. A callback emits four or five of them, and
/// a deployment logging them by default drowns the refusals that matter
/// more than the timings do.
#[test]
fn a_stage_is_below_the_default_level() {
    let logger = StdoutLogger::from_env_with(|key| match key {
        "RUST_LOG" => Some("info".to_string()),
        _ => None,
    });

    assert!(
        !logger.is_event_enabled(LogLevel::Debug, "oidc.callback_stage"),
        "a stage must not be reported at the default level"
    );
    assert!(
        StdoutLogger::from_env_with(|key| match key {
            "RUST_LOG" => Some("oidc=debug".to_string()),
            _ => None,
        })
        .is_event_enabled(LogLevel::Debug, "oidc.callback_stage"),
        "a stage appears when its subsystem is turned up"
    );
}
