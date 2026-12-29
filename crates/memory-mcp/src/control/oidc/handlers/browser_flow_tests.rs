use super::*;
use crate::control::oidc::test_provider::{
    MockProvider, MockProviderConfig, TokenAnswer, sign_id_token,
};
use crate::http::config::SignupMode;
use crate::http::registry::{InMemoryStore, RegistryHandle};
use crate::http::router::build_router;
use crate::http::test_state::HttpStateTestBuilder;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use tower_service::Service;

/// The audience the configured client and the token fixtures agree on, and
/// a far-future expiry so the assertions never race the wall clock.
const AUDIENCE: &str = "memory-mcp";
const FAR_FUTURE: u64 = 4_102_444_800; // 2100-01-01T00:00:00Z

/// The config every state in this module shares: the mock provider as the
/// issuer, the audience the token fixtures use, and the algorithm pin the
/// resource-server path expects.
fn sign_in_config(provider: &MockProvider) -> crate::http::config::HttpConfig {
    let mut config = crate::http::config::HttpConfig::default_for_test();
    config.oidc_issuer = provider.base_url().to_string();
    config.oidc_audience = AUDIENCE.to_string();
    config.oidc_allowed_alg = "RS256".to_string();
    config
}

/// Compose a state from `config`, with discovery against `provider`.
///
/// The browser policy is reconciled into the durable store the way
/// production does it: `store_oidc_request` rejects a request whose epoch
/// the store does not hold.
async fn compose(
    provider: &MockProvider,
    config: crate::http::config::HttpConfig,
    builder: HttpStateTestBuilder,
) -> Arc<HttpState> {
    let client = crate::control::oidc::OidcClient::new(
        provider.base_url(),
        "memory-mcp",
        AUDIENCE,
        "https://app.example/callback",
        "auto",
    )
    .await
    .expect("OIDC discovery against the mock provider");

    builder
        .with_config(config)
        .without_prejoined_browser_policy()
        .with_oidc_client(Arc::new(client))
        .build()
        .await
        .expect("composed OIDC state")
}

/// A state that serves the OIDC routes against `provider`, with
/// `signup_mode`.
async fn state_for(provider: &MockProvider, signup_mode: SignupMode) -> Arc<HttpState> {
    let mut config = sign_in_config(provider);
    config.signup_mode = signup_mode;
    compose(provider, config, HttpStateTestBuilder::new().await).await
}

/// [`state_for`] with an operator identity allowlist installed.
async fn state_for_operator(
    provider: &MockProvider,
    allowlist: Vec<String>,
    store: InMemoryStore,
) -> Arc<HttpState> {
    let mut config = sign_in_config(provider);
    config.signup_mode = SignupMode::Open;
    config.operator_identity_allowlist = allowlist;
    let registry = RegistryHandle::in_memory().with_inner_store(Arc::new(store));
    let builder = HttpStateTestBuilder::new().await.with_registry(registry);
    compose(provider, config, builder).await
}

/// Drive one GET through the router, with the host/origin/peer a browser
/// sends.
async fn get(router: axum::Router, uri: &str) -> axum::response::Response {
    let peer: SocketAddr = "127.0.0.1:54321".parse().expect("peer address");
    let request = Request::builder()
        .method("GET")
        .uri(uri)
        .header("host", "localhost")
        .header("origin", "http://localhost")
        .extension(axum::extract::connect_info::ConnectInfo(peer))
        .body(Body::empty())
        .expect("request");
    let mut router = router;
    router.call(request).await.expect("dispatch")
}

/// The `state` and `nonce` a provider authorize URL carries — the nonce is
/// what the ID token has to echo back.
fn flow_state_nonce(flow_url: &str) -> (String, String) {
    let url = reqwest::Url::parse(flow_url).expect("the flow URL is absolute");
    let query: HashMap<_, _> = url.query_pairs().into_owned().collect();
    (
        query.get("state").expect("state in the flow URL").clone(),
        query.get("nonce").expect("nonce in the flow URL").clone(),
    )
}

/// Start a sign-in and return the `state` and `nonce` the provider URL
/// carries.
async fn start_sign_in(router: axum::Router) -> (String, String) {
    let response = get(router, "/auth/oidc/authorize").await;
    assert_eq!(
        response.status(),
        StatusCode::SEE_OTHER,
        "authorize must redirect the browser to the provider"
    );
    let location = response
        .headers()
        .get(axum::http::header::LOCATION)
        .expect("the authorize redirect carries a Location")
        .to_str()
        .expect("Location is ASCII");
    flow_state_nonce(location)
}

/// Drive one GET through the router with the session cookie attached.
async fn get_with_cookie(
    router: axum::Router,
    uri: &str,
    cookie: &str,
) -> axum::response::Response {
    let peer: SocketAddr = "127.0.0.1:54321".parse().expect("peer address");
    let request = Request::builder()
        .method("GET")
        .uri(uri)
        .header("host", "localhost")
        .header("origin", "http://localhost")
        .header("cookie", format!("__Host-memory_mcp_session={cookie}"))
        .extension(axum::extract::connect_info::ConnectInfo(peer))
        .body(Body::empty())
        .expect("request");
    let mut router = router;
    router.call(request).await.expect("dispatch")
}

/// Complete a started flow (`flow_url` is the provider URL) through the
/// callback, with an ID token minted for `sub` against the flow's nonce.
async fn complete_flow(
    provider: &MockProvider,
    router: axum::Router,
    flow_url: &str,
    sub: &str,
) -> axum::response::Response {
    let (flow_state, nonce) = flow_state_nonce(flow_url);
    provider.set_token_answer(TokenAnswer::IdToken(id_token_for(provider, sub, &nonce)));
    get(
        router,
        &format!("/auth/oidc/callback?state={flow_state}&code=auth-code"),
    )
    .await
}

/// The subject-verifier blind index `(issuer, sub)` under the deployment's
/// key.
fn subject_verifier(
    state: &HttpState,
    provider: &MockProvider,
    sub: &str,
) -> crate::http::registry::models::SubjectVerifier {
    crate::http::registry::models::SubjectVerifier(
        crate::control::oidc::identity_subject_verifier(
            &state.config.keys.identity_index,
            provider.base_url(),
            sub,
        )
        .expect("identity index"),
    )
}

/// Seed a live session for `account_id` and return it, so a test can bind a
/// CSRF token to the same session.
async fn seed_session(
    state: &HttpState,
    account_id: &str,
    cookie: &str,
) -> crate::control::session::ControlPlaneSession {
    let policy = state.browser_policy.as_ref().expect("oidc fence").clone();
    let account = state
        .registry
        .accounts()
        .find_account_by_id(account_id)
        .await
        .expect("account lookup")
        .expect("the Account was seeded");
    let session = crate::control::session::ControlPlaneSession::new(
        &account,
        cookie,
        policy.epoch,
        &state.config,
        chrono::Utc::now(),
    )
    .expect("session");
    state
        .registry
        .sessions()
        .store_session(&policy, &session)
        .await
        .expect("store session");
    session
}

/// The ID token the provider would issue for a completed flow.
fn id_token_for(provider: &MockProvider, sub: &str, nonce: &str) -> String {
    sign_id_token(&serde_json::json!({
        "sub": sub,
        "iss": provider.base_url(),
        "aud": AUDIENCE,
        "nonce": nonce,
        "auth_time": chrono::Utc::now().timestamp(),
        "exp": FAR_FUTURE,
    }))
}

/// Seed an Account already linked to `(provider issuer, sub)`, so the
/// invite-only gate admits its re-login.
async fn seed_linked_account(state: &HttpState, provider: &MockProvider, sub: &str) {
    use crate::http::registry::models::{
        Account, AccountStatus, ExternalIdentity, NamespaceBinding, SubjectVerifier, Tenant,
        TenantStatus,
    };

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
                id: "acct_invited".into(),
                status: AccountStatus::Active,
                tenant_id: "ten_invited".into(),
                created_at: now,
                display_name: None,
            },
            &Tenant {
                id: "ten_invited".into(),
                status: TenantStatus::Ready,
                namespace_binding: NamespaceBinding {
                    namespace: "tns_invited".into(),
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
                id: "idn_invited".into(),
                issuer: provider.base_url().into(),
                subject_verifier: SubjectVerifier(verifier),
                account_id: "acct_invited".into(),
                created_at: now,
            }),
        )
        .await
        .expect("seed Account with identity");
}

/// The whole journey: authorize redirects to the provider, and the callback
/// comes back with a session cookie.
#[tokio::test]
async fn a_completed_sign_in_issues_a_session() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::Open).await;
    let router = build_router(state, None).expect("router builds");

    let (flow_state, nonce) = start_sign_in(router.clone()).await;
    provider.set_token_answer(TokenAnswer::IdToken(id_token_for(
        &provider, "user-1", &nonce,
    )));

    let response = get(
        router,
        &format!("/auth/oidc/callback?state={flow_state}&code=auth-code"),
    )
    .await;

    assert_eq!(
        response.status(),
        StatusCode::SEE_OTHER,
        "a completed sign-in redirects into the console"
    );
    let cookie = response
        .headers()
        .get(axum::http::header::SET_COOKIE)
        .expect("the sign-in sets the session cookie")
        .to_str()
        .expect("cookie is ASCII");
    assert!(
        cookie.contains("__Host-memory_mcp_session="),
        "got: {cookie}"
    );
}

#[tokio::test]
async fn sign_in_refuses_an_id_token_without_authentication_time() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::Open).await;
    let router = build_router(state, None).expect("router builds");
    let (flow_state, nonce) = start_sign_in(router.clone()).await;
    provider.set_token_answer(TokenAnswer::IdToken(sign_id_token(&serde_json::json!({
        "sub": "user-1", "iss": provider.base_url(), "aud": AUDIENCE,
        "nonce": nonce, "exp": FAR_FUTURE
    }))));
    let response = get(
        router,
        &format!("/auth/oidc/callback?state={flow_state}&code=auth-code"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(
        !response
            .headers()
            .contains_key(axum::http::header::SET_COOKIE)
    );
}

async fn sign_in_with_auth_time(auth_time: i64) -> axum::response::Response {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::Open).await;
    let router = build_router(state, None).expect("router builds");
    let (flow_state, nonce) = start_sign_in(router.clone()).await;
    provider.set_token_answer(TokenAnswer::IdToken(sign_id_token(&serde_json::json!({
        "sub": "user-1", "iss": provider.base_url(), "aud": AUDIENCE,
        "nonce": nonce, "exp": FAR_FUTURE, "auth_time": auth_time
    }))));
    get(
        router,
        &format!("/auth/oidc/callback?state={flow_state}&code=auth-code"),
    )
    .await
}

#[tokio::test]
async fn sign_in_refuses_old_provider_authentication() {
    let response = sign_in_with_auth_time(chrono::Utc::now().timestamp() - 601).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(
        !response
            .headers()
            .contains_key(axum::http::header::SET_COOKIE)
    );
}

#[tokio::test]
async fn sign_in_refuses_future_provider_authentication() {
    let response = sign_in_with_auth_time(chrono::Utc::now().timestamp() + 60).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(
        !response
            .headers()
            .contains_key(axum::http::header::SET_COOKIE)
    );
}

#[tokio::test]
async fn sign_in_persists_provider_authentication_time_in_session() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::Open).await;
    let router = build_router(state.clone(), None).expect("router builds");
    let (flow_state, nonce) = start_sign_in(router.clone()).await;
    let auth_time = chrono::Utc::now().timestamp() - 120;
    provider.set_token_answer(TokenAnswer::IdToken(sign_id_token(&serde_json::json!({
        "sub": "user-1", "iss": provider.base_url(), "aud": AUDIENCE,
        "nonce": nonce, "exp": FAR_FUTURE, "auth_time": auth_time
    }))));
    let response = get(
        router,
        &format!("/auth/oidc/callback?state={flow_state}&code=auth-code"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let cookie = response
        .headers()
        .get(axum::http::header::SET_COOKIE)
        .expect("cookie")
        .to_str()
        .expect("ASCII");
    let cookie_value =
        crate::control::session::parse_session_cookie(cookie, "").expect("session cookie");
    let session = crate::control::session::resolve_session_record(&state, cookie_value)
        .await
        .expect("stored session");
    assert_eq!(session.auth_time.timestamp(), auth_time);
}

/// A sign-in that succeeds is counted, and it is counted as a plain
/// number: no account, no subject, no tenant, nothing that would make the
/// counter a disclosure. It is the other half of
/// `memory_auth_refusals_total`, which is why the pair can be read as
/// "are people arriving" — a dashboard that lists only the ways people are
/// turned away answers the opposite question.
///
/// Asserted as a rise rather than as an exact count, because the recorder
/// is process-global and the other sign-in flows in this module do not take
/// the metrics lock: a sibling flow signing in between the two readings can
/// only make the number grow, never shrink, so `after > before` cannot fail
/// for a reason that has nothing to do with this flow — and it still fails
/// when this flow records nothing, which is the defect this exists to
/// catch. `sample_bare` reading a value is itself a second assertion: a
/// labelled counter renders with braces and would read as absent, so the
/// "carries nothing identifying" half is checked, not merely claimed.
#[tokio::test]
#[cfg(feature = "prometheus")]
async fn a_completed_sign_in_is_counted_for_the_exporter() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::Open).await;
    let router = build_router(state, None).expect("router builds");
    let (flow_state, nonce) = start_sign_in(router.clone()).await;
    provider.set_token_answer(TokenAnswer::IdToken(id_token_for(
        &provider, "user-1", &nonce,
    )));

    let (exposition, before, after) = crate::observability::tests::exposed(|| async {
        let signins = |exposition: &str| {
            crate::observability::tests::sample_bare(
                exposition,
                crate::observability::METRIC_AUTH_SIGNINS_TOTAL,
            )
            .unwrap_or(0.0)
        };
        let before = signins(&crate::observability::tests::render());
        get(
            router,
            &format!("/auth/oidc/callback?state={flow_state}&code=auth-code"),
        )
        .await;
        let exposition = crate::observability::tests::render();
        let after = signins(&exposition);
        (exposition, before, after)
    })
    .await;

    assert!(
        after > before,
        "a sign-in that issued a session must be counted, and counted \
             without a label: the counter went {before} -> {after} across a \
             completed sign-in: {exposition}"
    );
}

/// An invite-only deployment refuses an identity no Account holds, and says
/// so with 403 — the provider authenticated the caller, so 401 would blame
/// the credentials.
#[tokio::test]
async fn an_invite_only_deployment_refuses_an_unknown_identity() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::InviteOnly).await;
    let router = build_router(state, None).expect("router builds");
    let (flow_state, nonce) = start_sign_in(router.clone()).await;
    provider.set_token_answer(TokenAnswer::IdToken(id_token_for(
        &provider, "stranger", &nonce,
    )));

    let response = get(
        router,
        &format!("/auth/oidc/callback?state={flow_state}&code=auth-code"),
    )
    .await;

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

/// The same gate admits an identity that is already linked: invite-only
/// governs new accounts, not returning ones.
#[tokio::test]
async fn an_invite_only_deployment_admits_a_linked_identity() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::InviteOnly).await;
    seed_linked_account(&state, &provider, "user-1").await;
    let router = build_router(state, None).expect("router builds");
    let (flow_state, nonce) = start_sign_in(router.clone()).await;
    provider.set_token_answer(TokenAnswer::IdToken(id_token_for(
        &provider, "user-1", &nonce,
    )));

    let response = get(
        router,
        &format!("/auth/oidc/callback?state={flow_state}&code=auth-code"),
    )
    .await;

    assert_eq!(
        response.status(),
        StatusCode::SEE_OTHER,
        "a linked Account may sign in under invite-only"
    );
    assert!(
        response
            .headers()
            .contains_key(axum::http::header::SET_COOKIE),
        "the re-login must issue a session"
    );
}

/// A provider that reports an error is refused before any lookup, so a
/// cancelled sign-in never touches the durable store.
#[tokio::test]
async fn a_provider_error_is_refused() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::Open).await;
    let router = build_router(state, None).expect("router builds");

    let response = get(
        router,
        "/auth/oidc/callback?error=access_denied&state=whatever",
    )
    .await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

/// An authorization state no flow stored is refused.
#[tokio::test]
async fn an_unknown_authorization_state_is_refused() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::Open).await;
    let router = build_router(state, None).expect("router builds");

    let response = get(
            router,
            "/auth/oidc/callback?state=0000000000000000000000000000000000000000000000000000000000000000&code=x",
        )
        .await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

/// A callback that returns without a code is refused.
#[tokio::test]
async fn a_callback_without_a_code_is_refused() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::Open).await;
    let router = build_router(state, None).expect("router builds");
    let (flow_state, _nonce) = start_sign_in(router.clone()).await;

    let response = get(router, &format!("/auth/oidc/callback?state={flow_state}")).await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

/// An ID token that does not echo the flow's nonce is refused: the nonce is
/// the replay binding.
#[tokio::test]
async fn an_id_token_with_the_wrong_nonce_is_refused() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::Open).await;
    let router = build_router(state, None).expect("router builds");
    let (flow_state, _nonce) = start_sign_in(router.clone()).await;
    provider.set_token_answer(TokenAnswer::IdToken(id_token_for(
        &provider,
        "user-1",
        "some-other-nonce",
    )));

    let response = get(
        router,
        &format!("/auth/oidc/callback?state={flow_state}&code=auth-code"),
    )
    .await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

/// An RFC 9207 `iss` that names another authorization server is refused
/// before the code is exchanged.
#[tokio::test]
async fn a_callback_from_another_issuer_is_refused() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::Open).await;
    let router = build_router(state, None).expect("router builds");
    let (flow_state, _nonce) = start_sign_in(router.clone()).await;

    let response = get(
        router,
        &format!("/auth/oidc/callback?state={flow_state}&code=auth-code&iss=https://evil.example"),
    )
    .await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

/// An identity provider that refuses the code exchange is a server-side
/// fault and keeps 503 — it must not be relabelled as bad credentials.
#[tokio::test]
async fn a_provider_outage_during_the_exchange_is_unavailable() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::Open).await;
    let router = build_router(state, None).expect("router builds");
    let (flow_state, _nonce) = start_sign_in(router.clone()).await;
    provider.set_token_answer(TokenAnswer::Refused);

    let response = get(
        router,
        &format!("/auth/oidc/callback?state={flow_state}&code=auth-code"),
    )
    .await;

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

/// A composed state with one live browser session: the cookie value the
/// browser holds and the CSRF token bound to that session.
async fn state_with_session() -> (Arc<HttpState>, String, String) {
    use crate::http::registry::models::{Account, AccountStatus};

    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::Open).await;
    let account = Account {
        id: "acct_logout".into(),
        status: AccountStatus::Active,
        tenant_id: "ten_logout".into(),
        created_at: chrono::Utc::now(),
        display_name: None,
    };
    state
        .registry
        .accounts()
        .write_account(&account)
        .await
        .expect("seed account");
    let cookie = "logout-cookie".to_string();
    let policy = state.browser_policy.as_ref().expect("oidc fence").clone();
    let session = crate::control::session::ControlPlaneSession::new(
        &account,
        &cookie,
        policy.epoch,
        &state.config,
        chrono::Utc::now(),
    )
    .expect("session");
    state
        .registry
        .sessions()
        .store_session(&policy, &session)
        .await
        .expect("store session");
    let csrf =
        crate::control::csrf::compute_csrf(&state.config.keys.csrf, &account.id, &session.id)
            .expect("csrf token");
    (state, cookie, csrf)
}

/// Drive one POST through the router, optionally with the session cookie
/// and the CSRF token.
async fn post(
    router: axum::Router,
    uri: &str,
    cookie: Option<&str>,
    csrf: Option<&str>,
) -> axum::response::Response {
    let peer: SocketAddr = "127.0.0.1:54321".parse().expect("peer address");
    let mut builder = Request::builder()
        .method("POST")
        .uri(uri)
        .header("host", "localhost")
        .header("origin", "http://localhost");
    if let Some(cookie) = cookie {
        builder = builder.header("cookie", format!("__Host-memory_mcp_session={cookie}"));
    }
    if let Some(csrf) = csrf {
        builder = builder.header("x-csrf-token", csrf);
    }
    let request = builder
        .extension(axum::extract::connect_info::ConnectInfo(peer))
        .body(Body::empty())
        .expect("request");
    let mut router = router;
    router.call(request).await.expect("dispatch")
}

/// Signing out through the real CSRF and session stack revokes the session
/// and clears the cookie.
#[tokio::test]
async fn signing_out_revokes_the_session_and_clears_the_cookie() {
    let (state, cookie, csrf) = state_with_session().await;
    let router = build_router(state.clone(), None).expect("router builds");

    let response = post(router, "/auth/oidc/logout", Some(&cookie), Some(&csrf)).await;

    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let cleared = response
        .headers()
        .get(axum::http::header::SET_COOKIE)
        .expect("logout clears the cookie")
        .to_str()
        .expect("cookie is ASCII");
    assert!(cleared.contains("Max-Age=0"), "got: {cleared}");
    assert!(
        crate::control::session::resolve_session_record(&state, &cookie)
            .await
            .is_err(),
        "the revoked session must no longer resolve"
    );
}

/// A logout without a session is refused by the session middleware.
#[tokio::test]
async fn signing_out_without_a_session_is_unauthorized() {
    let (state, _cookie, csrf) = state_with_session().await;
    let router = build_router(state, None).expect("router builds");

    let response = post(router, "/auth/oidc/logout", None, Some(&csrf)).await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

/// A logout with a session but no CSRF token is refused by the CSRF
/// middleware.
#[tokio::test]
async fn signing_out_without_the_csrf_token_is_forbidden() {
    let (state, cookie, _csrf) = state_with_session().await;
    let router = build_router(state, None).expect("router builds");

    let response = post(router, "/auth/oidc/logout", Some(&cookie), None).await;

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

// --- link, invitation and operator journeys ---------------------------

/// Linking an identity through the callback attaches it to the signed-in
/// Account and leaves the browser's session alone.
#[tokio::test]
async fn linking_an_identity_attaches_it_without_touching_the_session() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::Open).await;
    seed_linked_account(&state, &provider, "existing-identity").await;
    let cookie = "link-cookie";
    let session = seed_session(&state, "acct_invited", cookie).await;
    let csrf =
        crate::control::csrf::compute_csrf(&state.config.keys.csrf, "acct_invited", &session.id)
            .expect("csrf token");
    let router = build_router(state.clone(), None).expect("router builds");

    let started = post(
        router.clone(),
        "/api/v1/account/identity_links",
        Some(cookie),
        Some(&csrf),
    )
    .await;
    assert_eq!(started.status(), StatusCode::OK);
    let body = axum::body::to_bytes(started.into_body(), usize::MAX)
        .await
        .expect("body");
    let flow_url =
        serde_json::from_slice::<serde_json::Value>(&body).expect("json body")["authorize_url"]
            .as_str()
            .expect("authorize_url")
            .to_string();

    let completed = complete_flow(&provider, router, &flow_url, "new-identity").await;

    assert_eq!(completed.status(), StatusCode::SEE_OTHER);
    assert!(
        !completed
            .headers()
            .contains_key(axum::http::header::SET_COOKIE),
        "linking leaves the existing session alone"
    );
    let linked = state
        .registry
        .accounts()
        .find_account_by_identity(
            provider.base_url(),
            &subject_verifier(&state, &provider, "new-identity"),
        )
        .await
        .expect("lookup")
        .expect("the callback attaches the identity");
    assert_eq!(linked.id, "acct_invited");
}

/// An invitation is accepted through the callback: the identity attaches to
/// the invited Account and, because the browser holds no session yet, it is
/// signed in as that Account.
#[tokio::test]
async fn an_invitation_is_accepted_and_signs_the_browser_in() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for(&provider, SignupMode::Open).await;
    seed_linked_account(&state, &provider, "existing-identity").await;
    let router = build_router(state.clone(), None).expect("router builds");

    let flow_url =
        crate::control::oidc::start_invite_flow(&state, "acct_invited", "acct_admin", false)
            .await
            .expect("the invitation flow starts");

    let completed = complete_flow(&provider, router, &flow_url, "invited-person").await;

    assert_eq!(completed.status(), StatusCode::SEE_OTHER);
    assert!(
        completed
            .headers()
            .contains_key(axum::http::header::SET_COOKIE),
        "accepting an invitation is the first login, so it issues a session"
    );
    let linked = state
        .registry
        .accounts()
        .find_account_by_identity(
            provider.base_url(),
            &subject_verifier(&state, &provider, "invited-person"),
        )
        .await
        .expect("lookup")
        .expect("the invitation attaches the identity");
    assert_eq!(linked.id, "acct_invited");
}

async fn signed_in_operator(provider: &MockProvider, store: InMemoryStore) -> Arc<HttpState> {
    let issuer = provider.base_url().to_string();
    let verifier = crate::control::oidc::identity_subject_verifier(
        &crate::http::config::HttpConfig::default_for_test()
            .keys
            .identity_index,
        &issuer,
        "operator-1",
    )
    .expect("identity index");
    let allowlist = vec![format!("{issuer}|{}", hex::encode(verifier))];
    let state = state_for_operator(provider, allowlist, store).await;
    seed_linked_account(&state, provider, "operator-1").await;
    seed_session(&state, "acct_invited", "operator-cookie").await;
    state
}

async fn assert_recovery_status(state: Arc<HttpState>, code: StatusCode, expected: &str) {
    let router = build_router(state, None).expect("router builds");

    let response = get_with_cookie(
        router,
        "/api/v1/operator/recovery/status",
        "operator-cookie",
    )
    .await;

    assert_eq!(response.status(), code);
    let bytes = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .expect("small status body");
    let body: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON status");
    assert_eq!(body, serde_json::json!({"status": expected}));
}

#[tokio::test]
async fn an_allowlisted_identity_grants_operator_access() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    assert_recovery_status(
        signed_in_operator(&provider, InMemoryStore::default()).await,
        StatusCode::OK,
        "ok",
    )
    .await;
}

#[tokio::test]
async fn operator_cannot_mistake_an_unreadable_registry_for_healthy_recovery() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = signed_in_operator(&provider, InMemoryStore::with_unreadable_recovery()).await;
    assert_recovery_status(state, StatusCode::SERVICE_UNAVAILABLE, "unavailable").await;
}

async fn operator_observes_deletion(age: chrono::Duration, expected: &str) {
    use crate::http::registry::models::{
        Account, AccountStatus, NamespaceBinding, Tenant, TenantStatus,
    };
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = signed_in_operator(&provider, InMemoryStore::default()).await;
    let started = chrono::Utc::now() - age;
    let account = Account {
        id: "acct_deleting".into(),
        tenant_id: "ten_deleting".into(),
        status: AccountStatus::Active,
        created_at: started,
        display_name: None,
    };
    let tenant = Tenant {
        id: account.tenant_id.clone(),
        status: TenantStatus::Ready,
        namespace_binding: NamespaceBinding {
            namespace: "tns_deleting".into(),
            database: "memory".into(),
        },
        plan_version: 1,
        schema_version: 0,
        retry_stage: None,
        provisioning_lease: None,
        created_at: started,
        version: 0,
    };
    state
        .registry
        .accounts()
        .create_account_bundle(&account, &tenant, None)
        .await
        .expect("second tenant");
    state
        .registry
        .tenants()
        .begin_operator_deletion(&tenant.id, "operator-1", started)
        .await
        .expect("start deletion");
    assert_recovery_status(state, StatusCode::OK, expected).await;
}

#[tokio::test]
async fn operator_recovery_status_includes_pending_deletion() {
    operator_observes_deletion(chrono::Duration::seconds(1), "pending").await;
}

#[tokio::test]
async fn operator_recovery_status_reports_stalled_deletion_without_identifiers() {
    operator_observes_deletion(chrono::Duration::minutes(10), "stalled").await;
}

/// The same request without the allowlist entry is refused: the allowlist is
/// what grants operator access, not merely holding a session.
#[tokio::test]
async fn an_account_without_an_allowlisted_identity_is_refused_operator_access() {
    let provider = MockProvider::spawn(MockProviderConfig::default()).await;
    let state = state_for_operator(&provider, Vec::new(), InMemoryStore::default()).await;
    seed_linked_account(&state, &provider, "operator-1").await;
    seed_session(&state, "acct_invited", "operator-cookie").await;
    let router = build_router(state, None).expect("router builds");

    let response = get_with_cookie(
        router,
        "/api/v1/operator/recovery/status",
        "operator-cookie",
    )
    .await;

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}
