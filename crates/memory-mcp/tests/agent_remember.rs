use std::sync::Arc;

use memory_mcp::memory::request_store::RequestStoreClient;
use memory_mcp::storage::{DbClient, EpisodeStoreClient, SurrealDbClient};
use serde_json::json;

struct ControlledRead {
    inner: Arc<SurrealDbClient>,
    barrier: Arc<tokio::sync::Barrier>,
    first: std::sync::atomic::AtomicBool,
    target: &'static str,
}

#[async_trait::async_trait]
impl DbClient for ControlledRead {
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
        if sql.starts_with(self.target)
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
    RequestStoreClient::new(request_database().await, "tenant")
}

async fn request_database() -> Arc<SurrealDbClient> {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open isolated store"),
    );
    db.apply_migrations("tenant")
        .await
        .expect("apply migrations");
    db
}

#[tokio::test]
async fn item_commits_an_accessible_source_dependency_with_its_receipt() {
    use memory_mcp::memory::episode_store::{AgentItemInput, SourceReferences};
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let base = json!({"episode_id":"episode:base", "source_type":"observation", "source_id":"base", "content":"base", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":["team"]});
    store
        .create_agent_observation("episode:base", "src_base", base)
        .await
        .expect("base source");
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember("owner", "retry", &json!({"items":[{"content":"derived"}]}))
        .await
        .expect("reserve request");
    let refs = vec!["src_base".to_owned(), "src_base".to_owned()];
    let allowed = vec!["team".to_owned()];
    store.create_agent_item(AgentItemInput { request_id:&request, item_index:0, record_id:"episode:derived", public_id:"src_derived", content:json!({"episode_id":"episode:derived", "source_type":"observation", "source_id":"derived", "content":"derived", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]}), references:SourceReferences { source_ids:&refs, allowed_tags:&allowed } }).await.expect("commit with dependency");
    let dependencies = db
        .query(
            "SELECT source_id, target_source_id FROM agent_source_dependency",
            None,
            "tenant",
        )
        .await
        .expect("read dependency");
    assert_eq!(
        dependencies,
        json!([{"source_id":"src_derived", "target_source_id":"src_base"}])
    );
}

#[tokio::test]
async fn missing_and_restricted_source_references_fail_identically_without_partial_writes() {
    use memory_mcp::memory::episode_store::{AgentItemInput, SourceReferences};
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    store.create_agent_observation("episode:secret", "src_secret", json!({"episode_id":"episode:secret", "source_type":"observation", "source_id":"secret", "content":"secret", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":["secret"]})).await.expect("restricted source");
    let requests = RequestStoreClient::new(db.clone(), "tenant");
    let missing_request = requests
        .reserve_remember("owner", "missing", &json!({"items":[{"content":"a"}]}))
        .await
        .expect("reserve missing");
    let denied_request = requests
        .reserve_remember("owner", "denied", &json!({"items":[{"content":"b"}]}))
        .await
        .expect("reserve denied");
    let missing_refs = vec!["src_missing".to_owned()];
    let denied_refs = vec!["src_secret".to_owned()];
    let missing = store.create_agent_item(AgentItemInput { request_id:&missing_request, item_index:0, record_id:"episode:missing", public_id:"src_new_missing", content:json!({"episode_id":"episode:missing", "source_type":"observation", "source_id":"missing", "content":"a", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]}), references:SourceReferences { source_ids:&missing_refs, allowed_tags:&[] } }).await.expect_err("missing reference");
    let denied = store.create_agent_item(AgentItemInput { request_id:&denied_request, item_index:0, record_id:"episode:denied", public_id:"src_new_denied", content:json!({"episode_id":"episode:denied", "source_type":"observation", "source_id":"denied", "content":"b", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]}), references:SourceReferences { source_ids:&denied_refs, allowed_tags:&[] } }).await.expect_err("restricted reference");
    assert_eq!(missing.to_string(), denied.to_string());
    assert!(
        db.select_one("episode:missing", "tenant")
            .await
            .expect("missing source")
            .is_none()
    );
    assert!(
        db.select_one("episode:denied", "tenant")
            .await
            .expect("denied source")
            .is_none()
    );
    assert_eq!(
        db.query("SELECT * FROM agent_source_dependency", None, "tenant")
            .await
            .expect("dependencies"),
        json!([])
    );
    assert_eq!(
        db.query("SELECT * FROM agent_request_item", None, "tenant")
            .await
            .expect("receipts"),
        json!([])
    );
    assert_eq!(
        db.query("SELECT * FROM event_projection_job", None, "tenant")
            .await
            .expect("jobs"),
        json!([])
    );
    assert_eq!(
        db.query(
            "SELECT VALUE revision FROM knowledge_revision",
            None,
            "tenant"
        )
        .await
        .expect("revisions"),
        json!([1])
    );
}

#[tokio::test]
async fn item_cannot_reference_the_source_being_created() {
    use memory_mcp::memory::episode_store::{AgentItemInput, SourceReferences};
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember("owner", "retry", &json!({"items":[{"content":"a"}]}))
        .await
        .expect("reserve request");
    let refs = vec!["src_self".to_owned()];
    let result = EpisodeStoreClient::new(db.clone(), "tenant").create_agent_item(AgentItemInput { request_id:&request, item_index:0, record_id:"episode:self", public_id:"src_self", content:json!({"episode_id":"episode:self", "source_type":"observation", "source_id":"self", "content":"a", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]}), references:SourceReferences { source_ids:&refs, allowed_tags:&[] } }).await;
    assert!(result.is_err());
    assert!(
        db.select_one("episode:self", "tenant")
            .await
            .expect("source lookup")
            .is_none()
    );
    assert_eq!(
        db.query("SELECT * FROM agent_request_item", None, "tenant")
            .await
            .expect("receipts"),
        json!([])
    );
}

#[tokio::test]
async fn reference_cannot_cross_the_bound_surreal_namespace() {
    use memory_mcp::memory::episode_store::{AgentItemInput, SourceReferences};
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
    EpisodeStoreClient::new(a, "tenant_a").create_agent_observation("episode:private", "src_private", json!({"episode_id":"episode:private", "source_type":"observation", "source_id":"private", "content":"private", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]})).await.expect("source in a");
    let request = RequestStoreClient::new(b.clone(), "tenant_b")
        .reserve_remember("owner", "retry", &json!({"items":[{"content":"b"}]}))
        .await
        .expect("reserve in b");
    let refs = vec!["src_private".to_owned()];
    let result = EpisodeStoreClient::new(b.clone(), "tenant_b").create_agent_item(AgentItemInput { request_id:&request, item_index:0, record_id:"episode:foreign", public_id:"src_foreign", content:json!({"episode_id":"episode:foreign", "source_type":"observation", "source_id":"foreign", "content":"b", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]}), references:SourceReferences { source_ids:&refs, allowed_tags:&[] } }).await;
    assert!(result.is_err());
    assert!(
        b.select_one("episode:foreign", "tenant_b")
            .await
            .expect("source lookup")
            .is_none()
    );
    assert_eq!(
        b.query("SELECT * FROM agent_source_dependency", None, "tenant_b")
            .await
            .expect("dependencies"),
        json!([])
    );
}

#[tokio::test]
async fn retired_mentions_create_no_jobs_even_after_replay() {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember(
            "owner",
            "retry",
            &json!({"items": [{"content":"original"}]}),
        )
        .await
        .expect("reserve request");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let content = json!({"episode_id":"episode:one", "source_type":"observation", "source_id":"one", "content":"original", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]});
    store
        .create_agent_observation_with_receipt(
            &request,
            0,
            "episode:one",
            "src_one",
            content.clone(),
        )
        .await
        .expect("commit");
    store
        .create_agent_observation_with_receipt(&request, 0, "episode:one", "src_one", content)
        .await
        .expect("replay");
    let jobs = db.query("SELECT episode_id, processing_version, status FROM event_projection_job WHERE episode_id = 'episode:one'", None, "tenant").await.expect("query jobs");
    assert_eq!(jobs, json!([]));
}

#[tokio::test]
async fn database_rejects_duplicate_enrichment_for_source_and_version() {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    db.query("CREATE event_projection_job:first SET job_id = 'first', episode_id = 'episode:one', processing_version = 1, status = 'awaiting_policy', attempts = 0, max_attempts = 5, origin_kind = 'unknown', created_at = '2026-01-01T00:00:00Z'", None, "tenant").await.expect("first job");
    let duplicate = db.query("CREATE event_projection_job:second SET job_id = 'second', episode_id = 'episode:one', processing_version = 1, status = 'awaiting_policy', attempts = 0, max_attempts = 5, origin_kind = 'unknown', created_at = '2026-01-01T00:00:00Z'", None, "tenant").await;
    assert!(duplicate.is_err());
}

#[tokio::test]
async fn migration_preserves_multiple_legacy_jobs_for_one_episode() {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    db.query("REMOVE INDEX event_projection_job_source_version ON event_projection_job; REMOVE FIELD processing_version ON event_projection_job; DEFINE FIELD OVERWRITE event_id ON event_projection_job TYPE string; DELETE script_migration:⟨065_agent_enrichment_job_surql⟩", None, "tenant").await.expect("restore old schema");
    db.query("CREATE event_projection_job:first SET job_id = 'first', event_id = 'first', episode_id = 'episode:one', status = 'pending', attempts = 0, max_attempts = 5, origin_kind = 'lifecycle_adapter', created_at = '2026-01-01T00:00:00Z'; CREATE event_projection_job:second SET job_id = 'second', event_id = 'second', episode_id = 'episode:one', status = 'pending', attempts = 0, max_attempts = 5, origin_kind = 'lifecycle_adapter', created_at = '2026-01-01T00:00:00Z'", None, "tenant").await.expect("seed old jobs");
    db.apply_migrations("tenant")
        .await
        .expect("upgrade old jobs");
    let jobs = db
        .query(
            "SELECT VALUE event_id FROM event_projection_job ORDER BY event_id",
            None,
            "tenant",
        )
        .await
        .expect("read old jobs");
    assert_eq!(jobs, json!(["first", "second"]));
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
        Arc::new(ControlledRead {
            inner: first,
            barrier: barrier.clone(),
            first: std::sync::atomic::AtomicBool::new(false),
            target: "SELECT request_id, payload_digest FROM agent_request",
        }),
        "tenant",
    );
    let second = RequestStoreClient::new(
        Arc::new(ControlledRead {
            inner: second,
            barrier,
            first: std::sync::atomic::AtomicBool::new(false),
            target: "SELECT request_id, payload_digest FROM agent_request",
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
    std::assert_matches!(changed, Err(memory_mcp::MemoryError::Conflict(_)));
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

async fn open_request_store(path: &std::path::Path) -> Arc<SurrealDbClient> {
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

#[derive(Default)]
struct TestAuthority {
    read_tags: Option<Vec<String>>,
    revoke_after_admission: bool,
    admitted: std::sync::atomic::AtomicBool,
}

#[async_trait::async_trait]
impl memory_mcp::memory::api::RememberAuthority for TestAuthority {
    fn reference_tags(&self) -> Option<&[String]> {
        self.read_tags.as_deref()
    }
    fn owner(&self) -> &str {
        "owner"
    }
    async fn authorize(&self) -> Result<(), memory_mcp::MemoryError> {
        if self.revoke_after_admission
            && self
                .admitted
                .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(memory_mcp::MemoryError::Auth(
                "write permission revoked".into(),
            ));
        }
        Ok(())
    }
}

#[tokio::test]
async fn replay_cannot_return_a_receipt_after_revocation() {
    use memory_mcp::memory::api::{RememberBatch, remember_batch};
    let db = request_database().await;
    let service =
        memory_mcp::service::MemoryService::new(db, "tenant".into(), "warn".into(), 50, 100)
            .expect("service");
    let command = RememberBatch {
        items: vec!["original".into()],
        idempotency_key: Some("retry".into()),
    };
    remember_batch(&service, &TestAuthority::default(), &command)
        .await
        .expect("store");
    let revoked = TestAuthority {
        revoke_after_admission: true,
        ..Default::default()
    };
    let replay = remember_batch(&service, &revoked, &command).await;
    std::assert_matches!(
        replay,
        Err(memory_mcp::MemoryError::Auth(_)),
        "revocation must withhold the stored outcome"
    );
}

#[tokio::test]
async fn revocation_stops_unfinished_positions() {
    use memory_mcp::memory::api::{RememberBatch, remember_batch};
    let db = request_database().await;
    let service = memory_mcp::service::MemoryService::new(
        db.clone(),
        "tenant".into(),
        "warn".into(),
        50,
        100,
    )
    .expect("service");
    let command = RememberBatch {
        items: vec!["original".into(), "next".into()],
        idempotency_key: Some("retry".into()),
    };
    let revoked = TestAuthority {
        revoke_after_admission: true,
        ..Default::default()
    };
    let result = remember_batch(&service, &revoked, &command).await;
    std::assert_matches!(result, Err(memory_mcp::MemoryError::Auth(_)));
    assert_eq!(
        db.query("SELECT VALUE content FROM episode", None, "tenant")
            .await
            .expect("read committed items"),
        json!(["original"])
    );
}

async fn reference_fixture() -> (Arc<SurrealDbClient>, memory_mcp::service::MemoryService) {
    let db = request_database().await;
    EpisodeStoreClient::new(db.clone(), "tenant")
        .create_agent_observation(
            "episode:base",
            "src_base",
            json!({
                "episode_id":"episode:base", "source_type":"observation", "source_id":"base",
                "content":"planned", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":["team"]
            }),
        )
        .await
        .expect("seed team observation");
    let service = memory_mcp::service::MemoryService::new(
        db.clone(),
        "tenant".into(),
        "warn".into(),
        50,
        100,
    )
    .expect("service");
    (db, service)
}

fn dependent_item(id: &str) -> memory_mcp::memory::api::RememberItem {
    memory_mcp::memory::api::RememberItem {
        based_on: Some(vec![id.into()]),
        .."follow-up".into()
    }
}

#[tokio::test]
async fn batch_source_links_are_committed_and_bound_to_the_retry_key() {
    use memory_mcp::memory::api::{RememberBatch, remember_batch};
    use memory_mcp::memory::episode_store::AgentItemOutcome::Stored;
    let (db, service) = reference_fixture().await;
    let authority = TestAuthority {
        read_tags: Some(vec!["team".into()]),
        ..Default::default()
    };
    let mut command = RememberBatch {
        items: vec![dependent_item("src_base")],
        idempotency_key: Some("retry".into()),
    };
    let results = remember_batch(&service, &authority, &command)
        .await
        .expect("store");
    let [Stored(id)] = results.as_slice() else {
        panic!("accessible dependency must be accepted")
    };
    let links = db
        .query(
            "SELECT source_id, target_source_id FROM agent_source_dependency",
            None,
            "tenant",
        )
        .await
        .expect("read links");
    assert_eq!(
        links,
        json!([{"source_id":id, "target_source_id":"src_base"}])
    );
    command.items[0] = dependent_item("src_other");
    let changed = remember_batch(&service, &authority, &command).await;
    std::assert_matches!(changed, Err(memory_mcp::MemoryError::Conflict(_)));
}

#[tokio::test]
async fn batch_source_refusals_are_indistinguishable_and_preserve_the_next_item() {
    use memory_mcp::memory::api::{RememberBatch, remember_batch};
    use memory_mcp::memory::episode_store::AgentItemOutcome::{Rejected, Stored};
    let (db, service) = reference_fixture().await;
    let authority = TestAuthority {
        read_tags: Some(vec![]),
        ..Default::default()
    };
    let command = RememberBatch {
        items: vec![
            dependent_item("src_base"),
            dependent_item("src_missing"),
            "independent".into(),
        ],
        idempotency_key: Some("retry".into()),
    };
    let results = remember_batch(&service, &authority, &command)
        .await
        .expect("item results");
    std::assert_matches!(
        results.as_slice(), [Rejected(a), Rejected(b), Stored(_)] if a == b && a.field.as_deref() == Some("based_on")
    );
    assert_eq!(
        db.query(
            "SELECT VALUE content FROM episode ORDER BY content",
            None,
            "tenant"
        )
        .await
        .expect("sources"),
        json!(["independent", "planned"])
    );
    assert_eq!(
        db.query("SELECT * FROM agent_source_dependency", None, "tenant")
            .await
            .expect("links"),
        json!([])
    );
    let granted = TestAuthority {
        read_tags: Some(vec!["team".into()]),
        ..Default::default()
    };
    assert_eq!(
        remember_batch(&service, &granted, &command)
            .await
            .expect("replay"),
        results
    );
}

#[tokio::test]
async fn batch_source_replay_hides_the_receipt_while_reference_access_is_lost() {
    use memory_mcp::memory::api::{RememberBatch, remember_batch};
    use memory_mcp::memory::episode_store::AgentItemOutcome::{Rejected, Stored};
    let (_, service) = reference_fixture().await;
    let granted = TestAuthority {
        read_tags: Some(vec!["team".into()]),
        ..Default::default()
    };
    let command = RememberBatch {
        items: vec![dependent_item("src_base")],
        idempotency_key: Some("retry".into()),
    };
    let original = remember_batch(&service, &granted, &command)
        .await
        .expect("store");
    std::assert_matches!(original.as_slice(), [Stored(_)]);
    let hidden = remember_batch(&service, &TestAuthority::default(), &command)
        .await
        .expect("safe refusal");
    std::assert_matches!(
        hidden.as_slice(), [Rejected(reason)] if reason.code == "reference_unavailable"
    );
    assert_eq!(
        remember_batch(&service, &granted, &command)
            .await
            .expect("restored access"),
        original
    );
}

#[tokio::test]
async fn batch_observation_time_rejects_only_the_invalid_position_and_preserves_the_instant() {
    use memory_mcp::memory::api::{
        PolicyTagVisibility, RememberBatch, RememberItem, recall_observation, remember_batch,
    };
    use memory_mcp::memory::episode_store::AgentItemOutcome::{Rejected, Stored};
    let db = request_database().await;
    let service = memory_mcp::service::MemoryService::new(
        db.clone(),
        "tenant".into(),
        "warn".into(),
        50,
        100,
    )
    .expect("service");
    let command = RememberBatch {
        items: vec![
            RememberItem {
                observed_at: Some("2025-02-29T10:00:00Z".into()),
                .."invalid".into()
            },
            RememberItem {
                observed_at: Some("2024-02-29T10:00:00+03:00".into()),
                .."dated".into()
            },
            "unknown".into(),
        ],
        idempotency_key: Some("retry".into()),
    };
    let results = remember_batch(&service, &TestAuthority::default(), &command)
        .await
        .expect("admit batch");
    let [Rejected(reason), Stored(dated), Stored(unknown)] = results.as_slice() else {
        panic!("only the invalid date must be refused")
    };
    assert_eq!(reason.code, "invalid_timestamp");
    assert_eq!(reason.field.as_deref(), Some("observed_at"));
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let visibility = PolicyTagVisibility::new(vec![]);
    let read = recall_observation(&store, &visibility, dated)
        .await
        .expect("lookup")
        .expect("dated");
    assert_eq!(
        read.observed_at,
        Some("2024-02-29T07:00:00Z".parse().expect("expected time"))
    );
    assert_eq!(
        recall_observation(&store, &visibility, unknown)
            .await
            .expect("lookup")
            .expect("undated")
            .observed_at,
        None
    );
    assert_eq!(
        db.query(
            "SELECT VALUE content FROM episode ORDER BY content",
            None,
            "tenant"
        )
        .await
        .expect("sources"),
        json!(["dated", "unknown"])
    );
}

#[tokio::test]
async fn fully_rejected_batch_binds_retry_key_until_a_fresh_key_is_used() {
    use memory_mcp::memory::api::{RememberBatch, RememberItem, remember_batch};
    use memory_mcp::memory::episode_store::AgentItemOutcome;

    let db = request_database().await;
    let service =
        memory_mcp::service::MemoryService::new(db, "tenant".into(), "warn".into(), 50, 100)
            .expect("service");
    let rejected = RememberBatch {
        items: vec![RememberItem {
            observed_at: Some("2026-12-24".into()),
            .."dated".into()
        }],
        idempotency_key: Some("facts-v1".into()),
    };
    let first = remember_batch(&service, &TestAuthority::default(), &rejected)
        .await
        .expect("admit batch");
    std::assert_matches!(
        first.as_slice(),
        [AgentItemOutcome::Rejected(reason)] if reason.code == "invalid_timestamp"
    );
    let corrected = RememberBatch {
        items: vec![RememberItem {
            observed_at: Some("2026-12-24T09:00:00Z".into()),
            .."dated".into()
        }],
        idempotency_key: Some("facts-v1".into()),
    };
    std::assert_matches!(
        remember_batch(&service, &TestAuthority::default(), &corrected).await,
        Err(memory_mcp::MemoryError::Conflict(_))
    );
    let fresh = RememberBatch {
        idempotency_key: Some("facts-v2".into()),
        ..corrected
    };
    let stored = remember_batch(&service, &TestAuthority::default(), &fresh)
        .await
        .expect("corrected retry with a fresh key");
    std::assert_matches!(stored.as_slice(), [AgentItemOutcome::Stored(_)]);
}

#[tokio::test]
async fn batch_attribution_keeps_agent_interpretation_out_of_source_evidence() {
    use memory_mcp::memory::api::{
        PolicyTagVisibility, RememberBatch, RememberItem, remember_batch, search_observations,
    };
    use memory_mcp::memory::episode_store::AgentItemOutcome::StoredWithWarning;
    let db = request_database().await;
    let service = memory_mcp::service::MemoryService::new(
        db.clone(),
        "tenant".into(),
        "warn".into(),
        50,
        100,
    )
    .expect("service");
    let command = RememberBatch {
        items: vec![RememberItem {
            interpretation: Some("Atlas deployed".into()),
            origin: Some("tool_observation".into()),
            source_ref: Some("ticket-42".into()),
            valid_from: Some("2027-01-01T00:00:00Z".into()),
            .."Atlas planned".into()
        }],
        idempotency_key: None,
    };
    let results = remember_batch(&service, &TestAuthority::default(), &command)
        .await
        .expect("admit batch");
    let [
        StoredWithWarning {
            source_id: id,
            warning: "ambiguous_valid_from",
        },
    ] = results.as_slice()
    else {
        panic!("source must be preserved")
    };
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let source = store
        .select_agent_observation(id)
        .await
        .expect("read")
        .expect("stored");
    assert_eq!(source["content"], "Atlas planned");
    assert_eq!(source["agent_interpretation"], "Atlas deployed");
    assert_eq!(source["declared_origin"], "tool_observation");
    assert_eq!(source["external_source_ref"], "ticket-42");
    assert!(source.get("t_ref").is_none());
    assert!(
        source["valid_from_hint"]
            .as_str()
            .expect("retained hint")
            .starts_with("2027-01-01T00:00:00")
    );
    let policy = PolicyTagVisibility::new(vec![]);
    let found = search_observations(&store, &policy, "planned", 5)
        .await
        .expect("source search")
        .items;
    std::assert_matches!(found.as_slice(), [item] if item.content == "Atlas planned");
    assert_eq!(
        json!(found[0].attribution)["interpretation_status"],
        "unverified"
    );
    assert!(
        search_observations(&store, &policy, "deployed", 5)
            .await
            .expect("interpretation search")
            .items
            .is_empty()
    );
    assert_eq!(
        db.query(
            "SELECT VALUE origin_kind FROM event_projection_job",
            None,
            "tenant"
        )
        .await
        .expect("job origin"),
        json!([])
    );
}

#[tokio::test]
async fn batch_attribution_refuses_unsafe_or_invalid_metadata_before_writing() {
    use memory_mcp::memory::api::{RememberBatch, RememberItem, remember_batch};
    use memory_mcp::memory::episode_store::AgentItemOutcome::Rejected;
    let db = request_database().await;
    let service = memory_mcp::service::MemoryService::new(
        db.clone(),
        "tenant".into(),
        "warn".into(),
        50,
        100,
    )
    .expect("service");
    let command = RememberBatch {
        items: vec![
            RememberItem {
                interpretation: Some("API_KEY=sensitive-lineage-canary".into()),
                .."first".into()
            },
            RememberItem {
                source_ref: Some("API_KEY=sensitive-lineage-canary".into()),
                .."second".into()
            },
            RememberItem {
                origin: Some("verified".into()),
                .."third".into()
            },
            RememberItem {
                valid_from: Some("yesterday".into()),
                .."fourth".into()
            },
        ],
        idempotency_key: None,
    };
    let results = remember_batch(&service, &TestAuthority::default(), &command)
        .await
        .expect("item results");
    let [Rejected(a), Rejected(b), Rejected(c), Rejected(d)] = results.as_slice() else {
        panic!("invalid annotations cannot enter memory")
    };
    assert_eq!(a.field.as_deref(), Some("interpretation"));
    assert_eq!(b.field.as_deref(), Some("source_ref"));
    assert_eq!(c.field.as_deref(), Some("origin"));
    assert_eq!(d.field.as_deref(), Some("valid_from"));
    assert_eq!(
        d.message,
        "Use an RFC 3339 instant with offset, for example 2026-12-24T09:00:00Z; a calendar date alone is rejected."
    );
    assert_eq!(
        db.query("SELECT VALUE id FROM episode", None, "tenant")
            .await
            .expect("read"),
        json!([])
    );
}

#[tokio::test]
async fn batch_attribution_preserves_both_values_without_deriving_authority_from_origin() {
    use memory_mcp::memory::api::{
        PolicyTagVisibility, RememberBatch, RememberItem, remember_batch, search_observations,
    };
    use memory_mcp::memory::episode_store::AgentItemOutcome::Stored;
    let db = request_database().await;
    let service = memory_mcp::service::MemoryService::new(
        db.clone(),
        "tenant".into(),
        "warn".into(),
        50,
        100,
    )
    .expect("service");
    let command = RememberBatch {
        items: vec![
            "Atlas listens on port 443".into(),
            RememberItem {
                origin: Some("user_statement".into()),
                .."Atlas listens on port 8443".into()
            },
        ],
        idempotency_key: None,
    };
    let results = remember_batch(&service, &TestAuthority::default(), &command)
        .await
        .expect("admit competing reports");
    let [Stored(first), Stored(second)] = results.as_slice() else {
        panic!("both observations must survive")
    };
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let found = search_observations(&store, &PolicyTagVisibility::new(vec![]), "Atlas", 5)
        .await
        .expect("search")
        .items;
    assert_eq!(found.len(), 2);
    assert!(
        found
            .iter()
            .any(|row| &row.source_id == first && row.content == "Atlas listens on port 443")
    );
    assert!(
        found
            .iter()
            .any(|row| &row.source_id == second && row.content == "Atlas listens on port 8443")
    );
    assert_eq!(
        db.query(
            "SELECT VALUE origin_kind FROM event_projection_job",
            None,
            "tenant"
        )
        .await
        .expect("job origins"),
        json!([])
    );
    assert_eq!(
        db.query("SELECT VALUE id FROM claim", None, "tenant")
            .await
            .expect("no inferred claims"),
        json!([])
    );
}

fn batch_payload() -> serde_json::Value {
    json!({"items":[{"content":"original"},{"content":"next"}]})
}

#[tokio::test]
async fn changing_one_byte_in_a_later_item_conflicts_with_the_reserved_batch() {
    let store = store().await;
    let payload = batch_payload();
    store
        .reserve_remember("owner", "retry", &payload)
        .await
        .expect("reserve");
    let mut changed = payload;
    changed["items"][1]["content"] = json!("Next");
    let result = store.reserve_remember("owner", "retry", &changed).await;
    std::assert_matches!(result, Err(memory_mcp::MemoryError::Conflict(_)));
}

#[tokio::test]
#[ignore = "spawned only by the process recovery test"]
async fn commit_item_zero_child() {
    let path = std::env::var_os("AGENT_REMEMBER_TEST_DIR").expect("isolated directory");
    let db = open_request_store(std::path::Path::new(&path)).await;
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember("owner", "retry", &batch_payload())
        .await
        .expect("reserve");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    store
        .create_agent_observation_with_receipt(
            &request,
            0,
            "episode:first",
            "src_first",
            json!({"episode_id":"episode:first", "source_type":"observation", "source_id":"first",
        "content":"original", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]}),
        )
        .await
        .expect("commit item zero");
    signal_and_wait_for_kill().await;
}

async fn signal_and_wait_for_kill() {
    std::fs::write(
        std::env::var_os("AGENT_REMEMBER_COMMIT_MARKER").expect("marker path"),
        b"committed",
    )
    .expect("signal parent");
    tokio::time::timeout(
        std::time::Duration::from_secs(90),
        std::future::pending::<()>(),
    )
    .await
    .expect("parent must terminate the child after commit");
}

async fn kill_after_signal(dir: &tempfile::TempDir, scenario: &str) -> Arc<SurrealDbClient> {
    let marker = dir.path().join("committed");
    let store_dir = dir.path().join("store");
    let mut child = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args(["--ignored", "--exact", scenario])
        .env("AGENT_REMEMBER_TEST_DIR", &store_dir)
        .env("AGENT_REMEMBER_COMMIT_MARKER", &marker)
        .spawn()
        .expect("start writer");
    let committed = tokio::time::timeout(std::time::Duration::from_mins(1), async {
        while !marker.exists() {
            if let Some(status) = child.try_wait().expect("poll writer") {
                panic!("premature exit: {status}");
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await;
    child.kill().expect("kill writer");
    child.wait().expect("reap writer");
    committed.expect("child must signal before deadline");
    open_request_store(&store_dir).await
}

#[tokio::test]
async fn recover_after_process_kill_at_item_zero() {
    let dir = tempfile::tempdir().expect("isolated directory");
    let db = kill_after_signal(&dir, "commit_item_zero_child").await;
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember("owner", "retry", &batch_payload())
        .await
        .expect("resume");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    assert_eq!(
        store
            .read_agent_item_outcome(&request, 1)
            .await
            .expect("unfinished"),
        None
    );
    let service = memory_mcp::service::MemoryService::new(
        db.clone(),
        "tenant".into(),
        "warn".into(),
        50,
        100,
    )
    .expect("service");
    let command = memory_mcp::memory::api::RememberBatch {
        items: vec!["original".into(), "next".into()],
        idempotency_key: Some("retry".into()),
    };
    let results =
        memory_mcp::memory::api::remember_batch(&service, &TestAuthority::default(), &command)
            .await
            .expect("resume automatically");
    use memory_mcp::memory::episode_store::AgentItemOutcome::Stored;
    std::assert_matches!(
        results.as_slice(), [Stored(first), Stored(next)] if first == "src_first" && next != first
    );
    assert_eq!(
        memory_mcp::memory::api::remember_batch(&service, &TestAuthority::default(), &command)
            .await
            .expect("replay"),
        results
    );
    assert_eq!(
        db.query(
            "SELECT VALUE revision FROM knowledge_revision ORDER BY revision",
            None,
            "tenant"
        )
        .await
        .expect("read revisions"),
        json!([1, 2])
    );
    db.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn reserved_request_survives_surreal_kv_restart() {
    let directory = tempfile::tempdir().expect("temporary database");
    let db = open_request_store(directory.path()).await;
    let store = RequestStoreClient::new(db.clone(), "tenant");
    let payload = json!({"items": [{"content": "original"}, {"content": "invalid"}]});
    let first = store
        .reserve_remember("owner", "retry", &payload)
        .await
        .expect("reserve");
    let source = EpisodeStoreClient::new(db.clone(), "tenant")
        .create_agent_observation_with_receipt(
            &first,
            0,
            "episode:first",
            "src_first",
            json!({
                "episode_id": "episode:first", "source_type": "observation", "source_id": "first",
                "content": "original", "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
            }),
        )
        .await
        .expect("commit item");
    let rejection = memory_mcp::memory::episode_store::ItemRejection {
        code: "invalid".into(),
        message: "Invalid item".into(),
        field: None,
    };
    EpisodeStoreClient::new(db.clone(), "tenant")
        .reject_agent_observation(&first, 1, rejection.clone())
        .await
        .expect("record rejection");
    drop(store);
    db.shutdown().await.expect("shutdown");
    drop(db);
    let reopened = open_request_store(directory.path()).await;
    let store = RequestStoreClient::new(reopened.clone(), "tenant");
    let replay = store
        .reserve_remember("owner", "retry", &payload)
        .await
        .expect("replay");
    assert_eq!(first, replay);
    let replayed_source = EpisodeStoreClient::new(reopened.clone(), "tenant")
        .create_agent_observation_with_receipt(
            &replay,
            0,
            "episode:second",
            "src_second",
            json!({
                "episode_id": "episode:second", "source_type": "observation", "source_id": "second",
                "content": "original", "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
            }),
        )
        .await
        .expect("replay item after reopen");
    assert_eq!(source, replayed_source);
    let jobs = reopened
        .query(
            "SELECT episode_id, processing_version, status FROM event_projection_job",
            None,
            "tenant",
        )
        .await
        .expect("read jobs after restart");
    assert_eq!(jobs, json!([]));
    assert_eq!(
        EpisodeStoreClient::new(reopened.clone(), "tenant")
            .read_agent_item_outcome(&replay, 1)
            .await
            .expect("replay rejected item"),
        Some(memory_mcp::memory::episode_store::AgentItemOutcome::Rejected(rejection)),
    );
    let revisions = reopened
        .query(
            "SELECT VALUE revision FROM knowledge_revision",
            None,
            "tenant",
        )
        .await
        .expect("read revisions");
    assert_eq!(revisions, json!([1]));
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

#[tokio::test]
async fn committed_item_replay_returns_original_source_without_duplicate_revision() {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let requests = RequestStoreClient::new(db.clone(), "tenant");
    let request = requests
        .reserve_remember(
            "owner",
            "retry",
            &json!({"items": [{"content": "original"}]}),
        )
        .await
        .expect("reserve request");
    let sources = EpisodeStoreClient::new(db.clone(), "tenant");
    let first = sources
        .create_agent_observation_with_receipt(
            &request,
            0,
            "episode:first",
            "src_first",
            json!({
                "episode_id": "episode:first", "source_type": "observation", "source_id": "first",
                "content": "original", "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
            }),
        )
        .await
        .expect("commit first item");
    let replay = sources
        .create_agent_observation_with_receipt(
            &request,
            0,
            "episode:second",
            "src_second",
            json!({
                "episode_id": "episode:second", "source_type": "observation", "source_id": "second",
                "content": "original", "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
            }),
        )
        .await
        .expect("replay item");
    assert_eq!(
        first,
        memory_mcp::memory::episode_store::AgentItemOutcome::Stored("src_first".into())
    );
    assert_eq!(replay, first);
    let revisions = db
        .query(
            "SELECT VALUE revision FROM knowledge_revision",
            None,
            "tenant",
        )
        .await
        .expect("read revisions");
    assert_eq!(revisions, json!([1]));
    assert!(
        db.select_one("episode:second", "tenant")
            .await
            .expect("query duplicate")
            .is_none()
    );
}

#[tokio::test]
async fn receipt_failure_rolls_back_source_identity_and_revision() {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember(
            "owner",
            "retry",
            &json!({"items": [{"content":"original"}]}),
        )
        .await
        .expect("reserve request");
    db.query("DEFINE FIELD OVERWRITE source_id ON agent_request_item TYPE option<string> ASSERT $value != 'src_broken'", None, "tenant")
        .await.expect("inject receipt refusal");
    let result = EpisodeStoreClient::new(db.clone(), "tenant")
        .create_agent_observation_with_receipt(
            &request,
            0,
            "episode:broken",
            "src_broken",
            json!({
                "episode_id": "episode:broken", "source_type": "observation", "source_id": "broken",
                "content": "original", "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
            }),
        )
        .await;
    assert!(result.is_err());
    assert!(
        db.select_one("episode:broken", "tenant")
            .await
            .expect("read source")
            .is_none()
    );
    let mappings = db
        .query("SELECT * FROM agent_source_identity", None, "tenant")
        .await
        .expect("read mappings");
    let receipts = db
        .query("SELECT * FROM agent_request_item", None, "tenant")
        .await
        .expect("read receipts");
    let revisions = db
        .query("SELECT * FROM knowledge_revision", None, "tenant")
        .await
        .expect("read revisions");
    assert_eq!(mappings, json!([]));
    assert_eq!(receipts, json!([]));
    assert_eq!(revisions, json!([]));
}

#[tokio::test]
async fn item_cannot_commit_without_a_reserved_request() {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let result = EpisodeStoreClient::new(db.clone(), "tenant")
        .create_agent_observation_with_receipt("req_missing", 0, "episode:missing", "src_missing", json!({
            "episode_id": "episode:missing", "source_type": "observation", "source_id": "missing",
            "content": "original", "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []
        })).await;
    assert!(result.is_err());
    assert!(
        db.select_one("episode:missing", "tenant")
            .await
            .expect("read source")
            .is_none()
    );
    let revisions = db
        .query("SELECT * FROM knowledge_revision", None, "tenant")
        .await
        .expect("read revisions");
    assert_eq!(revisions, json!([]));
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn http_item_replay_emits_one_event_with_one_receipt() {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    db.query(
        include_str!("../migrations/042_tenant_change_event.surql"),
        None,
        "tenant",
    )
    .await
    .expect("install outbox");
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember(
            "owner",
            "retry",
            &json!({"items": [{"content":"original"}]}),
        )
        .await
        .expect("reserve");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let content = |episode: &str| {
        json!({"episode_id": episode, "source_type":"observation", "source_id":episode,
        "content":"original", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]})
    };
    let first = store
        .create_agent_observation_with_receipt_and_event(
            &request,
            0,
            "episode:first",
            "src_first",
            content("episode:first"),
            "ui://memory/apps/ingestion_review",
        )
        .await
        .expect("commit");
    let replay = store
        .create_agent_observation_with_receipt_and_event(
            &request,
            0,
            "episode:second",
            "src_second",
            content("episode:second"),
            "ui://memory/apps/ingestion_review",
        )
        .await
        .expect("replay");
    assert_eq!(first, replay);
    let events = db
        .query(
            "SELECT VALUE change_kind FROM tenant_change_event",
            None,
            "tenant",
        )
        .await
        .expect("read events");
    let revisions = db
        .query(
            "SELECT VALUE revision FROM knowledge_revision",
            None,
            "tenant",
        )
        .await
        .expect("read revisions");
    let held = db
        .query(
            "SELECT VALUE status FROM event_projection_job",
            None,
            "tenant",
        )
        .await
        .expect("HTTP job");
    assert_eq!(held, json!([]));
    assert_eq!(events, json!(["episode_created"]));
    assert_eq!(revisions, json!([1]));
}

#[tokio::test]
async fn concurrent_item_attempts_commit_one_source_and_receipt() {
    let root = surrealdb::Surreal::new::<surrealdb::engine::local::Mem>(())
        .await
        .expect("open engine");
    let a = root.clone();
    a.use_ns("tenant").use_db("memory").await.expect("bind a");
    let b = root.clone();
    b.use_ns("tenant").use_db("memory").await.expect("bind b");
    let a = Arc::new(SurrealDbClient::from_prebound_mem(a, "tenant", "warn"));
    let b = Arc::new(SurrealDbClient::from_prebound_mem(b, "tenant", "warn"));
    a.apply_migrations("tenant").await.expect("migrate");
    let request = RequestStoreClient::new(a.clone(), "tenant")
        .reserve_remember(
            "owner",
            "retry",
            &json!({"items": [{"content":"original"}]}),
        )
        .await
        .expect("reserve");
    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let first = EpisodeStoreClient::new(
        Arc::new(ControlledRead {
            inner: a.clone(),
            barrier: barrier.clone(),
            first: std::sync::atomic::AtomicBool::new(false),
            target: "SELECT source_id, rejection_code",
        }),
        "tenant",
    );
    let second = EpisodeStoreClient::new(
        Arc::new(ControlledRead {
            inner: b,
            barrier,
            first: std::sync::atomic::AtomicBool::new(false),
            target: "SELECT source_id, rejection_code",
        }),
        "tenant",
    );
    let content = |episode: &str| json!({"episode_id": episode, "source_type": "observation", "source_id": episode, "content": "original", "t_ingested": "2026-01-01T00:00:00Z", "policy_tags": []});
    let (a_result, b_result) = tokio::join!(
        first.create_agent_observation_with_receipt(
            &request,
            0,
            "episode:first",
            "src_first",
            content("episode:first")
        ),
        second.create_agent_observation_with_receipt(
            &request,
            0,
            "episode:second",
            "src_second",
            content("episode:second")
        ),
    );
    assert_eq!(
        a_result.expect("first attempt"),
        b_result.expect("second attempt")
    );
    let revisions = a
        .query(
            "SELECT VALUE revision FROM knowledge_revision",
            None,
            "tenant",
        )
        .await
        .expect("read revisions");
    let receipts = a
        .query("SELECT * FROM agent_request_item", None, "tenant")
        .await
        .expect("read receipts");
    assert_eq!(revisions, json!([1]));
    assert_eq!(receipts.as_array().expect("receipts").len(), 1);
    let jobs = a
        .query(
            "SELECT VALUE processing_version FROM event_projection_job",
            None,
            "tenant",
        )
        .await
        .expect("read jobs");
    assert_eq!(jobs, json!([]));
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn http_outbox_failure_rolls_back_source_dependencies() {
    use memory_mcp::memory::episode_store::{AgentItemInput, SourceReferences};
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    db.query(
        include_str!("../migrations/042_tenant_change_event.surql"),
        None,
        "tenant",
    )
    .await
    .expect("install outbox");
    db.query("DEFINE FIELD OVERWRITE change_kind ON tenant_change_event TYPE string ASSERT $value != 'episode_created'", None, "tenant").await.expect("inject outbox failure");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    store.create_agent_observation("episode:base", "src_base", json!({"episode_id":"episode:base", "source_type":"observation", "source_id":"base", "content":"base", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]})).await.expect("base source");
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember("owner", "retry", &json!({"items":[{"content":"a"}]}))
        .await
        .expect("reserve request");
    let refs = vec!["src_base".to_owned()];
    let result = store.create_agent_item_with_event(AgentItemInput { request_id:&request, item_index:0, record_id:"episode:new", public_id:"src_new", content:json!({"episode_id":"episode:new", "source_type":"observation", "source_id":"new", "content":"a", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]}), references:SourceReferences { source_ids:&refs, allowed_tags:&[] } }, "ui://memory/apps/ingestion_review").await;
    assert!(result.is_err());
    assert!(
        db.select_one("episode:new", "tenant")
            .await
            .expect("source lookup")
            .is_none()
    );
    assert_eq!(
        db.query("SELECT * FROM agent_source_dependency", None, "tenant")
            .await
            .expect("dependencies"),
        json!([])
    );
    assert_eq!(
        db.query("SELECT * FROM agent_request_item", None, "tenant")
            .await
            .expect("receipts"),
        json!([])
    );
    assert_eq!(
        db.query("SELECT * FROM tenant_change_event", None, "tenant")
            .await
            .expect("outbox"),
        json!([])
    );
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn http_receipt_failure_does_not_publish_an_outbox_event() {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    db.query(
        include_str!("../migrations/042_tenant_change_event.surql"),
        None,
        "tenant",
    )
    .await
    .expect("install outbox");
    db.query("DEFINE FIELD OVERWRITE source_id ON agent_request_item TYPE option<string> ASSERT $value != 'src_broken'", None, "tenant").await.expect("inject failure");
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember("owner", "retry", &json!({"items":[{"content":"original"}]}))
        .await
        .expect("reserve request");
    let result = EpisodeStoreClient::new(db.clone(), "tenant").create_agent_observation_with_receipt_and_event(&request, 0, "episode:broken", "src_broken", json!({"episode_id":"episode:broken", "source_type":"observation", "source_id":"broken", "content":"original", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]}), "ui://memory/apps/ingestion_review").await;
    assert!(result.is_err());
    assert!(
        db.select_one("episode:broken", "tenant")
            .await
            .expect("source lookup")
            .is_none()
    );
    assert_eq!(
        db.query("SELECT * FROM tenant_change_event", None, "tenant")
            .await
            .expect("outbox"),
        json!([])
    );
    assert_eq!(
        db.query("SELECT * FROM agent_request_item", None, "tenant")
            .await
            .expect("receipts"),
        json!([])
    );
}

#[cfg(feature = "streamable-http")]
#[tokio::test]
async fn http_event_failure_rolls_back_source_and_receipt() {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    db.query(
        include_str!("../migrations/042_tenant_change_event.surql"),
        None,
        "tenant",
    )
    .await
    .expect("install outbox");
    db.query("DEFINE FIELD OVERWRITE change_kind ON tenant_change_event TYPE string ASSERT $value != 'episode_created'", None, "tenant").await.expect("inject event refusal");
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember(
            "owner",
            "retry",
            &json!({"items": [{"content":"original"}]}),
        )
        .await
        .expect("reserve");
    let result = EpisodeStoreClient::new(db.clone(), "tenant").create_agent_observation_with_receipt_and_event(&request, 0, "episode:broken", "src_broken", json!({
        "episode_id":"episode:broken", "source_type":"observation", "source_id":"broken", "content":"original", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]
    }), "ui://memory/apps/ingestion_review").await;
    assert!(result.is_err());
    assert!(
        db.select_one("episode:broken", "tenant")
            .await
            .expect("read source")
            .is_none()
    );
    assert_eq!(
        db.query("SELECT * FROM event_projection_job", None, "tenant")
            .await
            .expect("read jobs"),
        json!([])
    );
    for table in [
        "agent_source_identity",
        "agent_request_item",
        "knowledge_revision",
        "tenant_change_event",
    ] {
        assert_eq!(
            db.query(&format!("SELECT * FROM {table}"), None, "tenant")
                .await
                .expect("read rolled back records"),
            json!([]),
            "{table}"
        );
    }
}

#[tokio::test]
async fn unkeyed_requests_always_reserve_independent_identities() {
    let store = store().await;
    let payload = json!({"items": [{"content":"identical"}]});
    let first = store
        .reserve_fresh_remember("owner", &payload)
        .await
        .expect("first request");
    let second = store
        .reserve_fresh_remember("owner", &payload)
        .await
        .expect("second request");
    assert_ne!(first, second);
}

#[tokio::test]
async fn supplied_key_cannot_collide_with_an_unkeyed_operation() {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let store = RequestStoreClient::new(db.clone(), "tenant");
    let payload = json!({"items": [{"content":"identical"}]});
    let fresh = store
        .reserve_fresh_remember("owner", &payload)
        .await
        .expect("fresh request");
    let rows = db
        .query(
            "SELECT retry_key FROM agent_request WHERE request_id = $id",
            Some(json!({"id": fresh})),
            "tenant",
        )
        .await
        .expect("inspect generated key");
    let generated = rows[0]["retry_key"].as_str().expect("generated key");
    let keyed = store
        .reserve_remember("owner", generated, &payload)
        .await
        .expect("keyed request");
    assert_ne!(fresh, keyed);
}

#[tokio::test]
async fn rejected_item_replay_preserves_the_original_reason_without_a_source() {
    use memory_mcp::memory::episode_store::{AgentItemOutcome, ItemRejection};

    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember("owner", "batch", &json!({"items": [{"observed_at":"bad"}]}))
        .await
        .expect("reserve");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let original = ItemRejection {
        code: "invalid_timestamp".into(),
        message: "Use an RFC 3339 instant with offset, for example 2026-12-24T09:00:00Z; a calendar date alone is rejected.".into(),
        field: Some("observed_at".into()),
    };
    let first = store
        .reject_agent_observation(&request, 0, original.clone())
        .await
        .expect("record rejection");
    let replay = store
        .reject_agent_observation(
            &request,
            0,
            ItemRejection {
                code: "different".into(),
                message: "different".into(),
                field: None,
            },
        )
        .await
        .expect("replay");
    assert_eq!(first, AgentItemOutcome::Rejected(original));
    assert_eq!(replay, first);
    assert_eq!(
        db.query("SELECT * FROM episode", None, "tenant")
            .await
            .expect("sources"),
        json!([])
    );
    assert_eq!(
        db.query("SELECT * FROM knowledge_revision", None, "tenant")
            .await
            .expect("revisions"),
        json!([])
    );
}

#[tokio::test]
async fn rejected_position_cannot_later_create_a_source() {
    use memory_mcp::memory::episode_store::{AgentItemOutcome, ItemRejection};
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember("owner", "batch", &json!({"items": ["bad"]}))
        .await
        .expect("reserve");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    store
        .reject_agent_observation(
            &request,
            0,
            ItemRejection {
                code: "invalid".into(),
                message: "Invalid item".into(),
                field: None,
            },
        )
        .await
        .expect("reject");
    let result = store.create_agent_observation_with_receipt(&request, 0, "episode:late", "src_late", json!({
        "episode_id":"episode:late", "source_type":"observation", "source_id":"late", "content":"late", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]
    })).await;
    std::assert_matches!(result, Ok(AgentItemOutcome::Rejected(_)));
    assert!(
        db.select_one("episode:late", "tenant")
            .await
            .expect("source lookup")
            .is_none()
    );
}

#[tokio::test]
async fn existing_stored_position_wins_over_a_later_rejection() {
    use memory_mcp::memory::episode_store::{AgentItemOutcome, ItemRejection};
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember("owner", "batch", &json!({"items": ["valid"]}))
        .await
        .expect("reserve");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    store.create_agent_observation_with_receipt(&request, 0, "episode:valid", "src_valid", json!({
        "episode_id":"episode:valid", "source_type":"observation", "source_id":"valid", "content":"valid", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]
    })).await.expect("commit");
    let outcome = store
        .reject_agent_observation(
            &request,
            0,
            ItemRejection {
                code: "invalid".into(),
                message: "Invalid item".into(),
                field: None,
            },
        )
        .await
        .expect("replay");
    assert_eq!(outcome, AgentItemOutcome::Stored("src_valid".into()));
}

#[tokio::test]
async fn rejection_cannot_be_recorded_for_an_unreserved_request() {
    use memory_mcp::memory::episode_store::ItemRejection;
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let result = EpisodeStoreClient::new(db.clone(), "tenant")
        .reject_agent_observation(
            "req_missing",
            0,
            ItemRejection {
                code: "invalid".into(),
                message: "Invalid item".into(),
                field: None,
            },
        )
        .await;
    assert!(result.is_err());
    assert_eq!(
        db.query("SELECT * FROM agent_request_item", None, "tenant")
            .await
            .expect("receipts"),
        json!([])
    );
}

#[tokio::test]
async fn upgrading_legacy_receipts_preserves_stored_source_outcome() {
    use memory_mcp::memory::episode_store::AgentItemOutcome;
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember("owner", "batch", &json!({"items": ["valid"]}))
        .await
        .expect("reserve");
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    store.create_agent_observation_with_receipt(&request, 0, "episode:valid", "src_valid", json!({
        "episode_id":"episode:valid", "source_type":"observation", "source_id":"valid", "content":"valid", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]
    })).await.expect("commit original");
    db.query("REMOVE TABLE agent_request_item; DELETE script_migration:⟨063_agent_request_outcomes_surql⟩", None, "tenant").await.expect("rewind receipt schema");
    db.query(
        include_str!("../migrations/062_agent_request_item.surql"),
        None,
        "tenant",
    )
    .await
    .expect("restore old schema");
    db.query("CREATE agent_request_item SET request_id = $request, item_index = 0, source_id = 'src_valid'", Some(json!({"request":request})), "tenant").await.expect("insert old receipt");
    db.apply_migrations("tenant").await.expect("upgrade");
    db.apply_migrations("tenant").await.expect("repeat upgrade");
    assert_eq!(
        store
            .read_agent_item_outcome(&request, 0)
            .await
            .expect("read outcome"),
        Some(AgentItemOutcome::Stored("src_valid".into()))
    );
}

#[tokio::test]
async fn concurrent_rejection_and_storage_have_one_terminal_outcome() {
    use memory_mcp::memory::episode_store::{AgentItemOutcome, ItemRejection};
    let db = Arc::new(
        SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
            .await
            .expect("open store"),
    );
    db.apply_migrations("tenant").await.expect("migrate");
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember("owner", "batch", &json!({"items": ["item"]}))
        .await
        .expect("reserve");
    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let wrap = || {
        Arc::new(ControlledRead {
            inner: db.clone(),
            barrier: barrier.clone(),
            first: std::sync::atomic::AtomicBool::new(false),
            target: "SELECT source_id, rejection_code",
        })
    };
    let first = EpisodeStoreClient::new(wrap(), "tenant");
    let second = EpisodeStoreClient::new(wrap(), "tenant");
    let (stored, rejected) = tokio::join!(
        first.create_agent_observation_with_receipt(&request, 0, "episode:race", "src_race", json!({"episode_id":"episode:race", "source_type":"observation", "source_id":"race", "content":"race", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]})),
        second.reject_agent_observation(&request, 0, ItemRejection { code: "invalid".into(), message: "Invalid item".into(), field: None })
    );
    let outcome = EpisodeStoreClient::new(db.clone(), "tenant")
        .read_agent_item_outcome(&request, 0)
        .await
        .expect("read")
        .expect("outcome");
    assert_eq!(rejected.expect("resolved rejection attempt"), outcome);
    assert_eq!(stored.expect("resolved storage attempt"), outcome);
    if let AgentItemOutcome::Rejected(_) = outcome {
        assert!(
            db.select_one("episode:race", "tenant")
                .await
                .expect("read source")
                .is_none()
        );
    }
    let receipts = db
        .query("SELECT * FROM agent_request_item", None, "tenant")
        .await
        .expect("receipts");
    assert_eq!(receipts.as_array().expect("rows").len(), 1);
}

#[tokio::test]
async fn missing_rejection_field_blocks_schema_readiness() {
    let db = SurrealDbClient::connect_in_memory("agent_request", "tenant", "warn")
        .await
        .expect("open store");
    db.apply_migrations("tenant").await.expect("migrate");
    db.query(
        "REMOVE FIELD rejection_code ON agent_request_item",
        None,
        "tenant",
    )
    .await
    .expect("damage schema");
    let error = db
        .apply_migrations("tenant")
        .await
        .expect_err("missing outcome field must block readiness");
    assert!(error.to_string().contains("rejection_code"));
}

#[tokio::test]
async fn retired_mentions_legacy_state_does_not_affect_visibility() {
    use memory_mcp::memory::api::{PolicyTagVisibility, recall_observation};
    let dir = tempfile::tempdir().expect("directory");
    let db = open_request_store(dir.path()).await;
    let store = EpisodeStoreClient::new(db.clone(), "tenant");
    let request = RequestStoreClient::new(db.clone(), "tenant")
        .reserve_remember("owner", "private", &batch_payload())
        .await
        .expect("reserve");
    store.create_agent_observation_with_receipt(&request, 0, "episode:secret", "src_secret",
        json!({"episode_id":"episode:secret", "source_type":"observation", "source_id":"secret",
               "content":"original", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":["private"]}))
        .await.expect("restricted source");
    db.query(
        "CREATE event_projection_job:old SET job_id='old',episode_id='episode:secret',processing_version=1,status='completed',origin_kind='unknown',created_at='2026-01-01T00:00:00Z'",
        None,
        "tenant",
    )
    .await
    .expect("seed legacy job");
    let denied = PolicyTagVisibility::new(vec![]);
    let allowed = PolicyTagVisibility::new(vec!["private".into()]);
    assert!(
        recall_observation(&store, &allowed, "src_secret")
            .await
            .expect("read")
            .is_some()
    );
    assert_eq!(
        recall_observation(&store, &denied, "src_secret")
            .await
            .expect("hidden"),
        None
    );
    db.shutdown().await.expect("close");
}

async fn retained_lease() -> memory_mcp::storage::AgentMemoryStore {
    let db = request_database().await;
    db.query("CREATE event_projection_job:first SET job_id = 'first', episode_id = 'episode:first', processing_version = 1, status = 'leased', lease_owner = 'owner', lease_expires_at = '2026-01-01T00:01:00Z', origin_kind = 'unknown', created_at = '2026-01-01T00:00:00Z'", None, "tenant").await.expect("leased source job");
    memory_mcp::storage::AgentMemoryStore::new(db, "tenant")
}

#[tokio::test]
async fn retired_mentions_cannot_be_renewed_by_previous_owner() {
    let queue = retained_lease().await;
    assert!(
        !queue
            .renew_projection_job(
                "first",
                "owner",
                "2026-01-01T00:00:01Z",
                "2026-01-01T00:02:00Z"
            )
            .await
            .expect("renew")
    );
}

#[tokio::test]
async fn retired_mentions_cannot_be_requeued_by_previous_owner() {
    let queue = retained_lease().await;
    assert!(
        !queue
            .fail_projection_job("first", "owner", "2026-01-01T00:00:01Z", "stale")
            .await
            .expect("fail")
    );
}

#[tokio::test]
async fn retired_mentions_cannot_be_completed_as_events() {
    let queue = retained_lease().await;
    assert!(
        !queue
            .complete_projection_job("first", "owner", "2026-01-01T00:00:01Z")
            .await
            .expect("conditional completion")
    );
}

#[tokio::test]
async fn retired_mentions_cannot_starve_event_queue_or_be_claimed() {
    let db = request_database().await;
    db.query("CREATE event_projection_job:old SET job_id='old', episode_id='episode:old', processing_version=1, status='leased',lease_owner='old',lease_expires_at='2026-01-01T00:00:01Z',origin_kind='unknown',created_at='2026-01-01T00:00:00Z';
    CREATE event_projection_job:pending SET job_id='pending', episode_id='episode:pending', processing_version=1, status='pending',origin_kind='unknown',created_at='2026-01-01T00:00:00Z';
    CREATE event_projection_job:live SET job_id='live',event_id='live',episode_id='episode:live',status='pending',origin_kind='lifecycle_adapter',created_at='2026-01-01T00:00:00Z'",None,"tenant").await.expect("mixed queue");
    let queue = memory_mcp::storage::AgentMemoryStore::new(db, "tenant");
    let now = "2026-01-01T00:00:02Z";
    let jobs = queue.load_pending_jobs(now, 1).await.expect("queue");
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].job_id, "live");
    assert_eq!(
        queue
            .load_pending_jobs(now, 50)
            .await
            .expect("unfiltered batch")
            .len(),
        1
    );
    assert!(
        !queue
            .claim_projection_job("old", "worker", now, "2026-01-01T00:01:00Z")
            .await
            .expect("expired lease")
    );
    assert!(
        !queue
            .claim_projection_job("pending", "worker", now, "2026-01-01T00:01:00Z")
            .await
            .expect("pending")
    );
}

struct InterruptedTask {
    task: &'static str,
    remaining: std::sync::atomic::AtomicUsize,
}
#[async_trait::async_trait]
impl memory_mcp::memory::api::RememberAuthority for InterruptedTask {
    fn owner(&self) -> &str {
        "owner"
    }
    fn task_id(&self) -> Option<&str> {
        Some(self.task)
    }
    fn cancellation_requested(&self) -> bool {
        self.remaining
            .try_update(
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
                |n| n.checked_sub(1),
            )
            .is_err()
    }
    async fn authorize(&self) -> Result<(), memory_mcp::MemoryError> {
        Ok(())
    }
}

#[tokio::test]
async fn cancelled_task_replay_recovers_only_committed_positions() {
    use memory_mcp::memory::api::{RememberBatch, remember_batch};
    use memory_mcp::memory::episode_store::AgentItemOutcome::{Stored, Unfinished};
    let db = request_database().await;
    let service = memory_mcp::service::MemoryService::new(
        db.clone(),
        "tenant".into(),
        "warn".into(),
        50,
        100,
    )
    .expect("service");
    let batch = RememberBatch {
        items: vec!["first".into(), "second".into()],
        idempotency_key: None,
    };
    let task = InterruptedTask {
        task: "operation-A",
        remaining: 1.into(),
    };
    let first = remember_batch(&service, &task, &batch)
        .await
        .expect("partial");
    std::assert_matches!(first.as_slice(), [Stored(_), Unfinished]);
    let replay = remember_batch(&service, &task, &batch)
        .await
        .expect("recover");
    assert_eq!(replay, first);
    assert_eq!(
        db.query(
            "SELECT VALUE item_index FROM agent_request_item",
            None,
            "tenant"
        )
        .await
        .expect("ledger"),
        json!([0])
    );
    let independent = InterruptedTask {
        task: "operation-B",
        remaining: 2.into(),
    };
    let next = remember_batch(&service, &independent, &batch)
        .await
        .expect("independent");
    assert_ne!(next[0], first[0]);
}

#[cfg(all(feature = "streamable-http", feature = "test-fixtures"))]
mod durable_remember {
    use super::*;
    use memory_mcp::http::tasks::{
        state::{TaskHandle, TaskStore},
        worker::DurableTaskStore,
    };
    use memory_mcp::memory::api::{RememberAuthority, RememberBatch, remember_batch};
    use memory_mcp::storage::BoundDbClient;

    struct Worker(TaskHandle);
    #[async_trait::async_trait]
    impl RememberAuthority for Worker {
        fn owner(&self) -> &str {
            "owner"
        }
        fn lease(&self) -> Option<memory_mcp::memory::api::RememberLease<'_>> {
            Some(memory_mcp::memory::api::RememberLease {
                task_id: &self.0.task_id,
                tenant_id: &self.0.tenant_id,
                worker: &self.0.lease_owner,
                generation: self.0.lease_generation,
                actor: self.owner(),
            })
        }
        async fn authorize(&self) -> Result<(), memory_mcp::MemoryError> {
            Ok(())
        }
    }

    async fn reclaimed(content: &str) {
        let db = request_database().await;
        let bound = Arc::new(BoundDbClient::new(db.clone(), "tenant"));
        memory_mcp::http::tasks::DurableTaskTestDriver::new(bound.clone(), "tenant".into())
            .apply_migrations_for_test("tenant")
            .await
            .unwrap();
        let queue = DurableTaskStore::new(bound, "tenant".into());
        queue
            .enqueue("remember", "operation", json!({"owner":"owner"}))
            .await
            .unwrap();
        let stale = Worker(queue.claim_next_due("worker").await.unwrap().unwrap());
        queue.force_requeue_all_for_test().await.unwrap();
        let current = Worker(queue.claim_next_due("worker").await.unwrap().unwrap());
        let service = memory_mcp::service::MemoryService::new(
            db.clone(),
            "tenant".into(),
            "warn".into(),
            50,
            100,
        )
        .unwrap();
        let batch = RememberBatch {
            items: vec![content.into()],
            idempotency_key: None,
        };
        let result = remember_batch(&service, &stale, &batch).await;
        assert!(result.is_err(), "{result:?}");
        assert_eq!(
            db.query(
                "SELECT VALUE item_index FROM agent_request_item",
                None,
                "tenant"
            )
            .await
            .unwrap(),
            json!([])
        );
        assert_eq!(
            db.query("SELECT VALUE id FROM episode", None, "tenant")
                .await
                .unwrap(),
            json!([])
        );
        remember_batch(&service, &current, &batch)
            .await
            .expect("new lease");
        assert_eq!(
            db.query(
                "SELECT VALUE item_index FROM agent_request_item",
                None,
                "tenant"
            )
            .await
            .unwrap(),
            json!([0])
        );
    }

    #[tokio::test]
    async fn remember_lease_blocks_stale_observation() {
        reclaimed("stale writer").await;
    }

    #[tokio::test]
    async fn remember_lease_blocks_stale_refusal() {
        reclaimed(" ").await;
    }
}
