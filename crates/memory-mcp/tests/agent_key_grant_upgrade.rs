#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

use std::sync::Arc;

use memory_mcp::http::principal::{
    AuthenticatedPrincipal,
    auth::{AuthDecision, Authenticator, RateLimiter},
    cache::PrincipalCache,
};
use memory_mcp::http::registry::{
    SurrealRegistryStore,
    models::{Account, AccountStatus, ApiKey, ApiKeyStatus, KeyedVerifier},
    storage::{AccountStore, ApiKeyStore},
};
use serde_json::{Value, json};
use surrealdb::{
    Surreal,
    engine::local::{Db, Mem},
};

async fn credential_fixture() -> (Arc<Surreal<Db>>, Authenticator, String) {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("embedded database"));
    let store = Arc::new(
        SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
            .await
            .expect("bind registry"),
    );
    store.apply_migrations().await.expect("migration");
    store
        .write_account(&Account {
            id: "acct".into(),
            tenant_id: "tenant".into(),
            status: AccountStatus::Active,
            created_at: chrono::Utc::now(),
            display_name: None,
        })
        .await
        .expect("account");
    let secret = "Ab3defghij0123456789Ab3defghij0123456789";
    let key_id = "ak_01234567-89ab-4cde-8f01-23456789abcd";
    store
        .write_api_key(&ApiKey {
            id: key_id.into(),
            account_id: "acct".into(),
            name: "test".into(),
            verifier: KeyedVerifier::compute(b"pepper", secret.as_bytes()),
            status: ApiKeyStatus::Active,
            created_at: chrono::Utc::now(),
            expires_at: None,
            last_used_at: None,
            version: 1,
            grants: vec!["memory:read".into(), "memory:retract".into()],
        })
        .await
        .expect("key");
    let auth = authenticator(store);
    let raw = format!("mem_sk_{key_id}_{secret}");
    (db, auth, raw)
}

fn authenticator(store: Arc<SurrealRegistryStore>) -> Authenticator {
    Authenticator::new(
        store.clone(),
        store,
        Arc::new(PrincipalCache::new(8)),
        b"pepper".to_vec(),
        Arc::new(RateLimiter::new(4, std::time::Duration::from_secs(60), 100)),
    )
}

#[tokio::test]
async fn withdrawal_downgrade_invalidates_a_warm_replica_and_its_existing_principal() {
    let (db, first, raw) = credential_fixture().await;
    db.query("CREATE api_key_authority:acct SET revision=1, allow_retract=true;")
        .await
        .expect("seed")
        .check()
        .expect("policy");
    let peer = authenticator(Arc::new(
        SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
            .await
            .expect("peer"),
    ));
    assert!(matches!(
        first.authenticate_bearer(&raw).await,
        AuthDecision::Allow(_)
    ));
    let AuthDecision::Allow(principal) = peer.authenticate_bearer(&raw).await else {
        panic!("peer denied")
    };
    db.query("UPDATE api_key_authority:acct SET allow_retract=false;")
        .await
        .expect("change")
        .check()
        .expect("downgrade");
    assert!(!peer.is_current(&principal).await);
    assert!(matches!(
        peer.authenticate_bearer(&raw).await,
        AuthDecision::Deny
    ));
    assert!(matches!(
        first.authenticate_bearer(&raw).await,
        AuthDecision::Deny
    ));
}

#[tokio::test]
async fn expiry_invalidates_warm_cache_and_existing_principal() {
    let (db, auth, raw) = credential_fixture().await;
    let AuthDecision::Allow(principal) = auth.authenticate_bearer(&raw).await else {
        panic!("initial key denied")
    };
    db.query("UPDATE api_key SET expires_at=time::now()-1s WHERE account_id='acct';")
        .await
        .expect("change")
        .check()
        .expect("expire");
    assert!(!auth.is_current(&principal).await);
    assert!(matches!(
        auth.authenticate_bearer(&raw).await,
        AuthDecision::Deny
    ));
}

#[tokio::test]
async fn warmed_cache_observes_grant_removal_and_invalidates_old_principal() {
    let (db, auth, raw) = credential_fixture().await;
    let AuthDecision::Allow(principal) = auth.authenticate_bearer(&raw).await else {
        panic!("initial key denied")
    };
    db.query("UPDATE api_key SET grants = ['memory:read'] WHERE account_id = 'acct';")
        .await
        .expect("update grants")
        .check()
        .expect("valid update");
    assert!(
        !auth.is_current(&principal).await,
        "existing stream or task must lose stale grants"
    );
    let AuthDecision::Allow(AuthenticatedPrincipal::ApiKey { grants, .. }) =
        auth.authenticate_bearer(&raw).await
    else {
        panic!("updated key denied")
    };
    assert_eq!(grants, vec!["memory:read"]);
}

#[tokio::test]
async fn existing_principal_loses_authority_when_account_tenant_binding_changes() {
    let (db, auth, raw) = credential_fixture().await;
    let AuthDecision::Allow(principal) = auth.authenticate_bearer(&raw).await else {
        panic!("initial key denied")
    };
    db.query("UPDATE account SET tenant_id = 'other' WHERE id = account:acct;")
        .await
        .expect("change binding")
        .check()
        .expect("valid update");
    assert!(
        !auth.is_current(&principal).await,
        "a principal bound to the old tenant must expire"
    );
}

#[tokio::test]
async fn warmed_cache_rejects_the_old_secret_after_verifier_rotation() {
    let (db, auth, raw) = credential_fixture().await;
    let AuthDecision::Allow(principal) = auth.authenticate_bearer(&raw).await else {
        panic!("initial key denied")
    };
    let replacement = KeyedVerifier::compute(b"pepper", b"a-different-secret-which-is-long-enough");
    db.query("UPDATE api_key SET verifier = $verifier WHERE account_id = 'acct';")
        .bind(("verifier", hex::encode(replacement.0)))
        .await
        .expect("rotate verifier")
        .check()
        .expect("valid update");
    assert!(
        !auth.is_current(&principal).await,
        "an existing subscription or task cannot outlive its credential verifier"
    );
    assert!(matches!(
        auth.authenticate_bearer(&raw).await,
        AuthDecision::Deny
    ));
}

#[tokio::test]
async fn completed_upgrade_without_its_backfill_marker_refuses_startup() {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("embedded database"));
    let store = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .expect("bind registry");
    store.apply_migrations().await.expect("initial migration");
    db.query("DELETE api_key_grant_upgrade:legacy;")
        .await
        .expect("remove marker")
        .check()
        .expect("valid mutation");
    assert!(
        store.apply_migrations().await.is_err(),
        "missing marker must not be accepted as completed"
    );
}

#[tokio::test]
async fn replay_does_not_grant_permissions_to_a_later_key_with_missing_grants() {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("embedded database"));
    let store = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .expect("bind registry");
    store.apply_migrations().await.expect("initial migration");
    db.query("CREATE api_key:later SET id = 'later', account_id = 'account', name = 'new', verifier = 'abcd', status = 'active', created_at = d'2025-01-01T00:00:00Z', version = 0;")
        .await.expect("seed incomplete key").check().expect("valid incomplete key");

    db.query(include_str!("../migrations/060_api_key_grants.surql"))
        .await
        .expect("replay migration")
        .check()
        .expect("valid replay");

    let mut response = db
        .query("SELECT * FROM api_key:later;")
        .await
        .expect("read key");
    let key: Option<Value> = response.take(0).expect("decode key");
    assert!(key.expect("key retained").get("grants").is_none());
}

#[tokio::test]
async fn upgrade_preserves_legacy_key_and_backfills_only_existing_permissions() {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("embedded database"));
    let store = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .expect("bind registry");
    store
        .apply_migrations()
        .await
        .expect("initialize provenance");
    db.query("REMOVE FIELD IF EXISTS grants ON api_key; REMOVE TABLE IF EXISTS api_key_grant_upgrade; DELETE migration_ledger WHERE file_name = '060_api_key_grants.surql';")
        .await.expect("restore old schema").check().expect("valid old schema");
    db.query("CREATE api_key:legacy SET id = 'legacy', account_id = 'account', name = 'old', verifier = 'abcd', status = 'active', created_at = d'2025-01-01T00:00:00Z', version = 7;")
        .await.expect("seed legacy key").check().expect("valid legacy key");
    db.query("CREATE api_key:expired SET id = 'expired', account_id = 'account', name = 'expired', verifier = 'abcd', status = 'active', created_at = d'2020-01-01T00:00:00Z', expires_at = d'2021-01-01T00:00:00Z', version = 3;")
        .await.expect("seed expired key").check().expect("valid expired key");

    db.query("CREATE api_key:revoked SET id = 'revoked', account_id = 'account', name = 'revoked', verifier = 'ef01', status = 'revoked', created_at = d'2025-01-01T00:00:00Z', version = 9;")
        .await.expect("seed revoked key").check().expect("valid revoked key");

    async fn keys(db: &Surreal<Db>) -> Vec<Value> {
        db.query("SELECT * FROM api_key ORDER BY name")
            .await
            .expect("read credentials")
            .take(0)
            .expect("decode credentials")
    }
    let mut expected = keys(&db).await;
    assert_eq!(expected.len(), 3);
    let active = expected
        .iter_mut()
        .find(|row| row["name"] == "old")
        .expect("active legacy key");
    active["grants"] = json!(["memory:read", "memory:write"]);

    store.apply_migrations().await.expect("upgrade registry");
    assert_eq!(keys(&db).await, expected, "only eligible grants may change");
    store.apply_migrations().await.expect("repeat upgrade");
    assert_eq!(
        keys(&db).await,
        expected,
        "repeat must preserve every credential field"
    );
}

async fn interrupted_grant_fixture() -> (Arc<Surreal<Db>>, SurrealRegistryStore) {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("embedded database"));
    let store = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .expect("bind registry");
    store.apply_migrations().await.expect("commit backfill");
    let mut setup = db
        .query(
            "
        UPDATE migration_ledger SET status = 'applying', completed_at = NONE,
            owner = 'stopped', lease_expires_at = d'2020-01-01T00:00:00Z'
            WHERE file_name = '060_api_key_grants.surql' RETURN AFTER;
        CREATE api_key:later SET id = 'later', account_id = 'account', name = 'new',
            verifier = 'abcd', status = 'active', created_at = d'2025-01-01T00:00:00Z', version = 0;
    ",
        )
        .await
        .unwrap()
        .check()
        .unwrap();
    let interrupted: Vec<Value> = setup.take(0).unwrap();
    assert_eq!(interrupted.len(), 1);
    (db, store)
}

#[tokio::test]
async fn interrupted_grant_upgrade_refuses_new_schema_without_marker() {
    let (db, store) = interrupted_grant_fixture().await;
    db.query("DELETE api_key_grant_upgrade:legacy")
        .await
        .unwrap()
        .check()
        .unwrap();
    assert!(store.apply_migrations().await.is_err());
    let mut result = db
        .query("SELECT * FROM api_key:later")
        .await
        .unwrap()
        .check()
        .unwrap();
    let later: Option<Value> = result.take(0).unwrap();
    assert!(later.expect("later key retained").get("grants").is_none());
}

#[tokio::test]
async fn interrupted_grant_upgrade_reclaims_expired_lease_without_granting_later_keys() {
    let (db, store) = interrupted_grant_fixture().await;
    store
        .apply_migrations()
        .await
        .expect("recover interrupted migration");
    let mut result = db
        .query(
            "
        SELECT VALUE status FROM migration_ledger WHERE file_name = '060_api_key_grants.surql';
        SELECT * FROM api_key:later;
    ",
        )
        .await
        .unwrap()
        .check()
        .unwrap();
    let states: Vec<String> = result.take(0).unwrap();
    let later: Option<Value> = result.take(1).unwrap();
    assert_eq!(states, ["completed"]);
    assert!(later.expect("later key retained").get("grants").is_none());
}
