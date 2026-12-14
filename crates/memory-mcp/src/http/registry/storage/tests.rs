use super::*;
use std::sync::Arc;

#[test]
fn trait_object_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Arc<dyn StoreHealth>>();
    assert_send_sync::<Arc<dyn AccountStore>>();
    assert_send_sync::<Arc<dyn IdentityStore>>();
    assert_send_sync::<Arc<dyn TenantStore>>();
    assert_send_sync::<Arc<dyn ApiKeyStore>>();
    assert_send_sync::<Arc<dyn ProvisioningStore>>();
    assert_send_sync::<Arc<dyn UsageStore>>();
    assert_send_sync::<Arc<dyn SessionStore>>();
    assert_send_sync::<Arc<dyn BrowserPolicyStore>>();
}

/// The bundle's blanket vtable only builds because every supertrait
/// desugars its `async fn`. Dropping `#[async_trait]` from one would
/// still compile the *declarations* and fail only where a trait object
/// is constructed, so pin it here rather than leaving it to a
/// downstream `dyn` use to notice.
#[test]
fn every_owner_trait_is_dyn_compatible() {
    fn assert_dyn<T: Send + Sync + 'static>() {}
    assert_dyn::<Arc<dyn AccountStore>>();
    assert_dyn::<Arc<dyn IdentityStore>>();
    assert_dyn::<Arc<dyn TenantStore>>();
    assert_dyn::<Arc<dyn ApiKeyStore>>();
    assert_dyn::<Arc<dyn ProvisioningStore>>();
    assert_dyn::<Arc<dyn UsageStore>>();
    assert_dyn::<Arc<dyn SessionStore>>();
    assert_dyn::<Arc<dyn BrowserPolicyStore>>();
}

/// A store must satisfy each owner trait *and* the bundle, so the
/// split cannot drift so that a concrete store no longer matches a
/// supertrait the bundle names.
#[test]
fn both_stores_satisfy_every_owner_trait() {
    fn assert_each<T>()
    where
        T: AccountStore
            + IdentityStore
            + TenantStore
            + ApiKeyStore
            + ProvisioningStore
            + UsageStore
            + SessionStore
            + BrowserPolicyStore,
    {
    }
    assert_each::<InMemoryStore>();
    assert_each::<InMemoryStore>();
    assert_each::<crate::http::registry::SurrealRegistryStore>();
    assert_each::<crate::http::registry::SurrealRegistryStore>();
}

#[tokio::test]
async fn in_memory_store_round_trips_account_and_tenant() {
    let s = InMemoryStore::default();
    let account = Account {
        id: "acct_1".into(),
        status: AccountStatus::Active,
        tenant_id: "ten_1".into(),
        created_at: chrono::Utc::now(),
        display_name: None,
    };
    let tenant = Tenant {
        id: "ten_1".into(),
        status: TenantStatus::Reserved,
        namespace_binding: NamespaceBinding {
            namespace: "tns_x".into(),
            database: "memory".into(),
        },
        plan_version: 1,
        schema_version: 0,
        retry_stage: None,
        provisioning_lease: None,
        created_at: chrono::Utc::now(),
        version: 0,
    };
    s.write_account(&account).await.unwrap();
    s.write_tenant(&tenant).await.unwrap();
    let got = s.find_account_by_id("acct_1").await.unwrap().unwrap();
    assert_eq!(got.id, "acct_1");
    let t = s.find_tenant_by_account("acct_1").await.unwrap().unwrap();
    assert_eq!(t.id, "ten_1");
}

#[tokio::test]
async fn tenant_deletion_wins_over_ready_schema_version_cas() {
    let store = InMemoryStore::default();
    let tenant = Tenant {
        id: "ten_schema_upgrade".into(),
        status: TenantStatus::Ready,
        namespace_binding: NamespaceBinding {
            namespace: "tns_schema_upgrade".into(),
            database: "memory".into(),
        },
        plan_version: 1,
        schema_version: 44,
        retry_stage: None,
        provisioning_lease: None,
        created_at: chrono::Utc::now(),
        version: 7,
    };
    store
        .write_tenant(&tenant)
        .await
        .expect("seed ready tenant");

    store
        .update_tenant_state(
            &tenant.id,
            tenant.version,
            TenantStatus::Ready,
            TenantStatus::Deleting,
        )
        .await
        .expect("deletion transitions the tenant first");

    let upgrade = store
        .update_ready_tenant_schema_version(&tenant.id, tenant.version, 44, 45)
        .await;
    std::assert_matches!(upgrade, Err(MemoryError::Conflict(_)));
    let persisted = store
        .find_tenant_by_id(&tenant.id)
        .await
        .expect("read tenant after competing transition")
        .expect("tenant remains stored");
    assert_eq!(persisted.status, TenantStatus::Deleting);
    assert_eq!(persisted.schema_version, 44);
    assert_eq!(persisted.version, tenant.version + 1);
}

#[tokio::test]
async fn rewriting_an_account_keeps_its_display_name() {
    // `write_account` names an explicit field list rather than merging, so a
    // write that omits `display_name` would silently blank a stored name.
    // This is the guard for that: seed a name, write the same account back,
    // and require the name to survive.
    let s = InMemoryStore::default();
    let account = Account {
        id: "acct_1".into(),
        status: AccountStatus::Active,
        tenant_id: "ten_1".into(),
        created_at: chrono::Utc::now(),
        display_name: Some("Ada Lovelace".into()),
    };
    s.write_account(&account).await.unwrap();
    s.write_account(&account).await.unwrap();
    let reread = s.find_account_by_id("acct_1").await.unwrap().unwrap();
    assert_eq!(reread.display_name.as_deref(), Some("Ada Lovelace"));
}

#[tokio::test]
async fn an_account_written_without_a_display_name_reads_back_as_none() {
    // Rows written before the migration, and providers that assert no name,
    // both land here: absence must round-trip as `None`, not as an error or
    // an empty string.
    let s = InMemoryStore::default();
    let account = Account {
        id: "acct_1".into(),
        status: AccountStatus::Active,
        tenant_id: "ten_1".into(),
        created_at: chrono::Utc::now(),
        display_name: None,
    };
    s.write_account(&account).await.unwrap();
    let reread = s.find_account_by_id("acct_1").await.unwrap().unwrap();
    assert_eq!(reread.display_name, None);
}

#[tokio::test]
async fn create_account_bundle_persists_all_three_records() {
    let s = InMemoryStore::default();
    let account = Account {
        id: "acct_bundle_1".into(),
        status: AccountStatus::Active,
        tenant_id: "ten_bundle_1".into(),
        created_at: chrono::Utc::now(),
        display_name: None,
    };
    let tenant = Tenant {
        id: "ten_bundle_1".into(),
        status: TenantStatus::Reserved,
        namespace_binding: NamespaceBinding {
            namespace: "tns_bundle".into(),
            database: "memory".into(),
        },
        plan_version: 1,
        schema_version: 0,
        retry_stage: None,
        provisioning_lease: None,
        created_at: chrono::Utc::now(),
        version: 0,
    };
    let identity = ExternalIdentity {
        id: "idn_x".into(),
        issuer: "https://issuer".into(),
        subject_verifier: SubjectVerifier([0xAAu8; 32]),
        account_id: "acct_bundle_1".into(),
        created_at: chrono::Utc::now(),
    };
    s.create_account_bundle(&account, &tenant, Some(&identity))
        .await
        .unwrap();
    let found = s
        .find_account_by_identity("https://issuer", &SubjectVerifier([0xAAu8; 32]))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.id, "acct_bundle_1");
    let ids = s.find_external_identities("acct_bundle_1").await.unwrap();
    assert_eq!(ids.len(), 1);
    assert_eq!(ids[0].issuer, "https://issuer");
}

#[tokio::test]
async fn create_account_bundle_rejects_tenant_account_mismatch() {
    let s = InMemoryStore::default();
    let account = Account {
        id: "acct_2".into(),
        status: AccountStatus::Active,
        tenant_id: "ten_other".into(),
        created_at: chrono::Utc::now(),
        display_name: None,
    };
    let tenant = Tenant {
        id: "ten_2".into(),
        status: TenantStatus::Reserved,
        namespace_binding: NamespaceBinding {
            namespace: "tns_x".into(),
            database: "memory".into(),
        },
        plan_version: 1,
        schema_version: 0,
        retry_stage: None,
        provisioning_lease: None,
        created_at: chrono::Utc::now(),
        version: 0,
    };
    let res = s.create_account_bundle(&account, &tenant, None).await;
    std::assert_matches!(res, Err(MemoryError::Validation(_)));
}

/// Invitation remediation: an administrator may replace a mis-bound
/// single identity through a new attested round trip. The swap is one
/// guarded change — the Account never has zero identities and both audit
/// rows (unlink + link) commit together with it (ADR-0057).
#[tokio::test]
async fn replace_external_identity_swaps_the_single_identity_atomically() {
    let s = InMemoryStore::default();
    s.write_account(&Account {
        id: "acct_a".into(),
        status: AccountStatus::Active,
        tenant_id: "ten_a".into(),
        created_at: chrono::Utc::now(),
        display_name: None,
    })
    .await
    .unwrap();
    let old = ExternalIdentity {
        id: "idn_old".into(),
        issuer: "https://issuer".into(),
        subject_verifier: SubjectVerifier([0x01u8; 32]),
        account_id: "acct_a".into(),
        created_at: chrono::Utc::now(),
    };
    s.link_external_identity(
        &old,
        &IdentityAudit::by_account("acct_a", chrono::Utc::now()),
    )
    .await
    .unwrap();
    let new = ExternalIdentity {
        id: "idn_new".into(),
        issuer: "https://issuer".into(),
        subject_verifier: SubjectVerifier([0x02u8; 32]),
        account_id: "acct_a".into(),
        created_at: chrono::Utc::now(),
    };
    s.replace_external_identity(
        &new,
        &IdentityAudit::by_operator("admin_root", chrono::Utc::now()),
    )
    .await
    .expect("replace the mis-bound identity");

    let held = s.find_external_identities("acct_a").await.unwrap();
    assert_eq!(held.len(), 1, "the Account never has zero identities");
    assert_eq!(held[0].id, "idn_new");
}

#[tokio::test]
async fn replace_external_identity_requires_exactly_one_existing_identity() {
    let s = InMemoryStore::default();
    s.write_account(&Account {
        id: "acct_a".into(),
        status: AccountStatus::Active,
        tenant_id: "ten_a".into(),
        created_at: chrono::Utc::now(),
        display_name: None,
    })
    .await
    .unwrap();
    let new = ExternalIdentity {
        id: "idn_new".into(),
        issuer: "https://issuer".into(),
        subject_verifier: SubjectVerifier([0x02u8; 32]),
        account_id: "acct_a".into(),
        created_at: chrono::Utc::now(),
    };
    // No identity yet: an invitation is `add`, not `replace`.
    let res = s
        .replace_external_identity(
            &new,
            &IdentityAudit::by_operator("admin_root", chrono::Utc::now()),
        )
        .await;
    std::assert_matches!(res, Err(MemoryError::Conflict(_)));

    for id in ["idn_one", "idn_two"] {
        let held = ExternalIdentity {
            id: id.into(),
            issuer: "https://issuer".into(),
            subject_verifier: SubjectVerifier([id.as_bytes()[id.len() - 1]; 32]),
            account_id: "acct_a".into(),
            created_at: chrono::Utc::now(),
        };
        s.link_external_identity(
            &held,
            &IdentityAudit::by_account("acct_a", chrono::Utc::now()),
        )
        .await
        .unwrap();
    }
    // Two identities: which one would be replaced is ambiguous.
    let res = s
        .replace_external_identity(
            &new,
            &IdentityAudit::by_operator("admin_root", chrono::Utc::now()),
        )
        .await;
    std::assert_matches!(res, Err(MemoryError::Conflict(_)));
}

#[tokio::test]
async fn replace_external_identity_refuses_a_tuple_held_by_another_account() {
    let s = InMemoryStore::default();
    for (id, tenant_id) in [("acct_a", "ten_a"), ("acct_b", "ten_b")] {
        s.write_account(&Account {
            id: id.into(),
            status: AccountStatus::Active,
            tenant_id: tenant_id.into(),
            created_at: chrono::Utc::now(),
            display_name: None,
        })
        .await
        .unwrap();
    }
    let sv = SubjectVerifier([0x42u8; 32]);
    let held = ExternalIdentity {
        id: "idn_a".into(),
        issuer: "https://issuer".into(),
        subject_verifier: sv.clone(),
        account_id: "acct_a".into(),
        created_at: chrono::Utc::now(),
    };
    s.link_external_identity(
        &held,
        &IdentityAudit::by_account("acct_a", chrono::Utc::now()),
    )
    .await
    .unwrap();
    let stolen = ExternalIdentity {
        id: "idn_b".into(),
        issuer: "https://issuer".into(),
        subject_verifier: sv,
        account_id: "acct_b".into(),
        created_at: chrono::Utc::now(),
    };
    let res = s
        .replace_external_identity(
            &stolen,
            &IdentityAudit::by_operator("admin_root", chrono::Utc::now()),
        )
        .await;
    std::assert_matches!(res, Err(MemoryError::Conflict(_)));
}

#[tokio::test]
async fn replace_external_identity_is_idempotent_for_the_same_tuple() {
    let s = InMemoryStore::default();
    s.write_account(&Account {
        id: "acct_a".into(),
        status: AccountStatus::Active,
        tenant_id: "ten_a".into(),
        created_at: chrono::Utc::now(),
        display_name: None,
    })
    .await
    .unwrap();
    let sv = SubjectVerifier([0x07u8; 32]);
    let held = ExternalIdentity {
        id: "idn_same".into(),
        issuer: "https://issuer".into(),
        subject_verifier: sv.clone(),
        account_id: "acct_a".into(),
        created_at: chrono::Utc::now(),
    };
    s.link_external_identity(
        &held,
        &IdentityAudit::by_account("acct_a", chrono::Utc::now()),
    )
    .await
    .unwrap();
    let replay = ExternalIdentity {
        id: "idn_other".into(),
        issuer: "https://issuer".into(),
        subject_verifier: sv,
        account_id: "acct_a".into(),
        created_at: chrono::Utc::now(),
    };
    s.replace_external_identity(
        &replay,
        &IdentityAudit::by_operator("admin_root", chrono::Utc::now()),
    )
    .await
    .expect("the same tuple is a no-op, not a conflict");
    let held = s.find_external_identities("acct_a").await.unwrap();
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].id, "idn_same", "the held identity stays as is");
}

#[tokio::test]
async fn link_external_identity_rejects_duplicate_tuple() {
    let s = InMemoryStore::default();
    for (id, tenant_id) in [("acct_a", "ten_a"), ("acct_b", "ten_b")] {
        s.write_account(&Account {
            id: id.into(),
            status: AccountStatus::Active,
            tenant_id: tenant_id.into(),
            created_at: chrono::Utc::now(),
            display_name: None,
        })
        .await
        .unwrap();
    }
    let sv = SubjectVerifier([0x42u8; 32]);
    let i1 = ExternalIdentity {
        id: "idn_a".into(),
        issuer: "https://issuer".into(),
        subject_verifier: sv.clone(),
        account_id: "acct_a".into(),
        created_at: chrono::Utc::now(),
    };
    let i2 = ExternalIdentity {
        id: "idn_b".into(),
        issuer: "https://issuer".into(),
        subject_verifier: sv,
        account_id: "acct_b".into(),
        created_at: chrono::Utc::now(),
    };
    s.link_external_identity(
        &i1,
        &IdentityAudit::by_account("acct_a", chrono::Utc::now()),
    )
    .await
    .unwrap();
    let res = s
        .link_external_identity(
            &i2,
            &IdentityAudit::by_account("acct_b", chrono::Utc::now()),
        )
        .await;
    std::assert_matches!(res, Err(MemoryError::Conflict(_)));
}

/// ADR-0057: the in-memory double mirrors the guarded removal — the set
/// narrows, the epoch advances, and the last method stays.
#[tokio::test]
#[cfg(feature = "control-plane")]
async fn in_memory_removal_narrows_the_policy_and_advances_the_epoch() {
    use crate::http::config::BrowserAuthMethod;
    let s = InMemoryStore::default();
    s.reconcile_browser_policy(&[BrowserAuthMethod::Local, BrowserAuthMethod::Oidc], None)
        .await
        .expect("reconcile a dual-method policy");

    let fence = s
        .remove_browser_auth_method(BrowserAuthMethod::Local)
        .await
        .expect("remove the local method");
    assert_eq!(fence.methods, vec![BrowserAuthMethod::Oidc]);
    assert_eq!(fence.epoch, 2, "a policy change advances the epoch");

    // The whole point of the removal: the narrowed configuration now
    // reconciles instead of being refused.
    s.reconcile_browser_policy(&[BrowserAuthMethod::Oidc], None)
        .await
        .expect("an SSO-only configuration must be accepted after the removal");

    let refused = s.remove_browser_auth_method(BrowserAuthMethod::Oidc).await;
    std::assert_matches!(
        refused,
        Err(MemoryError::Conflict(_)),
        "the last method must not be removable, got {refused:?}"
    );
    let absent = s.remove_browser_auth_method(BrowserAuthMethod::Local).await;
    std::assert_matches!(
        absent,
        Err(MemoryError::Conflict(_)),
        "an absent method must be refused, got {absent:?}"
    );
}

#[tokio::test]
async fn in_memory_plan_default_preserves_requested_version() {
    let s = InMemoryStore::default();
    let plan = s.load_plan(17).await.unwrap();
    assert_eq!(plan.id, "free");
    assert_eq!(plan.version, 17);
}

#[tokio::test]
async fn api_key_ids_are_not_reusable() {
    let s = InMemoryStore::default();
    let key = ApiKey {
        id: "ak_reusable".into(),
        account_id: "acct_keys".into(),
        name: "first".into(),
        verifier: KeyedVerifier([1; 32]),
        status: ApiKeyStatus::Active,
        created_at: chrono::Utc::now(),
        expires_at: None,
        last_used_at: None,
        version: 0,
        grants: vec!["memory:read".into(), "memory:write".into()],
    };
    s.write_api_key(&key).await.unwrap();
    let duplicate = ApiKey {
        name: "replacement".into(),
        verifier: KeyedVerifier([2; 32]),
        ..key.clone()
    };
    let result = s.write_api_key(&duplicate).await;
    std::assert_matches!(result, Err(MemoryError::Conflict(_)));
    assert_eq!(
        s.find_api_key(&key.id).await.unwrap().unwrap().name,
        "first"
    );
}

#[tokio::test]
async fn create_api_key_if_below_limit_enforces_cap() {
    let s = InMemoryStore::default();
    let mut k1 = ApiKey {
        id: "ak_1".into(),
        account_id: "acct_x".into(),
        name: "k1".into(),
        verifier: KeyedVerifier([0u8; 32]),
        status: ApiKeyStatus::Active,
        created_at: chrono::Utc::now(),
        expires_at: None,
        last_used_at: None,
        version: 0,
        grants: vec!["memory:read".into(), "memory:write".into()],
    };
    s.create_api_key_if_below_limit(&k1, 1).await.unwrap();
    k1.id = "ak_2".into();
    let res = s.create_api_key_if_below_limit(&k1, 1).await;
    std::assert_matches!(res, Err(MemoryError::Conflict(_)));
}

#[tokio::test]
async fn transition_account_state_rejects_wrong_from() {
    use super::super::models::AccountStatus;
    let s = InMemoryStore::default();
    let account = Account {
        id: "acct_t".into(),
        status: AccountStatus::Active,
        tenant_id: "ten_t".into(),
        created_at: chrono::Utc::now(),
        display_name: None,
    };
    s.write_account(&account).await.unwrap();
    let res = s
        .transition_account_state("acct_t", AccountStatus::Suspended, AccountStatus::Deleting)
        .await;
    std::assert_matches!(res, Err(MemoryError::Conflict(_)));
    let res = s
        .transition_account_state("acct_t", AccountStatus::Active, AccountStatus::Deleting)
        .await;
    assert!(res.is_ok());
    let again = s
        .transition_account_state("acct_t", AccountStatus::Active, AccountStatus::Deleting)
        .await;
    std::assert_matches!(again, Err(MemoryError::Conflict(_)));
}

#[tokio::test]
async fn revoke_all_api_keys_only_touches_active() {
    let s = InMemoryStore::default();
    let active = ApiKey {
        id: "ak_a".into(),
        account_id: "acct_k".into(),
        name: "active".into(),
        verifier: KeyedVerifier([0u8; 32]),
        status: ApiKeyStatus::Active,
        created_at: chrono::Utc::now(),
        expires_at: None,
        last_used_at: None,
        version: 0,
        grants: vec!["memory:read".into(), "memory:write".into()],
    };
    let revoked = ApiKey {
        id: "ak_r".into(),
        account_id: "acct_k".into(),
        name: "revoked".into(),
        verifier: KeyedVerifier([0u8; 32]),
        status: ApiKeyStatus::Revoked,
        created_at: chrono::Utc::now(),
        expires_at: None,
        last_used_at: None,
        version: 0,
        grants: vec!["memory:read".into(), "memory:write".into()],
    };
    s.write_api_key(&active).await.unwrap();
    s.write_api_key(&revoked).await.unwrap();
    let n = s.revoke_all_api_keys("acct_k").await.unwrap();
    assert_eq!(n, 1);
    let keys = s.list_api_keys("acct_k").await.unwrap();
    assert_eq!(keys.len(), 2);
    assert!(keys.iter().all(|k| k.status == ApiKeyStatus::Revoked));
}

#[tokio::test]
async fn list_ready_tenants_pages_with_cursor() {
    let s = InMemoryStore::default();
    for i in 0..5 {
        let t = Tenant {
            id: format!("ten_{i}"),
            status: TenantStatus::Ready,
            namespace_binding: NamespaceBinding {
                namespace: format!("tns_{i}"),
                database: "memory".into(),
            },
            plan_version: 1,
            schema_version: 0,
            retry_stage: None,
            provisioning_lease: None,
            created_at: chrono::Utc::now(),
            version: 0,
        };
        let a = Account {
            id: format!("acct_{i}"),
            status: AccountStatus::Active,
            tenant_id: t.id.clone(),
            created_at: chrono::Utc::now(),
            display_name: None,
        };
        s.write_account(&a).await.unwrap();
        s.write_tenant(&t).await.unwrap();
    }
    let first = s.list_ready_tenants(None, 2).await.unwrap();
    assert_eq!(first.len(), 2);
    let second = s
        .list_ready_tenants(Some(&first.last().unwrap().id), 2)
        .await
        .unwrap();
    assert_eq!(second.len(), 2);
    assert_ne!(first[0].id, second[0].id);
}

#[tokio::test]
#[cfg(feature = "control-plane")]
async fn deletion_challenge_consume_is_one_use() {
    let s = InMemoryStore::default();
    let now = chrono::Utc::now();
    let record = DeletionChallengeRecord {
        id: "del_1".into(),
        verifier: "verifier_x".into(),
        account_id: "acct_d".into(),
        session_id: "ses_d".into(),
        expires_at: now + chrono::Duration::seconds(60),
        consumed_at: None,
    };
    s.create_deletion_challenge(&record).await.unwrap();
    s.consume_deletion_challenge("verifier_x", "acct_d", "ses_d", now)
        .await
        .unwrap();
    let replay = s
        .consume_deletion_challenge("verifier_x", "acct_d", "ses_d", now)
        .await;
    std::assert_matches!(replay, Err(MemoryError::Conflict(_)));
}

#[tokio::test]
#[cfg(feature = "control-plane")]
async fn deletion_challenge_rejects_expired() {
    let s = InMemoryStore::default();
    let past = chrono::Utc::now() - chrono::Duration::seconds(60);
    let record = DeletionChallengeRecord {
        id: "del_2".into(),
        verifier: "verifier_y".into(),
        account_id: "acct_d".into(),
        session_id: "ses_d".into(),
        expires_at: past,
        consumed_at: None,
    };
    s.create_deletion_challenge(&record).await.unwrap();
    let res = s
        .consume_deletion_challenge("verifier_y", "acct_d", "ses_d", chrono::Utc::now())
        .await;
    std::assert_matches!(res, Err(MemoryError::Conflict(_)));
}

#[tokio::test]
#[cfg(feature = "control-plane")]
async fn deletion_challenge_rejects_account_mismatch() {
    let s = InMemoryStore::default();
    let now = chrono::Utc::now();
    let record = DeletionChallengeRecord {
        id: "del_3".into(),
        verifier: "verifier_z".into(),
        account_id: "acct_d".into(),
        session_id: "ses_d".into(),
        expires_at: now + chrono::Duration::seconds(60),
        consumed_at: None,
    };
    s.create_deletion_challenge(&record).await.unwrap();
    let res = s
        .consume_deletion_challenge("verifier_z", "acct_other", "ses_d", now)
        .await;
    std::assert_matches!(res, Err(MemoryError::Conflict(_)));
}

#[tokio::test]
#[cfg(feature = "control-plane")]
async fn deletion_start_is_atomic_and_retains_control_records() {
    let s = InMemoryStore::default();
    let now = Utc::now();
    let policy = s
        .reconcile_browser_policy(&[BrowserAuthMethod::Oidc], None)
        .await
        .expect("reconcile browser policy");
    let account = Account {
        id: "acct_delete".into(),
        status: AccountStatus::Active,
        tenant_id: "ten_delete".into(),
        created_at: now,
        display_name: None,
    };
    let tenant = Tenant {
        id: "ten_delete".into(),
        status: TenantStatus::Ready,
        namespace_binding: NamespaceBinding {
            namespace: "tns_delete".into(),
            database: "memory".into(),
        },
        plan_version: 1,
        schema_version: 1,
        retry_stage: None,
        provisioning_lease: None,
        created_at: now,
        version: 0,
    };
    s.write_account(&account).await.unwrap();
    s.write_tenant(&tenant).await.unwrap();
    s.write_api_key(&ApiKey {
        id: "ak_delete".into(),
        account_id: account.id.clone(),
        name: "key".into(),
        verifier: KeyedVerifier([1; 32]),
        status: ApiKeyStatus::Active,
        created_at: now,
        expires_at: None,
        last_used_at: None,
        version: 0,
        grants: vec!["memory:read".into(), "memory:write".into()],
    })
    .await
    .unwrap();
    s.link_external_identity(
        &ExternalIdentity {
            id: "idn_delete".into(),
            issuer: "https://issuer".into(),
            subject_verifier: SubjectVerifier([2; 32]),
            account_id: account.id.clone(),
            created_at: now,
        },
        &IdentityAudit::by_account(&account.id, now),
    )
    .await
    .unwrap();
    s.store_session(
        &policy,
        &crate::control::session::ControlPlaneSession {
            id: "ses_delete".into(),
            cookie_hash: "cookie_delete".into(),
            account_id: account.id.clone(),
            browser_policy_epoch: Some(policy.epoch),
            auth_time: now,
            idle_expiry: now + chrono::Duration::minutes(5),
            absolute_expiry: now + chrono::Duration::hours(1),
        },
    )
    .await
    .unwrap();
    s.create_deletion_challenge(&DeletionChallengeRecord {
        id: "del_atomic".into(),
        verifier: "verifier_atomic".into(),
        account_id: account.id.clone(),
        session_id: "ses_delete".into(),
        expires_at: now + chrono::Duration::minutes(5),
        consumed_at: None,
    })
    .await
    .unwrap();

    let invalid = s
        .begin_account_deletion("verifier_atomic", &account.id, "wrong_session", now)
        .await;
    std::assert_matches!(invalid, Err(MemoryError::Conflict(_)));
    assert_eq!(
        s.find_account_by_id(&account.id)
            .await
            .unwrap()
            .unwrap()
            .status,
        AccountStatus::Active
    );
    assert_eq!(
        s.find_tenant_by_id(&tenant.id)
            .await
            .unwrap()
            .unwrap()
            .status,
        TenantStatus::Ready
    );
    assert_eq!(
        s.find_api_key("ak_delete").await.unwrap().unwrap().status,
        ApiKeyStatus::Active
    );

    s.begin_account_deletion("verifier_atomic", &account.id, "ses_delete", now)
        .await
        .unwrap();
    assert_eq!(
        s.find_account_by_id(&account.id)
            .await
            .unwrap()
            .unwrap()
            .status,
        AccountStatus::Deleting
    );
    assert_eq!(
        s.find_tenant_by_id(&tenant.id)
            .await
            .unwrap()
            .unwrap()
            .status,
        TenantStatus::Deleting
    );
    assert_eq!(
        s.find_api_key("ak_delete").await.unwrap().unwrap().status,
        ApiKeyStatus::Revoked
    );
    assert!(
        s.find_session(&policy, "cookie_delete")
            .await
            .expect("session lookup")
            .is_none(),
        "account deletion must revoke every browser session"
    );
    assert_eq!(
        s.find_external_identities(&account.id).await.unwrap().len(),
        1
    );
    let events = s.audit_events();
    assert_eq!(
        events
            .iter()
            .filter(|event| event.action == "account_deletion_started")
            .count(),
        1,
        "the deletion start must append exactly one row"
    );
    assert_eq!(events.len(), 2, "the earlier link keeps its own row");

    let replay = s
        .begin_account_deletion("verifier_atomic", &account.id, "ses_delete", now)
        .await;
    std::assert_matches!(replay, Err(MemoryError::Conflict(_)));
}

#[tokio::test]
#[cfg(feature = "control-plane")]
async fn deletion_finalization_is_fenced_and_idempotent() {
    let s = InMemoryStore::default();
    let now = Utc::now();
    s.write_account(&Account {
        id: "acct_finalize".into(),
        status: AccountStatus::Deleting,
        tenant_id: "ten_finalize".into(),
        created_at: now,
        display_name: None,
    })
    .await
    .unwrap();
    s.write_tenant(&Tenant {
        id: "ten_finalize".into(),
        status: TenantStatus::Deleting,
        namespace_binding: NamespaceBinding {
            namespace: "tns_finalize".into(),
            database: "memory".into(),
        },
        plan_version: 1,
        schema_version: 1,
        retry_stage: None,
        provisioning_lease: None,
        created_at: now,
        version: 0,
    })
    .await
    .unwrap();
    let lease = s
        .claim_provisioning("ten_finalize", "deletion-scheduler", "lease_finalize", 60)
        .await
        .unwrap()
        .unwrap();
    s.finalize_account_deletion(
        "ten_finalize",
        &lease.owner_id,
        &lease.lease_id,
        lease.fencing_generation,
        now,
    )
    .await
    .unwrap();
    assert_eq!(
        s.find_tenant_by_id("ten_finalize")
            .await
            .unwrap()
            .unwrap()
            .status,
        TenantStatus::Purged
    );
    assert_eq!(
        s.find_account_by_id("acct_finalize")
            .await
            .unwrap()
            .unwrap()
            .status,
        AccountStatus::Deleting
    );
    assert_eq!(s.audit_events().len(), 1);
    s.finalize_account_deletion(
        "ten_finalize",
        &lease.owner_id,
        &lease.lease_id,
        lease.fencing_generation,
        now,
    )
    .await
    .unwrap();
    assert_eq!(s.audit_events().len(), 1);
}
