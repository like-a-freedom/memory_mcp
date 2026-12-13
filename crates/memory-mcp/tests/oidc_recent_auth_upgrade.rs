#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

use std::sync::Arc;

use memory_mcp::http::registry::SurrealRegistryStore;
use serde_json::Value;
use surrealdb::{Surreal, engine::local::Mem};

#[tokio::test]
async fn upgrade_does_not_trust_creation_time_of_existing_sessions() {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("embedded database"));
    let store = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .expect("bind registry");
    store.apply_migrations().await.expect("initial migration");
    db.query("REMOVE TABLE IF EXISTS oidc_auth_time_upgrade; DELETE migration_ledger WHERE file_name = '061_oidc_auth_time_upgrade.surql'; CREATE control_plane_session:old SET id = 'old', cookie_hash = 'old-cookie', account_id = 'account', browser_policy_epoch = 1, auth_time = time::now(), idle_expiry = time::now() + 30m, absolute_expiry = time::now() + 1d;")
        .await.expect("seed legacy session").check().expect("valid legacy session");

    store.apply_migrations().await.expect("upgrade registry");
    let mut response = db.query("SELECT auth_time < time::now() - 10m AS stale, account_id, cookie_hash, browser_policy_epoch, idle_expiry > time::now() AS idle_live, absolute_expiry > time::now() AS absolute_live FROM control_plane_session:old;")
        .await.expect("read session");
    let session: Option<Value> = response.take(0).expect("decode session");
    let session = session.expect("session retained");
    assert_eq!(session["stale"], true);
    assert_eq!(session["account_id"], "account");
    assert_eq!(session["cookie_hash"], "old-cookie");
    assert_eq!(session["browser_policy_epoch"], 1);
    assert_eq!(session["idle_live"], true);
    assert_eq!(session["absolute_live"], true);
}

#[tokio::test]
async fn migration_replay_preserves_later_verified_sessions() {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("embedded database"));
    let store = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .expect("bind registry");
    store.apply_migrations().await.expect("initial migration");
    db.query("CREATE control_plane_session:new SET id = 'new', cookie_hash = 'new-cookie', account_id = 'account', browser_policy_epoch = 1, auth_time = time::now(), idle_expiry = time::now() + 30m, absolute_expiry = time::now() + 1d;")
        .await.expect("seed verified session").check().expect("valid session");
    db.query(include_str!(
        "../migrations/061_oidc_auth_time_upgrade.surql"
    ))
    .await
    .expect("replay migration")
    .check()
    .expect("valid replay");
    let mut response = db
        .query("SELECT auth_time > time::now() - 10m AS recent FROM control_plane_session:new;")
        .await
        .expect("read session");
    let session: Option<Value> = response.take(0).expect("decode session");
    assert_eq!(session.expect("session retained")["recent"], true);
}

#[tokio::test]
async fn missing_upgrade_marker_refuses_startup() {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("embedded database"));
    let store = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .expect("bind registry");
    store.apply_migrations().await.expect("initial migration");
    db.query("DELETE oidc_auth_time_upgrade:legacy;")
        .await
        .expect("remove marker")
        .check()
        .expect("valid deletion");
    assert!(store.apply_migrations().await.is_err());
}

#[tokio::test]
async fn interrupted_reset_rolls_back_and_upgrade_can_retry() {
    let db = Arc::new(Surreal::new::<Mem>(()).await.expect("embedded database"));
    let store = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .expect("bind registry");
    store.apply_migrations().await.expect("initial migration");
    db.query("REMOVE TABLE IF EXISTS oidc_auth_time_upgrade; DELETE migration_ledger WHERE file_name = '061_oidc_auth_time_upgrade.surql'; CREATE control_plane_session:old SET id = 'old', cookie_hash = 'old-cookie', account_id = 'account', browser_policy_epoch = 1, auth_time = time::now(), idle_expiry = time::now() + 30m, absolute_expiry = time::now() + 1d;")
        .await.expect("seed legacy session").check().expect("valid legacy session");
    let interrupted = db.query("BEGIN TRANSACTION; UPDATE control_plane_session SET auth_time = d'1970-01-01T00:00:00Z'; THROW 'interrupted'; COMMIT TRANSACTION;")
        .await.expect("interrupted response").check();
    assert!(interrupted.is_err());
    let mut response = db
        .query("SELECT auth_time > time::now() - 10m AS unchanged FROM control_plane_session:old;")
        .await
        .expect("read session after failure");
    let session: Option<Value> = response.take(0).expect("decode session");
    assert_eq!(session.expect("session retained")["unchanged"], true);

    store.apply_migrations().await.expect("retry upgrade");
    let mut response = db
        .query("SELECT auth_time < time::now() - 10m AS stale FROM control_plane_session:old;")
        .await
        .expect("read session after retry");
    let session: Option<Value> = response.take(0).expect("decode session");
    assert_eq!(session.expect("session retained")["stale"], true);
}
