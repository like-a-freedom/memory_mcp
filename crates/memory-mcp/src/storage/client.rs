//! SurrealDB client implementation.

mod inventory;
pub(crate) use inventory::Inventory;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(feature = "eval-support")]
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde_json::{Value, json};
use surrealdb::Surreal;
use surrealdb::engine::local::Db;
use surrealdb::engine::local::Mem;

use surrealdb::engine::remote::ws::{Client, Ws, Wss};
use surrealdb::opt::auth::Root;
use surrealdb::types::Value as SurrealValue;

use crate::config::{StorageBackend, SurrealConfig};
use crate::error::MemoryError;
use crate::logging::{LogLevel, StdoutLogger};

use super::helpers::{
    SurrealRemoteEndpoint, ensure_dir_exists, is_missing_table_error, surreal_remote_endpoint,
};
use super::json_conversion::surreal_records_to_json;
use super::queries::{build_create_query, build_select_one_query, build_update_query};
use super::v4_maintenance::{
    DatabaseIdentity, DatabaseProvenance, IndexBuildState, IndexInspection, MAINTENANCE_REVISION,
    MaintenanceKey, MaintenanceRecord, ManagedIndex, ServerVersion, V4MaintenancePort,
    parse_server_version,
};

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
        match self.db.query(sql, vars, &self.namespace).await {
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

    /// Connects to an embedded in-memory SurrealDB instance.
    ///
    /// This is primarily intended for tests that should exercise the real
    /// SurrealDB query engine without touching the filesystem.
    pub async fn connect_in_memory(
        database: &str,
        active_namespace: &str,
        log_level: &str,
    ) -> Result<Self, MemoryError> {
        Self::connect_in_memory_with_embedding_dimension(
            database,
            active_namespace,
            log_level,
            crate::config::DEFAULT_EMBEDDING_DIMENSION,
        )
        .await
    }

    /// Connects an isolated in-memory database using the actual configured
    /// provider dimension. Available only to the evaluation-support build so
    /// acceptance runs exercise an ANN index matching the production model.
    #[cfg(feature = "eval-support")]
    pub async fn connect_in_memory_with_dimension(
        database: &str,
        active_namespace: &str,
        log_level: &str,
        fact_embedding_dimension: usize,
    ) -> Result<Self, MemoryError> {
        Self::connect_in_memory_with_embedding_dimension(
            database,
            active_namespace,
            log_level,
            fact_embedding_dimension,
        )
        .await
    }

    async fn connect_in_memory_with_embedding_dimension(
        database: &str,
        active_namespace: &str,
        log_level: &str,
        fact_embedding_dimension: usize,
    ) -> Result<Self, MemoryError> {
        if fact_embedding_dimension == 0 {
            return Err(MemoryError::ConfigInvalid(
                "embedding dimension must be greater than zero".into(),
            ));
        }

        let db = Surreal::new::<Mem>(())
            .await
            .map_err(|err| MemoryError::Storage(format!("SurrealDB memory init failed: {err}")))?;
        db.use_ns(active_namespace)
            .use_db(database)
            .await
            .map_err(|err| MemoryError::Storage(format!("SurrealDB use_failed: {err}")))?;

        Ok(Self {
            engine: DbEngine::Mem(Arc::new(db)),
            active_namespace: active_namespace.to_string(),
            active_database: Some(database.to_string()),
            logger: StdoutLogger::new(log_level),
            fact_embedding_dimension,
            revision_transaction_lock: tokio::sync::Mutex::new(()),
            #[cfg(feature = "eval-support")]
            eval_query_observer: OnceLock::new(),
        })
    }

    /// Transitional constructor retained for test and adapter migration.
    ///
    /// The production client has one bound storage session. More than one
    /// namespace is rejected rather than silently routing through the first one.
    pub async fn connect_in_memory_with_namespaces(
        database: &str,
        namespaces: &[String],
        log_level: &str,
    ) -> Result<Self, MemoryError> {
        let [active_namespace] = namespaces else {
            return Err(MemoryError::ConfigInvalid(
                "one active namespace is required for an in-memory client".to_string(),
            ));
        };
        Self::connect_in_memory(database, active_namespace, log_level).await
    }

    /// Connects to a privileged remote SurrealDB endpoint and binds one
    /// namespace/database. The HTTP profile uses a root credential
    /// because later provisioning must issue namespace/database DDL;
    /// stdio never calls this constructor.
    pub async fn connect_bound(
        target: &crate::config::SurrealTargetConfig,
        log_level: &str,
    ) -> Result<Self, MemoryError> {
        Self::connect_bound_with_embedding_dimension(
            target,
            log_level,
            crate::config::DEFAULT_EMBEDDING_DIMENSION,
        )
        .await
    }

    /// Connects a bound remote client with an explicit embedding dimension for
    /// evaluation fixtures. This constructor is absent from regular builds.
    #[cfg(feature = "eval-support")]
    pub async fn connect_bound_with_dimension(
        target: &crate::config::SurrealTargetConfig,
        log_level: &str,
        fact_embedding_dimension: usize,
    ) -> Result<Self, MemoryError> {
        Self::connect_bound_with_embedding_dimension(target, log_level, fact_embedding_dimension)
            .await
    }

    async fn connect_bound_with_embedding_dimension(
        target: &crate::config::SurrealTargetConfig,
        log_level: &str,
        fact_embedding_dimension: usize,
    ) -> Result<Self, MemoryError> {
        let db = Self::connect_remote_endpoint(&target.url).await?;
        db.signin(Root {
            username: target.username.clone(),
            password: target.password.clone(),
        })
        .await
        .map_err(|err| MemoryError::Storage(format!("SurrealDB signin failed: {err}")))?;
        db.use_ns(target.namespace.as_str())
            .use_db(target.database.as_str())
            .await
            .map_err(|err| MemoryError::Storage(format!("SurrealDB use_failed: {err}")))?;
        Ok(Self {
            engine: DbEngine::Remote(Arc::new(db)),
            active_namespace: target.namespace.clone(),
            active_database: Some(target.database.clone()),
            logger: StdoutLogger::new(log_level),
            fact_embedding_dimension,
            revision_transaction_lock: tokio::sync::Mutex::new(()),
            #[cfg(feature = "eval-support")]
            eval_query_observer: OnceLock::new(),
        })
    }

    /// Wraps an already-bound remote (Ws) client. The caller
    /// MUST have called `use_ns(...).use_db(...)` on `db`
    /// exactly once before passing it in; this constructor
    /// never rebinds. stdio never calls this constructor.
    pub fn from_prebound_remote(
        db: Surreal<Client>,
        active_namespace: &str,
        log_level: &str,
    ) -> Self {
        Self::from_prebound_remote_with_dimension(
            db,
            active_namespace,
            log_level,
            crate::config::DEFAULT_EMBEDDING_DIMENSION,
        )
    }

    /// As [`Self::from_prebound_remote`], rendering migrations with an explicit
    /// embedding dimension.
    ///
    /// The HTTP profile resolves its provider dimension once per deployment and
    /// hands it to every tenant client here, so a tenant namespace's
    /// `fact_embedding_hnsw` is defined with the dimension its vectors are
    /// actually written at. The default-dimension constructor cannot do that:
    /// it would render 1536 for a deployment whose provider emits 2048.
    pub fn from_prebound_remote_with_dimension(
        db: Surreal<Client>,
        active_namespace: &str,
        log_level: &str,
        fact_embedding_dimension: usize,
    ) -> Self {
        Self {
            engine: DbEngine::Remote(Arc::new(db)),
            active_namespace: active_namespace.to_string(),
            active_database: None,
            logger: StdoutLogger::new(log_level),
            fact_embedding_dimension,
            revision_transaction_lock: tokio::sync::Mutex::new(()),
            #[cfg(feature = "eval-support")]
            eval_query_observer: OnceLock::new(),
        }
    }

    /// Wraps an already-bound embedded (SurrealKV) client.
    /// The caller MUST have called `use_ns(...).use_db(...)` on
    /// `db` exactly once before passing it in; this constructor
    /// never rebinds. stdio never calls this constructor.
    pub fn from_prebound(db: Surreal<Db>, active_namespace: &str, log_level: &str) -> Self {
        Self::from_prebound_with_dimension(
            db,
            active_namespace,
            log_level,
            crate::config::DEFAULT_EMBEDDING_DIMENSION,
        )
    }

    /// As [`Self::from_prebound`], rendering migrations with an explicit
    /// embedding dimension.
    pub fn from_prebound_with_dimension(
        db: Surreal<Db>,
        active_namespace: &str,
        log_level: &str,
        fact_embedding_dimension: usize,
    ) -> Self {
        Self {
            engine: DbEngine::Local(Arc::new(db)),
            active_namespace: active_namespace.to_string(),
            active_database: None,
            logger: StdoutLogger::new(log_level),
            fact_embedding_dimension,
            revision_transaction_lock: tokio::sync::Mutex::new(()),
            #[cfg(feature = "eval-support")]
            eval_query_observer: OnceLock::new(),
        }
    }

    /// Wraps an already-bound embedded `Mem` (test) client.
    /// The handle type is `Surreal<Db>` because `Mem` is a
    /// configuration marker, not a `Connection` impl; the kv
    /// engine is in-memory under the hood. Used by test
    /// fixtures and bootstrap.
    pub fn from_prebound_mem(db: Surreal<Db>, active_namespace: &str, log_level: &str) -> Self {
        Self::from_prebound_mem_with_dimension(
            db,
            active_namespace,
            log_level,
            crate::config::DEFAULT_EMBEDDING_DIMENSION,
        )
    }

    /// As [`Self::from_prebound_mem`], rendering migrations with an explicit
    /// embedding dimension.
    pub fn from_prebound_mem_with_dimension(
        db: Surreal<Db>,
        active_namespace: &str,
        log_level: &str,
        fact_embedding_dimension: usize,
    ) -> Self {
        Self {
            engine: DbEngine::Mem(Arc::new(db)),
            active_namespace: active_namespace.to_string(),
            active_database: None,
            logger: StdoutLogger::new(log_level),
            fact_embedding_dimension,
            revision_transaction_lock: tokio::sync::Mutex::new(()),
            #[cfg(feature = "eval-support")]
            eval_query_observer: OnceLock::new(),
        }
    }

    /// Connects to SurrealDB using the provided configuration.
    pub async fn connect(config: &SurrealConfig) -> Result<Self, MemoryError> {
        let active_namespace = config.active_namespace().as_str().to_string();
        let engine = match StorageBackend::from_embedded(config.embedded) {
            StorageBackend::Embedded => Self::connect_embedded(config).await?,
            StorageBackend::Remote => Self::connect_remote(config).await?,
        };

        Ok(Self {
            engine,
            active_namespace,
            active_database: Some(config.db_name.clone()),
            logger: StdoutLogger::new(&config.log_level),
            fact_embedding_dimension: config.embedding.fallback_dimension(),
            revision_transaction_lock: tokio::sync::Mutex::new(()),
            #[cfg(feature = "eval-support")]
            eval_query_observer: OnceLock::new(),
        })
    }

    /// Maps an embedded SurrealKV initialization error into an actionable startup
    /// error. SurrealKV remains the final ownership arbiter; only known lock /
    /// resource-busy signatures are translated.
    fn map_embedded_init_error(data_dir: &Path, message: &str) -> MemoryError {
        let lowered = message.to_ascii_lowercase();
        let is_lock_error = lowered.contains("resource busy")
            || lowered.contains("lock")
            || lowered.contains("would block")
            || lowered.contains("permission denied");
        if is_lock_error {
            MemoryError::ConfigInvalid(format!(
                "embedded data directory `{}` is locked by another Memory MCP process: {message}. \
                 Each stdio client needs a unique SURREALDB_DATA_DIR (changing only the database \
                 name or namespace does not avoid the directory lock), or use a remote SurrealDB.",
                data_dir.display()
            ))
        } else {
            MemoryError::Storage(format!("SurrealDB embedded init failed: {message}"))
        }
    }

    /// Connects to embedded SurrealKV instance.
    async fn connect_embedded(config: &SurrealConfig) -> Result<DbEngine, MemoryError> {
        use surrealdb::opt::{Config as SurrealOptConfig, capabilities::Capabilities};

        let data_dir = PathBuf::from(config.data_dir_or_default());
        ensure_dir_exists(data_dir.as_path())?;

        let root = Root {
            username: config.username.clone(),
            password: config.password.clone(),
        };

        let cfg = SurrealOptConfig::new()
            .user(root.clone())
            .capabilities(Capabilities::default());
        let cfg = if config.upgrade_from_3x {
            cfg.datastore_option("experimental_upgrade_from_3x", true)
        } else {
            cfg
        };

        let db = Surreal::new::<surrealdb::engine::local::SurrealKv>((data_dir.clone(), cfg))
            .await
            .map_err(|err| Self::map_embedded_init_error(&data_dir, &err.to_string()))?;

        db.signin(root)
            .await
            .map_err(|err| MemoryError::Storage(format!("SurrealDB signin failed: {err}")))?;

        db.use_ns(config.active_namespace().as_str())
            .use_db(&config.db_name)
            .await
            .map_err(|err| MemoryError::Storage(format!("SurrealDB use_failed: {err}")))?;

        Ok(DbEngine::Local(Arc::new(db)))
    }

    async fn connect_remote_endpoint(url: &str) -> Result<Surreal<Client>, MemoryError> {
        let endpoint = surreal_remote_endpoint(url)?;
        let result = match endpoint {
            SurrealRemoteEndpoint::Ws(address) => Surreal::new::<Ws>(address.as_str()).await,
            SurrealRemoteEndpoint::Wss(address) => Surreal::new::<Wss>(address.as_str()).await,
        };
        result.map_err(|err| MemoryError::Storage(format!("SurrealDB connect failed: {err}")))
    }

    /// Connects to remote WebSocket instance.
    async fn connect_remote(config: &SurrealConfig) -> Result<DbEngine, MemoryError> {
        let db = Self::connect_remote_endpoint(config.url.as_deref().unwrap_or("")).await?;

        db.signin(Root {
            username: config.username.clone(),
            password: config.password.clone(),
        })
        .await
        .map_err(|err| MemoryError::Storage(format!("SurrealDB signin failed: {err}")))?;

        db.use_ns(config.active_namespace().as_str())
            .use_db(&config.db_name)
            .await
            .map_err(|err| MemoryError::Storage(format!("SurrealDB use_failed: {err}")))?;

        Ok(DbEngine::Remote(Arc::new(db)))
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

    /// Executes a migration script that returns no result (C5 seam: the
    /// migration runtime in `migrations.rs` is the only consumer).
    pub(crate) async fn execute_migration_script(
        &self,
        sql: &str,
        namespace: &str,
    ) -> Result<(), MemoryError> {
        self.execute_raw_query(sql, None, namespace).await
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
        let result = crate::platform::persistence::transactions::with_db_retry(
            "execute_query",
            &self.logger,
            || self.execute_sql_with_timing(sql, vars_for_retry.clone(), namespace),
        )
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
                Err(err)
            }
        }
    }

    /// Execute a query that doesn't return a value (internal helper).
    async fn execute_raw_query(
        &self,
        sql: &str,
        vars: Option<Value>,
        namespace: &str,
    ) -> Result<(), MemoryError> {
        let timer = Instant::now();
        self.logger.log(
            build_db_execute_event(
                "db.execute_raw_query.start",
                namespace,
                sql,
                vars.as_ref(),
                None,
                None,
            ),
            LogLevel::Debug,
        );

        let vars_for_retry = vars.clone();
        let result = crate::platform::persistence::transactions::with_db_retry(
            "execute_raw_query",
            &self.logger,
            || self.execute_sql_void_with_timing(sql, vars_for_retry.clone(), namespace),
        )
        .await;

        match result {
            Ok(()) => {
                self.logger.log(
                    build_db_execute_event(
                        "db.execute_raw_query.done",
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
                        vars.as_ref(),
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

    /// Shared SQL execution: runs a query and discards the result.
    async fn execute_sql_void_with_timing(
        &self,
        sql: &str,
        vars: Option<Value>,
        namespace: &str,
    ) -> Result<(), MemoryError> {
        sql_query_take(self, namespace, sql, vars).await?;
        Ok(())
    }
}

#[async_trait]
impl V4MaintenancePort for SurrealDbClient {
    async fn acquire_embedding_catalog_lock(&self) -> Result<String, MemoryError> {
        super::coordination::acquire(self, &self.active_namespace).await
    }

    async fn release_embedding_catalog_lock(&self, owner: &str) -> Result<(), MemoryError> {
        super::coordination::release(self, &self.active_namespace, owner).await
    }

    async fn recover_embedding_catalog_lock(&self) -> Result<(), MemoryError> {
        super::coordination::recover(self, &self.active_namespace).await
    }
    async fn server_version(&self) -> Result<ServerVersion, MemoryError> {
        let display = self
            .server_version(&self.active_namespace)
            .await?
            .ok_or_else(|| {
                MemoryError::Storage("SurrealDB version operation returned no version".into())
            })?;
        let raw = display.trim_prefix("SurrealDB ");
        parse_server_version(raw)
    }

    async fn database_identity(&self) -> Result<DatabaseIdentity, MemoryError> {
        let database = self.active_database.clone().ok_or_else(|| {
            MemoryError::ConfigInvalid(
                "SurrealDB maintenance requires a client bound with its database identity".into(),
            )
        })?;
        Ok(DatabaseIdentity {
            namespace: self.active_namespace.clone(),
            database,
        })
    }

    async fn database_is_empty(&self) -> Result<bool, MemoryError> {
        let value = self.maintenance_query("INFO FOR DB;", None).await?;
        let info = first_json_row(value).ok_or_else(|| {
            MemoryError::Storage("SurrealDB database information returned no result".into())
        })?;
        let tables = info
            .get("tables")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                MemoryError::Storage(
                    "SurrealDB database information did not include a table catalog".into(),
                )
            })?;
        Ok(tables
            .keys()
            .all(|name| name == super::coordination::LOCK_TABLE))
    }

    async fn read_provenance(&self) -> Result<Option<DatabaseProvenance>, MemoryError> {
        let value = match self
            .maintenance_query(
                "SELECT * FROM memory_v4_maintenance_provenance:current;",
                None,
            )
            .await
        {
            Ok(value) => value,
            Err(MemoryError::Storage(message)) if is_missing_table_error(&message) => {
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let Some(row) = first_json_row(value) else {
            return Ok(None);
        };
        let Some(provenance) = row.get("provenance").cloned() else {
            return Err(MemoryError::Storage(
                "SurrealDB maintenance provenance record is malformed".into(),
            ));
        };
        serde_json::from_value(provenance)
            .map(Some)
            .map_err(|error| {
                MemoryError::Storage(format!(
                    "SurrealDB maintenance provenance is invalid: {error}"
                ))
            })
    }

    async fn create_provenance(&self, provenance: DatabaseProvenance) -> Result<bool, MemoryError> {
        let record = json!({"provenance": provenance});
        match self
            .maintenance_query(
                "CREATE ONLY memory_v4_maintenance_provenance:current CONTENT $record;",
                Some(json!({"record": record})),
            )
            .await
        {
            Ok(_) => Ok(true),
            Err(error) if is_record_already_exists_error(&error.to_string()) => Ok(false),
            Err(error) => Err(error),
        }
    }

    async fn read_claim(
        &self,
        key: &MaintenanceKey,
    ) -> Result<Option<MaintenanceRecord>, MemoryError> {
        self.ensure_maintenance_key(key)?;
        let query = format!(
            "SELECT * FROM memory_v4_maintenance_claim:{};",
            key.revision
        );
        let value = match self.maintenance_query(&query, None).await {
            Ok(value) => value,
            Err(MemoryError::Storage(message)) if is_missing_table_error(&message) => {
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let Some(row) = first_json_row(value) else {
            return Ok(None);
        };
        let claim: MaintenanceRecord = serde_json::from_value(row).map_err(|error| {
            MemoryError::Storage(format!("SurrealDB maintenance claim is malformed: {error}"))
        })?;
        if claim.key.namespace != key.namespace
            || claim.key.database != key.database
            || claim.key.revision != key.revision
        {
            return Err(MemoryError::Storage(
                "SurrealDB maintenance claim key does not match the active database".into(),
            ));
        }
        Ok(Some(claim))
    }

    async fn create_claim(&self, record: &MaintenanceRecord) -> Result<bool, MemoryError> {
        let key = self.key_for_record(record).await?;
        if key.revision != record.key.revision {
            return Err(MemoryError::ConfigInvalid(
                "SurrealDB maintenance claim revision does not match the active database".into(),
            ));
        }
        let content = serde_json::to_value(record).map_err(|error| {
            MemoryError::Storage(format!(
                "could not serialize SurrealDB maintenance claim: {error}"
            ))
        })?;
        let query = format!(
            "CREATE ONLY memory_v4_maintenance_claim:{} CONTENT $record;",
            key.revision
        );
        match self
            .maintenance_query(&query, Some(json!({"record": content})))
            .await
        {
            Ok(_) => Ok(true),
            Err(error) if is_record_already_exists_error(&error.to_string()) => Ok(false),
            Err(error) => Err(error),
        }
    }

    async fn replace_claim(
        &self,
        expected_attempt_id: &str,
        record: &MaintenanceRecord,
    ) -> Result<bool, MemoryError> {
        self.update_claim(expected_attempt_id, record).await
    }

    async fn save_claim(
        &self,
        expected_attempt_id: &str,
        record: &MaintenanceRecord,
    ) -> Result<bool, MemoryError> {
        self.update_claim(expected_attempt_id, record).await
    }

    async fn inspect_index(&self, index: ManagedIndex) -> Result<IndexInspection, MemoryError> {
        let table_query = format!("INFO FOR TABLE {};", index.table);
        let table_info = self.maintenance_query(&table_query, None).await?;
        let table_info = first_json_row(table_info);
        let actual_definition = table_info
            .as_ref()
            .and_then(Value::as_object)
            .and_then(|info| info.get("indexes"))
            .and_then(Value::as_object)
            .and_then(|indexes| indexes.get(index.name))
            .and_then(Value::as_str);
        let definition_matches = index_info_matches(actual_definition, index);
        if !definition_matches {
            return Ok(IndexInspection {
                definition_matches: false,
                state: IndexBuildState::Missing,
            });
        }

        let index_query = format!("INFO FOR INDEX {} ON TABLE {};", index.name, index.table);
        let index_info = self.maintenance_query(&index_query, None).await?;
        let index_info = first_json_row(index_info);
        let state = index_build_state(index_info.as_ref().and_then(Value::as_object));
        Ok(IndexInspection {
            definition_matches,
            state,
        })
    }

    async fn rebuild_index(&self, index: ManagedIndex) -> Result<(), MemoryError> {
        let query = format!("REBUILD INDEX {} ON TABLE {};", index.name, index.table);
        self.maintenance_query(&query, None).await?;
        Ok(())
    }
}

impl SurrealDbClient {
    fn ensure_maintenance_key(&self, key: &MaintenanceKey) -> Result<(), MemoryError> {
        let identity = self.active_database.as_deref().ok_or_else(|| {
            MemoryError::ConfigInvalid(
                "SurrealDB maintenance requires a client bound with its database identity".into(),
            )
        })?;
        if key.namespace != self.active_namespace
            || key.database != identity
            || key.revision != MAINTENANCE_REVISION
        {
            return Err(MemoryError::ConfigInvalid(
                "SurrealDB maintenance key does not match the active database".into(),
            ));
        }
        Ok(())
    }

    async fn key_for_record(
        &self,
        record: &MaintenanceRecord,
    ) -> Result<MaintenanceKey, MemoryError> {
        let identity = self.database_identity().await?;
        let key = MaintenanceKey {
            namespace: identity.namespace,
            database: identity.database,
            revision: MAINTENANCE_REVISION,
        };
        self.ensure_maintenance_key(&key)?;
        if record.key.namespace != key.namespace || record.key.database != key.database {
            return Err(MemoryError::ConfigInvalid(
                "SurrealDB maintenance claim does not match the active database".into(),
            ));
        }
        Ok(key)
    }

    async fn update_claim(
        &self,
        expected_attempt_id: &str,
        record: &MaintenanceRecord,
    ) -> Result<bool, MemoryError> {
        let key = self.key_for_record(record).await?;
        let content = serde_json::to_value(record).map_err(|error| {
            MemoryError::Storage(format!(
                "could not serialize SurrealDB maintenance claim: {error}"
            ))
        })?;
        let query = format!(
            "UPDATE memory_v4_maintenance_claim:{} CONTENT $record WHERE attempt_id = $expected_attempt_id RETURN AFTER;",
            key.revision
        );
        let value = self
            .maintenance_query(
                &query,
                Some(json!({
                    "record": content,
                    "expected_attempt_id": expected_attempt_id,
                })),
            )
            .await?;
        Ok(match value {
            Value::Array(rows) => !rows.is_empty(),
            Value::Object(_) => true,
            _ => false,
        })
    }
}

fn first_json_row(value: Value) -> Option<Value> {
    match value {
        Value::Array(rows) => rows.into_iter().next(),
        Value::Object(_) => Some(value),
        _ => None,
    }
}

fn index_info_matches(actual_definition: Option<&str>, index: ManagedIndex) -> bool {
    let expected_definition = if index.definition.contains("__FACT_EMBEDDING_DIMENSION__") {
        let Some(definition) = actual_definition else {
            return false;
        };
        let tokens = tokenize_sql(definition);
        let Some(dimension) = tokens.array_windows::<2>().find_map(|pair| {
            (pair[0] == "dimension")
                .then(|| pair[1].parse::<usize>().ok())
                .flatten()
                .filter(|dimension| *dimension > 0)
        }) else {
            return false;
        };
        index
            .definition
            .replace("__FACT_EMBEDDING_DIMENSION__", &dimension.to_string())
    } else {
        index.definition.to_owned()
    };
    actual_definition
        .is_some_and(|definition| normalize_sql(definition) == normalize_sql(&expected_definition))
}

fn normalize_sql(sql: &str) -> String {
    let mut tokens = tokenize_sql(sql);
    if tokens.last().is_some_and(|token| token == ";") {
        tokens.pop();
    }

    if tokens.len() >= 5
        && tokens[0] == "define"
        && tokens[1] == "index"
        && tokens[2] == "if"
        && tokens[3] == "not"
        && tokens[4] == "exists"
    {
        tokens.drain(2..5);
    }

    let mut normalized = Vec::with_capacity(tokens.len());
    let mut position = 0;
    while position < tokens.len() {
        if tokens[position] == "on"
            && tokens
                .get(position + 1)
                .is_some_and(|token| token == "table")
            && tokens
                .get(position + 3)
                .is_some_and(|token| matches!(token.as_str(), "fields" | "columns"))
        {
            normalized.push("on".to_owned());
            position += 2;
            continue;
        }

        normalized.push(if tokens[position] == "columns" {
            "fields".to_owned()
        } else {
            tokens[position].clone()
        });
        position += 1;
    }

    normalized.join(" ")
}

fn tokenize_sql(sql: &str) -> Vec<String> {
    let characters = sql.chars().collect::<Vec<_>>();
    let mut tokens = Vec::new();
    let mut position = 0;

    while position < characters.len() {
        let character = characters[position];
        if character.is_whitespace() {
            position += 1;
            continue;
        }

        if matches!(character, '\'' | '"' | '`') {
            let quote = character;
            let start = position;
            position += 1;
            while position < characters.len() {
                if characters[position] == '\\' && position + 1 < characters.len() {
                    position += 2;
                    continue;
                }
                if characters[position] == quote {
                    if characters.get(position + 1) == Some(&quote) {
                        position += 2;
                        continue;
                    }
                    position += 1;
                    break;
                }
                position += 1;
            }
            let quoted = characters[start..position].iter().collect::<String>();
            if quote == '`' && quoted.ends_with('`') {
                let identifier = &quoted[1..quoted.len() - 1];
                if !identifier.is_empty()
                    && identifier.chars().all(|character| {
                        character.is_ascii_alphanumeric() || matches!(character, '_' | '$')
                    })
                {
                    tokens.push(identifier.to_ascii_lowercase());
                } else {
                    tokens.push(quoted);
                }
            } else {
                tokens.push(quoted);
            }
            continue;
        }

        if character.is_ascii_alphanumeric() || matches!(character, '_' | '$') {
            let start = position;
            position += 1;
            while position < characters.len()
                && (characters[position].is_ascii_alphanumeric()
                    || matches!(characters[position], '_' | '$'))
            {
                position += 1;
            }
            tokens.push(
                characters[start..position]
                    .iter()
                    .collect::<String>()
                    .to_ascii_lowercase(),
            );
            continue;
        }

        tokens.push(character.to_string());
        position += 1;
    }

    tokens
}

fn index_build_state(info: Option<&serde_json::Map<String, Value>>) -> IndexBuildState {
    crate::storage::v4_maintenance::index_build_state_from_info(info)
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
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::storage::table_scope::ReleaseOwnedTable;

    #[test]
    fn stored_embedding_index_dimension_can_differ_from_runtime_dimension() {
        let index = crate::storage::v4_maintenance::managed_indexes_for_role(
            crate::storage::v4_maintenance::DatabaseRole::HttpTenant,
        )
        .iter()
        .copied()
        .find(|index| index.name == "fact_embedding_hnsw")
        .expect("managed vector index");
        let stored_definition = "DEFINE INDEX fact_embedding_hnsw ON TABLE fact FIELDS embedding HNSW DIMENSION 17 DIST EUCLIDEAN TYPE F32 EFC 150 M 12 M0 24 LM 0.40242960438184466f";

        assert!(index_info_matches(Some(stored_definition), index));
        let wrong_metric = stored_definition.replace("EUCLIDEAN", "COSINE");
        assert!(!index_info_matches(Some(&wrong_metric), index));
    }

    #[test]
    fn index_definition_normalization_preserves_predicate_negation() {
        let with_negation =
            normalize_sql("DEFINE INDEX idx ON TABLE fact FIELDS state WHERE state IS NOT NONE;");
        let without_negation =
            normalize_sql("DEFINE INDEX idx ON TABLE fact FIELDS state WHERE state IS NONE;");

        assert_ne!(with_negation, without_negation);
    }

    #[test]
    fn index_definition_normalization_preserves_string_literal_case() {
        let uppercase =
            normalize_sql("DEFINE INDEX idx ON TABLE fact FIELDS label WHERE label = 'A';");
        let lowercase =
            normalize_sql("DEFINE INDEX idx ON TABLE fact FIELDS label WHERE label = 'a';");

        assert_ne!(uppercase, lowercase);
    }

    #[test]
    fn index_definition_normalization_accepts_only_known_catalog_syntax_variants() {
        let authored =
            normalize_sql("DEFINE INDEX IF NOT EXISTS idx ON TABLE fact COLUMNS `label`;");
        let canonical = normalize_sql("DEFINE INDEX idx ON fact FIELDS label;");

        assert_eq!(authored, canonical);
    }

    #[test]
    fn embedded_init_error_translates_lock_signatures_actionably() {
        let data_dir = PathBuf::from("/tmp/locked-data-dir");

        for message in [
            "IO error: ... LOCK ... Resource busy",
            "Resource busy: lock held by another process",
            "database would block",
            "LOCK: lock already held",
        ] {
            let error = SurrealDbClient::map_embedded_init_error(&data_dir, message);
            let text = error.to_string();
            assert!(
                matches!(error, MemoryError::ConfigInvalid(_)),
                "lock-like error must be ConfigInvalid: {message}"
            );
            assert!(
                text.contains("/tmp/locked-data-dir"),
                "must mention the data directory: {text}"
            );
            assert!(
                text.contains("SURREALDB_DATA_DIR"),
                "must mention unique SURREALDB_DATA_DIR: {text}"
            );
            assert!(
                text.contains("remote SurrealDB"),
                "must mention remote SurrealDB: {text}"
            );
        }
    }

    #[test]
    fn embedded_init_error_retains_generic_wording_for_unrelated_failures() {
        let data_dir = PathBuf::from("/tmp/data-dir");
        let error =
            SurrealDbClient::map_embedded_init_error(&data_dir, "unsupported engine options");
        assert!(matches!(error, MemoryError::Storage(_)));
        assert!(error.to_string().contains("SurrealDB embedded init failed"));
        assert!(!error.to_string().contains("SURREALDB_DATA_DIR"));
    }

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
                QueryBehavior::OtherError => {
                    Err(MemoryError::Storage("connection lost".to_string()))
                }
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

        assert!(matches!(error, MemoryError::Storage(message) if message == "connection lost"));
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

        assert!(matches!(error, MemoryError::Storage(message) if message.contains("expected 2")));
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

        assert!(
            matches!(error, MemoryError::Storage(message) if message == "later grouped term failed")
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

        assert!(matches!(error, MemoryError::Storage(message) if message == "connection lost"));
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
        let result = SurrealDbClient::connect_in_memory_with_dimension(
            "eval_zero_dimension",
            "main",
            "warn",
            0,
        )
        .await;

        assert!(
            matches!(result, Err(MemoryError::ConfigInvalid(message)) if message.contains("dimension must be greater than zero"))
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

        assert!(matches!(
            result,
            Err(MemoryError::ConfigInvalid(message)) if message.contains("one active namespace")
        ));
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

        assert!(
            matches!(error, MemoryError::ConfigInvalid(message) if message.contains("not active"))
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

    fn index_info(value: serde_json::Value) -> serde_json::Map<String, Value> {
        value.as_object().cloned().expect("index info object")
    }

    #[test]
    fn index_build_state_reports_aborted_as_failed() {
        // SurrealDB 4 spells an interrupted local builder `aborted`, and a
        // failed durable build `error`. Both must be actionable failures
        // rather than an unknown state that blocks recovery forever.
        for status in ["aborted", "error"] {
            let info = index_info(serde_json::json!({
                "building": {"status": status, "active": false, "compacting": false, "queued": false}
            }));
            assert_eq!(
                index_build_state(Some(&info)),
                IndexBuildState::Failed,
                "status `{status}` is a failed index build"
            );
        }
    }

    #[test]
    fn index_build_state_reports_in_progress_statuses_as_building() {
        for status in ["started", "cleaning", "indexing"] {
            let info = index_info(serde_json::json!({
                "building": {"status": status, "active": false}
            }));
            assert_eq!(
                index_build_state(Some(&info)),
                IndexBuildState::Building,
                "status `{status}` is a durable build in progress"
            );
        }
    }

    #[test]
    fn index_build_state_ignores_caller_local_compaction() {
        // SurrealDB 4 reports `active` for the caller's own compaction pass,
        // not for durable build state, so it must not be read as a build.
        let info = index_info(serde_json::json!({
            "building": {"status": "ready", "active": true}
        }));
        assert_eq!(index_build_state(Some(&info)), IndexBuildState::Ready);
    }
}
