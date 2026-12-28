use super::*;

/// Integration regression: another runner can finish between a retry's
/// initial ledger read and its attempt to take over the reservation.
#[tokio::test]
async fn delayed_migration_retry_cannot_reopen_an_applied_script() {
    let namespace = "migration_delayed_retry";
    let client = SurrealDbClient::connect_in_memory("memory", namespace, "error")
        .await
        .expect("in-memory migration store");
    client
        .apply_migrations(namespace)
        .await
        .expect("finish migrations");
    let id = migration_record_id("075_cyrillic_stemming.surql");
    let completed = client
        .select_one(&id, namespace)
        .await
        .expect("read ledger")
        .expect("completed migration");
    assert_eq!(completed["status"], "applied");

    let claimed = claim_existing_migration(&client, &id, "delayed-runner", namespace)
        .await
        .expect("retry reservation");

    assert!(!claimed, "completed DDL cannot be reserved again");
    assert_eq!(
        client
            .select_one(&id, namespace)
            .await
            .expect("ledger after"),
        Some(completed)
    );
}

/// Integration regression: a reclaimed lease must fence the stale runner's
/// terminal transition even when its backfill found an empty tail.
#[tokio::test]
async fn stale_migration_owner_cannot_mark_applied() {
    let namespace = "migration_stale_applied";
    let client = SurrealDbClient::connect_in_memory("memory", namespace, "error")
        .await
        .expect("in-memory migration store");
    ensure_migration_runner_schema(&client, namespace)
        .await
        .expect("runner schema");
    let id = migration_record_id("057_fact_access_isolation.surql");
    let old_owner = migration_owner();
    create_migration_lease(
        &client,
        &id,
        "057_fact_access_isolation.surql",
        "checksum",
        &old_owner,
        namespace,
    )
    .await
    .expect("initial lease");
    client
        .query(
            "UPDATE script_migration SET lease_expires_at = time::now() - 1s",
            None,
            namespace,
        )
        .await
        .expect("expire the first reservation");
    // Two attempts can run on the same executor thread, or on replicas
    // sharing a PID and worker name. Only the second may finish the script.
    let successor = migration_owner();
    assert!(
        claim_existing_migration(&client, &id, &successor, namespace)
            .await
            .expect("reclaim expired reservation")
    );

    let result = mark_migration_applied(
        &client,
        &id,
        "057_fact_access_isolation.surql",
        "checksum",
        &old_owner,
        namespace,
    )
    .await;

    assert!(result.is_err(), "stale runner must not report readiness");
    let ledger = client
        .select_one(&id, namespace)
        .await
        .expect("read ledger")
        .expect("ledger exists");
    assert_eq!(ledger["status"], "applying");
    assert_eq!(ledger["owner"], successor);
}

#[tokio::test]
async fn stale_migration_owner_cannot_mark_failed() {
    let namespace = "migration_stale_failed";
    let client = SurrealDbClient::connect_in_memory("memory", namespace, "error")
        .await
        .expect("in-memory migration store");
    ensure_migration_runner_schema(&client, namespace)
        .await
        .expect("runner schema");
    let id = migration_record_id("057_fact_access_isolation.surql");
    create_migration_lease(
        &client,
        &id,
        "057_fact_access_isolation.surql",
        "checksum",
        "old-owner",
        namespace,
    )
    .await
    .expect("initial lease");
    client
        .query(
            "UPDATE script_migration SET owner = 'new-owner' WHERE owner = 'old-owner'",
            None,
            namespace,
        )
        .await
        .expect("deterministic lease takeover");
    let before = client
        .select_one(&id, namespace)
        .await
        .expect("ledger before");

    let result = mark_migration_failed(&client, &id, "old-owner", "stale failure", namespace).await;

    assert!(result.is_err(), "stale failure must report lost ownership");
    assert_eq!(
        client
            .select_one(&id, namespace)
            .await
            .expect("ledger after"),
        before
    );
}

#[tokio::test]
async fn catalog_replay_does_not_recreate_index_during_reembedding() {
    let namespace = "reembed_catalog_replay";
    let client = SurrealDbClient::connect_in_memory("memory", namespace, "error")
        .await
        .expect("connect");
    run_migrations(&client, namespace)
        .await
        .expect("initial catalog");
    client
        .query(
            "CREATE embedding_state:fact SET status = 'rebuilding', updated_at = time::now()",
            None,
            namespace,
        )
        .await
        .expect("maintenance marker");
    client
        .query(
            "REMOVE INDEX fact_embedding_hnsw ON TABLE fact",
            None,
            namespace,
        )
        .await
        .expect("remove index");
    let _result = run_migrations(&client, namespace).await;
    let info = client
        .query("INFO FOR TABLE fact", None, namespace)
        .await
        .expect("index definitions");
    assert!(
        !info.to_string().contains("fact_embedding_hnsw"),
        "catalog must leave index ownership to reembed"
    );
}

// Real-store integration cases: IF NOT EXISTS must not make an
// incompatible pre-existing field definition appear ready.
macro_rules! incompatible_fact_access_field {
    ($name:ident, $field:literal, $wrong_type:literal) => {
        #[tokio::test]
        async fn $name() {
            let namespace = stringify!($name);
            let client = SurrealDbClient::connect_in_memory("memory", namespace, "error")
                .await
                .expect("in-memory migration store");
            run_migrations(&client, namespace)
                .await
                .expect("valid schema");
            client
                .query(
                    concat!(
                        "DEFINE FIELD OVERWRITE ",
                        $field,
                        " ON fact_access TYPE ",
                        $wrong_type
                    ),
                    None,
                    namespace,
                )
                .await
                .expect("install incompatible field");

            let error = verify_schema_postconditions(&client, namespace)
                .await
                .expect_err("incompatible field must block readiness");

            assert!(
                error.to_string().contains(concat!("field `", $field, "`")),
                "{error}"
            );
        }
    };
}

incompatible_fact_access_field!(
    fact_access_readiness_rejects_string_counter,
    "access_count",
    "string"
);
incompatible_fact_access_field!(
    fact_access_readiness_rejects_optional_source,
    "source_episode",
    "option<string>"
);
incompatible_fact_access_field!(
    fact_access_readiness_rejects_string_timestamp,
    "last_accessed",
    "string"
);
incompatible_fact_access_field!(
    fact_access_readiness_rejects_union_timestamp,
    "last_accessed",
    "option<datetime> | string"
);
incompatible_fact_access_field!(
    fact_access_readiness_rejects_type_named_in_assertion,
    "last_accessed",
    "string ASSERT $value != 'option<datetime>'"
);

#[test]
fn versioned_migrations_includes_embedding_rebuild_maintenance() {
    assert!(
        versioned_migrations()
            .iter()
            .any(|migration| migration.file_name == "019_embedding_rebuild_maintenance.surql")
    );
    assert!(versioned_migrations().iter().any(|migration| {
        migration.file_name == "020_embedding_job_namespace_progress_flexible.surql"
    }));
    assert!(
        versioned_migrations().iter().any(|migration| {
            migration.file_name == "021_query_log_retrieval_diagnostics.surql"
        })
    );
}

#[test]
fn versioned_migrations_includes_026_cyrillic_fts_active() {
    // 026 is a checksummed part of the upgrade path. 075 subsequently
    // moves Russian stemming ahead of transliteration and rebuilds postings.
    assert!(
        versioned_migrations()
            .iter()
            .any(|migration| migration.file_name == "026_cyrillic_fts_active.surql")
    );
}

#[test]
fn versioned_migrations_includes_027_agent_memory_lifecycle() {
    let migrations = versioned_migrations();
    assert!(
        migrations
            .iter()
            .any(|migration| migration.file_name == "027_agent_memory_lifecycle.surql")
    );
}

#[test]
fn versioned_migrations_includes_028_procedural_memory() {
    let migrations = versioned_migrations();
    assert!(
        migrations
            .iter()
            .any(|migration| migration.file_name == "028_procedural_memory.surql")
    );
}

#[test]
fn versioned_migrations_includes_031_entity_extraction_projection() {
    let migrations = versioned_migrations();
    assert!(
        migrations
            .iter()
            .any(|migration| migration.file_name == "031_entity_extraction_projection.surql")
    );
}

#[test]
fn versioned_migrations_includes_032_scope_free_expand() {
    let migrations = versioned_migrations();
    assert!(migrations.iter().any(|migration| {
        migration.file_name == "032_scope_free_active_namespace_expand.surql"
    }));
}

#[test]
fn versioned_migrations_includes_edge_provenance_schema_fix() {
    assert!(
        versioned_migrations()
            .iter()
            .any(|migration| { migration.file_name == "034_edge_provenance_schema_fix.surql" })
    );
}

#[tokio::test]
async fn provenance_migrations_apply_when_both_are_pending_and_when_034_is_applied() {
    let fresh_namespace = "migration_order_fresh";
    let fresh_client = SurrealDbClient::connect_in_memory("memory", fresh_namespace, "error")
        .await
        .expect("connect fresh in-memory SurrealDB");

    run_migrations(&fresh_client, fresh_namespace)
        .await
        .expect("fresh catalog should apply 034 before nested provenance fields in 022");

    let namespace = "migration_resume_partial";
    let client = SurrealDbClient::connect_in_memory("memory", namespace, "error")
        .await
        .expect("connect partially migrated in-memory SurrealDB");
    let initial_schema = render_sql_template(
        include_str!("../../../migrations/__Initial.surql"),
        client.migration_embedding_dimension(),
    );
    match client
        .execute_migration_script(&initial_schema, namespace)
        .await
    {
        Ok(()) => {}
        Err(MemoryError::Storage(message)) => assert!(
            is_tolerable_initial_schema_error(&message),
            "initial schema failed for an unexpected reason: {message}"
        ),
        Err(error) => panic!("initial schema failed with an unexpected error: {error}"),
    }
    ensure_migration_runner_schema(&client, namespace)
        .await
        .expect("create migration runner schema");
    let migration_034 = versioned_migrations()
        .iter()
        .find(|migration| migration.file_name == "034_edge_provenance_schema_fix.surql")
        .expect("034 is registered");
    apply_versioned_migration(&client, namespace, migration_034)
        .await
        .expect("apply 034 while 022 remains pending");

    run_migrations(&client, namespace)
        .await
        .expect("pending 022 should apply while already-applied 034 remains skipped");

    let migration_034_id = migration_record_id("034_edge_provenance_schema_fix.surql");
    let migration_022_id = migration_record_id("022_structured_provenance.surql");
    assert!(
        client
            .select_one(&migration_034_id, namespace)
            .await
            .expect("read 034 ledger")
            .is_some()
    );
    assert!(
        client
            .select_one(&migration_022_id, namespace)
            .await
            .expect("read 022 ledger")
            .is_some()
    );
}

#[test]
fn versioned_migrations_includes_optional_claim_legacy_identity() {
    assert!(
        versioned_migrations()
            .iter()
            .any(|migration| { migration.file_name == "035_claim_legacy_identity_optional.surql" })
    );
}

#[test]
fn versioned_migrations_includes_migration_runner_state() {
    assert!(
        versioned_migrations()
            .iter()
            .any(|migration| { migration.file_name == "036_migration_runner_state.surql" })
    );
}

#[test]
fn versioned_migrations_includes_039_filesystem_ingestion() {
    assert!(
        versioned_migrations()
            .iter()
            .any(|migration| { migration.file_name == "039_filesystem_ingestion.surql" })
    );
}

#[test]
fn versioned_migrations_includes_056_knowledge_revisions() {
    let migration = versioned_migrations()
        .iter()
        .find(|migration| migration.file_name == "056_knowledge_revisions.surql")
        .expect("knowledge revisions migration");

    assert!(migration.sql.contains("knowledge_revision_clock"));
    assert!(migration.sql.contains("known_revision ON fact"));
    assert!(migration.sql.contains("closed_revision ON claim_relation"));
}

#[test]
fn versioned_migrations_have_no_duplicate_file_names() {
    let mut names: Vec<&str> = versioned_migrations()
        .iter()
        .map(|migration| migration.file_name)
        .collect();
    names.sort_unstable();
    let initial_len = names.len();
    names.dedup();
    assert_eq!(
        names.len(),
        initial_len,
        "duplicate migration file names detected"
    );
}

#[test]
fn validate_migration_identity_accepts_recoverable_in_progress_records() {
    for status in ["applying", "failed"] {
        let existing = serde_json::json!({
            "script_name": "032_scope_free_active_namespace_expand.surql",
            "checksum": "expected-checksum",
            "status": status
        });

        assert!(
            validate_migration_identity(
                &existing,
                "032_scope_free_active_namespace_expand.surql",
                "expected-checksum"
            )
            .is_ok()
        );
    }
}

#[test]
fn validate_migration_identity_rejects_changed_name_or_checksum() {
    let existing = serde_json::json!({
        "script_name": "032_scope_free_active_namespace_expand.surql",
        "checksum": "expected-checksum",
        "status": "applying"
    });

    let name_error = validate_migration_identity(
        &existing,
        "033_claim_identity_version.surql",
        "expected-checksum",
    )
    .expect_err("a changed migration name must fail closed");
    assert!(name_error.to_string().contains("name mismatch"));

    let checksum_error = validate_migration_identity(
        &existing,
        "032_scope_free_active_namespace_expand.surql",
        "different-checksum",
    )
    .expect_err("a changed migration checksum must fail closed");
    assert!(checksum_error.to_string().contains("modified"));
}

#[test]
fn validate_applied_migration_requires_executed_at() {
    let existing = serde_json::json!({
        "script_name": "032_scope_free_active_namespace_expand.surql",
        "checksum": "expected-checksum",
        "status": "applied"
    });

    let error = validate_applied_migration(
        &existing,
        "032_scope_free_active_namespace_expand.surql",
        "expected-checksum",
    )
    .expect_err("applied records need a valid completion timestamp");
    assert!(error.to_string().contains("executed_at"));
}

#[test]
fn validate_applied_migration_allows_dynamic_embedding_checksum_drift_for_008() {
    let existing = serde_json::json!({
        "script_name": "008_fact_semantic_embeddings.surql",
        "checksum": "checksum-from-384-database",
        "executed_at": "2026-04-30T00:00:00Z"
    });

    let result = validate_applied_migration(
        &existing,
        "008_fact_semantic_embeddings.surql",
        "checksum-from-1536-render",
    );

    assert!(result.is_ok());
}

#[test]
fn migration_compatibility_allows_recovery_without_executed_at() {
    for status in ["applying", "failed"] {
        let existing = serde_json::json!({
            "script_name": "032_scope_free_active_namespace_expand.surql",
            "checksum": "expected-checksum",
            "status": status
        });

        validate_applied_migration_compatibility(
            &existing,
            "032_scope_free_active_namespace_expand.surql",
            "expected-checksum",
        )
        .expect("recoverable migration records do not need executed_at");
    }
}

#[test]
fn migration_compatibility_rejects_changed_recovery_record() {
    let existing = serde_json::json!({
        "script_name": "032_scope_free_active_namespace_expand.surql",
        "checksum": "expected-checksum",
        "status": "failed"
    });

    let error = validate_applied_migration_compatibility(
        &existing,
        "032_scope_free_active_namespace_expand.surql",
        "different-checksum",
    )
    .expect_err("recovery must not bypass checksum validation");
    assert!(error.to_string().contains("modified"));
}

#[test]
fn migration_lease_activity_is_conservative() {
    let future = (chrono::Utc::now() + chrono::Duration::minutes(1)).to_rfc3339();
    let past = (chrono::Utc::now() - chrono::Duration::minutes(1)).to_rfc3339();

    assert!(migration_lease_is_active(&serde_json::json!({
        "lease_expires_at": future
    })));
    assert!(!migration_lease_is_active(&serde_json::json!({
        "lease_expires_at": past
    })));
    assert!(!migration_lease_is_active(&serde_json::json!({
        "lease_expires_at": "not-a-datetime"
    })));
    assert!(!migration_lease_is_active(&serde_json::json!({})));
}

#[test]
fn initial_schema_tolerates_known_idempotent_definition_conflicts() {
    let message = [
        "statement 0: The table 'episode' already exists",
        "statement 1: The field 'episode_id' already exists",
        "statement 2: The analyzer 'memory_fts' already exists",
        "statement 3: The index 'fact_content_search' already exists",
        "statement 4: An error occurred: FLEXIBLE can only be used in SCHEMAFULL tables",
    ]
    .join("\n");
    let message = format!("SurrealDB query statement errors:\n{message}");

    for line in message.lines().skip(1) {
        let error = line.split_once(": ").map_or(line, |(_, error)| error);
        assert!(
            is_tolerable_initial_schema_conflict(error),
            "unexpectedly rejected known conflict: {error:?}"
        );
    }
    assert!(is_tolerable_initial_schema_error(&message));
    assert!(is_tolerable_initial_schema_error(
        "The table 'episode' already exists"
    ));
}

#[test]
fn initial_schema_rejects_unknown_or_mixed_definition_errors() {
    assert!(!is_tolerable_initial_schema_error(
        "SurrealDB query statement errors:\\nstatement 0: The table 'episode' already exists\\nstatement 1: analyzer error"
    ));
    assert!(!is_tolerable_initial_schema_error(
        "The table 'future_table' already exists"
    ));
    assert!(!is_tolerable_initial_schema_error(
        "The field 'future_field' already exists"
    ));
    assert!(!is_tolerable_initial_schema_error(
        "The analyzer 'future_analyzer' already exists"
    ));
    assert!(!is_tolerable_initial_schema_error(
        "The index 'future_index' already exists"
    ));
}

#[tokio::test]
async fn schema_postconditions_reject_missing_required_resources() {
    let client = SurrealDbClient::connect_in_memory("test_db", "test", "warn")
        .await
        .expect("in-memory db");

    client
        .query(
            "DEFINE TABLE episode SCHEMAFULL; DEFINE FIELD episode_id ON episode TYPE string;",
            None,
            "test",
        )
        .await
        .expect("seed partial schema");

    let error = verify_schema_postconditions(&client, "test")
        .await
        .expect_err("partial schema must fail readiness");
    let message = error.to_string();
    assert!(message.contains("missing table"));
    assert!(message.contains("entity"));
}

#[tokio::test]
async fn migration_does_not_resubmit_committed_statements_on_transient_error() {
    let namespace = "ddl_once";
    let client = SurrealDbClient::connect_in_memory("upgrade", namespace, "error")
        .await
        .expect("disposable database");
    ensure_migration_runner_schema(&client, namespace)
        .await
        .expect("runner schema");
    let migration = MigrationScript {
        file_name: "partial_commit.surql",
        sql: "DEFINE TABLE IF NOT EXISTS applied_chunk SCHEMALESS;
              CREATE applied_chunk SET submitted = true;
              THROW 'Transaction conflict';",
    };

    let error = apply_versioned_migration(&client, namespace, &migration)
        .await
        .expect_err("the last statement failed");

    assert!(error.to_string().contains("Transaction conflict"));
    let submissions = client
        .query("SELECT VALUE submitted FROM applied_chunk", None, namespace)
        .await
        .expect("read committed statements");
    assert_eq!(submissions, json!([true]));
}

async fn ddl_store(owner: &str) -> (SurrealDbClient, String) {
    let client = SurrealDbClient::connect_in_memory("upgrade", "ddl", "error")
        .await
        .expect("disposable database");
    ensure_migration_runner_schema(&client, "ddl")
        .await
        .expect("runner schema");
    let id = migration_record_id("rebuild.surql");
    create_migration_lease(&client, &id, "rebuild.surql", "checksum", owner, "ddl")
        .await
        .expect("start migration");
    (client, id)
}

#[tokio::test]
async fn long_ddl_extends_its_reservation_before_another_runner_can_take_over() {
    let (client, id) = ddl_store("indexer").await;
    client
        .query(
            "UPDATE script_migration SET lease_expires_at = time::now() + 15s",
            None,
            "ddl",
        )
        .await
        .expect("partly spent lease");
    tokio::time::pause();
    lease::run_ddl(&client, &id, "indexer", "ddl", async {
        tokio::time::advance(Duration::from_secs(12)).await;
        Ok(())
    })
    .await
    .expect("completed index rebuild");
    let long_enough = client
        .query(
            "SELECT VALUE lease_expires_at > time::now() + 20s FROM script_migration",
            None,
            "ddl",
        )
        .await
        .expect("check remaining time");
    assert_eq!(long_enough, json!([true]));
}

#[tokio::test]
async fn long_ddl_does_not_extend_a_successor_lease() {
    let (client, id) = ddl_store("successor").await;
    let before = client.select_one(&id, "ddl").await.expect("original lease");
    tokio::time::pause();
    let result = lease::run_ddl(&client, &id, "old", "ddl", async {
        tokio::time::advance(Duration::from_secs(12)).await;
        Ok(())
    })
    .await;
    std::assert_matches!(result, Err(MemoryError::Storage(_)));
    assert_eq!(client.select_one(&id, "ddl").await.expect("lease"), before);
}
