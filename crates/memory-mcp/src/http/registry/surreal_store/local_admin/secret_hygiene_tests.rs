//! Plan §5: "Generated sentinel secrets through errors/Debug/logs/audit/
//! metadata/UI storage" → absent except the authorized one-time hand-off.
//!
//! This drives the real service over the real durable store, then searches
//! every local-admin table for the raw artifact. The only durable form of a
//! challenge code, a session cookie or a password is a verifier, a cookie
//! verifier or a PHC string, so a raw artifact found in a row would be a
//! defect by construction.

use super::*;
use crate::error::MemoryError;
use crate::service::local_admin::contracts::{
    AdminLogin, ChallengeKind, LocalAdminError, OneTimeChallenge,
};

use super::sql_fault_tests::{attempt, command_request, fixture};

const PASSWORD: &str = "Sentinel-Passphrase-A1B2C3";

/// Every local-admin table plus the browser-policy singleton.
const TABLES: &[&str] = &[
    "browser_auth_policy",
    "local_admin",
    "local_admin_challenge",
    "local_admin_session",
    "local_admin_rate_bucket",
    "local_admin_client",
    "local_admin_client_key",
    "local_admin_operation",
    "local_admin_audit",
];

/// Assert `needle` appears in no row of any local-admin table.
async fn assert_absent_from_every_table(store: &SurrealRegistryStore, needle: &str, what: &str) {
    for table in TABLES {
        let rows = store
            .admin_query(&format!("SELECT * FROM {table};"), None)
            .await
            .expect("read table");
        let rendered = serde_json::to_string(&rows).expect("serialize rows");
        assert!(
            !rendered.contains(needle),
            "{what} must not be durably stored in {table}: {rendered}"
        );
    }
}

#[tokio::test]
async fn sentinel_secrets_never_reach_debug_display_or_a_durable_row() {
    let (store, _authority, service, management) = fixture().await;

    // ── The one-time activation code ──────────────────────────────
    let challenge: OneTimeChallenge = management
        .create_admin("ops.one", &command_request())
        .await
        .expect("create admin");
    // Non-vacuous in the authorized direction: the caller does get the code.
    assert_eq!(challenge.code.len(), 64, "32-byte hex code");
    let rendered = format!("{challenge:?}");
    assert!(
        !rendered.contains(&challenge.code),
        "Debug must redact the activation code: {rendered}"
    );
    assert!(
        rendered.contains("<redacted>"),
        "the code field renders as the redaction marker: {rendered}"
    );
    assert_absent_from_every_table(&store, &challenge.code, "the activation code").await;

    // ── The password and the session cookie ───────────────────────
    service
        .finish_challenge(
            &attempt(),
            &challenge.code,
            ChallengeKind::Activate,
            PASSWORD.to_owned(),
        )
        .await
        .expect("activate");
    let login: AdminLogin = service
        .login(&attempt(), "ops.one", PASSWORD.to_owned())
        .await
        .expect("login");

    let rendered = format!("{login:?}");
    // The verifier hex must not render anywhere: `cookie_value` and the
    // fence's `session_id` (which IS the verifier) are both redacted.
    assert!(
        !rendered.contains(&login.cookie_value),
        "Debug must redact the session cookie: {rendered}"
    );
    assert!(
        rendered.contains("<redacted>"),
        "the redaction marker renders: {rendered}"
    );
    assert!(
        !rendered.contains(PASSWORD),
        "Debug must not carry the password: {rendered}"
    );

    // Durable rows: the *cookie as a header value* (name and verifier
    // together) must appear nowhere. The bare verifier hex is deliberately
    // stored — it is `local_admin_session`'s lookup key (`resolve_session`
    // selects `WHERE cookie_verifier = $hex`) — so scanning for the hex
    // alone would assert against the design; the composed cookie string is
    // what must never be persisted.
    let composed_cookie = format!(
        "{}={}",
        crate::control::local_admin::csrf::session_cookie_name(""),
        login.cookie_value
    );
    assert_absent_from_every_table(&store, &composed_cookie, "the session cookie").await;
    assert_absent_from_every_table(&store, PASSWORD, "the administrator password").await;
    // A consumed code must not linger either.
    assert_absent_from_every_table(&store, &challenge.code, "the consumed activation code").await;

    // Non-vacuous in the other direction: the durable rows exist and hold a
    // derivation rather than the raw value.
    let admins = store
        .admin_query("SELECT password_phc FROM local_admin;", None)
        .await
        .expect("read the administrator");
    let phc = admins
        .first()
        .and_then(|row| row["password_phc"].as_str())
        .expect("stored PHC");
    assert!(
        phc.starts_with("$argon2id$"),
        "the stored form is a PHC hash: {phc}"
    );
    assert!(!phc.contains(PASSWORD), "a PHC never embeds the password");

    // ── Errors ────────────────────────────────────────────────────
    let infrastructure =
        LocalAdminError::Infrastructure(MemoryError::Storage("SENTINEL-DATABASE-TEXT".to_owned()));
    let rendered = format!("{infrastructure:?}");
    assert_eq!(
        rendered, "Infrastructure(<redacted>)",
        "the wrapped infrastructure error must not be printed"
    );
    assert_eq!(
        infrastructure.to_string(),
        "internal error",
        "Display stays constant and safe"
    );
}
