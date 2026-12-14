//! Plan §5 experiments that need a *statement* to fail.
//!
//! Each case arms [`crate::platform::fault_injection::SqlFaultHook`] with a
//! needle naming a local-admin statement, drives the real service over
//! the real durable store, and asserts both the surfaced error and the
//! absence of any partial credential, session, client or state change.

use super::*;
use crate::service::local_admin::auth::{
    AdminManagementService, LocalAdminAuthority, LocalAdminService,
};
use crate::service::local_admin::contracts::{AuthAttemptContext, ChallengeKind, RequestContext};
use crate::service::local_admin::password::PasswordHasher;
use std::sync::Arc;

const PASSWORD: &str = "SecureP@ssw0rd123";

pub(super) fn attempt() -> AuthAttemptContext {
    AuthAttemptContext {
        request: RequestContext {
            request_id: uuid::Uuid::new_v4(),
        },
        source: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

pub(super) fn command_request() -> RequestContext {
    RequestContext {
        request_id: uuid::Uuid::new_v4(),
    }
}

pub(super) async fn fixture() -> (
    Arc<SurrealRegistryStore>,
    Arc<LocalAdminAuthority>,
    Arc<LocalAdminService>,
    AdminManagementService,
) {
    let namespace = format!("local_admin_sql_{}", uuid::Uuid::new_v4().simple());
    let store = Arc::new(
        SurrealRegistryStore::connect_in_memory(&namespace, "registry")
            .await
            .expect("migrated Mem registry"),
    );
    let authority = LocalAdminAuthority::join_local_for_test(store.clone(), [1u8; 32], [2u8; 32])
        .await
        .expect("join durable local policy");
    let hasher = Arc::new(PasswordHasher::new().expect("supported KDF"));
    let service = Arc::new(LocalAdminService::new(authority.clone(), hasher));
    let management = AdminManagementService::new(authority.clone());
    (store, authority, service, management)
}

/// Row count for a local-admin table, read through the same seam the
/// production statements use.
async fn count_rows(store: &SurrealRegistryStore, table: &str) -> u64 {
    let rows = store
        .admin_query(&format!("SELECT VALUE id FROM {table};"), None)
        .await
        .expect("count rows");
    rows.len() as u64
}

/// Activate an administrator and return their session cookie verifier.
async fn activate_and_login(
    management: &AdminManagementService,
    service: &LocalAdminService,
) -> [u8; 32] {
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
    hex::decode(raw)
        .expect("hex cookie verifier")
        .try_into()
        .expect("32-byte cookie verifier")
}

#[tokio::test]
async fn reservation_storage_error_fails_closed_without_admitting_the_attempt() {
    // Plan §5: "DB unavailable during reserve". The reservation is the
    // first durable step, so failing it must produce one infrastructure
    // error, no session, and no admitted-failure audit row (the attempt
    // was never reserved).
    let (store, _authority, service, management) = fixture().await;
    let _ = activate_and_login(&management, &service).await;
    let sessions_before = count_rows(&store, "local_admin_session").await;
    // `create_admin`, activation and login each append one success
    // audit row (issue challenge, finish challenge, open session).
    let audits_before = count_rows(&store, "local_admin_audit").await;
    assert_eq!(audits_before, 3, "create + activate + login audit rows");

    store.arm_sql_fault("local_admin_rate_bucket");
    let denied = service
        .login(&attempt(), "ops.one", PASSWORD.to_owned())
        .await;
    std::assert_matches!(
        denied,
        Err(LocalAdminError::Infrastructure(_)),
        "a store outage must surface as infrastructure, not credentials"
    );

    assert_eq!(
        count_rows(&store, "local_admin_session").await,
        sessions_before,
        "a failed reservation must not open a session"
    );
    assert_eq!(
        count_rows(&store, "local_admin_audit").await,
        audits_before,
        "a throttled/never-admitted attempt is counted in the rate bucket, not appended"
    );

    // The service recovers as soon as the store does.
    assert!(
        service
            .login(&attempt(), "ops.one", PASSWORD.to_owned())
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn session_insert_statement_error_leaves_no_session_and_rolls_back() {
    // Plan §5: "Inject a nonselected SQL statement error" — the failure
    // lands on the session insert inside `open_session`, which aborts
    // the whole transaction, so no session row and no success audit row
    // can survive, and the admin can still log in afterwards.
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
    assert_eq!(count_rows(&store, "local_admin_session").await, 0);
    assert_eq!(
        count_rows(&store, "local_admin_audit").await,
        2,
        "issue challenge + activation audit rows only"
    );

    store.arm_sql_fault("CREATE type::record('local_admin_session'");
    let failed = service
        .login(&attempt(), "ops.one", PASSWORD.to_owned())
        .await;
    std::assert_matches!(
        failed,
        Err(LocalAdminError::Infrastructure(_)),
        "an aborted session insert must not be reported as success"
    );
    assert_eq!(
        count_rows(&store, "local_admin_session").await,
        0,
        "the aborted transaction must leave no session row"
    );
    assert_eq!(
        count_rows(&store, "local_admin_audit").await,
        2,
        "the aborted transaction must leave no success audit row"
    );

    assert!(
        service
            .login(&attempt(), "ops.one", PASSWORD.to_owned())
            .await
            .is_ok(),
        "the next login succeeds once storage recovers"
    );
}

#[tokio::test]
async fn success_audit_error_rolls_back_the_credential_change() {
    // Plan §5: "audit insert error" on the *success* path. The activation
    // transaction appends its audit row after the credential write, so
    // failing it must leave the admin pending and the challenge usable.
    let (store, _authority, service, management) = fixture().await;
    let challenge = management
        .create_admin("ops.one", &command_request())
        .await
        .expect("create admin");

    store.arm_sql_fault("CREATE type::record('local_admin_audit'");
    let failed = service
        .finish_challenge(
            &attempt(),
            &challenge.code,
            ChallengeKind::Activate,
            PASSWORD.to_owned(),
        )
        .await;
    std::assert_matches!(
        failed,
        Err(LocalAdminError::Infrastructure(_)),
        "a failed success-audit write must not report success"
    );
    assert_eq!(
        count_rows(&store, "local_admin_audit").await,
        1,
        "the issue-challenge audit row is the only one present"
    );
    assert!(
        service
            .login(&attempt(), "ops.one", PASSWORD.to_owned())
            .await
            .is_err(),
        "a rolled-back activation leaves no usable password"
    );

    // The same challenge still completes: nothing was half-consumed.
    assert!(
        service
            .finish_challenge(
                &attempt(),
                &challenge.code,
                ChallengeKind::Activate,
                PASSWORD.to_owned(),
            )
            .await
            .is_ok(),
        "the challenge must survive the rolled-back attempt"
    );
}

#[tokio::test]
async fn failure_audit_storage_error_is_sanitized_unavailable_not_a_rejection() {
    // Plan §5: "audit insert error" on the *failure* path. Spec §10
    // requires a failed-login audit write to fail closed with a
    // sanitized 503 and never to be silently dropped.
    let (store, _authority, service, management) = fixture().await;
    let _ = activate_and_login(&management, &service).await;
    let audits_before = count_rows(&store, "local_admin_audit").await;
    assert_eq!(audits_before, 3, "create + activate + login audit rows");

    store.arm_sql_fault("CREATE type::record('local_admin_audit'");
    let result = service
        .login(&attempt(), "ops.one", "WrongP@ssw0rd123".to_owned())
        .await;
    std::assert_matches!(
        result,
        Err(LocalAdminError::Unavailable),
        "a lost failure-audit write must not be reported as a credential rejection"
    );
    assert_eq!(
        count_rows(&store, "local_admin_audit").await,
        audits_before,
        "the failure event really was not written"
    );

    // Storage recovers: the rejection is recorded and reported as such.
    std::assert_matches!(
        service
            .login(&attempt(), "ops.one", "WrongP@ssw0rd123".to_owned())
            .await,
        Err(LocalAdminError::InvalidCredentials)
    );
    assert_eq!(
        count_rows(&store, "local_admin_audit").await,
        audits_before + 1,
        "the admitted failure appends exactly one audit row"
    );
}

#[tokio::test]
async fn admitted_failure_appends_one_row_per_request_id() {
    // One deduplicated, allowlisted event per reserved attempt, by
    // request id: repeating the same request must not append again, and
    // a different request must.
    let (store, authority, _service, _management) = fixture().await;
    let shared = RequestContext {
        request_id: uuid::Uuid::new_v4(),
    };
    let event = |reason: FailureReason| FailureAudit {
        request: shared.clone(),
        policy: authority.policy().clone(),
        action: FailureAction::Login,
        reason,
        admin_id: None,
        username_bucket: Some(7),
        source_bucket: Some(11),
        admitted_auth_attempt: true,
    };

    store
        .record_failure(event(FailureReason::InvalidCredentials))
        .await
        .expect("first failure event");
    store
        .record_failure(event(FailureReason::InvalidCredentials))
        .await
        .expect("replayed failure event");
    assert_eq!(
        count_rows(&store, "local_admin_audit").await,
        1,
        "one event per request id"
    );

    let rows = store
        .admin_query(
            "SELECT action, outcome, reason, actor_kind, target_admin_id FROM local_admin_audit;",
            None,
        )
        .await
        .expect("read the audit row");
    let row = rows.first().expect("one audit row");
    assert_eq!(row["action"], serde_json::json!("login"));
    assert_eq!(row["outcome"], serde_json::json!("failure"));
    assert_eq!(row["reason"], serde_json::json!("invalid_credentials"));
    assert_eq!(row["actor_kind"], serde_json::json!("anonymous"));
    assert!(
        row["target_admin_id"].is_null(),
        "an anonymous failure names no admin"
    );
}

#[tokio::test]
async fn failure_audit_accepts_a_stale_epoch_as_an_attribute() {
    // Plan §3.1: a stale supplied epoch is an event attribute, not a
    // reason to reject the record — otherwise every stale-fence
    // rejection would turn into an unrelated audit failure.
    let (store, authority, _service, _management) = fixture().await;
    let stale = BrowserPolicyFence {
        methods: vec![crate::http::config::BrowserAuthMethod::Local],
        epoch: authority.policy().epoch.wrapping_add(41),
    };
    store
        .record_failure(FailureAudit {
            request: RequestContext {
                request_id: uuid::Uuid::new_v4(),
            },
            policy: stale,
            action: FailureAction::Session,
            reason: FailureReason::StaleFence,
            admin_id: Some("admin_ops".to_owned()),
            username_bucket: None,
            source_bucket: None,
            admitted_auth_attempt: false,
        })
        .await
        .expect("a stale epoch must not fail the audit write");
    assert_eq!(count_rows(&store, "local_admin_audit").await, 1);

    let rows = store
        .admin_query(
            "SELECT action, reason, actor_kind FROM local_admin_audit;",
            None,
        )
        .await
        .expect("read the audit row");
    let row = rows.first().expect("one audit row");
    assert_eq!(row["reason"], serde_json::json!("stale_fence"));
    assert_eq!(
        row["actor_kind"],
        serde_json::json!("admin"),
        "a named actor is recorded as such"
    );
}
