//! Review findings on the mutation guard and the durable policy fence.
//!
//! The guard case drives the production [`MUTATION_GUARD`] fragment
//! exactly as the four guarded client mutations do; the fence cases drive
//! the real service over the real durable store.

use super::sql_fault_tests::{attempt, command_request, fixture};
use super::*;
use crate::service::local_admin::contracts::ChallengeKind;

const PASSWORD: &str = "SecureP@ssw0rd123";

#[tokio::test]
async fn mutation_guard_touches_a_session_in_its_final_thirty_minutes() {
    let (store, _authority, service, management) = fixture().await;
    let challenge = management
        .create_admin("ops.one", &command_request())
        .await
        .expect("create admin");
    service
        .finish_challenge(
            &attempt(),
            &challenge.code,
            ChallengeKind::Activate,
            PASSWORD.to_owned(),
        )
        .await
        .expect("activate");
    let login = service
        .login(&attempt(), "ops.one", PASSWORD.to_owned())
        .await
        .expect("login");

    // Test-only state surgery: put the session inside its final 30
    // minutes of absolute lifetime with a stale idle deadline.
    store
            .admin_query(
                "UPDATE local_admin_session SET absolute_expiry = time::now() + 600s, idle_expiry = time::now() + 60s;",
                None,
            )
            .await
            .expect("shrink the session lifetime");

    // The guard fragment must write the presented session row even here:
    // without a write intent there is no conflict with a concurrent
    // logout or rotation, and a paused mutation could serialize after
    // revocation (spec §7).
    let sql = format!(
        "BEGIN TRANSACTION;{MUTATION_GUARD}
             SELECT id FROM local_admin_session WHERE cookie_verifier = $session_verifier LIMIT 1;
             COMMIT TRANSACTION;"
    );
    store
        .admin_query(&sql, Some(with_guard(&login.principal.fence, json!({}))))
        .await
        .expect("guarded transaction near the absolute deadline");

    let rows = store
        .admin_query(
            "SELECT idle_expiry, absolute_expiry FROM local_admin_session;",
            None,
        )
        .await
        .expect("read deadlines");
    let row = rows.first().expect("one session row");
    let idle = parse_datetime(row, "idle_expiry").expect("idle expiry");
    let absolute = parse_datetime(row, "absolute_expiry").expect("absolute expiry");
    assert_eq!(
        idle, absolute,
        "the guard touches the row and caps the idle deadline at the absolute one"
    );
}

#[tokio::test]
async fn a_policy_epoch_bump_stops_session_resolution_and_minting() {
    let (store, _authority, service, management) = fixture().await;
    let challenge = management
        .create_admin("ops.one", &command_request())
        .await
        .expect("create admin");
    service
        .finish_challenge(
            &attempt(),
            &challenge.code,
            ChallengeKind::Activate,
            PASSWORD.to_owned(),
        )
        .await
        .expect("activate");
    let login = service
        .login(&attempt(), "ops.one", PASSWORD.to_owned())
        .await
        .expect("login");
    let raw = &login.cookie_value;
    let verifier: [u8; 32] = hex::decode(raw)
        .expect("hex cookie verifier")
        .try_into()
        .expect("32-byte cookie verifier");

    // What `admin auth-methods remove` and offline key rotation do to the
    // durable policy: advance the epoch.
    store
        .admin_query(
            "UPDATE browser_auth_policy SET epoch = epoch + 1, version = version + 1;",
            None,
        )
        .await
        .expect("advance the policy epoch");

    std::assert_matches!(
        service.resolve(&command_request(), &verifier).await,
        Err(LocalAdminError::Unauthenticated),
        "an old-epoch session must stop resolving the moment the epoch moves"
    );
    std::assert_matches!(
        service
            .login(&attempt(), "ops.one", PASSWORD.to_owned())
            .await,
        Err(LocalAdminError::Unauthenticated),
        "no session may be minted under the stale fence"
    );
}

#[tokio::test]
async fn a_policy_epoch_bump_rejects_challenge_inspection_and_finish() {
    let (store, _authority, service, management) = fixture().await;
    let challenge = management
        .create_admin("ops.one", &command_request())
        .await
        .expect("create admin");
    store
        .admin_query(
            "UPDATE browser_auth_policy SET epoch = epoch + 1, version = version + 1;",
            None,
        )
        .await
        .expect("advance the policy epoch");
    std::assert_matches!(
        service
            .inspect_challenge(&attempt(), &challenge.code, ChallengeKind::Activate)
            .await,
        Err(LocalAdminError::InvalidChallenge),
        "challenge inspection refuses the stale fence with the uniform answer"
    );
    std::assert_matches!(
        service
            .finish_challenge(
                &attempt(),
                &challenge.code,
                ChallengeKind::Activate,
                PASSWORD.to_owned(),
            )
            .await,
        Err(LocalAdminError::InvalidChallenge),
        "challenge completion refuses the stale fence too"
    );
}

#[tokio::test]
async fn local_admin_tables_deny_unprivileged_access() {
    // Migration 051 restores the 001 deny-everything permissions on the
    // nine local-admin tables (047 shipped without them). Table-level
    // permissions render in `INFO FOR DB`, not `INFO FOR TABLE`.
    let (store, _authority, _service, _management) = fixture().await;
    let rows = store
        .admin_query("INFO FOR DB;", None)
        .await
        .expect("db info");
    let row = rows.first().expect("one info envelope");
    for table in [
        "browser_auth_policy",
        "local_admin",
        "local_admin_challenge",
        "local_admin_session",
        "local_admin_rate_bucket",
        "local_admin_client",
        "local_admin_client_key",
        "local_admin_operation",
        "local_admin_audit",
    ] {
        let definition = row["tables"][table]
            .as_str()
            .unwrap_or_else(|| panic!("{table} has no table definition: {row}"));
        assert!(
            definition.contains("PERMISSIONS"),
            "{table} must declare permissions: {definition}"
        );
        assert!(
            definition.contains("WHERE false"),
            "{table} must deny unprivileged access: {definition}"
        );
    }
}
