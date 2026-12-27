//! Open or adopt one database connection with its fixed namespace.
use super::{DbEngine, SurrealDbClient};
use crate::config::{StorageBackend, SurrealConfig};
use crate::error::MemoryError;
use crate::logging::StdoutLogger;
use crate::storage::helpers::{SurrealRemoteEndpoint, ensure_dir_exists, surreal_remote_endpoint};
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(feature = "eval-support")]
use std::sync::OnceLock;
use surrealdb::Surreal;
use surrealdb::engine::local::{Db, Mem};
use surrealdb::engine::remote::ws::{Client, Ws, Wss};
use surrealdb::opt::auth::Root;

impl SurrealDbClient {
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
        Self::select_remote(&db, &target.namespace, &target.database, log_level).await?;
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

    // Concurrent first use can race to create the namespace or database.
    // Retry just the idempotent binding, never catalog DDL.
    async fn select_remote(
        db: &Surreal<Client>,
        namespace: &str,
        database: &str,
        log_level: &str,
    ) -> Result<(), MemoryError> {
        crate::platform::persistence::transactions::with_db_retry(
            "select_database",
            &StdoutLogger::new(log_level),
            || async {
                db.use_ns(namespace)
                    .use_db(database)
                    .await
                    .map_err(|err| MemoryError::Storage(format!("SurrealDB use_failed: {err}")))
            },
        )
        .await
        .map(|_| ())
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

        Self::select_remote(
            &db,
            config.active_namespace().as_str(),
            &config.db_name,
            &config.log_level,
        )
        .await?;

        Ok(DbEngine::Remote(Arc::new(db)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
            std::assert_matches!(
                error,
                MemoryError::ConfigInvalid(_),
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
        std::assert_matches!(error, MemoryError::Storage(_));
        assert!(error.to_string().contains("SurrealDB embedded init failed"));
        assert!(!error.to_string().contains("SURREALDB_DATA_DIR"));
    }
}
