//! OIDC HTTP handlers.
//!
//! Three routes wired by `http::router`:
//!
//! - `GET /api/v1/auth/authorize` — initiate OIDC login.
//! - `GET /api/v1/auth/callback` — OIDC provider redirects here.
//! - `POST /auth/oidc/logout` — revoke the current browser session
//!   and clear its cookie.
//!
//! The callback delegates to the `application::oidc_signup` workflow
//! for account resolution; it enforces the `SignupMode` policy
//! before delegating so the workflow stays policy-agnostic.

use chrono::Utc;

use crate::control::application::oidc_signup::{OidcSignup, VerifiedExternalIdentity};
use crate::control::error::ApiError;
use crate::control::session::ControlPlaneSession;
use crate::error::MemoryError;
use crate::http::HttpState;
use crate::http::config::SignupMode;

use crate::http::registry::models::SubjectVerifier;

#[cfg(test)]
use crate::http::registry::models::{ExternalIdentity, IdentityAudit, new_external_identity_id};

use super::flow_material::{OidcCallback, OidcFlowIntent, OidcNonce, OidcState, PkceCode};
use super::sealing::{identity_subject_verifier, seal_oidc_payload, unseal_oidc_payload};

mod diagnostics;
use diagnostics::{id_token_reason, log_stage, reject, reject_erroring, reject_with, timed};

/// Seal a flow's material under `oidc_state`, store it, and return the provider
/// URL to send the browser to.
///
/// Both flows — signing in and attaching an identity to an Account — go through
/// here, so they differ only in the intent they seal and the URL they return.
async fn begin_flow(
    state: &std::sync::Arc<HttpState>,
    intent: OidcFlowIntent,
) -> Result<String, ApiError> {
    let oidc = state.oidc.as_ref().ok_or(ApiError::Unavailable)?.client()?;
    let pkce = PkceCode::new();
    let state_token = OidcState::new();
    let nonce = OidcNonce::new();

    // Seal the flow material and store keyed hash + ciphertext.
    let state_hash = hex::encode(identity_subject_verifier(
        &state.config.keys.oidc_state,
        "",
        state_token.as_str(),
    )?);
    let (sealed, aead_nonce) = seal_oidc_payload(
        &state.config.keys.oidc_state,
        &state_token,
        &nonce,
        &pkce,
        &intent,
    )?;

    #[cfg(feature = "control-plane")]
    let policy = state.browser_policy.as_ref().ok_or(ApiError::Unavailable)?;
    state
        .registry
        .sessions()
        .store_oidc_request(policy, &state_hash, &sealed, &aead_nonce)
        .await?;

    let url = oidc.authorize_url(&state_token, &pkce, &nonce)?;
    Ok(url)
}

/// Start a flow that attaches the next provider-verified identity to
/// `account_id` (ADR-0057).
///
/// Called only from inside an authenticated Account session: the Account travels
/// in the sealed intent, so the callback that completes the flow does not have
/// to trust anything the browser presents beyond the state token.
#[cfg(feature = "control-plane")]
pub async fn start_link_flow(
    state: &std::sync::Arc<HttpState>,
    account_id: &str,
) -> Result<String, ApiError> {
    begin_flow(
        state,
        OidcFlowIntent::Link {
            account_id: account_id.to_owned(),
        },
    )
    .await
}

/// Where the browser lands after an OIDC flow: the console root —
/// origin root at an origin-root deployment, the mount base under a
/// prefix (the SPA lives there; the trailing-slash form `308`-
/// canonicalizes to it, so neither is a redirect chain).
fn console_home(base_path: &str) -> String {
    if base_path.is_empty() {
        "/".to_owned()
    } else {
        base_path.to_owned()
    }
}

/// GET /api/v1/auth/authorize — initiate OIDC login.
pub async fn authorize(
    axum::extract::State(state): axum::extract::State<std::sync::Arc<HttpState>>,
) -> Result<axum::response::Redirect, ApiError> {
    let url = begin_flow(&state, OidcFlowIntent::SignIn).await?;
    Ok(axum::response::Redirect::to(&url))
}

/// POST /auth/oidc/logout — revoke the current browser session and clear its
/// cookie. The route is mounted behind cookie authentication and CSRF.
pub async fn logout(
    axum::extract::State(state): axum::extract::State<std::sync::Arc<HttpState>>,
    axum::extract::Extension(session): axum::extract::Extension<ControlPlaneSession>,
) -> Result<(axum::http::HeaderMap, axum::response::Redirect), ApiError> {
    let policy = state.browser_policy.as_ref().ok_or(ApiError::Unavailable)?;
    state
        .registry
        .sessions()
        .delete_session(policy, &session.cookie_hash)
        .await?;
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        axum::http::header::SET_COOKIE,
        crate::control::session::clear_session_cookie(&state.config)
            .parse()
            .map_err(|_| {
                ApiError::Internal(MemoryError::ConfigInvalid(
                    "invalid logout cookie header".into(),
                ))
            })?,
    );
    headers.insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    Ok((
        headers,
        axum::response::Redirect::to(&console_home(&state.config.base_path)),
    ))
}

/// GET /api/v1/auth/callback — OIDC provider redirects here.
pub async fn callback(
    axum::extract::State(state): axum::extract::State<std::sync::Arc<HttpState>>,
    axum::extract::Query(params): axum::extract::Query<OidcCallback>,
    request_headers: axum::http::HeaderMap,
    // The id of this request, so a refusal names the same operation the access
    // log records. This is the request an operator most needs to trace and the
    // one that arrives without a session, so it must not be the case that
    // reports an id nothing can be found under.
    //
    // The type here is what `request_log` actually inserts. It asks for
    // `Option<RequestId>` on the belief that axum treats the `Option` as an
    // optional extractor — it does not: `Extension` looks the exact type up in
    // the extensions map and finds `RequestId`, not `Option<RequestId>`, so the
    // extractor is rejected and this route 500s before its body runs. The id
    // cannot be absent: `request_log` is the outermost layer and mints one for
    // every request that reaches a route.
    axum::Extension(request_id): axum::Extension<crate::http::logging::RequestId>,
) -> Result<(axum::http::header::HeaderMap, axum::response::Redirect), ApiError> {
    callback_inner(&state, params, request_headers, request_id)
        .await
        .map_err(|error| error.at_request(request_id.as_uuid()))
}

/// The callback's body, kept separate so every refusal passes back through the
/// one place that binds the request's id.
///
/// The id is a value, not an `Option`, and that is deliberate: the body cannot
/// be reached without one, so an optional parameter here would only invite a
/// caller to pass `None` and produce the same "refusal names no operation"
/// problem this route was fixed for.
async fn callback_inner(
    state: &std::sync::Arc<HttpState>,
    params: OidcCallback,
    request_headers: axum::http::HeaderMap,
    request_id: crate::http::logging::RequestId,
) -> Result<(axum::http::header::HeaderMap, axum::response::Redirect), ApiError> {
    let request_uuid = Some(request_id.as_uuid());
    // Reject if the provider reported an error.
    if params.error.is_some() {
        return Err(reject("provider_error"));
    }

    // The deployment joined the durable OIDC policy at startup; every
    // flow/session operation below is guarded by it in the same
    // transaction.
    let policy = state.browser_policy.as_ref().ok_or(ApiError::Unavailable)?;

    // Hash the incoming state to look up the sealed request.
    let state_hash = hex::encode(identity_subject_verifier(
        &state.config.keys.oidc_state,
        "",
        &params.state,
    )?);

    #[cfg(feature = "control-plane")]
    let (sealed, aead_nonce) = state
        .registry
        .sessions()
        .take_oidc_request(policy, &state_hash)
        .await?
        .ok_or_else(|| reject("take_oidc_request"))?;

    #[cfg(not(feature = "control-plane"))]
    {
        let _ = (&sealed, &aead_nonce);
        return Err(ApiError::Unavailable);
    }

    // The unseal is synchronous, so it is measured around the call rather than
    // around a future: the point is the work, not the await.
    let unseal_started = std::time::Instant::now();
    let stored = unseal_oidc_payload(&state.config.keys.oidc_state, &sealed, &aead_nonce);
    log_stage(
        "unseal",
        unseal_started.elapsed().as_secs_f64() * 1000.0,
        request_uuid,
    );
    let stored = stored?;
    if stored.state.as_str() != params.state {
        return Err(reject("state_mismatch"));
    }

    // No TTL check here — the registry enforces the deadline on consume; see
    // `StoredOidcRequest`.

    // RFC 9207 issuer check. Opportunistic defense-in-depth: the `iss`
    // parameter is optional and some providers never send it (Rauthy does
    // not), so `is_some_and` skips the check when absent — the binding one is
    // the id_token `iss` validation in `client::validate_id_token`. When the
    // parameter is present both sides are normalized (see
    // `client::normalize_issuer`): providers disagree about a trailing slash
    // on the issuer path.
    if params
        .iss
        .as_deref()
        .is_some_and(|issuer| !super::client::issuers_match(issuer, &state.config.oidc_issuer))
    {
        return Err(reject("rfc9207_issuer_mismatch"));
    }

    let code = params.code.ok_or_else(|| reject("missing_code"))?;

    let oidc = state.oidc.as_ref().ok_or(ApiError::Unavailable)?.client()?;

    // The exchange is the one stage that leaves the process, so its duration
    // is the number that separates "the provider answered" from "the provider
    // never answered" — the difference a support conversation asks about
    // first, and previously the only way to get was to time requests by hand.
    let tokens = timed("exchange", request_uuid, || async {
        oidc.exchange_code(code, stored.pkce).await
    })
    .await?;
    // The one branch worth reading first: `DisallowedAlgorithm` means our
    // configuration and the provider disagree, while `Jwt` means the token
    // itself failed. `reason` is a stable token to grep and to alert on; the
    // `AuthError` display names the same distinction in prose.
    let claims = match timed("validate", request_uuid, || async {
        oidc.validate_id_token(&tokens.id_token).await
    })
    .await
    {
        Ok(claims) => claims,
        Err(error) => {
            let detail = format!("reason={} kind={error}", id_token_reason(&error));
            return Err(reject_erroring("id_token", detail, ApiError::from(error)));
        }
    };

    // Validate nonce matches the one we generated for this request.
    if claims.nonce.as_deref() != Some(stored.nonce.as_str()) {
        // Shape, never content: the nonce is a secret, but whether one arrived
        // and whether its length matches is the whole diagnosis.
        return Err(reject_with(
            "nonce",
            format_args!(
                "token_present={} token_len={} stored_len={}",
                claims.nonce.is_some(),
                claims.nonce.as_deref().map(str::len).unwrap_or(0),
                stored.nonce.as_str().len()
            ),
        ));
    }

    // The ID token is signature-, issuer-, audience- and nonce-validated above.
    // A new cookie alone is not proof of a new provider authentication.
    let auth_time = claims
        .auth_time
        .and_then(|seconds| i64::try_from(seconds).ok())
        .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0))
        .ok_or_else(|| reject("auth_time_missing_or_invalid"))?;
    let age = Utc::now().signed_duration_since(auth_time);
    if age < chrono::Duration::zero()
        || age
            > chrono::Duration::from_std(super::super::recent_auth::DEFAULT_REAUTH_MAX_AGE)
                .map_err(|error| {
                    ApiError::Internal(MemoryError::ConfigInvalid(error.to_string()))
                })?
    {
        return Err(reject("auth_time_outside_window"));
    }

    let subject_verifier_bytes =
        identity_subject_verifier(&state.config.keys.identity_index, &claims.iss, &claims.sub)?;
    let subject_verifier = SubjectVerifier(subject_verifier_bytes);

    // A link flow (ADR-0057) attaches the identity to the Account that started
    // it and leaves the session alone: the browser is already signed in. The
    // Account comes from the sealed intent, so nothing the callback received
    // chose it.
    match stored.intent {
        OidcFlowIntent::Link { account_id } => {
            let actor = account_id.clone();
            crate::identity::api::link_verified_identity(
                state.verified_identity_transactions.as_ref(),
                &crate::identity::api::VerifiedIdentityCommand {
                    account_id,
                    issuer: claims.iss.clone(),
                    subject_verifier: subject_verifier.0,
                    actor,
                    mode: crate::identity::api::LinkMode::Add,
                },
                Utc::now(),
            )
            .await
            .map_err(|error| match error {
                crate::identity::api::IdentityError::Persistence(error) => {
                    ApiError::Internal(error)
                }
                _ => ApiError::Conflict,
            })?;
            return Ok((
                axum::http::header::HeaderMap::new(),
                axum::response::Redirect::to(&console_home(&state.config.base_path)),
            ));
        }
        // An invitation is the same link flow with the administrator as its
        // initiator: the Account and the inviter travel in the sealed intent.
        // Accepting one without a session is the first login, so the browser
        // is signed in as the bound Account unless it already holds a session.
        OidcFlowIntent::Invite {
            account_id,
            invited_by,
            replace,
        } => {
            return accept_invitation(
                state,
                &account_id,
                &invited_by,
                replace,
                VerifiedInvitationIdentity {
                    issuer: &claims.iss,
                    subject_verifier,
                    auth_time,
                },
                &request_headers,
            )
            .await;
        }
        OidcFlowIntent::SignIn => {}
    }

    // The HTTP callback enforces the signup policy before
    // delegating to the application workflow. The workflow
    // itself is policy-agnostic: it does not know about
    // `SignupMode` and the test suite exercises it without
    // an Axum router.
    if matches!(state.config.signup_mode, SignupMode::InviteOnly) {
        // Look up first; only reject if the identity is
        // genuinely new. An existing account linked to this
        // identity is allowed to re-login even under
        // invite-only policy.
        if state
            .registry
            .accounts()
            .find_account_by_identity(&claims.iss, &subject_verifier)
            .await?
            .is_none()
        {
            // Logged like every other refusal here, and still 403: the id
            // provider authenticated the caller, so answering 401 would claim
            // the credentials were bad. This branch used to answer silently,
            // which made it the one refusal an operator could not tell from a
            // working deployment — the browser said "forbidden" and the logs
            // said nothing. Neither the issuer nor the subject is recorded;
            // the pair identifies a person, and "not invited" is the whole
            // diagnosis.
            return Err(reject_erroring(
                "signup_invite_only",
                format_args!("mode=invite_only"),
                ApiError::Forbidden,
            ));
        }
    }

    // The deployment joined the durable OIDC policy at startup; the
    // signup bundle is guarded by that fence in one transaction.
    let account = OidcSignup::new(state.registry.accounts(), state.registry.provisioning())
        .resolve_or_create(
            policy,
            VerifiedExternalIdentity {
                issuer: claims.iss.clone(),
                subject_verifier,
                // Display only, and bounded at the boundary: a blank or
                // over-long provider claim must not reach the durable record.
                display_name: crate::models::registry::account_display_name(
                    claims.display_name_claim(),
                ),
            },
            chrono::Utc::now(),
        )
        .await
        .map_err(ApiError::Internal)?;

    let headers = issue_session(state, &account, policy, auth_time).await?;
    Ok((
        headers,
        axum::response::Redirect::to(&console_home(&state.config.base_path)),
    ))
}

/// Attach a provider-verified identity to an Account (ADR-0057).
///
/// The identity is the one the provider just attested to, so this is a
/// proof-of-ownership attachment rather than an assertion. It is idempotent for
/// an identity the Account already holds, and refused when *another* Account
/// holds it — including when that other link was made by whoever guessed the
/// subject first, which is why the old body-supplied route was not safe to
/// keep. `(issuer, subject_verifier)` is unique in the durable schema, so two
/// racing flows cannot both succeed.
#[cfg(all(test, feature = "control-plane"))]
async fn link_verified_identity(
    accounts: &std::sync::Arc<dyn crate::http::registry::storage::AccountStore>,
    identities: &std::sync::Arc<dyn crate::http::registry::storage::IdentityStore>,
    account_id: &str,
    issuer: &str,
    subject_verifier: SubjectVerifier,
) -> Result<(), MemoryError> {
    // Self-service link: the Account holder is the actor (the browser is
    // already signed in, and the identity is the one the provider attested).
    attach_verified_identity(
        accounts,
        identities,
        account_id,
        issuer,
        subject_verifier,
        &IdentityAudit::by_account(account_id, Utc::now()),
    )
    .await
}

/// Attach a provider-verified identity under the caller's audit actor, with
/// the same proof-of-ownership rules as [`link_verified_identity`]: idempotent
/// for an identity the Account already holds, refused when *another* Account
/// holds the tuple.
#[cfg(all(test, feature = "control-plane"))]
async fn attach_verified_identity(
    accounts: &std::sync::Arc<dyn crate::http::registry::storage::AccountStore>,
    identities: &std::sync::Arc<dyn crate::http::registry::storage::IdentityStore>,
    account_id: &str,
    issuer: &str,
    subject_verifier: SubjectVerifier,
    audit: &IdentityAudit,
) -> Result<(), MemoryError> {
    match accounts
        .find_account_by_identity(issuer, &subject_verifier)
        .await?
    {
        Some(existing) if existing.id == account_id => return Ok(()),
        Some(_) => {
            return Err(MemoryError::Conflict(
                "this identity is already linked to another account".into(),
            ));
        }
        None => {}
    }
    let identity = ExternalIdentity {
        id: new_external_identity_id(),
        issuer: issuer.to_owned(),
        subject_verifier,
        account_id: account_id.to_owned(),
        created_at: Utc::now(),
    };
    identities.link_external_identity(&identity, audit).await?;
    Ok(())
}

/// Issue an identity invitation (ADR-0057): a sealed provider round trip that
/// attaches the next attested identity to `account_id`. The returned
/// authorize URL *is* the invitation — it is completed by whoever owns the
/// identity, within the flow's TTL. `replace` swaps the Account's single
/// mis-bound identity instead of adding beside it.
#[cfg(feature = "control-plane")]
pub async fn start_invite_flow(
    state: &std::sync::Arc<HttpState>,
    account_id: &str,
    invited_by: &str,
    replace: bool,
) -> Result<String, ApiError> {
    crate::identity::api::validate_identity_invitation(
        state.identity_invitation_port.as_ref(),
        &crate::identity::api::IdentityInvitationCommand {
            account_id: account_id.to_owned(),
            invited_by: invited_by.to_owned(),
            replace,
        },
    )
    .await
    .map_err(|error| match error {
        crate::identity::api::IdentityError::NotFound => ApiError::NotFound,
        crate::identity::api::IdentityError::LastIdentityOrConflict => ApiError::Conflict,
        crate::identity::api::IdentityError::Persistence(error) => ApiError::Internal(error),
        _ => ApiError::Internal(MemoryError::ConfigInvalid(
            "invalid identity invitation".into(),
        )),
    })?;
    begin_flow(
        state,
        OidcFlowIntent::Invite {
            account_id: account_id.to_owned(),
            invited_by: invited_by.to_owned(),
            replace,
        },
    )
    .await
}

/// Accept an identity invitation: attach the attested identity (adding beside
/// the Account's identities, or replacing a single mis-bound one) and, when the
/// browser holds no session yet, sign it in as the bound Account — the
/// acceptance is the first login (R2). An existing session is left alone.
#[cfg(feature = "control-plane")]
struct VerifiedInvitationIdentity<'a> {
    issuer: &'a str,
    subject_verifier: SubjectVerifier,
    auth_time: chrono::DateTime<Utc>,
}

#[cfg(feature = "control-plane")]
async fn accept_invitation(
    state: &std::sync::Arc<HttpState>,
    account_id: &str,
    invited_by: &str,
    replace: bool,
    identity: VerifiedInvitationIdentity<'_>,
    request_headers: &axum::http::header::HeaderMap,
) -> Result<(axum::http::header::HeaderMap, axum::response::Redirect), ApiError> {
    crate::identity::api::link_verified_identity(
        state.verified_identity_transactions.as_ref(),
        &crate::identity::api::VerifiedIdentityCommand {
            account_id: account_id.to_owned(),
            issuer: identity.issuer.to_owned(),
            subject_verifier: identity.subject_verifier.0,
            actor: invited_by.to_owned(),
            mode: if replace {
                crate::identity::api::LinkMode::Replace
            } else {
                crate::identity::api::LinkMode::Add
            },
        },
        Utc::now(),
    )
    .await
    .map_err(|error| match error {
        crate::identity::api::IdentityError::Persistence(error) => ApiError::Internal(error),
        _ => ApiError::Conflict,
    })?;

    let cookie_value = request_headers
        .get(axum::http::header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|raw| {
            crate::control::session::parse_session_cookie(raw, &state.config.base_path)
        });
    let session = crate::identity::api::ensure_invitation_session(
        state.invitation_session_port.as_ref(),
        account_id,
        cookie_value,
        identity.auth_time,
    )
    .await
    .map_err(ApiError::Internal)?;
    let headers = if let Some(session) = session {
        let cookie =
            crate::control::session::build_session_cookie(session.cookie_value, &state.config);
        let mut headers = axum::http::header::HeaderMap::new();
        headers.insert(
            axum::http::header::SET_COOKIE,
            cookie.parse().map_err(|_| {
                ApiError::Internal(MemoryError::ConfigInvalid("invalid cookie header".into()))
            })?,
        );
        headers
    } else {
        axum::http::header::HeaderMap::new()
    };
    Ok((
        headers,
        axum::response::Redirect::to(&console_home(&state.config.base_path)),
    ))
}

/// Mint a control-plane session for the Account and the Set-Cookie header
/// that carries it. Shared by sign-in and invitation acceptance.
#[cfg(feature = "control-plane")]
async fn issue_session(
    state: &std::sync::Arc<HttpState>,
    account: &crate::http::registry::models::Account,
    policy: &crate::http::registry::models::BrowserPolicyFence,
    auth_time: chrono::DateTime<Utc>,
) -> Result<axum::http::header::HeaderMap, ApiError> {
    let cookie_value = crate::control::session::generate_session_cookie_value();
    let session = ControlPlaneSession::new(
        account,
        &cookie_value,
        policy.epoch,
        &state.config,
        auth_time,
    )?;
    state
        .registry
        .sessions()
        .store_session(policy, &session)
        .await?;

    // After the store accepted it, so the counter answers "how many people
    // got in" rather than "how many flows finished authenticating". No labels
    // here on purpose: see `METRIC_AUTH_SIGNINS_TOTAL`, which is also why this
    // call is unconditional within this module: the recorder is a no-op
    // without the `prometheus` feature, and a cfg on the call site would leave
    // it uncalled in exactly the builds a reader is least likely to notice.
    crate::observability::record_signin_success();

    let cookie = crate::control::session::build_session_cookie(cookie_value, &state.config);
    let mut headers = axum::http::header::HeaderMap::new();
    headers.insert(
        axum::http::header::SET_COOKIE,
        cookie.parse().map_err(|_| {
            ApiError::Internal(MemoryError::ConfigInvalid("invalid cookie header".into()))
        })?,
    );
    Ok(headers)
}

#[cfg(all(test, feature = "control-plane"))]
mod tests;

/// The browser OIDC journey against a loopback identity provider: the routes a
/// user's browser actually visits, driven through the real router.
///
/// These are the paths the unit tests around the handlers cannot reach — the
/// sealed request is stored by `/auth/oidc/authorize` and consumed by
/// `/auth/oidc/callback`, and `/auth/oidc/logout` sits behind the real CSRF and
/// session stack — so only a real round trip exercises them together.
#[cfg(test)]
mod browser_flow_tests;
