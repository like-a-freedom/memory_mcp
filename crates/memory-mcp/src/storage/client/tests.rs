use std::sync::{Arc, Mutex};

use super::*;
use crate::storage::table_scope::ReleaseOwnedTable;

#[derive(Clone, Default)]
struct RecordingDbClient {
    namespaces: Arc<Mutex<Vec<String>>>,
}

impl RecordingDbClient {
    fn record(&self, namespace: &str) {
        self.namespaces
            .lock()
            .expect("recording mutex should not be poisoned")
            .push(namespace.to_string());
    }

    fn recorded_namespaces(&self) -> Vec<String> {
        self.namespaces
            .lock()
            .expect("recording mutex should not be poisoned")
            .clone()
    }
}

#[async_trait]
impl DbClient for RecordingDbClient {
    async fn select_one(
        &self,
        _record_id: &str,
        namespace: &str,
    ) -> Result<Option<Value>, MemoryError> {
        self.record(namespace);
        Ok(None)
    }

    async fn select_table(
        &self,
        _table: crate::storage::table_scope::OwnedTable,
        namespace: &str,
    ) -> Result<Vec<Value>, MemoryError> {
        self.record(namespace);
        Ok(Vec::new())
    }

    async fn create(
        &self,
        _record_id: &str,
        _content: Value,
        namespace: &str,
        _temporal_fields: &[&str],
    ) -> Result<Value, MemoryError> {
        self.record(namespace);
        Ok(Value::Null)
    }

    async fn update(
        &self,
        _record_id: &str,
        _content: Value,
        namespace: &str,
        _temporal_fields: &[&str],
    ) -> Result<Value, MemoryError> {
        self.record(namespace);
        Ok(Value::Null)
    }

    async fn query(
        &self,
        _sql: &str,
        _vars: Option<Value>,
        namespace: &str,
    ) -> Result<Value, MemoryError> {
        self.record(namespace);
        Ok(Value::Null)
    }

    async fn apply_migrations(&self, namespace: &str) -> Result<(), MemoryError> {
        self.record(namespace);
        Ok(())
    }
}

#[tokio::test]
async fn bound_db_client_routes_every_operation_to_its_startup_namespace() {
    let recorder = Arc::new(RecordingDbClient::default());
    let bound = BoundDbClient::new(recorder.clone(), "main");

    bound
        .select_one("episode:test")
        .await
        .expect("bound select_one should succeed");
    bound
        .select_table(crate::storage::table_scope::MemoryTables::table("episode"))
        .await
        .expect("bound select_table should succeed");
    bound
        .create(
            "episode:test",
            serde_json::json!({"content": "test"}),
            crate::memory::queries::EPISODE_TEMPORAL_FIELDS,
        )
        .await
        .expect("bound create should succeed");
    bound
        .update(
            "episode:test",
            serde_json::json!({"status": "active"}),
            crate::memory::queries::EPISODE_TEMPORAL_FIELDS,
        )
        .await
        .expect("bound update should succeed");
    bound
        .query("SELECT * FROM episode", None)
        .await
        .expect("bound query should succeed");

    assert_eq!(
        recorder.recorded_namespaces(),
        vec!["main", "main", "main", "main", "main"]
    );
}

/// Scripted `DbClient` fake for exercising `BoundDbClient` query recipes.
#[derive(Clone)]
enum QueryBehavior {
    Rows(Value),
    MissingTable,
    OtherError,
    ErrorOnLaterGroup,
}

struct ScriptedQueryClient {
    behavior: QueryBehavior,
}

#[async_trait]
impl DbClient for ScriptedQueryClient {
    async fn select_one(
        &self,
        _record_id: &str,
        _namespace: &str,
    ) -> Result<Option<Value>, MemoryError> {
        Ok(None)
    }

    async fn select_table(
        &self,
        _table: crate::storage::table_scope::OwnedTable,
        _namespace: &str,
    ) -> Result<Vec<Value>, MemoryError> {
        Ok(Vec::new())
    }

    async fn create(
        &self,
        _record_id: &str,
        _content: Value,
        _namespace: &str,
        _temporal_fields: &[&str],
    ) -> Result<Value, MemoryError> {
        Ok(Value::Null)
    }

    async fn update(
        &self,
        _record_id: &str,
        _content: Value,
        _namespace: &str,
        _temporal_fields: &[&str],
    ) -> Result<Value, MemoryError> {
        Ok(Value::Null)
    }

    async fn query(
        &self,
        sql: &str,
        _vars: Option<Value>,
        _namespace: &str,
    ) -> Result<Value, MemoryError> {
        match &self.behavior {
            QueryBehavior::Rows(value) => Ok(value.clone()),
            QueryBehavior::MissingTable => Err(MemoryError::Storage(
                "The table 'fact' does not exist".to_string(),
            )),
            QueryBehavior::OtherError => Err(MemoryError::Storage("connection lost".to_string())),
            QueryBehavior::ErrorOnLaterGroup if sql.contains("later-group") => Err(
                MemoryError::Storage("later grouped term failed".to_string()),
            ),
            QueryBehavior::ErrorOnLaterGroup => Ok(serde_json::json!([
                [{"id": "first"}],
                [{"id": "later"}]
            ])),
        }
    }

    async fn apply_migrations(&self, _namespace: &str) -> Result<(), MemoryError> {
        Ok(())
    }
}

fn scripted_bound_client(behavior: QueryBehavior) -> BoundDbClient {
    BoundDbClient::new(Arc::new(ScriptedQueryClient { behavior }), "main")
}

#[tokio::test]
async fn query_rows_returns_rows_when_query_succeeds() {
    let rows = serde_json::json!([{"id": "fact:1"}, {"id": "fact:2"}]);
    let bound = scripted_bound_client(QueryBehavior::Rows(rows.clone()));

    let result = bound
        .query_rows("SELECT * FROM fact", None)
        .await
        .expect("query_rows should succeed");

    assert_eq!(result, rows.as_array().cloned().unwrap_or_default());
}

#[tokio::test]
async fn query_rows_returns_empty_for_a_non_array_success_value() {
    let bound = scripted_bound_client(QueryBehavior::Rows(serde_json::json!("not rows")));

    let result = bound.query_rows("SELECT * FROM fact", None).await;

    assert!(
        result
            .expect("successful non-array results degrade to empty")
            .is_empty()
    );
}

#[tokio::test]
async fn query_rows_returns_empty_when_table_missing() {
    let bound = scripted_bound_client(QueryBehavior::MissingTable);

    let result = bound
        .query_rows("SELECT * FROM fact", None)
        .await
        .expect("missing table must degrade to empty rows");

    assert!(result.is_empty());
}

#[tokio::test]
async fn query_rows_propagates_other_errors() {
    let bound = scripted_bound_client(QueryBehavior::OtherError);

    let error = bound
        .query_rows("SELECT * FROM fact", None)
        .await
        .expect_err("non-missing-table errors must propagate");

    std::assert_matches!(error, MemoryError::Storage(message) if message == "connection lost");
}

#[tokio::test]
async fn query_row_groups_preserves_group_order() {
    let groups = serde_json::json!([[{"id": "first"}], [{"id": "second"}]]);
    let bound = scripted_bound_client(QueryBehavior::Rows(groups));

    let result = bound
        .query_row_groups("RETURN [(SELECT first), (SELECT second)]", None, 2)
        .await
        .expect("both ordered groups should be returned");

    assert_eq!(result[0][0]["id"], "first");
    assert_eq!(result[1][0]["id"], "second");
}

#[tokio::test]
async fn query_row_groups_rejects_a_missing_group() {
    let groups = serde_json::json!([[{"id": "first"}]]);
    let bound = scripted_bound_client(QueryBehavior::Rows(groups));

    let error = bound
        .query_row_groups("RETURN [(SELECT first), (SELECT second)]", None, 2)
        .await
        .expect_err("a missing group must not become an empty result");

    std::assert_matches!(error, MemoryError::Storage(message) if message.contains("expected 2"));
}

#[tokio::test]
async fn query_row_groups_propagates_error_in_a_later_group() {
    let bound = scripted_bound_client(QueryBehavior::ErrorOnLaterGroup);

    let error = bound
        .query_row_groups(
            "RETURN [(SELECT first), (SELECT 'later-group' AS marker)]",
            None,
            2,
        )
        .await
        .expect_err("a later group failure must fail the whole grouped read");

    std::assert_matches!(
        error, MemoryError::Storage(message) if message == "later grouped term failed"
    );
}

#[tokio::test]
async fn query_row_groups_keeps_missing_table_compatibility_for_every_group() {
    let bound = scripted_bound_client(QueryBehavior::MissingTable);

    let result = bound
        .query_row_groups(
            "RETURN [(SELECT * FROM fact), (SELECT * FROM fact)]",
            None,
            2,
        )
        .await
        .expect("lazy missing table should degrade to empty result groups");

    assert_eq!(result, vec![Vec::<Value>::new(), Vec::<Value>::new()]);
}

#[tokio::test]
async fn query_first_returns_first_row_when_query_succeeds() {
    let rows = serde_json::json!([{"id": "fact:1"}, {"id": "fact:2"}]);
    let bound = scripted_bound_client(QueryBehavior::Rows(rows));

    let result = bound
        .query_first("SELECT * FROM fact LIMIT 1", None)
        .await
        .expect("query_first should succeed");

    assert_eq!(result, Some(serde_json::json!({"id": "fact:1"})));
}

#[tokio::test]
async fn query_first_returns_none_for_empty_or_missing_table() {
    let bound = scripted_bound_client(QueryBehavior::Rows(serde_json::json!([])));
    assert_eq!(
        bound
            .query_first("SELECT * FROM fact LIMIT 1", None)
            .await
            .expect("empty rows should succeed"),
        None
    );

    let bound = scripted_bound_client(QueryBehavior::MissingTable);
    assert_eq!(
        bound
            .query_first("SELECT * FROM fact LIMIT 1", None)
            .await
            .expect("missing table must degrade to None"),
        None
    );
}

#[tokio::test]
async fn query_first_propagates_other_errors() {
    let bound = scripted_bound_client(QueryBehavior::OtherError);

    let error = bound
        .query_first("SELECT * FROM fact LIMIT 1", None)
        .await
        .expect_err("non-missing-table errors must propagate");

    std::assert_matches!(error, MemoryError::Storage(message) if message == "connection lost");
}

#[tokio::test]
async fn query_propagates_error_in_second_statement() {
    let client = SurrealDbClient::connect_in_memory("test_db", "test", "warn")
        .await
        .expect("in-memory db");

    assert_eq!(client.active_namespace, "test");

    client
        .query(
            "DEFINE ANALYZER memory_fts TOKENIZERS class FILTERS lowercase;",
            None,
            "test",
        )
        .await
        .expect("pre-seed analyzer");

    let result = client
        .query(
            "RETURN 1; DEFINE ANALYZER memory_fts TOKENIZERS class FILTERS lowercase;",
            None,
            "test",
        )
        .await;

    let error = result.expect_err("later statement error must not be ignored");
    assert!(error.to_string().contains("memory_fts"));
}

#[cfg(feature = "eval-support")]
#[tokio::test]
async fn in_memory_client_rejects_a_zero_embedding_dimension() {
    let result =
        SurrealDbClient::connect_in_memory_with_dimension("eval_zero_dimension", "main", "warn", 0)
            .await;

    std::assert_matches!(
        result, Err(MemoryError::ConfigInvalid(message)) if message.contains("dimension must be greater than zero")
    );
}

#[tokio::test]
async fn multi_namespace_constructor_is_rejected() {
    let result = SurrealDbClient::connect_in_memory_with_namespaces(
        "namespace_binding",
        &["main".to_string(), "org".to_string()],
        "warn",
    )
    .await;

    std::assert_matches!(
        result.err(),
        Some(MemoryError::ConfigInvalid(message)) if message.contains("one active namespace")
    );
}

#[tokio::test]
async fn namespace_mismatch_does_not_execute_query() {
    let client = SurrealDbClient::connect_in_memory("namespace_binding", "main", "warn")
        .await
        .expect("in-memory db");

    let error = client
        .select_one("episode:missing", "org")
        .await
        .expect_err("a bound client must reject another namespace");

    std::assert_matches!(
        error, MemoryError::ConfigInvalid(message) if message.contains("not active")
    );
}

#[tokio::test]
async fn scope_free_records_are_writable_after_expand_migration() {
    let client = SurrealDbClient::connect_in_memory("scope_free_migration", "main", "warn")
        .await
        .expect("in-memory db");

    client
        .apply_migrations_impl("main")
        .await
        .expect("all migrations, including 032, should apply");

    client
        .create(
            "episode:scope-free",
            serde_json::json!({
                "episode_id": "episode:scope-free",
                "source_type": "test",
                "source_id": "scope-free-source",
                "content": "scope-free episode",
                "t_ref": "2026-08-12T00:00:00Z",
                "t_ingested": "2026-08-12T00:00:00Z",
                "policy_tags": []
            }),
            "main",
            crate::memory::queries::EPISODE_TEMPORAL_FIELDS,
        )
        .await
        .expect("episode without scope or visibility_scope should be accepted");

    client
        .create(
            "fact:scope-free",
            serde_json::json!({
                "fact_id": "fact:scope-free",
                "fact_type": "note",
                "content": "scope-free fact",
                "quote": "scope-free fact",
                "source_episode": "episode:scope-free",
                "t_valid": "2026-08-12T00:00:00Z",
                "t_ingested": "2026-08-12T00:00:00Z",
                "confidence": 1.0,
                "entity_links": [],
                "policy_tags": [],
                "provenance": {}
            }),
            "main",
            crate::knowledge::queries::FACT_TEMPORAL_FIELDS,
        )
        .await
        .expect("fact without scope should be accepted");

    let episode = client
        .select_one("episode:scope-free", "main")
        .await
        .expect("select episode")
        .expect("episode exists");
    assert!(episode.get("scope").is_none());
    assert!(episode.get("visibility_scope").is_none());

    let fact = client
        .select_one("fact:scope-free", "main")
        .await
        .expect("select fact")
        .expect("fact exists");
    assert!(fact.get("scope").is_none());
    assert!(fact.get("visibility_scope").is_none());
}

#[tokio::test]
async fn statement_deadline_is_reported_as_a_database_timeout() {
    let client = SurrealDbClient::connect_in_memory("deadline", "test", "warn")
        .await
        .expect("isolated store");
    let error = client
        .query(
            "SELECT VALUE { SLEEP 50ms; RETURN 1; } FROM [true] TIMEOUT 1ms",
            None,
            "test",
        )
        .await
        .expect_err("the statement must be cancelled");
    assert_eq!(error.code(), "database_timeout", "{error}");
}

// Integration: a duplicate definition during idempotent replay is not a failed upgrade.
#[tokio::test]
async fn successful_catalog_replay_does_not_report_an_outage() {
    let client = SurrealDbClient::connect_in_memory("replay", "main", "warn")
        .await
        .expect("isolated store");
    client.apply_migrations("main").await.expect("first run");
    let capture = crate::logging::capture::install();
    crate::logging::correlation::scope("req_schema_replay", client.apply_migrations("main"))
        .await
        .expect("idempotent replay");
    assert!(
        !capture
            .lines()
            .iter()
            .any(|line| line.contains("req_schema_replay") && line.contains("ERROR"))
    );
}

// Integration: the migration owner can identify a real postcondition failure.
#[tokio::test]
async fn rejected_catalog_reports_the_final_failure_without_sql_or_namespace() {
    let client = SurrealDbClient::connect_in_memory("drift", "private_namespace", "warn")
        .await
        .expect("isolated store");
    client
        .apply_migrations("private_namespace")
        .await
        .expect("first run");
    client
        .query(
            "REMOVE INDEX agent_source_dependency_source ON agent_source_dependency",
            None,
            "private_namespace",
        )
        .await
        .expect("simulate catalog drift");
    let capture = crate::logging::capture::install();
    let error = crate::logging::correlation::scope(
        "req_schema_drift",
        client.apply_migrations("private_namespace"),
    )
    .await
    .expect_err("missing index must block admission");
    let lines: Vec<_> = capture
        .lines()
        .into_iter()
        .filter(|line| line.contains("req_schema_drift") && line.contains("ERROR"))
        .collect();
    assert_eq!(lines.len(), 1);
    let line = &lines[0];
    assert!(line.contains("schema.init.error"), "{line}");
    assert!(line.contains(error.code()), "{line}");
    assert!(!line.contains("private_namespace"));
    assert!(!line.contains("agent_source_dependency"));
}

// Integration: a contended singleton is handled by the lock owner.
#[tokio::test]
async fn busy_catalog_lock_does_not_report_a_database_outage() {
    use crate::storage::coordination;
    let client = SurrealDbClient::connect_in_memory("busy", "main", "warn")
        .await
        .expect("isolated store");
    let owner = coordination::acquire(&client, "main")
        .await
        .expect("first owner");
    let capture = crate::logging::capture::install();
    let second = crate::logging::correlation::scope(
        "req_schema_busy",
        coordination::acquire(&client, "main"),
    )
    .await;
    coordination::release(&client, "main", &owner)
        .await
        .expect("original owner");
    std::assert_matches!(second, Err(MemoryError::Unavailable(_)));
    assert!(!capture.lines().iter().any(|line| line.contains("req_schema_busy") && line.contains("db.execute_query.error")));
}

// Integration: fail one statement inside the real database adapter.
#[tokio::test]
async fn recall_statement_failure_reports_the_error_level_without_sql_or_values() {
    let client = SurrealDbClient::connect_in_memory("failure", "private_namespace", "warn")
        .await
        .expect("isolated store");
    let capture = crate::logging::capture::install();
    let result = crate::logging::correlation::scope(
        "req_statement_failure",
        crate::logging::recall::RecallStage::StrictSearch.measure(client.query_once(
            "THROW $secret",
            Some(json!({"secret": "private value"})),
            "private_namespace",
        )),
    )
    .await;
    let error = result.expect_err("the statement must fail");
    let line = capture
        .lines()
        .into_iter()
        .find(|l| l.contains("req_statement_failure") && l.contains("db.execute_query.error"))
        .expect("correlated statement failure");
    assert!(line.contains("ERROR"), "{line}");
    assert!(line.contains(error.code()), "{line}");
    assert!(line.contains("recall_stage=strict_search"), "{line}");
    assert!(!line.contains("private"));
    assert!(!line.contains("vars_count"));
    assert!(!line.contains("THROW"));
}

// Integration: use the real adapter with an already exhausted request budget.
#[tokio::test]
async fn recall_timeout_identifies_the_stage_without_logging_the_namespace_or_sql() {
    let client = SurrealDbClient::connect_in_memory("deadline", "private_namespace", "warn")
        .await
        .expect("isolated store");
    let store = crate::memory::episode_store::EpisodeStoreClient::new(
        Arc::new(client),
        "private_namespace",
    );
    let capture = crate::logging::capture::install();
    let read = store.observation_snapshot(crate::models::TemporalContextQuery {
        valid_at: None,
        known_at: None,
        known_revision: None,
    });
    let result = crate::logging::correlation::scope(
        "req_snapshot_deadline",
        crate::platform::request_budget::scope(Instant::now(), read),
    )
    .await;
    std::assert_matches!(result.err(), Some(MemoryError::DatabaseTimeout));
    let line = capture
        .lines()
        .into_iter()
        .find(|l| l.contains("req_snapshot_deadline") && l.contains("db.execute_query.error"))
        .expect("database failure correlated to this recall");
    assert!(line.contains("database_timeout"), "{line}");
    assert!(line.contains("recall_stage=snapshot"), "{line}");
    assert!(line.contains("duration_ms="), "{line}");
    assert!(!line.contains("private_namespace"));
    assert!(!line.contains("sql="));
}
