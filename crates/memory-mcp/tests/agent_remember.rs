use std::sync::Arc;

use memory_mcp::memory::request_store::RequestStoreClient;
use memory_mcp::storage::{DbClient, SurrealDbClient};
use serde_json::json;

struct ConcurrentLookup {
    inner: Arc<SurrealDbClient>,
    barrier: Arc<tokio::sync::Barrier>,
    first: std::sync::atomic::AtomicBool,
}

#[async_trait::async_trait]
impl DbClient for ConcurrentLookup {
    async fn select_one(
        &self,
        id: &str,
        namespace: &str,
    ) -> Result<Option<serde_json::Value>, memory_mcp::MemoryError> {
        self.inner.select_one(id, namespace).await
    }
    async fn select_table(
        &self,
        table: memory_mcp::storage::table_scope::OwnedTable,
        namespace: &str,
    ) -> Result<Vec<serde_json::Value>, memory_mcp::MemoryError> {
        self.inner.select_table(table, namespace).await
    }
    async fn create(
        &self,
        id: &str,
        content: serde_json::Value,
        namespace: &str,
        fields: &[&str],
    ) -> Result<serde_json::Value, memory_mcp::MemoryError> {
        self.inner.create(id, content, namespace, fields).await
    }
    async fn update(
        &self,
        id: &str,
        content: serde_json::Value,
        namespace: &str,
        fields: &[&str],
    ) -> Result<serde_json::Value, memory_mcp::MemoryError> {
        self.inner.update(id, content, namespace, fields).await
    }
    async fn query(
        &self,
        sql: &str,
        vars: Option<serde_json::Value>,
        namespace: &str,
    ) -> Result<serde_json::Value, memory_mcp::MemoryError> {
        let result = self.inner.query(sql, vars, namespace).await?;
        if sql.starts_with("SELECT request_id, payload_digest FROM agent_request")
            && !self.first.swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            assert!(
                result.as_array().is_some_and(Vec::is_empty),
                "both clients must observe an unreserved key"
            );
            tokio::time::timeout(std::time::Duration::from_secs(10), self.barrier.wait())
                .await
                .expect("both lookups must complete");
        }
        Ok(result)
    }
    async fn transaction_query(
        &self,
        sql: &str,
        vars: Option<serde_json::Value>,
        namespace: &str,
    ) -> Result<(), memory_mcp::MemoryError> {
        self.inner.transaction_query(sql, vars, namespace).await
    }
    async fn apply_migrations(&self, namespace: &str) -> Result<(), memory_mcp::MemoryError> {
        self.inner.apply_migrations(namespace).await
    }
}

async fn store() -> RequestStoreClient {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open isolated store"),
    );
    db.apply_migrations("tenant")
        .await
        .expect("apply migrations");
    RequestStoreClient::new(db, "tenant")
}

#[tokio::test]
async fn same_owner_and_payload_reuses_the_reserved_request() {
    let store = store().await;
    let first = store
        .reserve_remember(
            "owner",
            "retry",
            &json!({"items":[{"content":"one", "origin":"user"}]}),
        )
        .await
        .expect("first reservation");
    let replay = store
        .reserve_remember(
            "owner",
            "retry",
            &json!({"items":[{"origin":"user", "content":"one"}]}),
        )
        .await
        .expect("replay");
    assert_eq!(first, replay);
}

#[tokio::test]
async fn same_key_with_changed_payload_is_rejected() {
    let store = store().await;
    store
        .reserve_remember("owner", "retry", &json!({"items":[{"content":"one"}]}))
        .await
        .expect("first reservation");
    let result = store
        .reserve_remember("owner", "retry", &json!({"items":[{"content":"two"}]}))
        .await;
    assert!(matches!(result, Err(memory_mcp::MemoryError::Conflict(_))));
}

#[tokio::test]
async fn different_owners_can_use_the_same_key_independently() {
    let store = store().await;
    let first = store
        .reserve_remember("owner-one", "retry", &json!({"items":[{"content":"one"}]}))
        .await
        .expect("first");
    let second = store
        .reserve_remember("owner-two", "retry", &json!({"items":[{"content":"one"}]}))
        .await
        .expect("second");
    assert_ne!(first, second);
}

#[tokio::test]
async fn concurrent_retries_resolve_to_one_request_identity() {
    let root = surrealdb::Surreal::new::<surrealdb::engine::local::Mem>(())
        .await
        .expect("open engine");
    let first = root.clone();
    first
        .use_ns("tenant")
        .use_db("memory")
        .await
        .expect("bind first");
    let second = root.clone();
    second
        .use_ns("tenant")
        .use_db("memory")
        .await
        .expect("bind second");
    let first = Arc::new(SurrealDbClient::from_prebound_mem(first, "tenant", "warn"));
    let second = Arc::new(SurrealDbClient::from_prebound_mem(second, "tenant", "warn"));
    first.apply_migrations("tenant").await.expect("migrate");
    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let first = RequestStoreClient::new(
        Arc::new(ConcurrentLookup {
            inner: first,
            barrier: barrier.clone(),
            first: std::sync::atomic::AtomicBool::new(false),
        }),
        "tenant",
    );
    let second = RequestStoreClient::new(
        Arc::new(ConcurrentLookup {
            inner: second,
            barrier,
            first: std::sync::atomic::AtomicBool::new(false),
        }),
        "tenant",
    );
    let payload = json!({"items": [{"content": "one"}]});
    let (first, second) = tokio::join!(
        first.reserve_remember("owner", "retry", &payload),
        second.reserve_remember("owner", "retry", &payload),
    );
    assert_eq!(first.expect("first"), second.expect("second"));
}

#[tokio::test]
async fn changing_item_order_under_one_key_conflicts() {
    let store = store().await;
    store
        .reserve_remember(
            "owner",
            "retry",
            &json!({"items": [{"content":"one"}, {"content":"two"}]}),
        )
        .await
        .expect("reserve");
    let changed = store
        .reserve_remember(
            "owner",
            "retry",
            &json!({"items": [{"content":"two"}, {"content":"one"}]}),
        )
        .await;
    assert!(matches!(changed, Err(memory_mcp::MemoryError::Conflict(_))));
}

#[tokio::test]
async fn retry_keys_are_isolated_by_surreal_namespace() {
    let root = surrealdb::Surreal::new::<surrealdb::engine::local::Mem>(())
        .await
        .expect("open engine");
    let a = root.clone();
    a.use_ns("tenant_a").use_db("memory").await.expect("bind a");
    let b = root.clone();
    b.use_ns("tenant_b").use_db("memory").await.expect("bind b");
    let a = Arc::new(SurrealDbClient::from_prebound_mem(a, "tenant_a", "warn"));
    let b = Arc::new(SurrealDbClient::from_prebound_mem(b, "tenant_b", "warn"));
    a.apply_migrations("tenant_a").await.expect("migrate a");
    b.apply_migrations("tenant_b").await.expect("migrate b");
    let a = RequestStoreClient::new(a, "tenant_a");
    let b = RequestStoreClient::new(b, "tenant_b");
    let first = a
        .reserve_remember("owner", "retry", &json!({"items": ["a"]}))
        .await
        .expect("reserve a");
    let second = b
        .reserve_remember("owner", "retry", &json!({"items": ["b"]}))
        .await
        .expect("reserve b");
    assert_ne!(first, second);
}

#[tokio::test]
async fn reserved_request_survives_surreal_kv_restart() {
    async fn open(path: &std::path::Path) -> Arc<SurrealDbClient> {
        let db = surrealdb::Surreal::new::<surrealdb::engine::local::SurrealKv>(
            path.to_string_lossy().to_string(),
        )
        .await
        .expect("open database");
        db.use_ns("tenant")
            .use_db("memory")
            .await
            .expect("bind database");
        let db = Arc::new(SurrealDbClient::from_prebound(db, "tenant", "warn"));
        db.apply_migrations("tenant").await.expect("migrate");
        db
    }
    let directory = tempfile::tempdir().expect("temporary database");
    let db = open(directory.path()).await;
    let store = RequestStoreClient::new(db.clone(), "tenant");
    let payload = json!({"items": [{"content": "original"}]});
    let first = store
        .reserve_remember("owner", "retry", &payload)
        .await
        .expect("reserve");
    drop(store);
    db.shutdown().await.expect("shutdown");
    drop(db);
    let reopened = open(directory.path()).await;
    let store = RequestStoreClient::new(reopened.clone(), "tenant");
    let replay = store
        .reserve_remember("owner", "retry", &payload)
        .await
        .expect("replay");
    assert_eq!(first, replay);
    drop(store);
    reopened
        .shutdown()
        .await
        .expect("shutdown reopened database");
}

#[tokio::test]
async fn request_key_without_unique_index_blocks_schema_readiness() {
    let db = SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
        .await
        .expect("open store");
    db.apply_migrations("tenant").await.expect("migrate");
    db.query(
        "REMOVE INDEX agent_request_key ON agent_request",
        None,
        "tenant",
    )
    .await
    .expect("remove uniqueness");
    let error = db
        .apply_migrations("tenant")
        .await
        .expect_err("missing uniqueness must block readiness");
    assert!(error.to_string().contains("agent_request_key"));
}
