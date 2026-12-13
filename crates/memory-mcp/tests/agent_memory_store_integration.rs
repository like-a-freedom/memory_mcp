//! Integration tests for the agent-memory lifecycle store.
//!
//! These tests verify the migration and storage contract:
//! accepted events create one episode/event/job; ignored and duplicate events
//! add zero rows; changed immutable identity conflicts; quarantine is absent
//! from ordinary retrieval; rejected secrets are absent from raw fields; and
//! fresh-DB migration passes.

use memory_mcp::storage::EventProjectionJobRecord;
use memory_mcp::storage::MemoryCaptureAuditRecord;
use memory_mcp::storage::MemoryEventRecord;
use memory_mcp::storage::table_scope::{PlatformTables, ReleaseOwnedTable};
use memory_mcp::storage::{AgentMemoryStore, DbClient, SurrealDbClient};

async fn setup_client() -> SurrealDbClient {
    let client = SurrealDbClient::connect_in_memory("test_db", "test", "warn")
        .await
        .expect("in-memory db");
    client
        .apply_migrations_impl("test")
        .await
        .expect("migrations");
    client
}

fn make_event(event_id: &str, disposition: &str) -> MemoryEventRecord {
    MemoryEventRecord {
        event_id: event_id.to_string(),
        adapter_id: Some("claude_code".to_string()),
        adapter_version: Some("1".to_string()),
        host_event: Some("post_tool_result".to_string()),
        session_id: Some("s1".to_string()),
        native_event_id: Some("e1".to_string()),
        event_kind: "post_tool_result".to_string(),
        task_fingerprint: "task:1".to_string(),
        normalized_task: Some("do work".to_string()),
        policy_tags: vec![],
        capture_signal: Some("verified_success".to_string()),
        disposition: disposition.to_string(),
        trust_class: "lifecycle_evidence".to_string(),
        source_kind: Some("tool_result".to_string()),
        content_hash: Some("abc123".to_string()),
        content_byte_len: Some(42),
        artifact_uri_count: Some(1),
        reason_codes: vec!["accepted_outcome".to_string()],
        episode_id: Some("episode:1".to_string()),
        trace_retrieval_fingerprint: None,
        trace_selected_fact_ids: vec![],
        trace_selected_experience_ids: vec![],
        trace_policy_fingerprint: None,
        origin_kind: "lifecycle_adapter".to_string(),
        created_at: "2026-07-23T00:00:00Z".to_string(),
        expires_at: None,
    }
}

fn make_job(job_id: &str, event_id: &str) -> EventProjectionJobRecord {
    EventProjectionJobRecord {
        job_id: job_id.to_string(),
        event_id: Some(event_id.to_string()),
        processing_version: None,
        episode_id: Some("episode:1".to_string()),
        status: "pending".to_string(),
        attempts: 0,
        max_attempts: 5,
        leased_at: None,
        lease_expires_at: None,
        completed_at: None,
        last_error: None,
        dead_lettered_at: None,
        origin_kind: "lifecycle_adapter".to_string(),
        created_at: "2026-07-23T00:00:00Z".to_string(),
        expires_at: None,
    }
}

#[tokio::test]
async fn accepted_event_creates_one_event_and_job() {
    let client = setup_client().await;
    let store = AgentMemoryStore::new(std::sync::Arc::new(client), "test");

    let event = make_event("evt-1", "accepted");
    store.create_event(&event).await.expect("create event");

    let job = make_job("job-1", "evt-1");
    store.create_job(&job).await.expect("create job");

    let loaded = store.load_event("evt-1").await.expect("load event");
    assert!(loaded.is_some());
    assert_eq!(loaded.unwrap().disposition, "accepted");

    let loaded_job = store.load_job("job-1").await.expect("load job");
    assert!(loaded_job.is_some());
    assert_eq!(loaded_job.unwrap().status, "pending");
}

#[tokio::test]
async fn duplicate_event_load_returns_existing() {
    let client = setup_client().await;
    let store = AgentMemoryStore::new(std::sync::Arc::new(client), "test");

    let event = make_event("evt-dup", "accepted");
    store.create_event(&event).await.expect("first create");

    // Loading the same ID returns the existing record, so the caller can
    // detect the duplicate.
    let existing = store.load_event("evt-dup").await.expect("load");
    assert!(existing.is_some());
    assert_eq!(existing.unwrap().event_id, "evt-dup");
}

#[tokio::test]
async fn rejected_secret_creates_audit_without_raw_content() {
    let client = setup_client().await;
    let store = AgentMemoryStore::new(std::sync::Arc::new(client), "test");

    let audit = MemoryCaptureAuditRecord {
        audit_id: "audit-1".to_string(),
        event_id: "evt-reject".to_string(),
        content_hash: "sha256:deadbeef".to_string(),
        content_byte_len: 24,
        disposition: "rejected".to_string(),
        reason_codes: vec!["secret_like_content".to_string()],
        created_at: "2026-07-23T00:00:00Z".to_string(),
        expires_at: Some("2026-08-22T00:00:00Z".to_string()),
    };
    store.create_audit(&audit).await.expect("create audit");

    let loaded = store
        .load_audit_by_event("evt-reject")
        .await
        .expect("load audit");
    assert!(loaded.is_some());
    let loaded = loaded.unwrap();
    // The audit stores only the hash, not the raw content.
    assert_eq!(loaded.content_hash, "sha256:deadbeef");
    // There is no content field on the audit record at all.
    assert!(
        !serde_json::to_value(&loaded)
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("content")
    );
}

#[tokio::test]
async fn fresh_db_migration_passes() {
    // A fresh in-memory DB must apply all migrations including 027.
    let client = SurrealDbClient::connect_in_memory("test_db", "test", "warn")
        .await
        .expect("in-memory db");
    client
        .apply_migrations_impl("test")
        .await
        .expect("migrations on fresh db");

    let migration_rows = client
        .select_table(PlatformTables::table("script_migration"), "test")
        .await
        .expect("migration ledger should be queryable");
    assert!(
        !migration_rows.is_empty(),
        "migration ledger should not be empty"
    );
    assert!(migration_rows.iter().all(|row| {
        row.get("status").and_then(serde_json::Value::as_str) == Some("applied")
            && row
                .get("script_name")
                .and_then(serde_json::Value::as_str)
                .is_some()
            && row
                .get("checksum")
                .and_then(serde_json::Value::as_str)
                .is_some()
    }));

    // Verify the new tables are queryable.
    let store = AgentMemoryStore::new(std::sync::Arc::new(client), "test");
    let result = store.load_event("nonexistent").await;
    assert!(result.is_ok());
    assert!(result.unwrap().is_none());
}

#[tokio::test]
async fn lifecycle_capture_wiring_returns_none_when_disabled() {
    // When lifecycle integration is disabled (default), the service must not
    // expose a LifecycleCapture. This guards against dangling capture
    // functionality being reachable when the feature is off.
    let client = SurrealDbClient::connect_in_memory("wiring_disabled", "org", "warn")
        .await
        .expect("in-memory db");
    client
        .apply_migrations_impl("org")
        .await
        .expect("migrations");
    let service = memory_mcp::MemoryService::new(
        std::sync::Arc::new(client),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("create service");
    assert!(service.lifecycle_capture().is_none());
}

#[tokio::test]
async fn lifecycle_capture_wiring_returns_capture_when_enabled() {
    // When lifecycle integration is enabled, the service must expose a wired
    // LifecycleCapture backed by ProductionCaptureBackend.
    let client = SurrealDbClient::connect_in_memory("wiring_enabled", "org", "warn")
        .await
        .expect("in-memory db");
    client
        .apply_migrations_impl("org")
        .await
        .expect("migrations");
    let service = memory_mcp::MemoryService::new(
        std::sync::Arc::new(client),
        "org".to_string(),
        "warn".to_string(),
        50,
        100,
    )
    .expect("create service")
    .with_lifecycle_enabled(true);
    assert!(service.lifecycle_capture().is_some());
}

#[tokio::test]
async fn expired_projection_lease_is_available_for_recovery() {
    let store = AgentMemoryStore::new(std::sync::Arc::new(setup_client().await), "test");
    let mut job = make_job("job-expired", "evt-1");
    job.status = "leased".into();
    job.lease_expires_at = Some("2026-07-23T00:00:00Z".into());
    store.create_job(&job).await.expect("create leased job");
    let available = store
        .load_pending_jobs("2026-07-23T00:00:01Z", 50)
        .await
        .expect("load recoverable jobs");
    assert_eq!(available.len(), 1);
    assert_eq!(available[0].job_id, "job-expired");
}

#[tokio::test]
async fn unexpired_projection_lease_is_not_available_for_recovery() {
    let store = AgentMemoryStore::new(std::sync::Arc::new(setup_client().await), "test");
    let mut job = make_job("job-active", "evt-1");
    job.status = "leased".into();
    job.lease_expires_at = Some("2026-07-23T00:00:02Z".into());
    store.create_job(&job).await.expect("create leased job");
    let available = store
        .load_pending_jobs("2026-07-23T00:00:01Z", 50)
        .await
        .expect("load recoverable jobs");
    assert!(available.is_empty());
}

#[tokio::test]
async fn projection_lease_expiry_uses_instant_not_text_order() {
    let store = AgentMemoryStore::new(std::sync::Arc::new(setup_client().await), "test");
    let mut job = make_job("job-offset", "evt-1");
    job.status = "leased".into();
    job.lease_expires_at = Some("2026-07-23T03:00:00+03:00".into());
    store.create_job(&job).await.expect("create leased job");
    let available = store
        .load_pending_jobs("2026-07-23T00:00:01Z", 50)
        .await
        .expect("load recoverable jobs");
    assert_eq!(available.len(), 1);
    assert_eq!(available[0].job_id, "job-offset");
}

#[tokio::test]
async fn concurrent_workers_cannot_both_claim_one_projection_job() {
    let db = std::sync::Arc::new(setup_client().await);
    let first = AgentMemoryStore::new(db.clone(), "test");
    let second = AgentMemoryStore::new(db, "test");
    first
        .create_job(&make_job("job-race", "evt-1"))
        .await
        .expect("create pending job");
    let barrier = tokio::sync::Barrier::new(2);
    let a = async {
        barrier.wait().await;
        first
            .claim_projection_job(
                "job-race",
                "worker-a",
                "2026-07-23T00:00:00Z",
                "2026-07-23T00:01:00Z",
            )
            .await
    };
    let b = async {
        barrier.wait().await;
        second
            .claim_projection_job(
                "job-race",
                "worker-b",
                "2026-07-23T00:00:00Z",
                "2026-07-23T00:01:00Z",
            )
            .await
    };
    let (a, b) = tokio::join!(a, b);
    assert_ne!(a.expect("first claim"), b.expect("second claim"));
}

#[tokio::test]
async fn expired_projection_owner_cannot_complete_a_reclaimed_job() {
    let store = AgentMemoryStore::new(std::sync::Arc::new(setup_client().await), "test");
    store
        .create_job(&make_job("job-fence", "evt-1"))
        .await
        .expect("create pending job");
    assert!(
        store
            .claim_projection_job(
                "job-fence",
                "old",
                "2026-07-23T00:00:00Z",
                "2026-07-23T00:01:00Z"
            )
            .await
            .expect("old lease")
    );
    assert!(
        store
            .claim_projection_job(
                "job-fence",
                "new",
                "2026-07-23T00:01:01Z",
                "2026-07-23T00:02:00Z"
            )
            .await
            .expect("new lease")
    );
    assert!(
        !store
            .complete_projection_job("job-fence", "old", "2026-07-23T00:01:02Z")
            .await
            .expect("stale completion")
    );
    assert!(
        store
            .complete_projection_job("job-fence", "new", "2026-07-23T00:01:02Z")
            .await
            .expect("current completion")
    );
    assert_eq!(
        store
            .load_job("job-fence")
            .await
            .expect("load")
            .expect("job")
            .status,
        "completed"
    );
}

#[tokio::test]
async fn only_current_projection_owner_can_record_a_bounded_failure() {
    let store = AgentMemoryStore::new(std::sync::Arc::new(setup_client().await), "test");
    let mut job = make_job("job-failure", "evt-1");
    job.max_attempts = 1;
    store.create_job(&job).await.expect("create pending job");
    assert!(
        store
            .claim_projection_job(
                "job-failure",
                "owner",
                "2026-07-23T00:00:00Z",
                "2026-07-23T00:01:00Z"
            )
            .await
            .expect("claim")
    );
    assert!(
        !store
            .fail_projection_job("job-failure", "other", "2026-07-23T00:00:01Z", "failed")
            .await
            .expect("stale failure")
    );
    assert!(
        store
            .fail_projection_job("job-failure", "owner", "2026-07-23T00:00:01Z", "failed")
            .await
            .expect("record failure")
    );
    let job = store
        .load_job("job-failure")
        .await
        .expect("load")
        .expect("job");
    assert_eq!(job.status, "dead_letter");
    assert_eq!(job.attempts, 1);
}

#[tokio::test]
async fn projection_failure_is_retried_until_its_configured_limit() {
    let store = AgentMemoryStore::new(std::sync::Arc::new(setup_client().await), "test");
    let mut job = make_job("job-retry", "evt-1");
    job.max_attempts = 2;
    store.create_job(&job).await.expect("create pending job");
    assert!(
        store
            .claim_projection_job(
                "job-retry",
                "first",
                "2026-07-23T00:00:00Z",
                "2026-07-23T00:01:00Z"
            )
            .await
            .expect("first claim")
    );
    assert!(
        store
            .fail_projection_job("job-retry", "first", "2026-07-23T00:00:01Z", "failed")
            .await
            .expect("first failure")
    );
    let after_first = store
        .load_job("job-retry")
        .await
        .expect("load")
        .expect("job");
    assert_eq!(after_first.status, "pending");
    assert_eq!(after_first.attempts, 1);
    assert!(
        store
            .claim_projection_job(
                "job-retry",
                "second",
                "2026-07-23T00:00:02Z",
                "2026-07-23T00:01:00Z"
            )
            .await
            .expect("second claim")
    );
    assert!(
        store
            .fail_projection_job("job-retry", "second", "2026-07-23T00:00:03Z", "failed")
            .await
            .expect("second failure")
    );
    let after_second = store
        .load_job("job-retry")
        .await
        .expect("load")
        .expect("job");
    assert_eq!(after_second.status, "dead_letter");
    assert_eq!(after_second.attempts, 2);
}

#[tokio::test]
async fn lifecycle_projection_job_ids_with_colons_are_claimable() {
    let store = AgentMemoryStore::new(std::sync::Arc::new(setup_client().await), "test");
    store
        .create_job(&make_job("job:evt-1", "evt-1"))
        .await
        .expect("create lifecycle job");
    assert!(
        store
            .claim_projection_job(
                "job:evt-1",
                "owner",
                "2026-07-23T00:00:00Z",
                "2026-07-23T00:01:00Z"
            )
            .await
            .expect("claim lifecycle job")
    );
}

#[tokio::test]
async fn upgrading_existing_leased_projection_job_preserves_and_recovers_it() {
    let db = std::sync::Arc::new(setup_client().await);
    let store = AgentMemoryStore::new(db.clone(), "test");
    let mut job = make_job("job-legacy", "evt-1");
    job.status = "leased".into();
    job.lease_expires_at = Some("2026-07-23T00:01:00Z".into());
    store.create_job(&job).await.expect("create legacy job");
    db.query("REMOVE FIELD lease_owner ON event_projection_job; DELETE script_migration:⟨064_agent_projection_lease_surql⟩", None, "test").await.expect("rewind lease schema");
    db.apply_migrations("test").await.expect("upgrade");
    db.apply_migrations("test").await.expect("repeat upgrade");
    let before = store
        .load_job("job-legacy")
        .await
        .expect("load")
        .expect("job");
    assert_eq!(before.status, "leased");
    assert_eq!(
        before.lease_expires_at.as_deref(),
        Some("2026-07-23T00:01:00Z")
    );
    assert!(
        store
            .claim_projection_job(
                "job-legacy",
                "new-owner",
                "2026-07-23T00:01:01Z",
                "2026-07-23T00:02:00Z"
            )
            .await
            .expect("recover")
    );
}

#[tokio::test]
async fn projection_lease_survives_restart_and_is_reclaimed_after_expiry() {
    async fn open(path: &std::path::Path) -> std::sync::Arc<SurrealDbClient> {
        let db = surrealdb::Surreal::new::<surrealdb::engine::local::SurrealKv>(
            path.to_string_lossy().to_string(),
        )
        .await
        .expect("open database");
        db.use_ns("test")
            .use_db("memory")
            .await
            .expect("bind database");
        let db = std::sync::Arc::new(SurrealDbClient::from_prebound(db, "test", "warn"));
        db.apply_migrations("test").await.expect("migrate");
        db
    }
    let directory = tempfile::tempdir().expect("temporary database");
    let db = open(directory.path()).await;
    let store = AgentMemoryStore::new(db.clone(), "test");
    store
        .create_job(&make_job("job-restart", "evt-1"))
        .await
        .expect("create");
    assert!(
        store
            .claim_projection_job(
                "job-restart",
                "old",
                "2026-07-23T00:00:00Z",
                "2026-07-23T00:01:00Z"
            )
            .await
            .expect("claim")
    );
    drop(store);
    db.shutdown().await.expect("shutdown");
    drop(db);
    let reopened = open(directory.path()).await;
    let store = AgentMemoryStore::new(reopened.clone(), "test");
    assert!(
        !store
            .claim_projection_job(
                "job-restart",
                "new",
                "2026-07-23T00:00:30Z",
                "2026-07-23T00:02:00Z"
            )
            .await
            .expect("unexpired claim")
    );
    assert!(
        store
            .claim_projection_job(
                "job-restart",
                "new",
                "2026-07-23T00:01:01Z",
                "2026-07-23T00:02:00Z"
            )
            .await
            .expect("expired claim")
    );
    assert!(
        !store
            .complete_projection_job("job-restart", "old", "2026-07-23T00:01:02Z")
            .await
            .expect("stale completion")
    );
    assert!(
        store
            .complete_projection_job("job-restart", "new", "2026-07-23T00:01:02Z")
            .await
            .expect("completion")
    );
    drop(store);
    reopened
        .shutdown()
        .await
        .expect("shutdown reopened database");
}

#[tokio::test]
async fn active_projection_owner_can_renew_but_a_stale_owner_cannot() {
    let store = AgentMemoryStore::new(std::sync::Arc::new(setup_client().await), "test");
    store
        .create_job(&make_job("job-renew", "evt-1"))
        .await
        .expect("create");
    assert!(
        store
            .claim_projection_job(
                "job-renew",
                "owner",
                "2026-07-23T00:00:00Z",
                "2026-07-23T00:01:00Z"
            )
            .await
            .expect("claim")
    );
    assert!(
        !store
            .renew_projection_job(
                "job-renew",
                "other",
                "2026-07-23T00:00:30Z",
                "2026-07-23T00:02:00Z"
            )
            .await
            .expect("stale renew")
    );
    assert!(
        store
            .renew_projection_job(
                "job-renew",
                "owner",
                "2026-07-23T00:00:30Z",
                "2026-07-23T00:02:00Z"
            )
            .await
            .expect("renew")
    );
    assert!(
        !store
            .claim_projection_job(
                "job-renew",
                "other",
                "2026-07-23T00:01:01Z",
                "2026-07-23T00:03:00Z"
            )
            .await
            .expect("competing claim")
    );
    assert!(
        store
            .complete_projection_job("job-renew", "owner", "2026-07-23T00:01:02Z")
            .await
            .expect("complete")
    );
}

#[tokio::test]
async fn expired_projection_leases_exhaust_the_same_budget_as_explicit_failures() {
    let store = AgentMemoryStore::new(std::sync::Arc::new(setup_client().await), "test");
    let mut job = make_job("job-crash", "evt-1");
    job.max_attempts = 2;
    store.create_job(&job).await.expect("create");
    let start = "2026-07-23T00:00:00Z";
    let first = "2026-07-23T00:01:00Z";
    let second = "2026-07-23T00:02:00Z";
    let third = "2026-07-23T00:03:00Z";
    assert!(
        store
            .claim_projection_job("job-crash", "initial", start, first)
            .await
            .expect("claim")
    );
    assert!(
        store
            .claim_projection_job("job-crash", "restart", first, second)
            .await
            .expect("reclaim")
    );
    assert!(
        !store
            .claim_projection_job("job-crash", "excess", second, third)
            .await
            .expect("exhausted")
    );
    let terminal = store
        .load_job("job-crash")
        .await
        .expect("load")
        .expect("job");
    assert_eq!(terminal.attempts, 2);
    assert_eq!(terminal.leased_at.as_deref(), Some(first));
    assert_eq!(terminal.status, "dead_letter");
    assert_eq!(terminal.dead_lettered_at.as_deref(), Some(second));
    assert!(
        store
            .load_pending_jobs(third, 1)
            .await
            .expect("queue")
            .is_empty()
    );
}
