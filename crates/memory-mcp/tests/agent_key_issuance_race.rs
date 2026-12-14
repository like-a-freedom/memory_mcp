#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

#[path = "common/issuance.rs"]
mod issuance;
use memory_mcp::http::registry::{
    SurrealRegistryStore,
    models::{ApiKey, ApiKeyStatus, KeyedVerifier},
    storage::ApiKeyStore,
};
use std::sync::Arc;
use surrealdb::{Surreal, engine::local::Mem};

async fn registry() -> (
    Arc<Surreal<surrealdb::engine::local::Db>>,
    SurrealRegistryStore,
) {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("embedded database"));
    let store = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .expect("bind registry");
    store.apply_migrations().await.expect("migrate registry");
    issuance::seed(&db).await;
    (db, store)
}

async fn issue(store: &SurrealRegistryStore, scope: &str) -> ApiKey {
    let key = ApiKey {
        id: "first".into(),
        account_id: "account".into(),
        name: "first".into(),
        verifier: KeyedVerifier([9; 32]),
        status: ApiKeyStatus::Active,
        created_at: chrono::Utc::now(),
        expires_at: None,
        last_used_at: None,
        version: 0,
        grants: vec![scope.into()],
    };
    store
        .create_api_key_if_below_limit(&key, 1)
        .await
        .expect("issue key");
    key
}

#[tokio::test]
async fn issuance_conflicts_with_a_concurrent_authority_change() {
    let (db, store) = registry().await;
    db.query("CREATE api_key_authority:account SET revision = 0, allow_retract = true;")
        .await
        .expect("seed fence")
        .check()
        .expect("valid fence");
    let transaction = (*db).clone().begin().await.expect("begin authority change");
    transaction
        .query("SELECT * FROM api_key_authority:account;")
        .await
        .expect("read snapshot")
        .check()
        .expect("valid read");
    let _key = issue(&store, "memory:retract").await;
    let update = transaction
        .query("UPDATE api_key_authority:account SET revision += 1, allow_retract = false;")
        .await
        .expect("update response")
        .check();
    if update.is_ok() {
        assert!(
            transaction.commit().await.is_err(),
            "a stale authority change must conflict with issuance"
        );
    } else {
        transaction
            .cancel()
            .await
            .expect("cancel failed transaction");
    }
}

#[tokio::test]
async fn issuance_does_not_conflict_with_a_different_accounts_authority_change() {
    let (db, store) = registry().await;
    db.query("CREATE api_key_authority:other SET revision = 0;")
        .await
        .expect("seed fence")
        .check()
        .expect("valid fence");
    let transaction = (*db).clone().begin().await.expect("begin authority change");
    transaction
        .query("SELECT * FROM api_key_authority:other;")
        .await
        .expect("read snapshot")
        .check()
        .expect("valid read");
    let _key = issue(&store, "memory:read").await;
    transaction
        .query("UPDATE api_key_authority:other SET revision += 1;")
        .await
        .expect("update response")
        .check()
        .expect("update other account");
    transaction
        .commit()
        .await
        .expect("independent account commits");
}

#[tokio::test]
async fn edit_key_grants_honors_owner_and_policy_and_keeps_secret() {
    let (db, store) = registry().await;
    db.query("CREATE api_key_authority:account SET revision = 0, allow_retract = true;")
        .await
        .expect("seed fence")
        .check()
        .expect("valid fence");
    let key = issue(&store, "memory:read").await;

    let grants = vec!["memory:read".to_owned(), "memory:retract".to_owned()];
    assert!(
        store
            .update_grants("other", "first", 0, &grants)
            .await
            .is_err()
    );
    store
        .update_grants("account", "first", 0, &grants)
        .await
        .expect("authorized edit");
    let stored = store.find_api_key("first").await.unwrap().unwrap();
    assert_eq!(stored.grants, grants);
    assert_eq!(stored.version, 1);
    assert_eq!(stored.verifier.0, key.verifier.0);
    let list = store.list_api_keys("account").await.unwrap();
    assert_eq!(list[0].version, 1);
    assert_eq!(list[0].grants, grants);
    db.query("UPDATE api_key_authority:account SET revision += 1, allow_retract = false;")
        .await
        .unwrap()
        .check()
        .unwrap();
    assert_eq!(
        store.find_api_key("first").await.unwrap().unwrap().status,
        ApiKeyStatus::Revoked
    );
    assert!(
        store
            .update_grants("account", "first", 2, &["memory:read".into()])
            .await
            .is_err()
    );
}
