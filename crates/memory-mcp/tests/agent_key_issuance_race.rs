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

#[tokio::test]
async fn issuance_conflicts_with_a_concurrent_authority_change() {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("embedded database"));
    let store = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .expect("bind registry");
    store.apply_migrations().await.expect("migrate registry");
    issuance::seed(&db).await;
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
        grants: vec!["memory:retract".into()],
    };
    store
        .create_api_key_if_below_limit(&key, 1)
        .await
        .expect("issue key");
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
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("embedded database"));
    let store = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .expect("bind registry");
    store.apply_migrations().await.expect("migrate registry");
    issuance::seed(&db).await;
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
        grants: vec!["memory:read".into()],
    };
    store
        .create_api_key_if_below_limit(&key, 1)
        .await
        .expect("issue key");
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
