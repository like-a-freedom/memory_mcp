#![cfg(all(
    feature = "streamable-http",
    feature = "test-fixtures",
    feature = "control-plane"
))]

//! Black-box control-plane coverage (Task 8).
//!
//! Seeds an authenticated control-plane session directly through
//! the new `MEMORY_MCP_HTTP_TEST_SEED_SESSION` env var so the
//! suite can drive `/api/v1/account/*` and `/api/v1/operator/*`
//! without running the OIDC callback. The OIDC client is still
//! initialized at startup, so each test process spins up a tiny
//! in-process OIDC discovery mock whose URL the fixture's
//! `MEMORY_MCP_HTTP_OIDC_ISSUER` points at.
//!
//! Run: cargo test -p memory_mcp --features streamable-http,mcp-apps,control-plane,test-fixtures \
//!      --test http_control_plane -- --test-threads=1

use std::time::Duration;

use common::http_server::{HttpServerConfig, HttpServerFixture, TestTenant, mcp_call, modern_meta};
use memory_mcp::http::principal::api_keys::ApiKeyCredential;
use serde_json::json;

mod common;

/// Bootstrap API key for the seeded control-plane account. Picked
/// to match the existing conformance-suite format (UUID v4 with
/// the 4-y nibble) so `ApiKeyCredential::parse` accepts it. The
/// secret tail is at least 32 chars of `[A-Za-z0-9_-]`.
const BOOTSTRAP_KEY: &str =
    "mem_sk_ak_00000000-0000-4000-8000-000000000000_controlplanetest0000000000000000";

const ACCOUNT_NAME: &str = "control_plane";

/// A 64-hex-char (32 byte) cookie value. Must be deterministic
/// across the run because the cookie hash is keyed by the
/// `MEMORY_MCP_HTTP_SESSION_KEY` env var. Random bytes are
/// acceptable because the production middleware accepts any
/// 64-hex string.
fn deterministic_cookie() -> String {
    // 32 bytes of 0x42 -> 64 hex chars. Deterministic and easy to
    // grep in failing tests.
    "42".repeat(32)
}

/// Handle to a tiny OIDC discovery mock the test process owns.
/// The mock only serves `/.well-known/openid-configuration`; the
/// real OIDC callback is never used because the suite seeds a
/// control-plane session directly through
/// `MEMORY_MCP_HTTP_TEST_SEED_SESSION`.
struct OidcMock {
    base_url: String,
    _task: tokio::task::JoinHandle<()>,
}

impl Drop for OidcMock {
    fn drop(&mut self) {
        self._task.abort();
    }
}

async fn spawn_oidc_mock() -> OidcMock {
    use axum::Router;
    use axum::body::Body;
    use axum::http::{HeaderValue, StatusCode, header::CONTENT_TYPE};
    use axum::response::Response;
    use axum::routing::get;
    use std::sync::Arc;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("oidc mock bind");
    let addr = listener.local_addr().expect("oidc mock addr");
    // The OidcClient validates discovery's `issuer` against the configured
    // issuer (comparison normalizes a trailing slash on both sides) and keeps
    // the *published* form authoritative for ID-token `iss` validation. Rauthy
    // >= 0.35 always publishes its issuer with a trailing slash and refuses to
    // drop it, so the mock does the same: the bare bind address is what the
    // fixture configures and discovery answers with `{addr}/`. Every test in
    // this suite therefore boots against a provider whose published issuer is
    // spelled differently from the configured one.
    let issuer = Arc::new(format!("http://{addr}"));
    let issuer_for_handler = issuer.clone();

    async fn discovery(
        axum::extract::State(issuer): axum::extract::State<Arc<String>>,
    ) -> Response {
        let body = serde_json::to_vec(&serde_json::json!({
            "issuer": format!("{}/", issuer.as_str()),
            "authorization_endpoint": format!("{}/auth", issuer.as_str()),
            "token_endpoint": format!("{}/token", issuer.as_str()),
            "jwks_uri": format!("{}/jwks", issuer.as_str()),
            "id_token_signing_alg_values_supported": ["RS256"],
        }))
        .expect("serialize oidc discovery");
        let mut resp = Response::new(Body::from(body));
        *resp.status_mut() = StatusCode::OK;
        resp.headers_mut()
            .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        resp
    }

    let app: Router = Router::new().route(
        "/.well-known/openid-configuration",
        get(discovery).with_state(issuer_for_handler),
    );
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    // Give the listener a tick to accept so a subsequent HTTP
    // request to the OIDC discovery URL never races the bind.
    tokio::time::sleep(Duration::from_millis(20)).await;
    OidcMock {
        base_url: (*issuer).clone(),
        _task: task,
    }
}

/// Spawn the binary and keep the OIDC mock alive for the lifetime
/// of the fixture. The mock task is aborted in its `Drop` impl
/// when the surrounding scope ends; the test holds the result in
/// `_mock_holder` so the OIDC listener outlives every request.
async fn spawn_with_env(
    extra_env: Vec<(&'static str, String)>,
) -> (HttpServerFixture, OidcMock, String) {
    spawn_with_env_configured_issuer(extra_env, false).await
}

/// Like [`spawn_with_env`], but controls the spelling of the configured
/// `MEMORY_MCP_HTTP_OIDC_ISSUER`. The mock always publishes its issuer with a
/// trailing slash (Rauthy >= 0.35 behavior), so `true` exercises an operator
/// typing the issuer exactly as published and `false` the bare form.
async fn spawn_with_env_configured_issuer(
    extra_env: Vec<(&'static str, String)>,
    configured_issuer_with_trailing_slash: bool,
) -> (HttpServerFixture, OidcMock, String) {
    let cookie = deterministic_cookie();
    let oidc = spawn_oidc_mock().await;
    let configured_issuer = if configured_issuer_with_trailing_slash {
        format!("{}/", oidc.base_url)
    } else {
        oidc.base_url.clone()
    };
    let mut config = HttpServerConfig::default()
        .with_tenant(TestTenant::new(ACCOUNT_NAME, BOOTSTRAP_KEY))
        .with_env("MEMORY_MCP_HTTP_AUTH_METHODS", "oidc")
        .with_env("MEMORY_MCP_HTTP_OIDC_ISSUER", &configured_issuer)
        .with_env("MEMORY_MCP_HTTP_OIDC_CLIENT_ID", "test-client")
        .with_env("MEMORY_MCP_HTTP_OIDC_AUDIENCE", "memory-mcp-test")
        .with_env(
            "MEMORY_MCP_HTTP_OIDC_REDIRECT_URI",
            "https://app.test.example.com/auth/oidc/callback",
        )
        .with_env("MEMORY_MCP_HTTP_OIDC_ALLOWED_ALG", "RS256")
        .with_env(
            "MEMORY_MCP_HTTP_TEST_SEED_SESSION",
            format!("{ACCOUNT_NAME}={cookie}"),
        );
    for (k, v) in extra_env {
        config = config.with_env(k, v);
    }
    let fixture = HttpServerFixture::spawn(config).await;
    (fixture, oidc, cookie)
}

fn cookie_header(cookie: &str) -> (&'static str, String) {
    ("cookie", format!("__Host-memory_mcp_session={cookie}"))
}

/// The seven plan-limit variables the `local` method requires. Values are the
/// same as `PlanLimits::default()`; the method demands them explicitly rather
/// than inventing them.
fn plan_limit_env() -> Vec<(&'static str, String)> {
    vec![
        ("MEMORY_MCP_HTTP_MAX_INGESTED_BYTES", "1073741824".into()),
        ("MEMORY_MCP_HTTP_MAX_EPISODE_COUNT", "100000".into()),
        ("MEMORY_MCP_HTTP_INGEST_PER_MINUTE", "60".into()),
        ("MEMORY_MCP_HTTP_MAX_OPEN_APP_SESSIONS", "32".into()),
        ("MEMORY_MCP_HTTP_MAX_ACTIVE_API_KEYS", "5".into()),
        ("MEMORY_MCP_HTTP_PER_TENANT_REQUEST_CONCURRENCY", "4".into()),
        ("MEMORY_MCP_HTTP_EXTRACTION_CONCURRENCY", "2".into()),
    ]
}

async fn fetch_csrf(
    client: &reqwest::Client,
    base_url: &str,
    cookie: &str,
) -> (reqwest::StatusCode, serde_json::Value) {
    let resp = client
        .get(format!("{base_url}/api/v1/account/csrf"))
        .header("host", "localhost")
        .header(cookie_header(cookie).0, cookie_header(cookie).1)
        .send()
        .await
        .expect("csrf request");
    let status = resp.status();
    let body: serde_json::Value = resp.json().await.expect("csrf json");
    (status, body)
}

/// The callback is the one control-plane route that must work without a session,
/// so a broken extractor on it takes sign-in down entirely while every other
/// route keeps answering. `request_log` mints the request id for every request
/// and inserts it as a `RequestId`, so a handler asking for any other type
/// never finds it and the route 500s before its body runs.
#[tokio::test]
async fn oidc_callback_answers_a_refusal_instead_of_panicking() {
    let (fixture, _mock, _cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");

    let unknown_state = "0".repeat(64);
    let resp = client
        .get(format!("{}/auth/oidc/callback", fixture.base_url))
        .header("host", "localhost")
        .query(&[("state", unknown_state.as_str()), ("code", "x")])
        .send()
        .await
        .expect("callback request");

    // An unknown state is refused with 401, which is the point: the refusal is
    // produced by the handler's own body. A 500 here means the request never
    // reached it.
    assert_eq!(
        resp.status(),
        reqwest::StatusCode::UNAUTHORIZED,
        "callback returned {:?}: {}",
        resp.status(),
        resp.text().await.unwrap_or_default()
    );
}

/// Providers disagree about a trailing slash on the issuer path: Rauthy >=
/// 0.35 always publishes `.../auth/v1/` and cannot be configured otherwise.
/// Both spellings of `MEMORY_MCP_HTTP_OIDC_ISSUER` must boot against the same
/// provider (OIDC Discovery compares issuer identifiers modulo this slash).
#[tokio::test]
async fn a_configured_issuer_with_a_trailing_slash_still_boots() {
    let (fixture, _mock, cookie) = spawn_with_env_configured_issuer(Vec::new(), true).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");

    let resp = client
        .get(format!("{}/api/v1/account", fixture.base_url))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .send()
        .await
        .expect("account request");
    assert_eq!(resp.status(), 200);
}

/// Zero-config OIDC: only the issuer and the client id are vitally necessary.
/// With audience, redirect URI, and algorithm allowlist left unset they are
/// derived, the server boots against the provider, and the authorize URL
/// carries the derived callback under the public base URL.
#[tokio::test]
async fn minimal_oidc_env_derives_the_rest() {
    let (fixture, _mock, cookie) = spawn_with_env(vec![
        ("MEMORY_MCP_HTTP_OIDC_AUDIENCE", String::new()),
        ("MEMORY_MCP_HTTP_OIDC_REDIRECT_URI", String::new()),
        ("MEMORY_MCP_HTTP_OIDC_ALLOWED_ALG", String::new()),
    ])
    .await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");

    let resp = client
        .get(format!("{}/api/v1/account", fixture.base_url))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .send()
        .await
        .expect("account request");
    assert_eq!(resp.status(), 200);

    let (status, csrf_body) = fetch_csrf(&client, &fixture.base_url, &cookie).await;
    assert_eq!(status, reqwest::StatusCode::OK);
    let csrf = csrf_body["csrf_token"]
        .as_str()
        .expect("csrf token")
        .to_owned();
    let resp = client
        .post(format!(
            "{}/api/v1/account/identity_links",
            fixture.base_url
        ))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .header("x-csrf-token", csrf)
        .json(&json!({}))
        .send()
        .await
        .expect("start identity link");
    assert_eq!(resp.status(), reqwest::StatusCode::OK);
    let body: serde_json::Value = resp.json().await.expect("link json");
    let url = body["authorize_url"].as_str().expect("authorize url");
    let parsed = reqwest::Url::parse(url).expect("parse authorize url");
    let redirect = parsed
        .query_pairs()
        .find(|(key, _)| key == "redirect_uri")
        .map(|(_, value)| value.into_owned())
        .expect("redirect_uri param");
    // The fixture's public base URL is http://localhost.
    assert_eq!(redirect, "http://localhost/auth/oidc/callback");
}

#[tokio::test]
async fn session_cookie_resolves_to_account_endpoint() {
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");

    let resp = client
        .get(format!("{}/api/v1/account", fixture.base_url))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .send()
        .await
        .expect("account request");
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.expect("account json");
    assert!(
        body.get("account").is_some(),
        "account response must include account record: {body}"
    );
    assert!(
        body.get("tenant_status").is_some(),
        "account response must include tenant_status: {body}"
    );
}

#[tokio::test]
async fn missing_cookie_is_rejected_with_401() {
    let (fixture, _mock, _cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");

    let resp = client
        .get(format!("{}/api/v1/account", fixture.base_url))
        .header("host", "localhost")
        .send()
        .await
        .expect("account request");
    assert_eq!(resp.status(), 401);
}

#[tokio::test]
async fn csrf_token_is_session_bound_and_unique_per_session() {
    // Two sessions attached to two distinct bootstrap accounts
    // must each see their own CSRF token. The token must be
    // stable on repeat reads with the same session, and must
    // never be shared across sessions.
    let cookie_a = deterministic_cookie();
    let cookie_b = "ab".repeat(32);
    let bootstrap_two_key: &str =
        "mem_sk_ak_11111111-2222-4333-8444-555555555555_controlplanetesttwo00000000000000";
    let oidc = spawn_oidc_mock().await;
    let config = HttpServerConfig::default()
        .with_tenant(TestTenant::new(ACCOUNT_NAME, BOOTSTRAP_KEY))
        .with_tenant(TestTenant::new("control_plane_two", bootstrap_two_key))
        .with_env("MEMORY_MCP_HTTP_AUTH_METHODS", "oidc")
        .with_env("MEMORY_MCP_HTTP_OIDC_ISSUER", &oidc.base_url)
        .with_env("MEMORY_MCP_HTTP_OIDC_CLIENT_ID", "test-client")
        .with_env("MEMORY_MCP_HTTP_OIDC_AUDIENCE", "memory-mcp-test")
        .with_env(
            "MEMORY_MCP_HTTP_OIDC_REDIRECT_URI",
            "https://app.test.example.com/auth/oidc/callback",
        )
        .with_env("MEMORY_MCP_HTTP_OIDC_ALLOWED_ALG", "RS256")
        .with_env(
            "MEMORY_MCP_HTTP_TEST_SEED_SESSION",
            format!("{ACCOUNT_NAME}={cookie_a},control_plane_two={cookie_b}"),
        );
    let fixture = HttpServerFixture::spawn(config).await;
    // Hold the OIDC mock for the duration of the test so the
    // listener is not aborted before the fixture finishes its
    // first request.
    let _mock_holder = oidc;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");

    let (status_a_first, body_a_first) = fetch_csrf(&client, &fixture.base_url, &cookie_a).await;
    assert_eq!(status_a_first, 200);
    let token_a = body_a_first["csrf_token"]
        .as_str()
        .expect("csrf token string")
        .to_string();
    assert!(!token_a.is_empty());

    // The same session must see the same CSRF token on a second
    // request — the session is bound to (account_id, session_id).
    let (status_a_second, body_a_second) = fetch_csrf(&client, &fixture.base_url, &cookie_a).await;
    assert_eq!(status_a_second, 200);
    assert_eq!(
        body_a_second["csrf_token"].as_str(),
        Some(token_a.as_str()),
        "csrf must be deterministic per (account, session)"
    );

    // A separate session with a separate cookie must observe a
    // different token. CSRF tokens MUST NOT be shared across
    // sessions even within the same account.
    let (status_b, body_b) = fetch_csrf(&client, &fixture.base_url, &cookie_b).await;
    assert_eq!(status_b, 200);
    let token_b = body_b["csrf_token"]
        .as_str()
        .expect("csrf token string")
        .to_string();
    assert_ne!(token_a, token_b, "csrf tokens must differ per session");
}

#[tokio::test]
async fn create_api_key_response_carries_cache_control_no_store() {
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");
    let (status, body) = fetch_csrf(&client, &fixture.base_url, &cookie).await;
    assert_eq!(status, 200);
    let csrf = body["csrf_token"].as_str().expect("csrf string");

    let resp = client
        .post(format!("{}/api/v1/account/api_keys", fixture.base_url))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .header("x-csrf-token", csrf)
        .header("content-type", "application/json")
        .body(json!({"name": "task-8-once-only"}).to_string())
        .send()
        .await
        .expect("create api key request");
    let cache = resp
        .headers()
        .get("cache-control")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    assert_eq!(
        cache.as_deref(),
        Some("no-store"),
        "create_api_key response must declare Cache-Control: no-store so the once-only secret cannot be cached"
    );
    let status = resp.status();
    let body: serde_json::Value = resp.json().await.expect("api key json");
    assert_eq!(status, 201);
    assert!(
        body.get("secret").is_some(),
        "create_api_key response must include the one-time secret: {body}"
    );
    assert!(body["secret"].as_str().unwrap_or("").len() >= 32);
    assert!(body["id"].as_str().unwrap_or("").starts_with("ak_"));
}

/// The secret this endpoint hands back must be a credential the data
/// plane accepts, not the bare HMAC-verified token.
///
/// The two are different strings. The registry stores
/// `HMAC(pepper, secret)`, and `ApiKeyCredential::parse` recovers the
/// same bare `secret` from the tail of a well-formed credential and
/// compares it in constant time — so the credential's tail is what the
/// verifier is checked against, and the tail must stay the bare secret
/// for the comparison to succeed. An endpoint that returns the bare
/// secret alone is therefore returning something the data plane's
/// parser rejects on the prefix check, and the operator's only symptom
/// is a 401 against a key that was shown exactly once and can never be
/// fetched again.
///
/// This is the regression guard for the account-key path specifically:
/// the service-layer test in `provisioning_api_keys` assembles the
/// credential itself, so it stays green whether or not the endpoint
/// does.
#[tokio::test]
async fn issued_api_key_secret_is_a_usable_data_plane_credential() {
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");
    let (status, body) = fetch_csrf(&client, &fixture.base_url, &cookie).await;
    assert_eq!(status, 200);
    let csrf = body["csrf_token"].as_str().expect("csrf string");

    let resp = client
        .post(format!("{}/api/v1/account/api_keys", fixture.base_url))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .header("x-csrf-token", csrf)
        .header("content-type", "application/json")
        .body(json!({"name": "data-plane-usable"}).to_string())
        .send()
        .await
        .expect("create api key request");

    assert_eq!(resp.status(), 201);
    let body: serde_json::Value = resp.json().await.expect("api key json");
    let secret = body["secret"]
        .as_str()
        .expect("the response must carry the one-time secret")
        .to_string();
    let id = body["id"].as_str().expect("the response must carry the id");

    let parsed = ApiKeyCredential::parse(&secret).unwrap_or_else(|error| {
        panic!("the console must hand out a credential the data plane accepts, but {secret} was refused ({error:?})")
    });
    assert_eq!(
        parsed.key_id(),
        id,
        "the credential must resolve back to the id that was stored, or revoking it by id is meaningless"
    );
}

/// The assembled credential must actually authenticate, not merely
/// parse. Parsing only proves the grammar; the verifier comparison is
/// what decides a 401, and it is computed over the bare secret — so a
/// credential whose tail were the *whole* assembled string would parse
/// cleanly and still be refused at authentication time. This drives the
/// real data-plane endpoint with the issued credential and therefore
/// closes the seam the parse-only test above cannot see.
#[tokio::test]
async fn write_key_cannot_trigger_fact_invalidation_through_app_command() {
    let (fixture, _mock, _cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");
    let response = mcp_call(&client, &fixture.base_url, BOOTSTRAP_KEY, "tools/call", json!({
        "name": "app_command", "arguments": {"session_id": "unused", "action": "recompute_decay", "confirmed": true}
    })).await;
    assert_eq!(response["http_status"], 403);
}

#[tokio::test]
async fn candidate_issue_read_only_key_cannot_write() {
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let resp = issue_key(
        &client,
        &fixture.base_url,
        &cookie,
        json!({"name":"reader","grants":["memory:read"]}),
    )
    .await;
    assert_eq!(resp.status(), 201);
    let issued: serde_json::Value = resp.json().await.unwrap();
    let key = issued["secret"].as_str().expect("credential");
    let list = mcp_call(&client, &fixture.base_url, key, "tools/list", json!({})).await;
    assert_eq!(list["http_status"], 200);
    let response = mcp_call(
        &client,
        &fixture.base_url,
        key,
        "tools/call",
        json!({"name":"remember","arguments":{"items":[{"content":"unauthorized"}]}}),
    )
    .await;
    assert_eq!(response["http_status"], 403);
}

async fn issue_key(
    client: &reqwest::Client,
    base_url: &str,
    cookie: &str,
    request: serde_json::Value,
) -> reqwest::Response {
    let (status, body) = fetch_csrf(client, base_url, cookie).await;
    assert_eq!(status, 200);
    client
        .post(format!("{base_url}/api/v1/account/api_keys"))
        .header("host", "localhost")
        .header(cookie_header(cookie).0, cookie_header(cookie).1)
        .header("x-csrf-token", body["csrf_token"].as_str().unwrap())
        .header("content-type", "application/json")
        .body(request.to_string())
        .send()
        .await
        .expect("create api key request")
}

#[tokio::test]
async fn issued_api_key_credential_authenticates_against_the_data_plane() {
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");
    let resp = issue_key(
        &client,
        &fixture.base_url,
        &cookie,
        json!({"name":"data-plane-authenticates"}),
    )
    .await;
    assert_eq!(resp.status(), 201);
    let body: serde_json::Value = resp.json().await.expect("api key json");
    let credential = body["secret"]
        .as_str()
        .expect("the response must carry the one-time secret")
        .to_string();

    let response = mcp_call(
        &client,
        &fixture.base_url,
        &credential,
        "tools/list",
        json!({}),
    )
    .await;

    assert_eq!(
        response["http_status"], 200,
        "a key issued by the console must authenticate against the data plane, but the credential was refused: {response}"
    );
}

#[tokio::test]
async fn list_api_keys_returns_bootstrap_key() {
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");
    let list = client
        .get(format!("{}/api/v1/account/api_keys", fixture.base_url))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .send()
        .await
        .expect("list api keys");
    assert_eq!(list.status(), 200);
    let list_body: serde_json::Value = list.json().await.expect("list json");
    let arr = list_body.as_array().expect("array of keys");
    assert_eq!(
        arr.len(),
        1,
        "the bootstrap key must be the only key for the freshly created account: {list_body}"
    );
    let key = &arr[0];
    assert_eq!(
        key["id"].as_str(),
        Some("ak_00000000-0000-4000-8000-000000000000"),
        "list must report the bootstrap key id: {key}"
    );
    assert_eq!(
        key["status"].as_str(),
        Some("active"),
        "the bootstrap key must be active: {key}"
    );
}

#[tokio::test]
async fn create_and_revoke_api_key_round_trip() {
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");
    let (status, body) = fetch_csrf(&client, &fixture.base_url, &cookie).await;
    assert_eq!(status, 200);
    let csrf = body["csrf_token"].as_str().expect("csrf string");

    // The bootstrap key id is `ak_<uuid>` from the api key secret.
    let bootstrap_key_id = "ak_00000000-0000-4000-8000-000000000000";

    let revoke_bootstrap = client
        .delete(format!(
            "{}/api/v1/account/api_keys/{bootstrap_key_id}",
            fixture.base_url
        ))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .header("x-csrf-token", csrf)
        .send()
        .await
        .expect("revoke bootstrap key");
    assert_eq!(revoke_bootstrap.status(), 204);

    // Create a new key, capture the id. The 201/secret/headers
    // assertions are the primary list-create-revoke contract.
    let create = client
        .post(format!("{}/api/v1/account/api_keys", fixture.base_url))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .header("x-csrf-token", csrf)
        .header("content-type", "application/json")
        .body(json!({"name": "list-then-revoke"}).to_string())
        .send()
        .await
        .expect("create api key");
    assert_eq!(create.status(), 201);
    let body: serde_json::Value = create.json().await.expect("create json");
    let key_id = body["id"].as_str().expect("key id").to_string();

    let revoke = client
        .delete(format!(
            "{}/api/v1/account/api_keys/{}",
            fixture.base_url, key_id
        ))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .header("x-csrf-token", csrf)
        .send()
        .await
        .expect("revoke api key");
    assert_eq!(revoke.status(), 204);
}

#[tokio::test]
async fn identity_links_endpoint_is_reachable_and_well_formed() {
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");

    let resp = client
        .get(format!(
            "{}/api/v1/account/identity_links",
            fixture.base_url
        ))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .send()
        .await
        .expect("identity links");
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.expect("identity links json");
    let arr = body.as_array().expect("array of identities");
    // A fresh bootstrap account has no OIDC links.
    assert!(
        arr.is_empty(),
        "fresh account has no identity links: {body}"
    );
}

/// ADR-0057: attaching an identity starts a provider round trip. The response
/// names no identity, and nothing is linked until the provider attests to one —
/// which is what stops an account holder from pre-attaching somebody else's
/// identity by guessing its subject.
#[tokio::test]
async fn identity_link_starts_a_provider_round_trip_and_links_nothing() {
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");

    let (status, csrf_body) = fetch_csrf(&client, &fixture.base_url, &cookie).await;
    assert_eq!(status, reqwest::StatusCode::OK);
    let csrf = csrf_body["csrf_token"]
        .as_str()
        .expect("csrf token")
        .to_owned();

    // The body is the shape the removed route accepted. It must be ignored
    // rather than honoured.
    let resp = client
        .post(format!(
            "{}/api/v1/account/identity_links",
            fixture.base_url
        ))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .header("x-csrf-token", csrf)
        .json(&json!({
            "issuer": "https://idp.example.com",
            "subject": "claimed-without-proof",
        }))
        .send()
        .await
        .expect("start identity link");
    assert_eq!(resp.status(), reqwest::StatusCode::OK);
    let body: serde_json::Value = resp.json().await.expect("link json");
    let url = body["authorize_url"].as_str().expect("authorize url");
    assert!(
        url.contains("/auth"),
        "the flow must be sent to the provider: {url}"
    );
    assert!(
        !url.contains("claimed-without-proof"),
        "no identity may be carried into the provider flow: {url}"
    );

    // Nothing was linked: the provider has not attested to anything yet.
    let listing = client
        .get(format!(
            "{}/api/v1/account/identity_links",
            fixture.base_url
        ))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .send()
        .await
        .expect("identity links");
    assert_eq!(listing.status(), reqwest::StatusCode::OK);
    let body: serde_json::Value = listing.json().await.expect("identity links json");
    assert!(
        body.as_array().expect("array of identities").is_empty(),
        "a started flow must not link anything: {body}"
    );
}

/// Every authenticated account route must be answerable by the wiring it is
/// mounted with, and must reach its own handler to say so.
///
/// This is the sweep that catches the extraction-time 500. An `Extension<T>`
/// that nothing inserted is rejected by axum before the handler body runs, so
/// the route answers 500 whatever the request says — and because the account
/// surface sits behind the session middleware, an unauthenticated probe is
/// refused with 401 *before* the bad extractor is ever consulted. Only a
/// request carrying a real session and a real CSRF token actually reaches the
/// handler, which is why this drives one.
///
/// Every case pins its exact status. "Not 5xx" alone would also pass on a
/// request that never left the middleware, which is how a sweep of this shape
/// goes vacuous without anyone noticing: the CSRF middleware refuses any
/// method other than GET/HEAD/OPTIONS, so a POST sent without the token is
/// answered 403 without the handler ever running, and the original assertion
/// would have called that a pass.
///
/// The operator routes are absent by design rather than by omission: the
/// seeded session is an ordinary account, so `authenticate_control_plane_operator`
/// refuses before any operator handler is reached and such a case could only
/// ever assert that refusal.
#[tokio::test]
async fn no_authenticated_account_route_answers_an_internal_error() {
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");
    let (status, body) = fetch_csrf(&client, &fixture.base_url, &cookie).await;
    assert_eq!(status, 200);
    let csrf = body["csrf_token"]
        .as_str()
        .expect("csrf string")
        .to_string();

    // (method, path, json body, expected). Every body is intentionally
    // unusable — the point is which handler runs, not whether its validation
    // passes — so each route has exactly one correct answer.
    //
    // The expectation is part of the case, not decoration. "Not 5xx" alone would
    // pass on a request that never left the middleware: `require_control_plane_csrf`
    // refuses any method other than GET/HEAD/OPTIONS, so a POST sent without the
    // token is answered 403 by the middleware and the handler is never consulted.
    // Pinning the status makes that visible instead of silently vacuous.
    let calls = [
        ("GET", "/api/v1/account", None, 200),
        ("GET", "/api/v1/account/csrf", None, 200),
        ("GET", "/api/v1/account/api_keys", None, 200),
        ("GET", "/api/v1/account/identity_links", None, 200),
        (
            "POST",
            "/api/v1/account/api_keys",
            Some(json!({"name": "sweep"})),
            201,
        ),
        (
            "POST",
            "/api/v1/account/identity_links",
            Some(json!({})),
            200,
        ),
        ("POST", "/api/v1/account/delete", None, 200),
        // The route that takes the fault injector as an extension. Nothing else
        // in the account surface requires one, so it is the only route whose
        // wiring can disagree with its handler. A JSON error envelope is the
        // tell that the body ran: the middleware's refusals are bare text.
        (
            "POST",
            "/api/v1/account/delete/confirm",
            Some(json!({"confirmation_token": "not-a-token", "typed_phrase": "nope"})),
            403,
        ),
        // The bootstrap key, which this fixture really provisioned, so the
        // handler runs and revokes it (204). A key that does not exist would
        // also prove the handler ran, but reusing a real one keeps the sweep
        // from creating state the other cases in this suite assert on.
        (
            "DELETE",
            "/api/v1/account/api_keys/ak_00000000-0000-4000-8000-000000000000",
            None,
            204,
        ),
        // 409 from the handler: the link handle is malformed, and the JSON
        // error envelope is the proof this reached the body rather than a
        // middleware, whose refusals are bare text.
        ("DELETE", "/api/v1/account/identity_links/link_x", None, 409),
    ];

    for (method, path, payload, expected) in calls {
        let mut req = client
            .request(
                reqwest::Method::from_bytes(method.as_bytes()).expect("method"),
                format!("{base_url}{path}", base_url = fixture.base_url),
            )
            .header("host", "localhost")
            .header(cookie_header(&cookie).0, cookie_header(&cookie).1);
        // Same method rule the middleware applies, so a token is never sent to
        // a route that ignores it and never withheld from one that demands it.
        if !matches!(method, "GET" | "HEAD" | "OPTIONS") {
            req = req
                .header("x-csrf-token", &csrf)
                .header("content-type", "application/json");
        }
        let resp = req
            .body(payload.map_or_default(|p| p.to_string()))
            .send()
            .await
            .unwrap_or_else(|error| panic!("{method} {path} could not be sent: {error}"));
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        assert!(
            !status.is_server_error(),
            "{method} {path} answered {status} — an internal error means the handler was \
             never reached, so this route is broken the way the OIDC callback was: {text}"
        );
        assert_eq!(
            status.as_u16(),
            expected,
            "{method} {path} answered {status}, expected {expected}. A middleware refusal \
             here means the sweep never exercised the handler: {text}"
        );
    }
}

#[tokio::test]
async fn start_account_deletion_returns_one_time_token() {
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");
    let (status, body) = fetch_csrf(&client, &fixture.base_url, &cookie).await;
    assert_eq!(status, 200);
    let csrf = body["csrf_token"].as_str().expect("csrf string");

    let resp = client
        .post(format!("{}/api/v1/account/delete", fixture.base_url))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .header("x-csrf-token", csrf)
        .send()
        .await
        .expect("deletion request");
    assert_eq!(resp.status(), 200);
    // The one-time confirmation token must be present and the
    // response must declare no-store so the secret is not cached.
    let cache = resp
        .headers()
        .get("cache-control")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    assert_eq!(
        cache.as_deref(),
        Some("no-store"),
        "deletion challenge must declare Cache-Control: no-store"
    );
    let body: serde_json::Value = resp.json().await.expect("deletion json");
    assert!(
        body["confirmation_token"]
            .as_str()
            .is_some_and(|s| !s.is_empty()),
        "deletion response must include a confirmation_token: {body}"
    );
    assert!(
        body["typed_phrase"].as_str().is_some(),
        "deletion response must include the typed_phrase: {body}"
    );
    assert!(
        body["expires_at"].as_str().is_some(),
        "deletion response must include expires_at: {body}"
    );
}

#[tokio::test]
async fn operator_route_returns_403_without_operator_identity() {
    // The seeded session is a normal account — not an operator.
    // The /api/v1/operator/* routes must reject it.
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");

    let resp = client
        .get(format!(
            "{}/api/v1/operator/tenants/anything",
            fixture.base_url
        ))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .send()
        .await
        .expect("operator request");
    // 403 forbidden is the contract: the session is valid, but the
    // identity allowlist does not include this principal.
    assert!(
        resp.status() == 403 || resp.status() == 401,
        "operator route must reject a non-operator session: {}",
        resp.status()
    );
}

/// Reembed is a Class B maintenance operation: it rewrites every vector in a
/// namespace irreversibly, so it is reachable only by an operator on the
/// deployment allowlist. The seeded session is a normal account.
///
/// The assertion is 401/403 and deliberately not 404: a route that does not
/// exist also answers 404, and accepting 404 would make this test pass without
/// the route existing at all.
#[tokio::test]
async fn operator_reembed_route_rejects_a_non_operator_session() {
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");
    let (csrf_status, csrf_body) = fetch_csrf(&client, &fixture.base_url, &cookie).await;
    assert_eq!(csrf_status, 200);
    let csrf = csrf_body["csrf_token"]
        .as_str()
        .expect("csrf token")
        .to_owned();

    let resp = client
        .post(format!(
            "{}/api/v1/operator/tenants/anything/reembed",
            fixture.base_url
        ))
        .header("host", "localhost")
        .header(cookie_header(&cookie).0, cookie_header(&cookie).1)
        .header("x-csrf-token", csrf)
        .send()
        .await
        .expect("reembed request");

    assert!(
        resp.status() == 403 || resp.status() == 401,
        "the reembed route must reject a non-operator session with 401/403, \
         never 404 (which would mean the route is not mounted at all): {}",
        resp.status()
    );
}

#[tokio::test]
async fn api_v1_routes_take_precedence_over_static_fallback() {
    // The control plane and its compiled UI are part of this profile; the
    // route must still take precedence over any static fallback.
    // The /api/v1/account/csrf route must still resolve to the
    // control-plane handler, not be swallowed by any future static
    // fallback mounted at /. 200 + a JSON body proves precedence.
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");

    let (status, body) = fetch_csrf(&client, &fixture.base_url, &cookie).await;
    assert_eq!(
        status, 200,
        "/api/v1/account/csrf must precede any fallback"
    );
    assert!(
        body["csrf_token"].is_string(),
        "/api/v1/account/csrf must return a JSON body: {body}"
    );

    // Sanity: the discover endpoint (data-plane) also resolves.
    let resp = client
        .post(format!("{}/mcp", fixture.base_url))
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("authorization", format!("Bearer {BOOTSTRAP_KEY}"))
        .header("mcp-protocol-version", "2026-07-28")
        .header("mcp-method", "server/discover")
        .body(
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "server/discover",
                "params": {"_meta": modern_meta()},
            })
            .to_string(),
        )
        .send()
        .await
        .expect("discover");
    assert_eq!(
        resp.status(),
        200,
        "mcp /mcp must take precedence over fallback"
    );
}

/// Spec §8: `GET /api/v1/auth/config` is public and mounted **in both**
/// browser-auth methods, so an OIDC deployment can tell the UI which flow to
/// run. It discloses the enabled method set and nothing else.
#[tokio::test]
async fn auth_config_reports_the_oidc_method_without_disclosing_more() {
    let (fixture, _mock, _cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");

    let response = client
        .get(format!("{}/api/v1/auth/config", fixture.base_url))
        .header("host", "localhost")
        .send()
        .await
        .expect("auth config request");
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let body: serde_json::Value = response.json().await.expect("auth config json");
    assert_eq!(body["methods"], serde_json::json!(["oidc"]));
    assert!(body.get("issuer").is_none(), "no issuer disclosure");
    assert!(body.get("admin_count").is_none(), "no admin disclosure");

    // Local-only routes stay unmounted without the local method: a JSON 404,
    // not HTML.
    let local = client
        .get(format!("{}/api/v1/auth/local/csrf", fixture.base_url))
        .header("host", "localhost")
        .send()
        .await
        .expect("local csrf probe");
    assert_eq!(local.status(), reqwest::StatusCode::NOT_FOUND);
}

/// ADR-0057: a deployment may serve both methods at once, which is what makes
/// adding a provider to a running deployment an environment change rather than
/// a migration. Each enabled method mounts its own surface, and enabling one
/// never disturbs the other.
#[tokio::test]
async fn both_methods_are_served_side_by_side() {
    let mut extra: Vec<(&'static str, String)> = vec![
        ("MEMORY_MCP_HTTP_AUTH_METHODS", "local,oidc".to_string()),
        (
            "MEMORY_MCP_HTTP_LOCAL_DEFAULT_PLAN_VERSION",
            "1".to_string(),
        ),
    ];
    extra.extend(plan_limit_env());
    let (fixture, _mock, cookie) = spawn_with_env(extra).await;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client");

    // The disclosure names the whole set, in canonical order.
    let response = client
        .get(format!("{}/api/v1/auth/config", fixture.base_url))
        .header("host", "localhost")
        .send()
        .await
        .expect("auth config request");
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let body: serde_json::Value = response.json().await.expect("auth config json");
    assert_eq!(body["methods"], json!(["local", "oidc"]));

    // Both surfaces answer: the provider's CSRF endpoint and the
    // administrator's pre-auth CSRF endpoint.
    let (oidc_status, _) = fetch_csrf(&client, &fixture.base_url, &cookie).await;
    assert_eq!(oidc_status, reqwest::StatusCode::OK);
    let local = client
        .get(format!("{}/api/v1/auth/local/csrf", fixture.base_url))
        .header("host", "localhost")
        .send()
        .await
        .expect("local csrf request");
    assert_eq!(local.status(), reqwest::StatusCode::OK);
}

#[tokio::test]
async fn invalid_grants_are_refused_without_defaulting_to_write() {
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let status = async |request| {
        issue_key(&client, &fixture.base_url, &cookie, request)
            .await
            .status()
    };
    assert_eq!(
        status(json!({"name":"reader","grant":["memory:read"]})).await,
        400
    );
    assert_eq!(status(json!({"name":"reader","grants":null})).await, 400);
    assert_eq!(status(json!({"name":"reader","grants":[]})).await, 400);
    assert_eq!(
        status(json!({"name":"reader","grants":["memory:unknown"]})).await,
        400
    );
    assert_eq!(
        status(json!({"name":"reader","grants":["memory:read","memory:read"]})).await,
        400
    );
    assert_eq!(
        status(json!({"name":"reader","grants":["memory:retract"]})).await,
        403
    );
}

#[path = "common/fresh_registry.rs"]
mod fresh_registry;
use fresh_registry::fresh_remote_target;

#[tokio::test]
#[ignore = "requires disposable loopback Keycloak and fresh SurrealDB, see CREDENTIAL_ROTATION.md"]
async fn keycloak_recent_auth() {
    let port: u16 = std::env::var("DRILL_PORT").unwrap().parse().unwrap();
    let issuer = format!("http://127.0.0.1:{port}/realms/drill");
    use memory_mcp::storage::DbClient;
    let (url, engine) = fresh_remote_target().await;
    let config = || {
        HttpServerConfig::default()
            .with_storage_url(url.clone())
            .with_env("SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD", "true")
            .with_tenant(TestTenant::new(ACCOUNT_NAME, BOOTSTRAP_KEY))
            .with_env("MEMORY_MCP_HTTP_AUTH_METHODS", "oidc")
            .with_env("MEMORY_MCP_HTTP_SIGNUP_MODE", "open")
            .with_env("MEMORY_MCP_HTTP_OIDC_ISSUER", &issuer)
            .with_env("MEMORY_MCP_HTTP_OIDC_CLIENT_ID", "test-client")
            .with_env("MEMORY_MCP_HTTP_OIDC_AUDIENCE", "test-client")
            .with_env(
                "MEMORY_MCP_HTTP_OIDC_REDIRECT_URI",
                "https://app.test.example.com/auth/oidc/callback",
            )
            .with_env("MEMORY_MCP_HTTP_OIDC_ALLOWED_ALG", "RS256")
    };
    let mut fixture = HttpServerFixture::spawn(config()).await;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let old = keycloak_login(&client, &fixture, &issuer).await;
    assert_eq!(start_link(&client, &fixture, &old).await, 200);
    assert!(
        fixture
            .stop_gracefully(Duration::from_secs(10))
            .await
            .success()
    );
    let control = engine.bind_namespace("control", "control").await.unwrap();
    control
        .query(
            "REMOVE TABLE oidc_auth_time_upgrade;
        DELETE migration_ledger WHERE file_name = '061_oidc_auth_time_upgrade.surql';",
            None,
            "control",
        )
        .await
        .unwrap();
    let fixture = HttpServerFixture::spawn(config()).await;
    assert_eq!(start_link(&client, &fixture, &old).await, 401);
    let fresh = keycloak_login(&client, &fixture, &issuer).await;
    assert_eq!(start_link(&client, &fixture, &fresh).await, 200);
    let owner = tokio::time::timeout(Duration::from_secs(20), async {
        let mut tick = tokio::time::interval(Duration::from_millis(250));
        loop {
            tick.tick().await;
            let info: serde_json::Value = client
                .get(format!("{}/api/v1/account", fixture.base_url))
                .header("host", "localhost")
                .header("cookie", cookie_header(&fresh).1)
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json()
                .await
                .unwrap();
            if info["tenant_status"] == "ready" {
                break info["account"]["id"].as_str().unwrap().to_owned();
            }
        }
    })
    .await
    .expect("owner tenant provisioned");
    let request = json!({"name":"withdraw","grants":["memory:retract"]});
    let denied = issue_key(&client, &fixture.base_url, &fresh, request.clone()).await;
    assert_eq!(denied.status(), 403);
    control
        .query(
            "UPSERT type::record('api_key_authority',$owner)
            SET revision=(revision ?? 0)+1, allow_retract=true;",
            Some(json!({"owner":owner})),
            "control",
        )
        .await
        .unwrap();
    let stale = issue_key(&client, &fixture.base_url, &old, request.clone()).await;
    assert_eq!(stale.status(), 401);
    let response = issue_key(&client, &fixture.base_url, &fresh, request).await;
    assert_eq!(response.status(), 201);
    let issued: serde_json::Value = response.json().await.unwrap();
    let key = issued["secret"].as_str().unwrap();
    let write = mcp_call(
        &client,
        &fixture.base_url,
        key,
        "tools/call",
        json!({"name":"remember","arguments":{"items":[{"content":"refuse"}]}}),
    )
    .await;
    assert_eq!(write["http_status"], 403);
    let withdraw = mcp_call(
        &client,
        &fixture.base_url,
        key,
        "tools/call",
        json!({"name":"retract","arguments":{"ids":["src_absent"],"reason":"retired"}}),
    )
    .await;
    assert_eq!(withdraw["http_status"], 200);
    assert!(withdraw["payload"]["result"]["structuredContent"].is_object());
    assert_ne!(withdraw["payload"]["result"]["isError"], true);
}

async fn keycloak_login(
    client: &reqwest::Client,
    fixture: &HttpServerFixture,
    issuer: &str,
) -> String {
    let auth = client
        .get(format!("{}/auth/oidc/authorize", fixture.base_url))
        .header("host", "localhost")
        .send()
        .await
        .unwrap();
    let url = auth.headers()["location"].to_str().unwrap();
    assert!(url.starts_with(&format!("{issuer}/")));
    assert!(url.contains("max_age=600"));
    let login = client.get(url).send().await.unwrap();
    let cookies = login
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|h| h.to_str().unwrap().split(';').next().unwrap())
        .collect::<Vec<_>>()
        .join("; ");
    let html = login.text().await.unwrap();
    let action = html
        .split_once("action=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .replace("&amp;", "&");
    assert!(action.starts_with(&format!("{issuer}/login-actions/")));
    let pass = std::env::var("DRILL_PASSWORD").unwrap();
    assert!(
        pass.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    );
    let redirect = client
        .post(action)
        .header("cookie", cookies)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(format!("username=testowner&password={pass}"))
        .send()
        .await
        .unwrap();
    assert!(redirect.status().is_redirection());
    let query = redirect.headers()["location"]
        .to_str()
        .unwrap()
        .split_once('?')
        .unwrap()
        .1;
    let callback = client
        .get(format!("{}/auth/oidc/callback?{query}", fixture.base_url))
        .header("host", "localhost")
        .send()
        .await
        .unwrap();
    assert!(
        callback.status().is_redirection(),
        "callback {}",
        callback.status()
    );
    let cookie = callback.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .split_once('=')
        .unwrap()
        .1;
    cookie.to_owned()
}

async fn start_link(
    client: &reqwest::Client,
    fixture: &HttpServerFixture,
    cookie: &str,
) -> reqwest::StatusCode {
    let (status, csrf) = fetch_csrf(client, &fixture.base_url, cookie).await;
    assert_eq!(status, 200);
    let link = client
        .post(format!(
            "{}/api/v1/account/identity_links",
            fixture.base_url
        ))
        .header("host", "localhost")
        .header("cookie", cookie_header(cookie).1)
        .header("x-csrf-token", csrf["csrf_token"].as_str().unwrap())
        .send()
        .await
        .unwrap();
    link.status()
}

#[tokio::test]
async fn edit_key_grants_changes_discovery_without_rotating_secret() {
    let (fixture, _mock, cookie) = spawn_with_env(Vec::new()).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let base = &fixture.base_url;
    let issued: serde_json::Value = issue_key(&client, base, &cookie, json!({"name":"edit"}))
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let key = issued["secret"].as_str().unwrap();
    let id = issued["id"].as_str().unwrap();
    let before = mcp_call(&client, base, key, "tools/list", json!({})).await;
    assert_eq!(before["http_status"], 200);
    let patch = async |grants: serde_json::Value| {
        let (_, csrf) = fetch_csrf(&client, base, &cookie).await;
        client
            .patch(format!("{base}/api/v1/account/api_keys/{id}"))
            .header("host", "localhost")
            .header("cookie", cookie_header(&cookie).1)
            .header("x-csrf-token", csrf["csrf_token"].as_str().unwrap())
            .header("content-type", "application/json")
            .body(json!({"version":0,"grants":grants}).to_string())
            .send()
            .await
            .unwrap()
            .status()
    };
    let missing_csrf = client
        .patch(format!("{base}/api/v1/account/api_keys/{id}"))
        .header("host", "localhost")
        .header("cookie", cookie_header(&cookie).1)
        .body(json!({"version":0,"grants":["memory:write"]}).to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(missing_csrf.status(), 403);
    assert_eq!(patch(json!([])).await, 400);
    assert_eq!(patch(json!(["memory:retract"])).await, 403);
    assert_eq!(patch(json!(["memory:read"])).await, 204);
    assert_eq!(patch(json!(["memory:write"])).await, 409);
    let list: Vec<serde_json::Value> = client
        .get(format!("{base}/api/v1/account/api_keys"))
        .header("host", "localhost")
        .header("cookie", cookie_header(&cookie).1)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list.len(), 2);
    let changed = list.iter().find(|k| k["id"] == id).unwrap();
    assert_eq!(changed["grants"], json!(["memory:read"]));
    assert_eq!(changed["version"], 1);
    assert!(changed.get("secret").is_none() && changed.get("verifier").is_none());
    let after = mcp_call(&client, base, key, "tools/list", json!({})).await;
    let tools = after["payload"]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0]["name"], "recall");
}
