use super::*;
use crate::http::registry::storage::*;
use crate::service::local_admin::contracts::LocalKeyFingerprints;
use serde_json::json;

use crate::http::registry::models::{AccountStatus, NamespaceBinding, TenantStatus};
use surrealdb::engine::local::Mem;

#[test]
fn a_non_string_value_is_redacted_even_though_it_is_unquoted() {
    // SurrealDB renders a non-string value as bare SQL, with no quote
    // characters at all: "Found 42 for field `n` …". A redaction that
    // anchors on a quoted span finds nothing and returns the message
    // whole — so the value would reach the error log. `display_name` cannot
    // be non-string today, but this function is applied to every storage
    // error from every table, so it must not depend on the value's type.
    let mapped = map_storage_error(
        "write account",
        "Found 4242 for field `display_name`, with record `account:acct_1`, \
             but field must conform to: a string",
    );
    let rendered = mapped.to_string();
    assert!(
        !rendered.contains("4242"),
        "an unquoted value must still be stripped: {rendered}"
    );
    assert!(
        rendered.contains("field must conform to"),
        "the diagnosis must survive redaction: {rendered}"
    );
}

#[test]
fn a_value_quoted_with_backticks_is_redacted() {
    // One engine message shape quotes with backticks rather than single
    // quotes ("… but found `x`"). Anchoring only on `'` would miss it.
    let mapped = map_storage_error(
        "write account",
        "Expected a record ID during recursive graph traversal, but found `acct_secret`",
    );
    assert!(
        !mapped.to_string().contains("acct_secret"),
        "a backtick-quoted value must be stripped too: {mapped}"
    );
}

#[test]
fn a_rejected_value_is_not_echoed_into_the_error_message() {
    // SurrealDB's ASSERT failures quote the offending value ("Found 'xxx'
    // for field `display_name`"). That message becomes a MemoryError, whose
    // Display is written to the error log by `log_internal_error`, and
    // `http::logging` forbids unbounded identifiers there. So the value must
    // be stripped from the message before it can travel any further.
    let secret = "Ada Lovelace";
    let raw = format!(
        "Couldn't coerce value for field `display_name` of `account:acct_1`: \
             Expected `none | string` but found '{secret}'"
    );
    let mapped = map_storage_error("write account", raw.as_str());
    let rendered = mapped.to_string();
    assert!(
        !rendered.contains(secret),
        "an error message must not carry a display name: {rendered}"
    );
    assert!(
        !rendered.contains("Found 'Ada"),
        "the quoted value must be stripped whole, not partially: {rendered}"
    );
    assert!(
        rendered.contains("Couldn't"),
        "an apostrophe in the diagnosis is not a quote and must survive: {rendered}"
    );
    assert!(
        rendered.contains("write account"),
        "the operation context must survive redaction: {rendered}"
    );
}

#[test]
fn a_uniqueness_failure_still_classifies_as_a_conflict() {
    // Redaction must not swallow the classification that retry logic
    // depends on.
    let mapped = map_storage_error(
        "write account",
        "Database index `idx_x` already contains a record",
    );
    assert!(is_conflict_error(&mapped));
}

#[test]
fn an_error_with_no_quoted_value_is_left_alone() {
    // Ordinary failures carry no payload, so they must not be mangled.
    let mapped = map_storage_error("find account", "connection closed");
    assert!(mapped.to_string().contains("connection closed"));
}

fn account() -> Account {
    Account {
        id: "acct_shared".into(),
        status: AccountStatus::Active,
        tenant_id: "ten_shared".into(),
        created_at: Utc::now(),
        display_name: None,
    }
}

fn tenant() -> Tenant {
    Tenant {
        id: "ten_shared".into(),
        status: TenantStatus::Reserved,
        namespace_binding: NamespaceBinding {
            namespace: "tns_shared".into(),
            database: "memory".into(),
        },
        plan_version: 1,
        schema_version: 0,
        retry_stage: None,
        provisioning_lease: None,
        created_at: Utc::now(),
        version: 0,
    }
}

#[tokio::test]
async fn registry_catalog_finishes_its_v4_maintenance_record() {
    use serde_json::Value;

    let store = SurrealRegistryStore::connect_in_memory(
        "registry_maintenance_namespace",
        "registry_maintenance_database",
    )
    .await
    .expect("registry schema and maintenance");

    let claim = store
        .handle()
        .query_json(
            "SELECT * FROM memory_v4_maintenance_claim:surrealdb_4_index_rebuild_v2;",
            None,
        )
        .await
        .expect("read registry maintenance record");
    let claim: Vec<Value> = claim;

    assert_eq!(claim[0]["role"], "registry");
    assert_eq!(claim[0]["state"], "completed");
}

fn additional_key() -> ApiKey {
    ApiKey {
        id: "ak_shared_2".into(),
        account_id: "acct_shared".into(),
        name: "second".into(),
        verifier: KeyedVerifier([8; 32]),
        status: ApiKeyStatus::Active,
        created_at: Utc::now(),
        expires_at: None,
        last_used_at: None,
        version: 0,
        grants: vec!["memory:read".into(), "memory:write".into()],
    }
}

#[tokio::test]
async fn reserved_tenant_denies_key_issuance() {
    let store = SurrealRegistryStore::connect_in_memory("control", "registry")
        .await
        .unwrap();
    store
        .ensure_plan(&crate::http::registry::models::Plan::default())
        .await
        .unwrap();
    store
        .create_account_bundle(&account(), &tenant(), None)
        .await
        .unwrap();
    let result = store
        .create_api_key_if_below_limit(&additional_key(), 1)
        .await;
    std::assert_matches!(result, Err(MemoryError::Auth(_)));
    assert!(store.find_api_key("ak_shared_2").await.unwrap().is_none());
}

#[tokio::test]
async fn durable_registry_persists_across_store_handles() {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("mem engine"));
    let first = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .expect("bind first store");
    first
        .apply_migrations()
        .await
        .expect("apply registry schema");
    first
        .ensure_plan(&crate::http::registry::models::Plan::default())
        .await
        .expect("ensure default plan");
    let loaded_plan = first.load_plan(1).await.expect("load default plan");
    assert_eq!(loaded_plan.version, 1);
    assert_eq!(loaded_plan.limits.ingest_per_minute, 60);
    let identity = ExternalIdentity {
        id: "idn_shared".into(),
        issuer: "https://issuer.example".into(),
        subject_verifier: SubjectVerifier([7; 32]),
        account_id: "acct_shared".into(),
        created_at: Utc::now(),
    };
    let ready = Tenant {
        status: TenantStatus::Ready,
        schema_version: 44,
        ..tenant()
    };
    first
        .create_account_bundle(&account(), &ready, Some(&identity))
        .await
        .expect("create account bundle");

    let second = SurrealRegistryStore::from_local_db(db, "control", "registry")
        .await
        .expect("bind second store");
    let loaded_account = second
        .find_account_by_id("acct_shared")
        .await
        .expect("read account")
        .expect("account exists");
    assert_eq!(loaded_account.tenant_id, "ten_shared");
    let loaded_tenant = second
        .find_tenant_by_account("acct_shared")
        .await
        .expect("read tenant")
        .expect("tenant exists");
    assert_eq!(loaded_tenant.namespace_binding.namespace, "tns_shared");
    let loaded_identity = second
        .find_account_by_identity("https://issuer.example", &SubjectVerifier([7; 32]))
        .await
        .expect("read identity")
        .expect("identity resolves");
    assert_eq!(loaded_identity.id, "acct_shared");

    let key = ApiKey {
        id: "ak_shared".into(),
        account_id: "acct_shared".into(),
        name: "integration".into(),
        verifier: KeyedVerifier([9; 32]),
        status: ApiKeyStatus::Active,
        created_at: Utc::now(),
        expires_at: Some(Utc::now() + chrono::Duration::days(1)),
        last_used_at: None,
        version: 0,
        grants: vec!["memory:read".into(), "memory:write".into()],
    };
    second.write_api_key(&key).await.expect("write API key");
    let second_key = additional_key();
    let cap_result = second.create_api_key_if_below_limit(&second_key, 1).await;
    std::assert_matches!(
        cap_result, Err(MemoryError::Conflict(message)) if message.contains("limit")
    );
    let loaded_key = second
        .find_api_key("ak_shared")
        .await
        .expect("read API key")
        .expect("API key exists");
    assert_eq!(loaded_key.account_id, "acct_shared");
    assert_eq!(loaded_key.verifier.0, [9; 32]);

    second
        .begin_operator_deletion("ten_shared", "operator", Utc::now())
        .await
        .expect("operator deletion start");
    assert_eq!(
        second
            .find_account_by_id("acct_shared")
            .await
            .expect("read deleting account")
            .expect("account")
            .status,
        AccountStatus::Deleting
    );
    assert_eq!(
        second
            .find_api_key("ak_shared")
            .await
            .expect("read revoked key")
            .expect("key")
            .status,
        ApiKeyStatus::Revoked
    );

    let now = Utc::now();
    let account_delete = Account {
        id: "acct_delete".into(),
        status: AccountStatus::Active,
        tenant_id: "ten_delete".into(),
        created_at: now,
        display_name: None,
    };
    let tenant_delete = Tenant {
        id: "ten_delete".into(),
        status: TenantStatus::Ready,
        namespace_binding: NamespaceBinding {
            namespace: "tns_delete".into(),
            database: "memory".into(),
        },
        plan_version: 1,
        schema_version: 44,
        retry_stage: None,
        provisioning_lease: None,
        created_at: now,
        version: 0,
    };
    second
        .create_account_bundle(&account_delete, &tenant_delete, None)
        .await
        .expect("create deletion account");
    second
        .create_deletion_challenge(&DeletionChallengeRecord {
            id: "challenge_delete".into(),
            verifier: "verifier_delete".into(),
            account_id: account_delete.id.clone(),
            session_id: "session_delete".into(),
            expires_at: now + chrono::Duration::minutes(5),
            consumed_at: None,
        })
        .await
        .expect("create deletion challenge");
    second
        .begin_account_deletion("verifier_delete", "acct_delete", "session_delete", now)
        .await
        .expect("durable deletion start");
    assert_eq!(
        second
            .find_account_by_id("acct_delete")
            .await
            .expect("read deleting account")
            .expect("account")
            .status,
        AccountStatus::Deleting
    );
    let replay = second
        .begin_account_deletion("verifier_delete", "acct_delete", "session_delete", now)
        .await;
    std::assert_matches!(replay, Err(MemoryError::Conflict(_)));
}

#[tokio::test]
async fn tenant_deletion_wins_over_durable_ready_schema_version_cas() {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("mem engine"));
    let store = SurrealRegistryStore::from_local_db(db, "control", "registry")
        .await
        .expect("bind registry store");
    store
        .apply_migrations()
        .await
        .expect("apply registry schema");
    let mut ready = tenant();
    ready.status = TenantStatus::Ready;
    ready.schema_version = 44;
    ready.version = 7;
    store.write_tenant(&ready).await.expect("seed ready tenant");

    store
        .update_tenant_state(
            &ready.id,
            ready.version,
            TenantStatus::Ready,
            TenantStatus::Deleting,
        )
        .await
        .expect("deletion transitions tenant first");

    let upgrade = store
        .update_ready_tenant_schema_version(&ready.id, ready.version, 44, 45)
        .await;
    std::assert_matches!(upgrade, Err(MemoryError::Conflict(_)));
    let persisted = store
        .find_tenant_by_id(&ready.id)
        .await
        .expect("read tenant after competing transition")
        .expect("tenant remains stored");
    assert_eq!(persisted.status, TenantStatus::Deleting);
    assert_eq!(persisted.schema_version, 44);
    assert_eq!(persisted.version, ready.version + 1);
}

/// A tenant that fails provisioning must remember which stage it failed in.
///
/// This is the whole point of `retry_stage`. Both retry paths re-enter that
/// stage — the worker reads it directly, and the operator's retry moves the
/// tenant back to it — and the transition table admits `Failed` only to
/// `NamespaceCreating` and `Migrating`. A record that said `Failed` and
/// nothing else could not be retried by either, and every retry was answered
/// with an indistinguishable 409.
#[tokio::test]
async fn failing_a_tenant_records_the_stage_it_failed_in() {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("mem engine"));
    let store = SurrealRegistryStore::from_local_db(db, "control", "registry")
        .await
        .expect("bind store");
    store
        .apply_migrations()
        .await
        .expect("apply registry schema");
    store.write_tenant(&tenant()).await.expect("seed tenant");

    // Walk it to a working stage, then fail it, the way a worker does.
    for (from, to) in [
        (TenantStatus::Reserved, TenantStatus::NamespaceCreating),
        (TenantStatus::NamespaceCreating, TenantStatus::Migrating),
    ] {
        advance(&store, "ten_shared", from, to).await;
    }
    advance(
        &store,
        "ten_shared",
        TenantStatus::Migrating,
        TenantStatus::Failed,
    )
    .await;

    let failed = store
        .find_tenant_by_id("ten_shared")
        .await
        .expect("read failed tenant")
        .expect("tenant exists");
    assert_eq!(failed.status, TenantStatus::Failed);
    assert_eq!(
        failed.retry_stage,
        Some(TenantStatus::Migrating),
        "a failed tenant must record the stage it failed in, or neither retry path can \
         re-enter it"
    );
}

/// A tenant that has not failed must carry no stage from a failure it has
/// already moved past — otherwise a retry would re-enter a stage that has
/// nothing to do with the work that failed.
#[tokio::test]
async fn a_tenant_that_has_not_failed_carries_no_retry_stage() {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("mem engine"));
    let store = SurrealRegistryStore::from_local_db(db, "control", "registry")
        .await
        .expect("bind store");
    store
        .apply_migrations()
        .await
        .expect("apply registry schema");
    store.write_tenant(&tenant()).await.expect("seed tenant");

    advance(
        &store,
        "ten_shared",
        TenantStatus::Reserved,
        TenantStatus::NamespaceCreating,
    )
    .await;

    let advanced = store
        .find_tenant_by_id("ten_shared")
        .await
        .expect("read tenant")
        .expect("tenant exists");
    assert_eq!(advanced.status, TenantStatus::NamespaceCreating);
    assert_eq!(
        advanced.retry_stage, None,
        "only a move into Failed may record a stage"
    );
}

/// Move a tenant one step, reading the version the previous step left behind.
async fn advance(
    store: &SurrealRegistryStore,
    tenant_id: &str,
    from: TenantStatus,
    to: TenantStatus,
) {
    let version = store
        .find_tenant_by_id(tenant_id)
        .await
        .expect("read tenant")
        .expect("tenant exists")
        .version;
    let lifecycle = crate::http::registry::provisioning::TenantLifecycle::new(store);
    crate::provisioning::api::transition_tenant(&lifecycle, tenant_id, version, from, to)
        .await
        .unwrap_or_else(|error| panic!("{from:?} -> {to:?} should be a legal transition: {error}"));
}

#[cfg(feature = "control-plane")]
#[tokio::test]
async fn query_json_at_extracts_correct_index() {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("create mem db"));
    db.use_ns("test_qja")
        .use_db("test_qja")
        .await
        .expect("use ns/db");
    let registry_db = RegistryDb::Local(db);
    let sql = "LET $a = 'first'; LET $b = 'second'; RETURN $b;";
    let result = registry_db
        .as_dyn()
        .query_json_at(sql, None, 2)
        .await
        .expect("query_json_at");
    assert!(!result.is_empty());
}

#[cfg(feature = "control-plane")]
#[tokio::test]
async fn query_json_at_fails_on_bad_index() {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("create mem db"));
    db.use_ns("test_qja2")
        .use_db("test_qja2")
        .await
        .expect("use ns/db");
    let registry_db = RegistryDb::Local(db);
    let sql = "LET $a = 'first'; RETURN $a;";
    let result = registry_db.as_dyn().query_json_at(sql, None, 5).await;
    assert!(result.is_err());
}

/// `reconcile_browser_policy` creates the singleton on first call,
/// returns the same fence on every later call, and never narrows the set.
#[cfg(feature = "control-plane")]
#[tokio::test]
async fn reconcile_creates_singleton_extends_and_is_idempotent() {
    use crate::http::config::BrowserAuthMethod;
    let namespace = format!("join_oidc_{}", uuid::Uuid::new_v4().simple());
    let store = SurrealRegistryStore::connect_in_memory(&namespace, "registry")
        .await
        .expect("migrated in-memory registry");
    let oidc_only = [BrowserAuthMethod::Oidc];
    let first = store
        .reconcile_browser_policy(&oidc_only, None)
        .await
        .expect("reconcile browser policy");
    assert_eq!(first.methods, vec![BrowserAuthMethod::Oidc]);
    assert_eq!(first.epoch, 1);
    let second = store
        .reconcile_browser_policy(&oidc_only, None)
        .await
        .expect("idempotent reconcile");
    assert_eq!(second.methods, first.methods);
    assert_eq!(second.epoch, first.epoch);
    // Adding the local method extends the same row rather than replacing
    // it, which is what makes adding a provider an environment change.
    let extended = store
        .reconcile_browser_policy(
            &[BrowserAuthMethod::Oidc, BrowserAuthMethod::Local],
            Some(LocalKeyFingerprints {
                session: [0x11; 32],
                csrf: [0x22; 32],
            }),
        )
        .await
        .expect("extend the policy with local");
    assert_eq!(
        extended.methods,
        vec![BrowserAuthMethod::Local, BrowserAuthMethod::Oidc]
    );
    assert_eq!(extended.epoch, first.epoch, "extending keeps the epoch");
}

/// Removing a method is an explicit guarded operation, not a
/// reconciliation: a configuration that omits a method the row enables
/// must fail startup rather than narrow the row.
#[cfg(feature = "control-plane")]
#[tokio::test]
async fn reconcile_refuses_to_remove_a_durably_enabled_method() {
    use crate::http::config::BrowserAuthMethod;
    let namespace = format!("join_oidc_local_{}", uuid::Uuid::new_v4().simple());
    let store = SurrealRegistryStore::connect_in_memory(&namespace, "registry")
        .await
        .expect("migrated in-memory registry");
    store
        .reconcile_browser_policy(
            &[BrowserAuthMethod::Local],
            Some(LocalKeyFingerprints {
                session: [0x11; 32],
                csrf: [0x22; 32],
            }),
        )
        .await
        .expect("reconcile a local-only policy");
    let refused = store
        .reconcile_browser_policy(&[BrowserAuthMethod::Oidc], None)
        .await;
    std::assert_matches!(
        refused,
        Err(MemoryError::Conflict(_)),
        "an OIDC-only configuration over a local policy must fail, got {refused:?}"
    );
}

#[cfg(test)]
mod storage_error_classification {
    use super::*;

    /// SurrealDB spells a uniqueness violation two ways, and the adapter has
    /// to read both as a `Conflict`: a record insert says "already exists",
    /// while a unique index says "Database index `x` already contains …".
    /// Missing the second spelling reported a lost race to the caller as an
    /// infrastructure failure.
    #[test]
    fn both_unique_violation_spellings_are_conflicts() {
        let messages = [
            "Database index `idx_external_identity_issuer_subject` already contains \
                 ['https://issuer.example', 'aa'], with record `external_identity:idn_one`",
            "Database record `external_identity:idn_one` already exists",
        ];
        for message in messages {
            let mapped = map_storage_error("link external identity", message);
            std::assert_matches!(
                mapped,
                MemoryError::Conflict(_),
                "{message:?} must classify as a conflict, got {mapped:?}"
            );
            assert!(
                is_conflict_error(&mapped),
                "the classifier and the detector must agree on {message:?}"
            );
        }
    }

    /// The agreement above must not come from classifying everything as a
    /// conflict: a genuine transport failure keeps its own category.
    #[test]
    fn other_failures_keep_their_category() {
        let mapped = map_storage_error("read policy", "connection reset by peer");
        std::assert_matches!(mapped, MemoryError::Storage(_), "got {mapped:?}");
        assert!(!is_conflict_error(&mapped));

        let missing = map_storage_error("read policy", "no record found");
        std::assert_matches!(missing, MemoryError::NotFound(_), "got {missing:?}");
        assert!(!is_conflict_error(&missing));
    }
}

/// A migrated registry whose durable policy already enables `methods`.
async fn policy_store(methods: &[crate::http::config::BrowserAuthMethod]) -> SurrealRegistryStore {
    let namespace = format!("auth_policy_{}", uuid::Uuid::new_v4().simple());
    let store = SurrealRegistryStore::connect_in_memory(&namespace, "registry")
        .await
        .expect("migrated in-memory registry");
    let local = methods
        .contains(&crate::http::config::BrowserAuthMethod::Local)
        .then_some(LocalKeyFingerprints {
            session: [0x11; 32],
            csrf: [0x22; 32],
        });
    store
        .reconcile_browser_policy(methods, local)
        .await
        .expect("reconcile browser policy");
    store
}

/// An operator-action audit row, read through the same handle the production
/// statements use.
async fn removal_audit_rows(store: &SurrealRegistryStore) -> Vec<Value> {
    store
        .handle()
        .query_json(
            "SELECT actor_kind, actor_id, action, outcome, target_method FROM local_admin_audit \
                 WHERE action = 'auth_method_removed'",
            None,
        )
        .await
        .expect("read removal audit rows")
}

/// ADR-0057: the guarded removal narrows the durable set, advances the epoch
/// and records the operator action, all as one write — and afterwards the
/// configuration the operator was told to deploy is accepted at startup.
#[cfg(feature = "control-plane")]
#[tokio::test]
async fn removing_a_method_narrows_the_policy_and_audits_it() {
    use crate::http::config::BrowserAuthMethod;
    let store = policy_store(&[BrowserAuthMethod::Local, BrowserAuthMethod::Oidc]).await;

    let fence = store
        .remove_browser_auth_method(BrowserAuthMethod::Local)
        .await
        .expect("remove the local method");
    assert_eq!(fence.methods, vec![BrowserAuthMethod::Oidc]);
    assert_eq!(fence.epoch, 2, "a policy change advances the epoch");

    let rows = removal_audit_rows(&store).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["actor_kind"], "cli");
    assert_eq!(rows[0]["actor_id"], "local_admin_cli");
    assert_eq!(rows[0]["outcome"], "success");
    assert_eq!(rows[0]["target_method"], "local");

    // This is the whole point of the operation: the narrowed configuration
    // now reconciles instead of failing startup.
    let after_restart = store
        .reconcile_browser_policy(&[BrowserAuthMethod::Oidc], None)
        .await
        .expect("an SSO-only configuration must be accepted once local is removed");
    assert_eq!(after_restart.methods, vec![BrowserAuthMethod::Oidc]);
    assert_eq!(
        after_restart.epoch, fence.epoch,
        "reconciling an unchanged set keeps the epoch"
    );
}

/// Removing the only enabled method would leave a control plane that
/// authenticates nobody, and removing one that is not enabled is not the
/// operator's intent. Neither may write anything.
#[cfg(feature = "control-plane")]
#[tokio::test]
async fn removal_refuses_to_empty_the_policy_or_remove_an_absent_method() {
    use crate::http::config::BrowserAuthMethod;
    let store = policy_store(&[BrowserAuthMethod::Local]).await;

    let refusal = store
        .remove_browser_auth_method(BrowserAuthMethod::Local)
        .await;
    std::assert_matches!(
        refusal,
        Err(MemoryError::Conflict(_)),
        "the last method must not be removable, got {refusal:?}"
    );
    let refusal = store
        .remove_browser_auth_method(BrowserAuthMethod::Oidc)
        .await;
    std::assert_matches!(
        refusal,
        Err(MemoryError::Conflict(_)),
        "an absent method must be refused, got {refusal:?}"
    );
    assert!(
        removal_audit_rows(&store).await.is_empty(),
        "a refusal must not be audited as a removal"
    );

    let policy = store
        .reconcile_browser_policy(
            &[BrowserAuthMethod::Local],
            Some(LocalKeyFingerprints {
                session: [0x11; 32],
                csrf: [0x22; 32],
            }),
        )
        .await
        .expect("the policy is unchanged");
    assert_eq!(policy.methods, vec![BrowserAuthMethod::Local]);
    assert_eq!(
        policy.epoch, 1,
        "a refused removal must not advance the epoch"
    );
}

/// The OIDC flow operations that the black-box suite bypasses
/// (it seeds sessions directly) are exercised here on the durable
/// store: the policy guard parses, the documented result indices
/// decode, consumption is one-use, and a stale fence is rejected.
#[cfg(feature = "control-plane")]
#[tokio::test]
async fn oidc_flow_operations_are_policy_guarded() {
    use crate::http::config::BrowserAuthMethod;
    use crate::http::registry::models::BrowserPolicyFence;

    let namespace = format!("oidc_flow_{}", uuid::Uuid::new_v4().simple());
    let store = SurrealRegistryStore::connect_in_memory(&namespace, "registry")
        .await
        .expect("migrated in-memory registry");
    let policy = store
        .reconcile_browser_policy(&[BrowserAuthMethod::Oidc], None)
        .await
        .expect("reconcile browser policy");

    // store -> take is a one-use round-trip.
    store
        .store_oidc_request(&policy, "state_hash_1", b"sealed", &[7u8; 12])
        .await
        .expect("store OIDC request");
    let (payload, nonce) = store
        .take_oidc_request(&policy, "state_hash_1")
        .await
        .expect("take OIDC request")
        .expect("request present");
    assert_eq!(payload, b"sealed");
    assert_eq!(nonce, [7u8; 12]);
    assert!(
        store
            .take_oidc_request(&policy, "state_hash_1")
            .await
            .expect("second take")
            .is_none(),
        "an OIDC request is consumed exactly once"
    );

    // A stale or non-OIDC fence aborts the transaction.
    let stale = BrowserPolicyFence {
        methods: vec![BrowserAuthMethod::Oidc],
        epoch: policy.epoch + 1,
    };
    assert!(
        store
            .store_oidc_request(&stale, "state_hash_2", b"x", &[1u8; 12])
            .await
            .is_err(),
        "a stale fence must not write an OIDC request"
    );
    assert!(
        store
            .take_oidc_request(&stale, "state_hash_2")
            .await
            .is_err(),
        "a stale fence must not consume an OIDC request"
    );

    // Session delete is guarded by the current epoch.
    let now = Utc::now();
    let session = crate::control::session::ControlPlaneSession {
        id: "ses_flow".into(),
        cookie_hash: "cookie_flow".into(),
        account_id: "acct_flow".into(),
        browser_policy_epoch: Some(policy.epoch),
        auth_time: now,
        idle_expiry: now + chrono::Duration::minutes(30),
        absolute_expiry: now + chrono::Duration::hours(1),
    };
    store
        .store_session(&policy, &session)
        .await
        .expect("store session");
    assert!(
        store
            .find_session(&policy, "cookie_flow")
            .await
            .expect("find session")
            .is_some()
    );
    assert!(
        store.delete_session(&stale, "cookie_flow").await.is_err(),
        "a stale fence must not delete a session"
    );
    store
        .delete_session(&policy, "cookie_flow")
        .await
        .expect("delete session");
    assert!(
        store
            .find_session(&policy, "cookie_flow")
            .await
            .expect("find deleted session")
            .is_none(),
        "delete removes the session row"
    );
}

/// The callback carried its own `expires_at` check against a value stamped
/// at *unseal* time, which could never fail — the real deadline has always
/// been this predicate, inside the same DELETE that consumes the row. Pin
/// it: a request whose deadline has passed must not come back, since nothing
/// above the store checks the clock.
#[cfg(feature = "control-plane")]
#[tokio::test]
async fn an_expired_oidc_request_is_not_returned_by_take() {
    use crate::http::config::BrowserAuthMethod;

    let namespace = format!("oidc_ttl_{}", uuid::Uuid::new_v4().simple());
    let store = SurrealRegistryStore::connect_in_memory(&namespace, "registry")
        .await
        .expect("migrated in-memory registry");
    let policy = store
        .reconcile_browser_policy(&[BrowserAuthMethod::Oidc], None)
        .await
        .expect("reconcile browser policy");

    // Planted with raw SQL because `store_oidc_request` always writes a
    // live deadline; only this way can the row already be expired. The
    // column shapes mirror `store_oidc_request`: a byte array for the AEAD
    // nonce, an explicit `type::datetime` for the deadline.
    store
            .handle()
            .query_json(
                "CREATE type::record('oidc_request', $id) SET id = $id, state_hash = $hash, sealed_payload = 'c2VhbGVk', aead_nonce = $nonce, expires_at = type::datetime($expiry), created_at = time::now()",
                Some(json!({
                    "id": "state_expired",
                    "hash": "state_expired",
                    "nonce": vec![7u8; 12],
                    "expiry": (Utc::now() - chrono::Duration::hours(1)).to_rfc3339(),
                })),
            )
            .await
            .expect("seed an expired request");

    assert!(
        store
            .take_oidc_request(&policy, "state_expired")
            .await
            .expect("take expired")
            .is_none(),
        "an expired request must not be consumable — the callback relies \
             on this predicate for the entire TTL"
    );
}

/// The deliberate OIDC compatibility break: a session written before
/// the epoch column existed decodes as `None`, and a session carrying
/// a stale epoch is excluded, so neither can authenticate. Both rows
/// are planted with raw SQL because `store_session` refuses to write
/// either shape.
#[cfg(feature = "control-plane")]
#[tokio::test]
async fn find_session_rejects_legacy_and_stale_epoch_rows() {
    let namespace = format!("session_epoch_{}", uuid::Uuid::new_v4().simple());
    let store = SurrealRegistryStore::connect_in_memory(&namespace, "registry")
        .await
        .expect("migrated in-memory registry");
    let policy = store
        .reconcile_browser_policy(&[crate::http::config::BrowserAuthMethod::Oidc], None)
        .await
        .expect("reconcile browser policy");
    store
            .handle()
            .query_json(
                "CREATE type::record('control_plane_session', $id) SET id = $id, cookie_hash = $cookie, account_id = 'acct_legacy', auth_time = time::now(), idle_expiry = time::now() + 1800s, absolute_expiry = time::now() + 86400s",
                Some(json!({"id": "ses_legacy", "cookie": "cookie_legacy"})),
            )
            .await
            .expect("create legacy session");
    store
            .handle()
            .query_json(
                "CREATE type::record('control_plane_session', $id) SET id = $id, cookie_hash = $cookie, account_id = 'acct_stale', browser_policy_epoch = 99, auth_time = time::now(), idle_expiry = time::now() + 1800s, absolute_expiry = time::now() + 86400s",
                Some(json!({"id": "ses_stale", "cookie": "cookie_stale"})),
            )
            .await
            .expect("create stale session");
    assert!(
        store
            .find_session(&policy, "cookie_legacy")
            .await
            .expect("legacy lookup")
            .is_none(),
        "a session without an epoch must not resolve"
    );
    assert!(
        store
            .find_session(&policy, "cookie_stale")
            .await
            .expect("stale lookup")
            .is_none(),
        "a session with a stale epoch must not resolve"
    );
}

/// The invitation remediation against the real engine: the swap is one
/// transaction, both audit rows land with it, and the Account never has
/// zero identities.
#[cfg(feature = "control-plane")]
#[tokio::test]
async fn replace_external_identity_swaps_in_one_transaction() {
    let store = identity_change_store().await;
    let old = linked_identity("idn_old", 0x01);
    store
        .link_external_identity(&old, &IdentityAudit::by_operator("admin_root", Utc::now()))
        .await
        .expect("link the mis-bound identity");
    let new = linked_identity("idn_new", 0x02);
    store
        .replace_external_identity(&new, &IdentityAudit::by_operator("admin_root", Utc::now()))
        .await
        .expect("replace through the guarded transaction");

    let held = store
        .find_external_identities("acct_shared")
        .await
        .expect("list");
    assert_eq!(held.len(), 1, "the Account never has zero identities");
    assert_eq!(held[0].id, "idn_new");
    let unlinked = audit_rows(&store, "identity_unlinked").await;
    assert!(
        unlinked
            .iter()
            .any(|row| row["target_identity_id"] == "idn_old"),
        "the removal is audited: {unlinked:?}"
    );
    let linked = audit_rows(&store, "identity_linked").await;
    assert!(
        linked
            .iter()
            .any(|row| row["target_identity_id"] == "idn_new"),
        "the addition is audited: {linked:?}"
    );
}

/// The exactly-one guard against the real engine.
#[cfg(feature = "control-plane")]
#[tokio::test]
async fn replace_external_identity_requires_exactly_one_existing() {
    let store = identity_change_store().await;
    let new = linked_identity("idn_new", 0x03);
    let refused = store
        .replace_external_identity(&new, &IdentityAudit::by_operator("admin_root", Utc::now()))
        .await;
    std::assert_matches!(refused, Err(MemoryError::Conflict(_)));
}

/// A migrated control namespace with one Active Account, which is all an
/// identity change needs.
async fn identity_change_store() -> SurrealRegistryStore {
    let namespace = format!("identity_audit_{}", uuid::Uuid::new_v4().simple());
    let store = SurrealRegistryStore::connect_in_memory(&namespace, "registry")
        .await
        .expect("migrated Mem registry");
    store
        .ensure_plan(&crate::http::registry::models::Plan::default())
        .await
        .expect("ensure default plan");
    store
        .create_account_bundle(&account(), &tenant(), None)
        .await
        .expect("create account bundle");
    store
}

fn linked_identity(id: &str, tag: u8) -> ExternalIdentity {
    ExternalIdentity {
        id: id.into(),
        issuer: "https://issuer.example".into(),
        subject_verifier: SubjectVerifier([tag; 32]),
        account_id: "acct_shared".into(),
        created_at: Utc::now(),
    }
}

/// Durable audit rows carrying `action`, read through the same handle the
/// production statements use.
async fn audit_rows(store: &SurrealRegistryStore, action: &str) -> Vec<Value> {
    store
            .handle()
            .query_json(
                "SELECT account_id, actor_kind, actor_principal, action, target_identity_id, correlation_id FROM audit_event WHERE action = $action",
                Some(json!({"action": action})),
            )
            .await
            .expect("read audit rows")
}

/// ADR-0057: an identity change and its audit row are one durable write, and
/// the row names the Account, the actor and the identity — which is what
/// keeps the change readable once the identity itself has been deleted.
#[tokio::test]
async fn identity_changes_append_audit_rows_durably() {
    let store = identity_change_store().await;
    let audit = IdentityAudit::by_account("acct_shared", Utc::now());

    store
        .link_external_identity(&linked_identity("idn_one", 0x11), &audit)
        .await
        .expect("link first identity");
    let rows = audit_rows(&store, "identity_linked").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["account_id"], "acct_shared");
    assert_eq!(rows[0]["actor_kind"], "account");
    assert_eq!(rows[0]["actor_principal"], "acct_shared");
    assert_eq!(rows[0]["target_identity_id"], "idn_one");
    assert_eq!(rows[0]["correlation_id"], "identity_linked_idn_one");

    store
        .link_external_identity(&linked_identity("idn_two", 0x22), &audit)
        .await
        .expect("link second identity");
    store
        .unlink_external_identity("acct_shared", "idn_one", &audit)
        .await
        .expect("unlink one of two");

    let remaining = store
        .find_external_identities("acct_shared")
        .await
        .expect("list identities");
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, "idn_two");
    let rows = audit_rows(&store, "identity_unlinked").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["target_identity_id"], "idn_one");
    assert_eq!(rows[0]["account_id"], "acct_shared");
}

/// A refused identity change leaves nothing behind: the transaction that
/// would have appended the row is the one that was rolled back, so neither a
/// duplicate link nor a refused removal can produce a row that describes a
/// change that did not happen.
#[tokio::test]
async fn a_refused_identity_change_appends_no_audit_row() {
    let store = identity_change_store().await;
    let audit = IdentityAudit::by_account("acct_shared", Utc::now());
    let first = linked_identity("idn_one", 0x11);
    store
        .link_external_identity(&first, &audit)
        .await
        .expect("link first identity");

    // Same (issuer, subject_verifier) under a different row id: the durable
    // unique index is what refuses it.
    let duplicate = linked_identity("idn_duplicate", 0x11);
    let refused = store.link_external_identity(&duplicate, &audit).await;
    std::assert_matches!(
        refused,
        Err(MemoryError::Conflict(_)),
        "a duplicate identity tuple must be refused, got {refused:?}"
    );
    assert_eq!(audit_rows(&store, "identity_linked").await.len(), 1);

    let refused = store
        .unlink_external_identity("acct_shared", "idn_one", &audit)
        .await;
    std::assert_matches!(
        refused,
        Err(MemoryError::Conflict(_)),
        "the last identity must not be removable, got {refused:?}"
    );
    assert!(audit_rows(&store, "identity_unlinked").await.is_empty());
    assert_eq!(
        store
            .find_external_identities("acct_shared")
            .await
            .expect("list identities")
            .len(),
        1,
        "the refusal must not have removed anything"
    );
}

#[cfg(feature = "control-plane")]
#[tokio::test]
async fn deletion_recovery_status_includes_leased_work_and_detects_stalls() {
    let store = SurrealRegistryStore::connect_in_memory("recovery_status_test", "registry")
        .await
        .expect("registry");
    store
        .ensure_plan(&crate::http::registry::models::Plan::default())
        .await
        .expect("plan");
    let ready = Tenant {
        status: TenantStatus::Ready,
        ..tenant()
    };
    store
        .create_account_bundle(&account(), &ready, None)
        .await
        .expect("account");
    let now = Utc::now();
    let cutoff = now - chrono::Duration::minutes(5);
    store
        .begin_operator_deletion(
            "ten_shared",
            "operator",
            now - chrono::Duration::minutes(10),
        )
        .await
        .expect("deletion");
    assert!(store.has_pending_deletions().await.expect("pending"));
    assert!(
        store
            .has_stalled_deletions(now, cutoff)
            .await
            .expect("stalled")
    );
    store
        .claim_provisioning("ten_shared", "owner", "lease", 60)
        .await
        .expect("claim")
        .expect("lease");
    assert!(
        store
            .has_pending_deletions()
            .await
            .expect("pending with lease")
    );
    assert!(
        !store
            .has_stalled_deletions(now, cutoff)
            .await
            .expect("active lease")
    );
}
