//! Offline compatibility checks against disposable stores only.
use memory_mcp::storage::{DbClient, SurrealDbClient};

#[tokio::test]
async fn unknown_version_refuses_migration_before_catalog_writes() {
    let db = SurrealDbClient::connect_in_memory("upgrade", "main", "warn")
        .await
        .unwrap();
    db.apply_migrations_impl("main").await.unwrap();
    db.query(
        "CREATE script_migration:future SET script_name='private-marker.surql',
            checksum='future', status='applied', executed_at=time::now();
         REMOVE TABLE agent_request_item;
         DELETE script_migration:⟨063_agent_request_outcomes_surql⟩",
        None,
        "main",
    )
    .await
    .unwrap();
    let before = db.query("INFO FOR DB", None, "main").await.unwrap();
    let refusal = db
        .apply_migrations_impl("main")
        .await
        .expect_err("unknown version");
    assert!(
        refusal
            .to_string()
            .contains("unsupported memory migration ledger")
    );
    assert!(!refusal.to_string().contains("private-marker"));
    assert_eq!(db.query("INFO FOR DB", None, "main").await.unwrap(), before);
}

#[tokio::test]
async fn current_catalog_reopens_without_rewriting_history() {
    let db = SurrealDbClient::connect_in_memory("upgrade", "main", "warn")
        .await
        .unwrap();
    db.apply_migrations_impl("main").await.unwrap();
    let ledger = "SELECT * FROM script_migration ORDER BY id";
    let before = db.query(ledger, None, "main").await.unwrap();
    assert!(!before.as_array().unwrap().is_empty());
    db.apply_migrations_impl("main").await.unwrap();
    assert_eq!(db.query(ledger, None, "main").await.unwrap(), before);
}

#[cfg(all(feature = "streamable-http", feature = "test-fixtures"))]
#[tokio::test]
async fn unknown_registry_version_does_not_backfill_a_missing_predecessor() {
    use memory_mcp::http::registry::SurrealRegistryStore;
    use std::sync::Arc;
    use surrealdb::{Surreal, engine::local::Mem};
    let db = Arc::new(Surreal::new::<Mem>(()).await.unwrap());
    let store = SurrealRegistryStore::from_local_db(db.clone(), "control", "registry")
        .await
        .unwrap();
    store.apply_migrations().await.unwrap();
    db.query(
        "DELETE migration_ledger WHERE file_name = '063_api_key_withdrawal_policy.surql';
        CREATE migration_ledger:future SET file_name = 'private-marker.surql',
        status='completed', started_at=time::now(), completed_at=time::now(), checksum='future';",
    )
    .await
    .unwrap()
    .check()
    .unwrap();
    let error = store
        .apply_migrations()
        .await
        .expect_err("unknown control version");
    assert!(!error.to_string().contains("private-marker"));
    let files: Vec<String> = db.query("SELECT VALUE file_name FROM migration_ledger WHERE file_name = '063_api_key_withdrawal_policy.surql'").await.unwrap().take(0).unwrap();
    assert!(files.is_empty());
}
