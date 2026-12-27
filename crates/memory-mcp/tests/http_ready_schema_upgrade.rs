#![cfg(all(feature = "streamable-http", feature = "test-fixtures"))]

use std::sync::Arc;

use memory_mcp::http::leases::migration::{ApplyMigrations, SurrealTenantMigrations};
use memory_mcp::http::registry::RegistryHandle;
use memory_mcp::http::registry::models::{NamespaceBinding, Tenant, TenantStatus};
use memory_mcp::http::runtime::storage::{RuntimeOptions, build_runtime_with_options};
use memory_mcp::storage::DbClient;
use serde_json::Value;

type ReadyFixture = (
    RegistryHandle,
    Arc<dyn DbClient>,
    SurrealTenantMigrations,
    Tenant,
);

async fn provisioned_tenant(schema_version: u32) -> ReadyFixture {
    let registry = RegistryHandle::in_memory_with_default_mem_engine().await;
    let engine = registry
        .tenant_engine_optional()
        .expect("test engine is configured");
    let migrations = SurrealTenantMigrations::new(engine.clone());
    let tenant = Tenant {
        id: "tenant_legacy_ready".to_owned(),
        status: TenantStatus::Ready,
        namespace_binding: NamespaceBinding {
            namespace: "ns_legacy_ready".to_owned(),
            database: "memory".to_owned(),
        },
        plan_version: 1,
        schema_version,
        retry_stage: None,
        provisioning_lease: None,
        created_at: chrono::Utc::now(),
        version: 1,
    };
    registry
        .tenants()
        .write_tenant(&tenant)
        .await
        .expect("ready tenant is registered");
    migrations
        .ensure_namespace(
            &tenant.namespace_binding.namespace,
            &tenant.namespace_binding.database,
        )
        .await
        .expect("legacy tenant namespace is created");
    migrations
        .apply_migrations(
            &tenant.namespace_binding.namespace,
            &tenant.namespace_binding.database,
        )
        .await
        .expect("catalog is initially provisioned");
    let db = engine
        .bind_to_test_namespace(&tenant.namespace_binding.namespace)
        .await;
    let db: Arc<dyn DbClient> = db;
    (registry, db, migrations, tenant)
}

async fn ready_legacy_fixture() -> ReadyFixture {
    let (registry, db, migrations, tenant) = provisioned_tenant(44).await;
    db.query(
        "CREATE fact:ready_schema_probe SET fact_id = 'fact:ready_schema_probe', fact_type = 'decision', content = 'preserve this fact', quote = 'preserve this fact', source_episode = 'episode:ready_schema_probe', t_valid = d'2026-10-14T00:00:00Z', t_ingested = d'2026-10-14T00:00:00Z', confidence = 1.0, entity_links = [], scope = 'main', policy_tags = [], provenance = {}",
        None,
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("seed durable fact");
    db.query(
        "REMOVE INDEX fact_embedding_hnsw ON TABLE fact",
        None,
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("remove current embedding index before dimension preservation probe");
    db.query(
        "DEFINE INDEX fact_embedding_hnsw ON TABLE fact FIELDS embedding HNSW DIMENSION 17",
        None,
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("seed a dimension-specific index");
    let stored_vector: Vec<f64> = (1..=17).map(|value| f64::from(value) / 17.0).collect();
    db.query(
        "UPDATE fact:ready_schema_probe SET embedding = $embedding",
        Some(serde_json::json!({ "embedding": stored_vector })),
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("seed durable vector at its existing dimension");
    db.query(
        "UPSERT tenant_change_sequence:default SET value = 1341",
        None,
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("seed an outbox high-water mark");
    // Rewind the catalog records and the definitions under test while leaving
    // unrelated schema and durable application data intact.
    for sql in [
        "REMOVE INDEX episode_episode_id ON TABLE episode",
        "REMOVE INDEX fact_source_episode ON TABLE fact",
        "REMOVE INDEX fact_t_valid ON TABLE fact",
        "REMOVE INDEX episode_t_ref ON TABLE episode",
        "REMOVE INDEX edge_t_valid ON TABLE edge",
        "REMOVE INDEX entity_aliases ON TABLE entity",
        "REMOVE INDEX community_members ON TABLE community",
        "REMOVE INDEX episode_source_context ON TABLE episode",
        "REMOVE INDEX agent_source_dependency_source ON agent_source_dependency",
        "REMOVE INDEX agent_claim_withdrawal_episode ON agent_claim_withdrawal",
        "REMOVE INDEX agent_assertion_projection_by_public_id ON agent_assertion_projection",
        "REMOVE FIELD source_group ON TABLE episode",
        "REMOVE FIELD source_position ON TABLE episode",
        "REMOVE FIELD fts_length_v1 ON TABLE episode",
        "REMOVE FIELD kind ON TABLE tenant_task",
        "REMOVE TABLE recall_handle",
        "REMOVE TABLE recall_admission",
        "REMOVE FIELD known_revision ON TABLE episode",
        "REMOVE FIELD known_revision ON TABLE fact",
        "REMOVE FIELD known_revision ON TABLE edge",
        "REMOVE FIELD known_revision ON TABLE triple",
        "REMOVE FIELD known_revision ON TABLE claim",
        "REMOVE FIELD known_revision ON TABLE claim_relation",
        "REMOVE FIELD closed_revision ON TABLE fact",
        "REMOVE FIELD closed_revision ON TABLE edge",
        "REMOVE FIELD closed_revision ON TABLE triple",
        "REMOVE FIELD closed_revision ON TABLE claim",
        "REMOVE FIELD closed_revision ON TABLE claim_relation",
        "REMOVE TABLE knowledge_revision",
        "REMOVE TABLE knowledge_revision_clock",
    ] {
        db.query(sql, None, &tenant.namespace_binding.namespace)
            .await
            .unwrap_or_else(|error| panic!("legacy schema rewind failed for `{sql}`: {error}"));
    }
    for record_id in [
        "script_migration:053_context_lookup_indexes_surql",
        "script_migration:054_query_index_coverage_surql",
        "script_migration:055_episode_source_context_surql",
        "script_migration:056_knowledge_revisions_surql",
        "script_migration:074_recall_handles_surql",
        "script_migration:076_episode_fts_length_surql",
        "script_migration:077_agent_lookup_indexes_surql",
    ] {
        db.query(
            &format!("DELETE {record_id}"),
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .unwrap_or_else(|error| panic!("legacy ledger rewind failed for `{record_id}`: {error}"));
    }

    (registry, db, migrations, tenant)
}

#[tokio::test]
async fn ready_tenant_resumes_an_interrupted_lookup_index_build() {
    let (registry, db, _, tenant) = provisioned_tenant(47).await;
    let namespace = &tenant.namespace_binding.namespace;
    db.query(
        "REMOVE INDEX agent_claim_withdrawal_episode ON agent_claim_withdrawal;
         REMOVE INDEX agent_assertion_projection_by_public_id ON agent_assertion_projection;
         UPDATE script_migration:⟨077_agent_lookup_indexes_surql⟩
             SET status='applying', lease_expires_at=d'2020-01-01T00:00:00Z';",
        None,
        namespace,
    )
    .await
    .expect("simulate a stop after building only the first index");

    let _runtime = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .expect("resume the interrupted build before admitting the tenant");

    let state = db
        .query(
            "SELECT VALUE status FROM script_migration:⟨077_agent_lookup_indexes_surql⟩",
            None,
            namespace,
        )
        .await
        .expect("read the completed migration");
    assert_eq!(state, serde_json::json!(["applied"]));
}

#[tokio::test]
async fn ready_tenant_rejects_a_unique_lookup_even_with_an_applied_ledger() {
    let (registry, db, _, tenant) = provisioned_tenant(47).await;
    db.query(
        "DEFINE INDEX OVERWRITE agent_claim_withdrawal_episode ON agent_claim_withdrawal
         FIELDS source_episode_id UNIQUE",
        None,
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("simulate an index that would block a second withdrawal");

    let error = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .err()
        .expect("incompatible agent lookup admitted")
        .to_string();
    assert!(
        error.contains("agent_claim_withdrawal_episode")
            && error.contains("incompatible definition"),
        "{error}"
    );
}

#[tokio::test]
async fn ready_tenant_reindexes_existing_observations_before_admission() {
    verify_analyzer_upgrade(ready_legacy_fixture().await).await;
}

#[tokio::test]
async fn ready_v3_tenant_with_only_the_analyzer_upgrade_pending_reindexes_before_admission() {
    // Both v3.0 and v3.1 already recorded version 47 with catalog 074.
    // A tenant version check alone cannot determine index readiness.
    verify_analyzer_upgrade(provisioned_tenant(47).await).await;
}

async fn verify_analyzer_upgrade((registry, db, _, tenant): ReadyFixture) {
    let namespace = &tenant.namespace_binding.namespace;
    db.query(
        include_str!("../migrations/026_cyrillic_fts_active.surql"),
        None,
        namespace,
    )
    .await
    .expect("restore the former analyzer");
    db.query(
        "DELETE script_migration:⟨075_cyrillic_stemming_surql⟩;
         CREATE episode:log SET episode_id='log', source_type='document', source_id='log',
             content='Список приборов', t_ingested=d'2025-01-01T00:00:00Z', policy_tags=[]",
        None,
        namespace,
    )
    .await
    .expect("seed existing data");
    let search = "SELECT VALUE content FROM episode WHERE content @1@ 'прибор'";
    assert_eq!(
        db.query(search, None, namespace)
            .await
            .expect("old postings"),
        serde_json::json!([])
    );

    let _runtime = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .expect("admit upgraded tenant");
    assert_eq!(
        db.query(search, None, namespace)
            .await
            .expect("new postings"),
        serde_json::json!(["Список приборов"])
    );
}

#[tokio::test]
async fn ready_legacy_tenant_receives_missing_catalog_before_runtime_admission() {
    let (registry, db, _migrations, tenant) = ready_legacy_fixture().await;

    let before_episode = db
        .query(
            "INFO FOR TABLE episode",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("inspect legacy episode schema")
        .to_string();
    let before_task = db
        .query(
            "INFO FOR TABLE tenant_task",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("inspect legacy task schema")
        .to_string();
    assert!(!before_episode.contains("episode_episode_id"));
    assert!(!before_episode.contains("source_group"));
    assert!(!before_episode.contains("fts_length_v1"));
    assert!(!before_task.contains("kind"));

    let runtime = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .expect("legacy ready tenant upgrades before runtime admission");
    use memory_mcp::memory::api::{PolicyTagVisibility, RecallDetail};
    let tags = PolicyTagVisibility::new(vec![]);
    let ids = ["src_not_available".to_owned()];
    let pages = runtime.mcp_service.recall_pages();
    let first = pages
        .addressed("fixture", &tags, &ids, RecallDetail::Brief)
        .await
        .expect("issue snapshot after upgrade");
    let stored = db
        .query(
            "SELECT VALUE sealed FROM recall_handle",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("issued row");
    assert_eq!(stored.as_array().expect("rows").len(), 1);
    assert!(!stored.to_string().contains(&first.snapshot));
    db.query(
        "UPDATE recall_handle SET expires=time::now()",
        None,
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("expire");
    let result = pages
        .refine("fixture", &tags, &first.snapshot, &ids, RecallDetail::Brief)
        .await;
    std::assert_matches!(
        result.as_ref().err(),Some(memory_mcp::MemoryError::Validation(code)) if code=="snapshot_invalidated"
    );
    drop(runtime);

    let after_episode = db
        .query(
            "INFO FOR TABLE episode",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("inspect upgraded episode schema")
        .to_string();
    let after_fact = db
        .query(
            "INFO FOR TABLE fact",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("inspect upgraded fact schema")
        .to_string();
    let after_task = db
        .query(
            "INFO FOR TABLE tenant_task",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("inspect upgraded task schema")
        .to_string();
    assert!(
        after_episode.contains("episode_episode_id"),
        "{after_episode}"
    );
    assert!(after_episode.contains("episode_t_ref"));
    assert!(after_episode.contains("source_group"));
    assert!(after_episode.contains("source_position"));
    assert!(after_episode.contains("fts_length_v1"));
    assert!(after_fact.contains("fact_source_episode"));
    assert!(after_fact.contains("fact_t_valid"));
    assert!(after_task.contains("kind"));

    let applied = db
        .query(
            "SELECT VALUE script_name FROM script_migration WHERE script_name IN ['053_context_lookup_indexes.surql', '054_query_index_coverage.surql', '055_episode_source_context.surql', '056_knowledge_revisions.surql'] ORDER BY script_name ASC",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("read upgraded migration ledger");
    let applied: Vec<String> = serde_json::from_value(applied).expect("parse migration ledger");
    assert_eq!(
        applied,
        vec![
            "053_context_lookup_indexes.surql",
            "054_query_index_coverage.surql",
            "055_episode_source_context.surql",
            "056_knowledge_revisions.surql",
        ]
    );

    let fact = db
        .query(
            "SELECT content, embedding FROM fact:ready_schema_probe",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("read durable fact after upgrade");
    assert!(fact.to_string().contains("preserve this fact"));
    let fact_rows: Vec<Value> = serde_json::from_value(fact).expect("parse preserved fact");
    let stored_vector: Vec<f64> =
        serde_json::from_value(fact_rows[0]["embedding"].clone()).expect("parse preserved vector");
    assert_eq!(
        stored_vector,
        (1..=17)
            .map(|value| f64::from(value) / 17.0)
            .collect::<Vec<_>>()
    );
    let sequence = db
        .query(
            "SELECT VALUE value FROM tenant_change_sequence:default LIMIT 1",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("read outbox high-water mark after upgrade");
    let sequence: Vec<u64> = serde_json::from_value(sequence).expect("parse sequence");
    assert_eq!(sequence, vec![1341]);
    assert!(after_fact.to_lowercase().contains("dimension 17"));

    let persisted_tenant = registry
        .tenants()
        .find_tenant_by_id(&tenant.id)
        .await
        .expect("read upgraded tenant")
        .expect("tenant remains registered");
    assert_eq!(persisted_tenant.status, TenantStatus::Ready);
    assert_eq!(
        persisted_tenant.schema_version,
        memory_mcp::http::leases::migration::CURRENT_SCHEMA_VERSION
    );

    let maintenance = db
        .query(
            "SELECT * FROM memory_v4_maintenance_claim:surrealdb_4_index_rebuild_v2;",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("read completed tenant maintenance");
    let maintenance: Vec<Value> =
        serde_json::from_value(maintenance).expect("decode tenant maintenance record");
    assert_eq!(maintenance[0]["role"], "http_tenant");
    assert_eq!(maintenance[0]["state"], "completed");
}

#[tokio::test]
async fn wrong_existing_index_definition_requires_recovery_after_repair() {
    let (registry, db, _migrations, tenant) = ready_legacy_fixture().await;
    db.query(
        "DEFINE INDEX episode_episode_id ON episode FIELDS source_id",
        None,
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("seed conflicting same-name index");
    let options = RuntimeOptions::default();

    let result = build_runtime_with_options(&registry, &tenant, options.clone()).await;

    std::assert_matches!(
        result.as_ref().err(), Some(memory_mcp::MemoryError::Unavailable(message)) if message.contains("schema catalog failed on a fresh SurrealDB 4 database") && message.contains("episode_episode_id") && message.contains("incompatible definition"),
        "a partially applied catalog must keep tenant activation closed: {:?}",
        result.as_ref().err()
    );
    let stored = registry
        .tenants()
        .find_tenant_by_id(&tenant.id)
        .await
        .expect("read tenant after failed upgrade")
        .expect("tenant remains registered");
    assert_eq!(stored.schema_version, 44);

    db.query(
        "REMOVE INDEX episode_episode_id ON TABLE episode; DEFINE INDEX episode_episode_id ON TABLE episode FIELDS episode_id",
        None,
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("repair the catalog definition for retry");
    let retry = build_runtime_with_options(&registry, &tenant, options.clone()).await;
    std::assert_matches!(
        retry.as_ref().err(), Some(memory_mcp::MemoryError::Unavailable(message)) if message.contains("database lock"),
        "a failed catalog must retain its lock until explicit recovery: {:?}",
        retry.as_ref().err()
    );
    // This fixture has no outstanding DDL. Model the operator-confirmed lock
    // recovery; the CLI recovery path is exercised by the reembed tests.
    db.query(
        "DELETE memory_schema_reembed_lock:singleton",
        None,
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("clear the lock after confirming that no DDL can resume");
    let retry = build_runtime_with_options(&registry, &tenant, options).await;
    retry.expect("a fresh tenant retries its catalog after repair and explicit recovery");
}

#[tokio::test]
async fn ready_catalog_upgrade_refuses_to_overwrite_a_migration_checksum() {
    let (registry, db, _migrations, tenant) = ready_legacy_fixture().await;
    db.query(
        "CREATE script_migration:054_query_index_coverage_surql SET script_name = '054_query_index_coverage.surql', checksum = 'foreign-checksum', status = 'applied', executed_at = time::now()",
        None,
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("seed a foreign applied checksum");

    let namespace = &tenant.namespace_binding.namespace;
    let before = db.query("INFO FOR DB", None, namespace).await.unwrap();
    let result = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default()).await;

    std::assert_matches!(
        result.as_ref().err(), Some(memory_mcp::MemoryError::Unavailable(message)) if message.contains("memory schema preflight failed before migration") && message.contains("054_query_index_coverage.surql") && message.contains("modified"),
        "checksum drift must keep readiness closed without rewriting the record: {:?}",
        result.as_ref().err()
    );
    assert_eq!(
        db.query("INFO FOR DB", None, namespace).await.unwrap(),
        before
    );
    let checksum = db
        .query(
            "SELECT VALUE checksum FROM script_migration:054_query_index_coverage_surql LIMIT 1",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("read original foreign checksum");
    let checksum: Vec<String> = serde_json::from_value(checksum).expect("parse checksum");
    assert_eq!(checksum, vec!["foreign-checksum"]);
}

#[tokio::test]
async fn concurrent_ready_schema_activation_is_fenced_and_retryable() {
    let (registry, db, _migrations, tenant) = ready_legacy_fixture().await;
    let first = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default());
    let second = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default());

    let (first, second) = tokio::join!(first, second);
    assert!(
        first.is_ok() || second.is_ok(),
        "one replica must complete the exclusive catalog: first={:?}, second={:?}",
        first.as_ref().err(),
        second.as_ref().err()
    );
    for result in [&first, &second] {
        if let Err(error) = result {
            let message = error.to_string();
            assert!(
                message.contains("active in another process")
                    || message.contains("changed before catalog admission"),
                "a competing replica must fail closed with a retryable claim conflict: {message}"
            );
        }
    }
    drop(first);
    drop(second);
    build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .expect("a replica can retry after the exclusive catalog completes");

    let applied = db
        .query(
            "SELECT VALUE script_name FROM script_migration WHERE script_name IN ['053_context_lookup_indexes.surql', '054_query_index_coverage.surql', '055_episode_source_context.surql', '056_knowledge_revisions.surql'] ORDER BY script_name ASC",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("read shared migration ledger");
    let applied: Vec<String> = serde_json::from_value(applied).expect("parse migration ledger");
    assert_eq!(applied.len(), 4);
    assert_eq!(
        applied,
        vec![
            "053_context_lookup_indexes.surql",
            "054_query_index_coverage.surql",
            "055_episode_source_context.surql",
            "056_knowledge_revisions.surql",
        ]
    );
}

#[tokio::test]
async fn replay_after_055_ddl_before_ledger_commit_preserves_existing_rows() {
    let (_registry, db, migrations, tenant) = ready_legacy_fixture().await;
    memory_mcp::provisioning::api::ensure_ready_schema(
        &migrations,
        &tenant.namespace_binding,
        None,
    )
    .await
    .expect("first ready-schema pass commits DDL and migration ledger");
    db.query(
        "REMOVE INDEX agent_source_dependency_source ON agent_source_dependency;
         DELETE script_migration:⟨077_agent_lookup_indexes_surql⟩;
         UPDATE script_migration:055_episode_source_context_surql
             SET status = 'applying', lease_expires_at = d'2020-01-01T00:00:00Z'",
        None,
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("simulate a crash after durable 055 DDL with 077 still pending");
    let migration_state = db
        .query(
            "SELECT status, lease_expires_at FROM script_migration:055_episode_source_context_surql LIMIT 1",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("read crashed migration state");
    assert!(
        migration_state.to_string().contains("2020-01-01"),
        "crash fixture must expire its lease: {migration_state}"
    );
    let replay = memory_mcp::provisioning::api::ensure_ready_schema(
        &migrations,
        &tenant.namespace_binding,
        None,
    )
    .await;
    let migration_state_after_replay = db
        .query(
            "SELECT status, lease_expires_at, last_error FROM script_migration:055_episode_source_context_surql LIMIT 1",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("read migration state after replay");
    assert!(
        replay.is_ok(),
        "replay recognizes and verifies the already-applied immutable DDL: {:?}; state={migration_state_after_replay}",
        replay.as_ref().err()
    );

    let fact = db
        .query(
            "SELECT content FROM fact:ready_schema_probe",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("read fact after replay");
    assert!(fact.to_string().contains("preserve this fact"));
    let applied = db
        .query(
            "SELECT VALUE status FROM script_migration:055_episode_source_context_surql LIMIT 1",
            None,
            &tenant.namespace_binding.namespace,
        )
        .await
        .expect("read repaired ledger state");
    let applied: Vec<String> = serde_json::from_value(applied).expect("parse migration status");
    assert_eq!(applied, vec!["applied"]);
}

#[tokio::test]
async fn missing_source_context_index_blocks_readiness_after_migration_ledger_is_applied() {
    let (_registry, db, migrations, tenant) = ready_legacy_fixture().await;
    memory_mcp::provisioning::api::ensure_ready_schema(
        &migrations,
        &tenant.namespace_binding,
        None,
    )
    .await
    .expect("apply the current schema before simulating index loss");
    db.query(
        "REMOVE INDEX episode_source_context ON TABLE episode",
        None,
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("simulate missing source context index after schema ledger commit");

    let result = memory_mcp::provisioning::api::ensure_ready_schema(
        &migrations,
        &tenant.namespace_binding,
        None,
    )
    .await;

    std::assert_matches!(
        result.as_ref().err(), Some(memory_mcp::MemoryError::Unavailable(message)) if message.contains("schema catalog failed on a fresh SurrealDB 4 database") && message.contains("episode_source_context") && message.contains("missing"),
        "readiness must keep closed after a missing indexed source-context field: {:?}",
        result.as_ref().err()
    );
}

#[tokio::test]
async fn ready_schema_upgrade_preserves_existing_vector_dimension_for_all_supported_widths() {
    let (_registry, db, migrations, tenant) = ready_legacy_fixture().await;
    let expected_vector: Vec<f64> = (1..=17).map(|value| f64::from(value) / 17.0).collect();

    for dimension in [17, 384, 768, 1536, 2048, 3072] {
        memory_mcp::provisioning::api::ensure_ready_schema(
            &migrations,
            &tenant.namespace_binding,
            Some(dimension),
        )
        .await
        .unwrap_or_else(|error| panic!("schema upgrade failed at dimension {dimension}: {error}"));

        let schema = db
            .query(
                "INFO FOR TABLE fact",
                None,
                &tenant.namespace_binding.namespace,
            )
            .await
            .expect("inspect fact schema after dimension-specific upgrade")
            .to_string();
        assert!(
            schema.to_lowercase().contains("dimension 17"),
            "migration at deployment dimension {dimension} must not rebuild the existing index: {schema}"
        );
        let vector = db
            .query(
                "SELECT VALUE embedding FROM fact:ready_schema_probe LIMIT 1",
                None,
                &tenant.namespace_binding.namespace,
            )
            .await
            .expect("read vector after dimension-specific upgrade");
        let vector: Vec<Vec<f64>> = serde_json::from_value(vector).expect("parse stored vector");
        assert_eq!(vector, vec![expected_vector.clone()]);
    }
}

#[tokio::test]
async fn ready_tenant_upgrades_item_outcomes_before_runtime_admission() {
    let (registry, db, _migrations, tenant) = ready_legacy_fixture().await;
    let namespace = &tenant.namespace_binding.namespace;
    db.query("REMOVE TABLE agent_request_item; DELETE script_migration:⟨063_agent_request_outcomes_surql⟩", None, namespace).await.expect("rewind outcome schema");
    db.query(
        include_str!("../migrations/062_agent_request_item.surql"),
        None,
        namespace,
    )
    .await
    .expect("restore old receipt schema");
    let runtime = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .expect("upgrade before admission");
    drop(runtime);
    let schema = db
        .query("INFO FOR TABLE agent_request_item", None, namespace)
        .await
        .expect("inspect receipt schema")
        .to_string();
    assert!(schema.contains("rejection_code"));
    let applied = db.query("SELECT VALUE script_name FROM script_migration WHERE script_name = '063_agent_request_outcomes.surql'", None, namespace).await.expect("inspect migration ledger");
    assert_eq!(
        applied,
        serde_json::json!(["063_agent_request_outcomes.surql"])
    );
}

#[tokio::test]
async fn ready_tenant_upgrades_projection_lease_before_runtime_admission() {
    let (registry, db, _migrations, tenant) = ready_legacy_fixture().await;
    let namespace = &tenant.namespace_binding.namespace;
    db.query("CREATE event_projection_job:legacy SET job_id = 'legacy', event_id = 'event', status = 'leased', attempts = 0, max_attempts = 5, origin_kind = 'lifecycle_adapter', created_at = '2026-07-23T00:00:00Z', lease_expires_at = '2026-07-23T00:01:00Z'", None, namespace).await.expect("seed leased job");
    db.query("REMOVE FIELD lease_owner ON event_projection_job; DELETE script_migration:⟨064_agent_projection_lease_surql⟩", None, namespace).await.expect("rewind lease schema");
    let runtime = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .expect("upgrade before admission");
    drop(runtime);
    let store = memory_mcp::storage::AgentMemoryStore::new(db.clone(), namespace);
    let job = store
        .load_job("legacy")
        .await
        .expect("read")
        .expect("preserved job");
    assert_eq!(job.status, "leased");
    assert!(
        store
            .claim_projection_job(
                "legacy",
                "new-owner",
                "2026-07-23T00:01:01Z",
                "2026-07-23T00:02:00Z"
            )
            .await
            .expect("recover job")
    );
}

#[tokio::test]
async fn ready_tenant_upgrades_enrichment_schema_without_losing_legacy_jobs() {
    let (registry, db, _migrations, tenant) = ready_legacy_fixture().await;
    let namespace = &tenant.namespace_binding.namespace;
    db.query("REMOVE INDEX event_projection_job_source_version ON event_projection_job; REMOVE FIELD processing_version ON event_projection_job; DEFINE FIELD OVERWRITE event_id ON event_projection_job TYPE string; DELETE script_migration:⟨065_agent_enrichment_job_surql⟩", None, namespace).await.expect("rewind enrichment schema");
    db.query("CREATE event_projection_job:first SET job_id = 'first', event_id = 'first', episode_id = 'episode:one', status = 'pending', attempts = 0, max_attempts = 5, origin_kind = 'lifecycle_adapter', created_at = '2026-01-01T00:00:00Z'; CREATE event_projection_job:second SET job_id = 'second', event_id = 'second', episode_id = 'episode:one', status = 'pending', attempts = 0, max_attempts = 5, origin_kind = 'lifecycle_adapter', created_at = '2026-01-01T00:00:00Z'", None, namespace).await.expect("seed legacy jobs");
    let runtime = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .expect("upgrade before admission");
    drop(runtime);
    let jobs = db
        .query(
            "SELECT VALUE event_id FROM event_projection_job ORDER BY event_id",
            None,
            namespace,
        )
        .await
        .expect("read preserved jobs");
    assert_eq!(jobs, serde_json::json!(["first", "second"]));
}

#[tokio::test]
async fn ready_tenant_installs_source_dependencies_without_losing_sources() {
    let (registry, db, _migrations, tenant) = ready_legacy_fixture().await;
    let namespace = &tenant.namespace_binding.namespace;
    db.apply_migrations(namespace)
        .await
        .expect("install pre-upgrade schema");
    let store = memory_mcp::storage::EpisodeStoreClient::new(db.clone(), namespace);
    store.create_agent_observation("episode:existing", "src_existing", serde_json::json!({"episode_id":"episode:existing", "source_type":"observation", "source_id":"existing", "content":"existing", "t_ingested":"2026-01-01T00:00:00Z", "policy_tags":[]})).await.expect("seed source");
    db.query(
        "REMOVE TABLE agent_source_dependency;
         DELETE script_migration:⟨066_agent_source_dependency_surql⟩;
         DELETE script_migration:⟨077_agent_lookup_indexes_surql⟩;",
        None,
        namespace,
    )
    .await
    .expect("rewind dependency schema and its later lookup index");
    let runtime = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .expect("upgrade before admission");
    drop(runtime);
    assert!(
        store
            .select_agent_observation("src_existing")
            .await
            .expect("read source")
            .is_some()
    );
    let indexes = db
        .query("INFO FOR TABLE agent_source_dependency", None, namespace)
        .await
        .expect("read schema")
        .to_string();
    assert!(indexes.contains("agent_source_dependency_pair"));
    assert!(indexes.contains("agent_source_dependency_target"));
}

#[tokio::test]
async fn ready_tenant_installs_assertion_identity_without_losing_legacy_facts() {
    let (registry, db, _migrations, tenant) = ready_legacy_fixture().await;
    let namespace = &tenant.namespace_binding.namespace;
    db.query("REMOVE TABLE agent_assertion_projection; REMOVE TABLE agent_assertion_identity; DELETE script_migration:⟨067_agent_assertion_identity_surql⟩", None, namespace).await.expect("rewind assertion identity schema");

    let runtime = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .expect("upgrade before admission");
    drop(runtime);
    let fact = db
        .select_one("fact:ready_schema_probe", namespace)
        .await
        .expect("read fact")
        .expect("legacy fact remains");
    assert_eq!(fact["content"], "preserve this fact");
    let identity_schema = db
        .query("INFO FOR TABLE agent_assertion_identity", None, namespace)
        .await
        .expect("identity schema")
        .to_string();
    let projection_schema = db
        .query("INFO FOR TABLE agent_assertion_projection", None, namespace)
        .await
        .expect("projection schema")
        .to_string();
    assert!(identity_schema.contains("agent_assertion_key"));
    assert!(identity_schema.contains("agent_assertion_public"));
    assert!(projection_schema.contains("agent_assertion_projection_claim"));
    assert!(projection_schema.contains("agent_assertion_projection_public"));
}

#[tokio::test]
async fn http_assertion_catalog_drift_blocks_admission() {
    let (registry, db, _, tenant) = ready_legacy_fixture().await;
    let namespace = &tenant.namespace_binding.namespace;
    let changed = db.query(
        "UPDATE script_migration:⟨067_agent_assertion_identity_surql⟩ SET checksum = 'foreign' RETURN VALUE checksum",
        None, namespace,
    ).await.expect("alter registered assertion migration");
    assert_eq!(changed, serde_json::json!(["foreign"]));

    let error = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .err()
        .expect("drift must block admission");
    assert!(
        error
            .to_string()
            .contains("067_agent_assertion_identity.surql")
            && error.to_string().contains("modified"),
        "{error}"
    );
}

#[tokio::test]
async fn ready_tenant_preserves_legacy_episode_when_installing_annotations() {
    let (registry, db, _, tenant) = ready_legacy_fixture().await;
    let namespace = &tenant.namespace_binding.namespace;
    db.query(
        include_str!("fixtures/pre_observation_annotations.surql"),
        None,
        namespace,
    )
    .await
    .expect("rewind annotations");
    db.query("CREATE episode:historical SET episode_id='episode:historical', source_type='document', source_id='historical', content='planned', t_ingested=d'2025-01-01T00:00:00Z', policy_tags=[]", None, namespace)
        .await.expect("legacy source");
    let before = db
        .select_one("episode:historical", namespace)
        .await
        .expect("read before")
        .expect("legacy episode");
    let _runtime = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .expect("ready after upgrade");
    let after = db
        .select_one("episode:historical", namespace)
        .await
        .expect("read after")
        .expect("preserved episode");
    assert_eq!(before, after);
    let status = db
        .query(
            "SELECT VALUE status FROM script_migration:⟨068_agent_observation_annotations_surql⟩",
            None,
            namespace,
        )
        .await
        .expect("check migration");
    assert_eq!(status, serde_json::json!(["applied"]));
}

#[tokio::test]
async fn identity_upgrade_keeps_unattributed_sources_unchanged() {
    let (registry, db, _, tenant) = ready_legacy_fixture().await;
    let namespace = &tenant.namespace_binding.namespace;
    db.query("REMOVE FIELD name_origin ON episode; DELETE script_migration:⟨070_observation_name_origin_surql⟩; REMOVE INDEX episode_identity_lookup ON episode; REMOVE FIELD identity_keys ON episode; REMOVE FIELD identity_name ON episode; REMOVE FIELD identity_aliases ON episode; DELETE script_migration:⟨069_agent_identity_bindings_surql⟩",None,namespace).await.expect("rewind identity schema");
    db.query("CREATE episode:historical SET episode_id='episode:historical', source_type='document', source_id='historical', content='Observer 47', project='legacy', t_ingested=d'2025-01-01T00:00:00Z', policy_tags=[]", None, namespace).await.expect("legacy source");
    let before = db
        .select_one("episode:historical", namespace)
        .await
        .expect("read")
        .expect("episode");
    let _runtime = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .expect("upgrade");
    let after = db
        .select_one("episode:historical", namespace)
        .await
        .expect("read")
        .expect("episode");
    assert_eq!(before, after);
    let status = db
        .query(
            "SELECT VALUE status FROM [script_migration:⟨069_agent_identity_bindings_surql⟩,script_migration:⟨070_observation_name_origin_surql⟩]",
            None,
            namespace,
        )
        .await
        .expect("migration");
    assert_eq!(status, serde_json::json!(["applied", "applied"]));
}

#[tokio::test]
async fn http_identity_origin_drift_blocks_admission() {
    let (registry, db, _, tenant) = ready_legacy_fixture().await;
    db.query(
        "UPDATE script_migration:⟨070_observation_name_origin_surql⟩ SET checksum = 'foreign'",
        None,
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("damage checksum");
    let err = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .err()
        .expect("reject drift")
        .to_string();
    assert!(
        err.contains("070_observation_name_origin.surql") && err.contains("modified"),
        "{err}"
    );
}

#[tokio::test]
async fn withdrawal_upgrade_preserves_the_active_source_mapping() {
    let (registry, db, _, tenant) = ready_legacy_fixture().await;
    let namespace = &tenant.namespace_binding.namespace;
    db.query("REMOVE FIELD withdrawal_attempt ON agent_source_identity;
              REMOVE FIELD withdrawal_reason ON agent_source_identity;
              REMOVE FIELD withdrawal_revision ON agent_source_identity;
              REMOVE FIELD withdrawn_at ON agent_source_identity;
              DELETE script_migration:⟨071_source_withdrawal_surql⟩;
              CREATE episode:prior SET episode_id='episode:prior', source_type='document', source_id='prior', content='prior', t_ingested=d'2025-01-01T00:00:00Z', policy_tags=[];
              CREATE agent_source_identity:prior SET episode_id='episode:prior', public_id='src_prior'",None,namespace).await.expect("prior mapping");
    let before = db
        .select_one("agent_source_identity:prior", namespace)
        .await
        .expect("read")
        .expect("identity");
    let _runtime = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .expect("upgrade");
    let after = db
        .select_one("agent_source_identity:prior", namespace)
        .await
        .expect("read")
        .expect("identity");
    assert_eq!(before, after);
    assert_eq!(
        db.query(
            "SELECT VALUE status FROM script_migration:⟨071_source_withdrawal_surql⟩",
            None,
            namespace
        )
        .await
        .expect("migration"),
        serde_json::json!(["applied"])
    );
}

#[tokio::test]
async fn http_correction_catalog_drift_blocks_admission() {
    let (registry, db, _, tenant) = ready_legacy_fixture().await;
    let namespace = &tenant.namespace_binding.namespace;
    db.query(
        "UPDATE script_migration:⟨072_claim_correction_surql⟩ SET checksum='foreign'",
        None,
        namespace,
    )
    .await
    .expect("drift");
    let error = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .err()
        .expect("drift must block admission")
        .to_string();
    assert!(
        error.contains("072_claim_correction.surql") && error.contains("modified"),
        "{error}"
    );
}

#[tokio::test]
async fn http_claim_withdrawal_catalog_drift_blocks_admission() {
    let (registry, db, _, tenant) = ready_legacy_fixture().await;
    let namespace = &tenant.namespace_binding.namespace;
    db.query(
        "UPDATE script_migration:⟨073_claim_withdrawal_surql⟩ SET checksum='foreign'",
        None,
        namespace,
    )
    .await
    .expect("drift");
    let error = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .err()
        .expect("drift must block admission")
        .to_string();
    assert!(
        error.contains("073_claim_withdrawal.surql") && error.contains("modified"),
        "{error}"
    );
}

#[tokio::test]
async fn recall_admission_limits_one_actor_and_the_whole_namespace_atomically() {
    use memory_mcp::memory::api::{PolicyTagVisibility, RecallDetail};
    let (registry, db, _, tenant) = ready_legacy_fixture().await;
    let runtime = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .expect("runtime");
    let ns = &tenant.namespace_binding.namespace;
    let pages = runtime.mcp_service.recall_pages();
    let ids = ["src_missing".to_owned()];
    let tags = PolicyTagVisibility::new(vec![]);
    let first = pages
        .addressed("principal", &tags, &ids, RecallDetail::Brief)
        .await
        .expect("first");
    db.query(r"
        LET $owner = (SELECT VALUE actor FROM recall_handle LIMIT 1)[0];
        UPDATE recall_handle SET touched=time::now()-1h;
        FOR $i IN 0..63 {
            CREATE recall_handle SET actor=$owner,issuer='seed',touched=time::now(),expires=time::now()+1h,sealed='seed';
        };
        FOR $i IN 0..449 {
            CREATE recall_handle SET actor=string::concat('other',<string>$i),issuer='seed',touched=time::now()-1m,expires=time::now()+1h,sealed='seed';
        };
        ",None,ns).await.expect("saturate both limits");
    let current = pages
        .addressed("principal", &tags, &ids, RecallDetail::Brief)
        .await
        .expect("admit");
    let counts = db
        .query(
            "SELECT actor, count() AS n FROM recall_handle GROUP BY actor ORDER BY n DESC",
            None,
            ns,
        )
        .await
        .expect("remaining");
    let rows = counts.as_array().expect("grouped counts");
    assert_eq!(rows[0]["n"], 64);
    assert_eq!(
        rows.iter().filter_map(|row| row["n"].as_u64()).sum::<u64>(),
        512
    );
    assert!(
        pages
            .refine(
                "principal",
                &tags,
                &first.snapshot,
                &ids,
                RecallDetail::Brief
            )
            .await
            .is_err()
    );
    assert!(
        pages
            .refine(
                "principal",
                &tags,
                &current.snapshot,
                &ids,
                RecallDetail::Brief
            )
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn recall_handle_field_drift_blocks_admission() {
    let (registry, db, _, tenant) = ready_legacy_fixture().await;
    db.query(
        "DEFINE TABLE recall_handle SCHEMAFULL; DEFINE FIELD sealed ON recall_handle TYPE int",
        None,
        &tenant.namespace_binding.namespace,
    )
    .await
    .expect("seed incompatible continuation schema");
    let error = build_runtime_with_options(&registry, &tenant, RuntimeOptions::default())
        .await
        .err()
        .expect("unsafe continuation schema admitted")
        .to_string();
    assert!(error.contains("sealed"), "{error}");
}
