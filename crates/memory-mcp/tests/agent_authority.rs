#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

#[path = "common/issuance.rs"]
mod issuance;
use memory_mcp::http::registry::{
    SurrealRegistryStore,
    models::{ApiKey, ApiKeyStatus, KeyedVerifier, MEMORY_RETRACT_SCOPE},
    storage::ApiKeyStore,
};
use std::sync::Arc;
use surrealdb::{Surreal, engine::local::Db, engine::local::Mem};

async fn registry() -> (Arc<Surreal<Db>>, SurrealRegistryStore) {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("embedded database"));
    let store = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .expect("bind");
    store.apply_migrations().await.expect("migrate");
    issuance::seed(&db).await;
    (db, store)
}

fn withdrawal_key() -> ApiKey {
    ApiKey {
        id: "withdrawal".into(),
        account_id: "account".into(),
        name: "withdrawal".into(),
        verifier: KeyedVerifier([9; 32]),
        status: ApiKeyStatus::Active,
        created_at: chrono::Utc::now(),
        expires_at: None,
        last_used_at: None,
        version: 0,
        grants: vec![MEMORY_RETRACT_SCOPE.into()],
    }
}

#[tokio::test]
async fn missing_account_policy_refuses_withdrawal_without_persisting_a_key() {
    let (_, store) = registry().await;
    let key = withdrawal_key();
    let result = store.create_api_key_if_below_limit(&key, 1).await;
    assert!(
        matches!(result, Err(memory_mcp::MemoryError::Auth(_))),
        "{result:?}"
    );
    assert!(
        store
            .find_api_key(&key.id)
            .await
            .expect("inspect")
            .is_none()
    );
}

#[tokio::test]
async fn explicit_account_policy_allows_only_the_selected_account_to_issue_withdrawal() {
    let (db, store) = registry().await;
    db.query("CREATE api_key_authority:account SET revision=1, allow_retract=true;")
        .await
        .expect("seed")
        .check()
        .expect("policy");
    let key = withdrawal_key();
    store
        .create_api_key_if_below_limit(&key, 1)
        .await
        .expect("allowed");
    assert_eq!(
        store
            .find_api_key(&key.id)
            .await
            .expect("read")
            .expect("issued")
            .grants,
        key.grants
    );
    let mut other = key;
    other.account_id = "other".into();
    other.id = "other".into();
    assert!(matches!(
        store.create_api_key_if_below_limit(&other, 1).await,
        Err(memory_mcp::MemoryError::Auth(_))
    ));
}

#[tokio::test]
async fn account_policy_downgrade_blocks_later_issuance() {
    let (db, store) = registry().await;
    db.query("CREATE api_key_authority:account SET revision=1, allow_retract=true; UPDATE api_key_authority:account SET revision+=1, allow_retract=false;").await.expect("change").check().expect("policy");
    assert!(matches!(
        store
            .create_api_key_if_below_limit(&withdrawal_key(), 1)
            .await,
        Err(memory_mcp::MemoryError::Auth(_))
    ));
}

#[tokio::test]
async fn account_policy_removal_revokes_only_withdrawal_keys() {
    let (db, store) = registry().await;
    db.query("CREATE api_key_authority:account SET revision=1, allow_retract=true;")
        .await
        .expect("seed")
        .check()
        .expect("policy");
    let key = withdrawal_key();
    let mut ordinary = key.clone();
    ordinary.id = "ordinary".into();
    ordinary.grants = vec!["memory:write".into()];
    store
        .create_api_key_if_below_limit(&key, 2)
        .await
        .expect("withdrawal");
    store
        .create_api_key_if_below_limit(&ordinary, 2)
        .await
        .expect("ordinary");
    db.query("UPDATE api_key_authority:account SET allow_retract=NONE;")
        .await
        .expect("change")
        .check()
        .expect("remove policy");
    let revoked = store
        .find_api_key(&key.id)
        .await
        .expect("read")
        .expect("audit");
    assert_eq!(revoked.status, ApiKeyStatus::Revoked);
    assert_eq!(revoked.version, 1);
    assert_eq!(
        store
            .find_api_key(&ordinary.id)
            .await
            .expect("read")
            .expect("kept")
            .status,
        ApiKeyStatus::Active
    );
}

#[tokio::test]
async fn competing_account_keys_cannot_both_take_the_final_slot() {
    let (_, store) = registry().await;
    let mut first = withdrawal_key();
    first.grants = vec!["memory:read".into()];
    let mut other = first.clone();
    other.id = "other".into();
    let (a, b) = tokio::join!(
        store.create_api_key_if_below_limit(&first, 1),
        store.create_api_key_if_below_limit(&other, 1)
    );
    assert_ne!(a.is_ok(), b.is_ok());
    assert_eq!(
        store.list_api_keys("account").await.expect("inspect").len(),
        1
    );
}

#[tokio::test]
async fn registry_rejects_missing_withdrawal_revocation_event_on_restart() {
    let (db, store) = registry().await;
    db.query("REMOVE EVENT revoke_withdrawal_keys ON TABLE api_key_authority;")
        .await
        .expect("remove")
        .check()
        .expect("drift");
    let result = store.apply_migrations().await;
    assert!(
        matches!(&result,Err(memory_mcp::MemoryError::Unavailable(message)) if message.contains("revoke_withdrawal_keys")),
        "{result:?}"
    );
}

#[tokio::test]
async fn stale_preflight_limit_cannot_exceed_current_plan() {
    let (db, store) = registry().await;
    let mut first = withdrawal_key();
    first.grants = vec!["memory:read".into()];
    store
        .create_api_key_if_below_limit(&first, 2)
        .await
        .expect("first");
    db.query("CREATE plan:lower SET version=2, limits=$limits; UPDATE tenant:tenant1 SET plan_version=2;").bind(("limits",serde_json::json!(memory_mcp::http::registry::models::PlanLimits{max_active_api_keys:1,..Default::default()}))).await.expect("change").check().expect("plan");
    first.id = "second".into();
    let result = store.create_api_key_if_below_limit(&first, 2).await;
    assert!(
        matches!(result, Err(memory_mcp::MemoryError::Conflict(_))),
        "{result:?}"
    );
}
