//! SurrealDB client implementation.

mod connection;
mod inventory;
mod maintenance;

use std::collections::HashMap;
use std::sync::Arc;
#[cfg(feature = "eval-support")]
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde_json::{Value, json};
use surrealdb::Surreal;
use surrealdb::engine::local::Db;
use surrealdb::engine::remote::ws::Client;
use surrealdb::types::Value as SurrealValue;

use crate::error::MemoryError;
use crate::logging::{LogLevel, StdoutLogger};
use crate::platform::persistence::transactions::{DbRetryPolicy, with_db_retry_policy};

use super::helpers::is_missing_table_error;
use super::json_conversion::surreal_records_to_json;
use super::queries::{build_create_query, build_select_one_query, build_update_query};

/// Low-level database operations used by startup, migrations, and test fixtures.
///
/// The namespace argument is intentionally retained at this infrastructure
/// boundary while ordinary production code uses [`BoundDbClient`] and narrow
/// namespace-bound stores. It is not a request-level routing API and must not be
/// threaded into MCP, CLI, lifecycle, or domain method contracts.
#[async_trait]
pub trait DbClient: Send + Sync {
    /// Selects a single record by ID.
    async fn select_one(
        &self,
        record_id: &str,
        namespace: &str,
    ) -> Result<Option<Value>, MemoryError>;

    /// Selects all records from a table the caller's context owns.
    ///
    /// Takes an [`OwnedTable`] rather than a `&str`, so a table name can only
    /// be produced by the bounded context that claims it. The previous
    /// allowlist named ten of the twenty-three tables the migrations create,
    /// and the thirteen it missed were reachable by no caller at all — a
    /// `triple` query met `ConfigInvalid`, phrased as a configuration problem
    /// for what is really a missing list entry.
    async fn select_table(
        &self,
        table: crate::storage::table_scope::OwnedTable,
        namespace: &str,
    ) -> Result<Vec<Value>, MemoryError>;

    /// Creates a new record.
    /// `temporal_fields` names the record's datetime columns, so they are
    /// written as Surreal `datetime` values rather than as the RFC-3339
    /// strings they arrive as. The caller is the only thing that knows which
    /// columns those are for the table it is writing, and the port used to
    /// guess — which is how a claim's `observed_at` came back from the driver
    /// as a string and was refused.
    async fn create(
        &self,
        record_id: &str,
        content: Value,
        namespace: &str,
        temporal_fields: &[&str],
    ) -> Result<Value, MemoryError>;

    /// Updates an existing record.
    ///
    /// `temporal_fields` is the caller's table's datetime columns, for the
    /// same reason `create` takes it: which columns are datetimes is a
    /// property of the table, and the table belongs to a context.
    async fn update(
        &self,
        record_id: &str,
        content: Value,
        namespace: &str,
        temporal_fields: &[&str],
    ) -> Result<Value, MemoryError>;

    /// Executes a raw SQL query and returns JSON results.
    async fn query(
        &self,
        sql: &str,
        vars: Option<Value>,
        namespace: &str,
    ) -> Result<Value, MemoryError>;

    /// Submit one read. Adapters implementing retries must bypass them here.
    async fn query_once(
        &self,
        sql: &str,
        vars: Option<Value>,
        namespace: &str,
    ) -> Result<Value, MemoryError> {
        self.query(sql, vars, namespace).await
    }

    /// Executes all statements inside one database transaction. Implementors
    /// that cannot provide atomic transactions fail closed rather than falling
    /// back to a sequence of ordinary queries.
    async fn transaction_query(
        &self,
        _sql: &str,
        _vars: Option<Value>,
        _namespace: &str,
    ) -> Result<(), MemoryError> {
        Err(MemoryError::Unavailable(
            "database adapter does not support atomic transaction queries".into(),
        ))
    }

    /// Applies database migrations for a namespace.
    async fn apply_migrations(&self, namespace: &str) -> Result<(), MemoryError>;
}

/// Storage capability used by Context Assembly.
///
/// This deliberately exposes only retrieval, graph-expansion, provenance, and
/// access-log operations needed by the context domain. The legacy [`DbClient`]
/// remains the infrastructure adapter for now; callers in Context Assembly
/// depend on this narrower seam instead of the full database surface.
pub struct ContextFactQuery<'a> {
    pub cutoff: &'a str,
    pub query_contains: Option<&'a str>,
    pub limit: i32,
    pub fact_types: &'a [String],
}

/// Database adapter bound to the Active Namespace selected at startup.
///
/// The low-level `DbClient` remains namespace-parameterized for startup,
/// migrations, adapter compatibility, and explicit test fixtures. This adapter
/// is the production seam for namespace-free stores: callers can perform
/// operations, but cannot choose another namespace per call.
#[derive(Clone)]
pub struct BoundDbClient {
    pub(crate) db: Arc<dyn DbClient>,
    namespace: String,
    /// Fault injector consulted by the outbox commit path. The
    /// production default is [`NoFaults`]; the per-tenant runtime
    /// overrides it via [`Self::set_fault_injector`].
    ///
    /// Field exists only when the HTTP SaaS profile is compiled
    /// in; stdio builds carry the default [`NoFaults`] and never
    /// touch the outbox commit path.
    #[cfg(feature = "streamable-http")]
    pub fault_injector: Arc<dyn crate::platform::fault_injection::FaultInjector>,
}

impl BoundDbClient {
    #[cfg_attr(not(any(test, feature = "test-fixtures")), allow(dead_code))]
    pub fn new(db: Arc<dyn DbClient>, namespace: impl Into<String>) -> Self {
        Self {
            db,
            namespace: namespace.into(),
            #[cfg(feature = "streamable-http")]
            fault_injector: Arc::new(crate::platform::fault_injection::NoFaults),
        }
    }

    /// Override the fault injector consulted by the outbox
    /// commit path. Used by `TenantRuntime` so the
    /// composition-owned injector reaches the per-tenant
    /// store clients without an explicit constructor
    /// argument everywhere.
    #[cfg(feature = "streamable-http")]
    pub fn set_fault_injector(
        &mut self,
        injector: Arc<dyn crate::platform::fault_injection::FaultInjector>,
    ) {
        self.fault_injector = injector;
    }

    pub(crate) async fn select_one(&self, record_id: &str) -> Result<Option<Value>, MemoryError> {
        self.db.select_one(record_id, &self.namespace).await
    }

    pub(crate) async fn query(&self, sql: &str, vars: Option<Value>) -> Result<Value, MemoryError> {
        self.db.query(sql, vars, &self.namespace).await
    }

    pub(crate) async fn transaction_query(
        &self,
        sql: &str,
        vars: Option<Value>,
    ) -> Result<(), MemoryError> {
        self.db.transaction_query(sql, vars, &self.namespace).await
    }

    /// Runs a query and returns its result rows.
    ///
    /// Concentrates the store-wide recipe: a missing table degrades to an
    /// empty result set (stores are created lazily by migrations), while any
    /// other storage error propagates.
    pub(crate) async fn query_rows(
        &self,
        sql: &str,
        vars: Option<Value>,
    ) -> Result<Vec<Value>, MemoryError> {
        Self::rows(self.db.query(sql, vars, &self.namespace).await)
    }

    pub(crate) async fn query_rows_once(
        &self,
        sql: &str,
        vars: Option<Value>,
    ) -> Result<Vec<Value>, MemoryError> {
        Self::rows(self.db.query_once(sql, vars, &self.namespace).await)
    }

    fn rows(result: Result<Value, MemoryError>) -> Result<Vec<Value>, MemoryError> {
        match result {
            Ok(Value::Array(rows)) => Ok(rows),
            Ok(_) => Ok(Vec::new()),
            Err(MemoryError::Storage(message)) if is_missing_table_error(&message) => Ok(vec![]),
            Err(err) => Err(err),
        }
    }

    /// Runs one query that returns an ordered array of independent row groups.
    /// A malformed or incomplete response is an error: callers must not treat
    /// an omitted group as an empty result because that changes retrieval order.
    pub(crate) async fn query_row_groups(
        &self,
        sql: &str,
        vars: Option<Value>,
        expected_groups: usize,
    ) -> Result<Vec<Vec<Value>>, MemoryError> {
        match self.db.query(sql, vars, &self.namespace).await {
            Ok(Value::Array(groups)) if groups.len() == expected_groups => groups
                .into_iter()
                .enumerate()
                .map(|(index, group)| match group {
                    Value::Array(rows) => Ok(rows),
                    _ => Err(MemoryError::Storage(format!(
                        "grouped query result {index} is not a row array"
                    ))),
                })
                .collect(),
            Ok(Value::Array(groups)) => Err(MemoryError::Storage(format!(
                "grouped query returned {} groups; expected {expected_groups}",
                groups.len()
            ))),
            Ok(_) => Err(MemoryError::Storage(
                "grouped query returned a non-array result".to_string(),
            )),
            Err(MemoryError::Storage(message)) if is_missing_table_error(&message) => {
                Ok(vec![Vec::new(); expected_groups])
            }
            Err(err) => Err(err),
        }
    }

    /// Runs a query and returns its first result row, if any.
    ///
    /// Same missing-table degradation as [`Self::query_rows`].
    pub(crate) async fn query_first(
        &self,
        sql: &str,
        vars: Option<Value>,
    ) -> Result<Option<Value>, MemoryError> {
        let rows = self.query_rows(sql, vars).await?;
        Ok(rows.into_iter().next())
    }

    pub(crate) async fn select_table(
        &self,
        table: crate::storage::table_scope::OwnedTable,
    ) -> Result<Vec<Value>, MemoryError> {
        self.db.select_table(table, &self.namespace).await
    }

    pub(crate) async fn create(
        &self,
        record_id: &str,
        content: Value,
        temporal_fields: &[&str],
    ) -> Result<Value, MemoryError> {
        self.db
            .create(record_id, content, &self.namespace, temporal_fields)
            .await
    }

    pub(crate) async fn update(
        &self,
        record_id: &str,
        content: Value,
        temporal_fields: &[&str],
    ) -> Result<Value, MemoryError> {
        self.db
            .update(record_id, content, &self.namespace, temporal_fields)
            .await
    }

    pub(crate) fn namespace(&self) -> &str {
        &self.namespace
    }

    pub(crate) async fn apply_migrations(&self) -> Result<(), MemoryError> {
        self.db.apply_migrations(&self.namespace).await
    }
}

/// Unified database client that works with both embedded and remote SurrealDB.
pub struct SurrealDbClient {
    engine: DbEngine,
    active_namespace: String,
    active_database: Option<String>,
    logger: StdoutLogger,
    fact_embedding_dimension: usize,
    /// Revision writes serialize on one database clock row. Queue writes from
    /// this client before opening a transaction to avoid a local conflict
    /// storm; conflicts from other processes still use the bounded retry.
    revision_transaction_lock: tokio::sync::Mutex<()>,
    #[cfg(feature = "eval-support")]
    eval_query_observer: OnceLock<Arc<dyn QueryObserver>>,
}

/// One successful SQL execution observed at the storage funnel (ADR-0082).
///
/// Carries only the closed-vocabulary op name, the SQL text, and the already
/// measured duration — no request id, tenant, or row data.
#[cfg(feature = "eval-support")]
#[derive(Debug, Clone)]
pub struct SqlObservation {
    pub op: &'static str,
    pub sql: String,
    pub micros: u64,
}

/// Eval-only seam over the SQL funnel; installed once per client (ADR-0082).
#[cfg(feature = "eval-support")]
pub trait QueryObserver: Send + Sync + 'static {
    fn observe(&self, obs: &SqlObservation);

    /// Receives separate in-process revision-clock wait and successful
    /// transaction durations. Other observations need not implement this
    /// optional benchmark signal.
    fn observe_revision_transaction(&self, _lock_wait_micros: u64, _transaction_micros: u64) {}
}

enum DbEngine {
    Local(Arc<Surreal<Db>>),
    Remote(Arc<Surreal<Client>>),
    /// Embedded test backend (in-memory kv). Test fixtures and
    /// bootstrap use this; production never opens a Mem engine.
    /// The handle is `Surreal<Db>` underneath because `Mem` is
    /// just a configuration marker; the actual kv engine is in-memory.
    Mem(Arc<Surreal<Db>>),
}

impl SurrealDbClient {
    /// Gracefully shuts down the bound SurrealDB connection. Embedded
    /// backends use this to release the on-disk store lock before reopening a
    /// database during maintenance or a controlled process restart.
    pub async fn shutdown(&self) -> Result<(), MemoryError> {
        let result = match &self.engine {
            DbEngine::Local(db) | DbEngine::Mem(db) => db.shutdown().await,
            DbEngine::Remote(db) => db.shutdown().await,
        };
        result.map_err(|_| MemoryError::Unavailable("database shutdown failed".into()))
    }

    /// Installs the eval-only SQL observer (ADR-0082). The first caller wins;
    /// later calls are no-ops so a re-wrap cannot double-count statements.
    #[cfg(feature = "eval-support")]
    pub fn set_eval_query_observer(&self, obs: Arc<dyn QueryObserver>) {
        let _ = self.eval_query_observer.set(obs);
    }

    fn ensure_active_namespace(&self, namespace: &str) -> Result<(), MemoryError> {
        (namespace == self.active_namespace).ok_or_else(|| {
            MemoryError::ConfigInvalid(format!(
                "namespace `{namespace}` is not active; this process is bound to `{}`",
                self.active_namespace
            ))
        })
    }

    /// Records the selected database name for maintenance operations on an
    /// already-bound SDK client whose binding happened outside this adapter.
    #[cfg(feature = "streamable-http")]
    pub(crate) fn with_database_identity(mut self, database: impl Into<String>) -> Self {
        self.active_database = Some(database.into());
        self
    }

    /// Ask the connected SurrealDB instance for its semantic version.
    pub async fn server_version(&self, namespace: &str) -> Result<Option<String>, MemoryError> {
        self.ensure_active_namespace(namespace)?;
        let version = match &self.engine {
            DbEngine::Local(db) => db.version().await,
            DbEngine::Mem(db) => db.version().await,
            DbEngine::Remote(db) => db.version().await,
        }
        .map_err(|err| MemoryError::Storage(format!("SurrealDB version lookup failed: {err}")))?;

        Ok(Some(format!("SurrealDB {version}")))
    }

    /// Logs a database operation event.
    fn log_op(&self, op: &str, details: Vec<(&str, Value)>) {
        let mut event = HashMap::new();
        event.insert("op".to_string(), Value::String(op.to_string()));
        for (key, value) in details {
            event.insert(key.to_string(), value);
        }
        self.logger.log(event, LogLevel::Debug);
    }

    /// Applies database schema migrations.
    ///
    /// The migration runtime lives in [`super::migrations`] (C5); this method
    /// keeps the namespace gate and delegates the run.
    pub async fn apply_migrations_impl(&self, namespace: &str) -> Result<(), MemoryError> {
        self.ensure_active_namespace(namespace)?;
        super::migrations::run_migrations(self, namespace).await
    }

    /// Embedding dimension used to render migration SQL templates (C5 seam).
    pub(crate) fn migration_embedding_dimension(&self) -> usize {
        self.fact_embedding_dimension
    }

    /// Logger for migration events (C5 seam).
    pub(crate) fn migration_logger(&self) -> &StdoutLogger {
        &self.logger
    }

    /// Execute a query that returns a SurrealValue (internal helper).
    async fn maintenance_query(
        &self,
        sql: &str,
        vars: Option<Value>,
    ) -> Result<Value, MemoryError> {
        let result = sql_query_take(self, &self.active_namespace, sql, vars).await?;
        Ok(super::json_conversion::surreal_to_json(result))
    }

    async fn execute_query(
        &self,
        sql: &str,
        vars: Option<Value>,
        namespace: &str,
    ) -> Result<SurrealValue, MemoryError> {
        self.execute_with_policy(sql, vars, namespace, &DbRetryPolicy::default())
            .await
    }

    async fn execute_with_policy(
        &self,
        sql: &str,
        vars: Option<Value>,
        namespace: &str,
        policy: &DbRetryPolicy,
    ) -> Result<SurrealValue, MemoryError> {
        let timer = Instant::now();
        self.logger.log(
            build_db_execute_event(
                "db.execute_query.start",
                namespace,
                sql,
                vars.as_ref(),
                None,
                None,
            ),
            LogLevel::Debug,
        );

        let vars_for_retry = vars.clone();
        let result = with_db_retry_policy("execute_query", policy, &self.logger, || {
            self.execute_sql_with_timing(sql, vars_for_retry.clone(), namespace)
        })
        .await;

        match result {
            Ok(value) => {
                self.logger.log(
                    build_db_execute_event(
                        "db.execute_query.done",
                        namespace,
                        sql,
                        vars.as_ref(),
                        Some(timer.elapsed()),
                        None,
                    ),
                    LogLevel::Debug,
                );
                #[cfg(feature = "eval-support")]
                if let Some(observer) = self.eval_query_observer.get() {
                    observer.observe(&SqlObservation {
                        op: "db.execute_query",
                        sql: sql.to_owned(),
                        micros: u64::try_from(timer.elapsed().as_micros()).unwrap_or(u64::MAX),
                    });
                }
                Ok(value)
            }
            Err(err) => {
                if matches!(err, MemoryError::DatabaseTimeout) {
                    self.logger.log(
                        HashMap::from([
                            ("op".into(), json!("db.execute_query.error")),
                            ("duration_ms".into(), json!(duration_ms(timer.elapsed()))),
                            ("error_code".into(), json!(err.code())),
                        ]),
                        err.log_level(),
                    );
                } else {
                    self.logger.log(
                        build_db_execute_event(
                            "db.execute_query.error",
                            namespace,
                            sql,
                            vars.as_ref(),
                            Some(timer.elapsed()),
                            Some(&err),
                        ),
                        LogLevel::Debug,
                    );
                }
                Err(err)
            }
        }
    }

    /// Submit a schema script once. Earlier statements may already have
    /// committed when a later one fails, and a client timeout does not
    /// cancel a server-side rebuild. Only the migration runner owns replay.
    pub(crate) async fn execute_migration_script(
        &self,
        sql: &str,
        namespace: &str,
    ) -> Result<(), MemoryError> {
        let timer = Instant::now();
        self.logger.log(
            build_db_execute_event(
                "db.execute_raw_query.start",
                namespace,
                sql,
                None,
                None,
                None,
            ),
            LogLevel::Debug,
        );

        let policy = DbRetryPolicy {
            per_attempt_timeout: super::v4_maintenance::rebuild_timeout(),
            ..DbRetryPolicy::single_attempt()
        };
        let result = with_db_retry_policy("execute_raw_query", &policy, &self.logger, || {
            sql_query_take(self, namespace, sql, None)
        })
        .await
        .map(|_| ());

        match result {
            Ok(()) => {
                self.logger.log(
                    build_db_execute_event(
                        "db.execute_raw_query.done",
                        namespace,
                        sql,
                        None,
                        Some(timer.elapsed()),
                        None,
                    ),
                    LogLevel::Debug,
                );
                #[cfg(feature = "eval-support")]
                if let Some(observer) = self.eval_query_observer.get() {
                    observer.observe(&SqlObservation {
                        op: "db.execute_raw_query",
                        sql: sql.to_owned(),
                        micros: u64::try_from(timer.elapsed().as_micros()).unwrap_or(u64::MAX),
                    });
                }
                Ok(())
            }
            Err(err) => {
                self.logger.log(
                    build_db_execute_event(
                        "db.execute_raw_query.error",
                        namespace,
                        sql,
                        None,
                        Some(timer.elapsed()),
                        Some(&err),
                    ),
                    LogLevel::Debug,
                );
                Err(err)
            }
        }
    }

    /// Shared SQL execution: runs a query and extracts the first SurrealValue result.
    async fn execute_sql_with_timing(
        &self,
        sql: &str,
        vars: Option<Value>,
        namespace: &str,
    ) -> Result<SurrealValue, MemoryError> {
        sql_query_take(self, namespace, sql, vars).await
    }
}

/// Runs a SurrealDB query with optional variable bindings on the correct engine
/// and extracts the first result value.
async fn sql_query_take(
    client: &SurrealDbClient,
    namespace: &str,
    sql: &str,
    vars: Option<Value>,
) -> Result<SurrealValue, MemoryError> {
    client.ensure_active_namespace(namespace)?;
    match &client.engine {
        DbEngine::Local(db) => run_query_take(&**db, sql, vars).await,
        DbEngine::Mem(db) => run_query_take(&**db, sql, vars).await,
        DbEngine::Remote(db) => run_query_take(&**db, sql, vars).await,
    }
}

/// Runs a query on any connection and extracts the first result.
async fn run_query_take(
    db: &surrealdb::Surreal<impl surrealdb::Connection>,
    sql: &str,
    vars: Option<Value>,
) -> Result<SurrealValue, MemoryError> {
    let mut q = db.query(sql);
    if let Some(v) = vars {
        q = q.bind(v);
    }
    let mut response = q
        .await
        .map_err(|err| MemoryError::Storage(format!("SurrealDB query failed: {err}")))?;

    let mut statement_errors = response.take_errors().into_iter().collect::<Vec<_>>();
    if !statement_errors.is_empty() {
        statement_errors.sort_by_key(|(index, _)| *index);
        if matches!(
            statement_errors[0].1.details(),
            surrealdb::types::ErrorDetails::Query(Some(
                surrealdb::types::QueryError::TimedOut { .. }
            ))
        ) {
            return Err(MemoryError::DatabaseTimeout);
        }
        let details = statement_errors
            .into_iter()
            .map(|(index, error)| format!("statement {index}: {error}"))
            .collect::<Vec<_>>()
            .join("\n");
        return Err(MemoryError::Storage(format!(
            "SurrealDB query statement errors:\n{details}"
        )));
    }

    response
        .take::<SurrealValue>(0)
        .map_err(|err| MemoryError::Storage(format!("SurrealDB take failed: {err}")))
}

async fn run_transaction_query<C: surrealdb::Connection>(
    db: &Surreal<C>,
    sql: &str,
    vars: Option<Value>,
) -> Result<(), MemoryError> {
    let transaction = db
        .clone()
        .begin()
        .await
        .map_err(|error| transaction_error("begin", &error.to_string()))?;
    let mut query = transaction.query(sql);
    if let Some(vars) = vars {
        query = query.bind(vars);
    }
    let mut response = match query.await {
        Ok(response) => response,
        Err(error) => {
            let _ = transaction.cancel().await;
            return Err(transaction_error("query", &error.to_string()));
        }
    };
    let mut statement_errors = response.take_errors().into_iter().collect::<Vec<_>>();
    if !statement_errors.is_empty() {
        statement_errors.sort_by_key(|(index, _)| *index);
        let is_conflict = statement_errors.iter().any(|(_, error)| {
            let message = error.to_string();
            let lowered = message.to_ascii_lowercase();
            lowered.contains("transaction conflict") || lowered.contains("write conflict")
        });
        let is_duplicate = statement_errors
            .iter()
            .any(|(_, error)| is_record_already_exists_error(&error.to_string()));
        let _ = transaction.cancel().await;
        return Err(if is_conflict {
            MemoryError::Storage("Transaction conflict".into())
        } else if is_duplicate {
            MemoryError::Storage("record already exists".into())
        } else {
            MemoryError::Storage("transaction statement failed".into())
        });
    }
    transaction
        .commit()
        .await
        .map_err(|error| transaction_error("commit", &error.to_string()))?;
    Ok(())
}

fn transaction_error(stage: &str, message: &str) -> MemoryError {
    let lowered = message.to_ascii_lowercase();
    if lowered.contains("transaction conflict") || lowered.contains("write conflict") {
        MemoryError::Storage("Transaction conflict".into())
    } else {
        MemoryError::Storage(format!("transaction {stage} failed"))
    }
}

pub(crate) fn is_record_already_exists_error(message: &str) -> bool {
    let lowered = message.to_ascii_lowercase();
    lowered.contains("already exists")
        && (lowered.contains("record") || lowered.contains("script_migration"))
}

fn duration_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

fn bind_var_count(vars: Option<&Value>) -> usize {
    match vars {
        Some(Value::Object(map)) => map.len(),
        Some(Value::Array(values)) => values.len(),
        Some(Value::Null) | None => 0,
        Some(_) => 1,
    }
}

fn record_id_log_detail(record_id: &str) -> (&'static str, Value) {
    (
        "record_id_chars",
        Value::Number(serde_json::Number::from(record_id.chars().count())),
    )
}

fn build_db_execute_event(
    op: &str,
    namespace: &str,
    sql: &str,
    vars: Option<&Value>,
    duration: Option<Duration>,
    error: Option<&MemoryError>,
) -> HashMap<String, Value> {
    let mut event = HashMap::from([
        ("op".to_string(), json!(op)),
        ("namespace".to_string(), json!(namespace)),
        ("sql".to_string(), json!(sql)),
        ("vars_count".to_string(), json!(bind_var_count(vars))),
    ]);
    if let Some(duration) = duration {
        event.insert("duration_ms".to_string(), json!(duration_ms(duration)));
    }
    if let Some(error) = error {
        event.insert("error_code".to_string(), json!(error.code()));
    }
    event
}

#[async_trait]
impl DbClient for SurrealDbClient {
    async fn select_one(
        &self,
        record_id: &str,
        namespace: &str,
    ) -> Result<Option<Value>, MemoryError> {
        self.log_op(
            "db.select_one",
            vec![
                record_id_log_detail(record_id),
                ("namespace", Value::String(namespace.to_string())),
            ],
        );

        let (sql, bind) = build_select_one_query(record_id);

        let surreal_val = match self
            .execute_query(&sql, bind.map(|b| json!({"id": b})), namespace)
            .await
        {
            Ok(value) => value,
            Err(MemoryError::Storage(message)) if is_missing_table_error(&message) => {
                return Ok(None);
            }
            Err(err) => return Err(err),
        };

        let result = surreal_records_to_json(surreal_val).into_iter().next();

        self.log_op(
            "db.select_one.result",
            vec![
                record_id_log_detail(record_id),
                ("found", Value::Bool(result.is_some())),
            ],
        );

        Ok(result)
    }

    async fn select_table(
        &self,
        table: crate::storage::table_scope::OwnedTable,
        namespace: &str,
    ) -> Result<Vec<Value>, MemoryError> {
        // No allowlist to consult: the table can only be an `OwnedTable`, and
        // only the context that declares it can produce one.
        self.log_op(
            "db.select_table",
            vec![
                ("table", Value::String(table.as_str().to_string())),
                ("namespace", Value::String(namespace.to_string())),
            ],
        );

        let sql = format!("SELECT * FROM {table}");
        let surreal_val = match self.execute_query(&sql, None, namespace).await {
            Ok(value) => value,
            Err(MemoryError::Storage(message)) if is_missing_table_error(&message) => {
                return Ok(Vec::new());
            }
            Err(err) => return Err(err),
        };
        let results = surreal_records_to_json(surreal_val);

        self.log_op(
            "db.select_table.result",
            vec![(
                "count",
                Value::Number(serde_json::Number::from(results.len())),
            )],
        );

        Ok(results)
    }

    #[allow(clippy::too_many_arguments)]
    async fn create(
        &self,
        record_id: &str,
        content: Value,
        namespace: &str,
        temporal_fields: &[&str],
    ) -> Result<Value, MemoryError> {
        self.log_op(
            "db.create",
            vec![
                record_id_log_detail(record_id),
                ("namespace", Value::String(namespace.to_string())),
            ],
        );

        let (sql, vars) = build_create_query(record_id, content, temporal_fields);
        let surreal_val = self.execute_query(&sql, Some(vars), namespace).await?;
        let result = surreal_records_to_json(surreal_val)
            .into_iter()
            .next()
            .unwrap_or(Value::Null);

        self.log_op(
            "db.create.result",
            vec![("result", Value::String("ok".to_string()))],
        );

        Ok(result)
    }

    async fn update(
        &self,
        record_id: &str,
        content: Value,
        namespace: &str,
        temporal_fields: &[&str],
    ) -> Result<Value, MemoryError> {
        self.log_op(
            "db.update",
            vec![
                record_id_log_detail(record_id),
                ("namespace", Value::String(namespace.to_string())),
            ],
        );

        let (sql, vars) = build_update_query(record_id, content, temporal_fields)?;
        let surreal_val = self.execute_query(&sql, Some(vars), namespace).await?;
        let result = surreal_records_to_json(surreal_val)
            .into_iter()
            .next()
            .unwrap_or(Value::Null);

        self.log_op(
            "db.update.result",
            vec![("result", Value::String("ok".to_string()))],
        );

        Ok(result)
    }

    async fn query(
        &self,
        sql: &str,
        vars: Option<Value>,
        namespace: &str,
    ) -> Result<Value, MemoryError> {
        self.log_op(
            "db.query",
            vec![
                ("sql", Value::String(sql.to_string())),
                ("namespace", Value::String(namespace.to_string())),
            ],
        );

        if let Some(Value::Object(map)) = &vars {
            self.log_op(
                "db.query.vars",
                vec![("count", Value::Number(serde_json::Number::from(map.len())))],
            );
        }

        let surreal_val = self.execute_query(sql, vars, namespace).await?;
        let results = surreal_records_to_json(surreal_val);

        self.log_op(
            "db.query.result",
            vec![(
                "count",
                Value::Number(serde_json::Number::from(results.len())),
            )],
        );

        Ok(Value::Array(results))
    }

    async fn query_once(
        &self,
        sql: &str,
        vars: Option<Value>,
        namespace: &str,
    ) -> Result<Value, MemoryError> {
        let value = self
            .execute_with_policy(sql, vars, namespace, &DbRetryPolicy::single_attempt())
            .await?;
        Ok(Value::Array(surreal_records_to_json(value)))
    }

    async fn transaction_query(
        &self,
        sql: &str,
        vars: Option<Value>,
        namespace: &str,
    ) -> Result<(), MemoryError> {
        self.ensure_active_namespace(namespace)?;
        #[cfg(feature = "eval-support")]
        let lock_wait_started = Instant::now();
        let _revision_guard = self.revision_transaction_lock.lock().await;
        #[cfg(feature = "eval-support")]
        let lock_wait_micros =
            u64::try_from(lock_wait_started.elapsed().as_micros()).unwrap_or(u64::MAX);
        let timer = Instant::now();
        self.logger.log(
            build_db_execute_event(
                "db.execute_query.start",
                namespace,
                sql,
                vars.as_ref(),
                None,
                None,
            ),
            LogLevel::Debug,
        );
        let vars_for_retry = vars.clone();
        let result = match &self.engine {
            DbEngine::Local(db) | DbEngine::Mem(db) => {
                crate::platform::persistence::transactions::with_db_retry(
                    "transaction_query",
                    &self.logger,
                    || async { run_transaction_query(db, sql, vars_for_retry.clone()).await },
                )
                .await
            }
            DbEngine::Remote(db) => {
                crate::platform::persistence::transactions::with_remote_transaction_retry(
                    "transaction_query",
                    &self.logger,
                    || async { run_transaction_query(db, sql, vars_for_retry.clone()).await },
                )
                .await
            }
        };
        match result {
            Ok(()) => {
                self.logger.log(
                    build_db_execute_event(
                        "db.execute_query.done",
                        namespace,
                        sql,
                        vars.as_ref(),
                        Some(timer.elapsed()),
                        None,
                    ),
                    LogLevel::Debug,
                );
                #[cfg(feature = "eval-support")]
                if let Some(observer) = self.eval_query_observer.get() {
                    let transaction_micros =
                        u64::try_from(timer.elapsed().as_micros()).unwrap_or(u64::MAX);
                    observer.observe(&SqlObservation {
                        op: "db.execute_query",
                        sql: sql.to_owned(),
                        micros: transaction_micros,
                    });
                    if sql.contains("knowledge_revision_clock:active") {
                        observer.observe_revision_transaction(lock_wait_micros, transaction_micros);
                    }
                }
                Ok(())
            }
            Err(error) => {
                self.logger.log(
                    build_db_execute_event(
                        "db.execute_query.error",
                        namespace,
                        sql,
                        vars.as_ref(),
                        Some(timer.elapsed()),
                        Some(&error),
                    ),
                    LogLevel::Debug,
                );
                Err(error)
            }
        }
    }

    async fn apply_migrations(&self, namespace: &str) -> Result<(), MemoryError> {
        self.apply_migrations_impl(namespace).await
    }
}

#[cfg(test)]
mod tests;
