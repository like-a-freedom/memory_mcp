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
