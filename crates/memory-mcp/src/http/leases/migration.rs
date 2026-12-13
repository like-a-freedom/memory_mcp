//! Migration worker.
//!
//! `provision_one(registry, tenant_id, lease)` is the single
//! production path that takes a Tenant from `Reserved` to
//! `Ready`. The state machine is `can_transition` from
//! `registry::provisioning`; the CAS predicate is
//! `(version, owner, lease, generation)` and the only
//! failure path transitions the Tenant to `Failed` and
//! records the error.
//!
//! The actual SurrealDB work (DDL + migrations) is delegated
//! to the [`ApplyMigrations`] trait so the worker does not
//! know whether the backend is the embedded Mem engine or a
//! remote Ws engine. The trait is wired into the
//! `PrivilegedEngine` enum; tests use a stub implementation
//! that records calls in-memory.

use std::sync::Arc;

use crate::error::MemoryError;
use crate::http::leases::ProvisioningLease;
use crate::http::registry::models::TenantStatus;
use crate::http::registry::storage::LeaseFence;
use crate::http::registry::storage::{ProvisioningStore, TenantStore};
use crate::platform::fault_injection::{FaultInjector, FaultPoint};
use crate::provisioning::api::transition_tenant_fenced;

/// The two owner traits the provisioning worker crosses.
///
/// Advancing a tenant is a `tenant` write under a lease; the lease itself
/// lives in provisioning's fenced store. They are one workflow, so they arrive
/// together — but naming them is the point: this worker can no longer reach the
/// account, identity, session or API-key tables, which the omnibus handle
/// allowed it to.
#[derive(Clone)]
pub struct TenantAndProvisioning {
    pub tenants: Arc<dyn TenantStore>,
    pub provisioning: Arc<dyn ProvisioningStore>,
}

impl TenantAndProvisioning {
    pub fn from_stores(stores: &crate::http::registry::RegistryStores) -> Self {
        Self {
            tenants: Arc::clone(&stores.tenants),
            provisioning: Arc::clone(&stores.provisioning),
        }
    }
}

impl std::ops::Deref for TenantAndProvisioning {
    type Target = dyn TenantStore;

    /// Tenant reads resolve through this, so the worker's existing call sites
    /// read the same as before. Provisioning's own calls name the field.
    fn deref(&self) -> &Self::Target {
        &*self.tenants
    }
}

/// The schema version this binary ships. The actual
/// migrations live in
/// `crates/memory-mcp/migrations/*.surql` and bump this
/// constant via the release process; the runner copies the
/// value out at compile time so the test path can compare
/// against it without an env var.
pub const CURRENT_SCHEMA_VERSION: u32 = 47;

/// Inclusive range of schema versions this replica can
/// serve. The lower bound is `CURRENT_SCHEMA_VERSION - 1`
/// so a rolling N → N+1 deployment keeps tenants with
/// schema N reachable on the old replica while the new
/// replica migrates them to N+1.
pub const REPLICA_SCHEMA_RANGE: std::ops::RangeInclusive<u32> =
    CURRENT_SCHEMA_VERSION.saturating_sub(1)..=CURRENT_SCHEMA_VERSION;

/// What `provision_one` needs from a privileged SurrealDB
/// engine: `ensure_namespace` plus the ability to apply the
/// versioned migrations in `storage/migrations.rs` to the bound
/// tenant namespace.
#[async_trait::async_trait]
pub trait ApplyMigrations: Send + Sync + 'static {
    /// Ensure the (namespace, database) pair exists.
    /// Implemented by `ensure_namespace`.
    async fn ensure_namespace(&self, namespace: &str, database: &str) -> Result<(), MemoryError>;

    /// Apply the versioned migrations to the bound client. The database is
    /// explicit because a tenant binding is an immutable namespace/database
    /// pair and must never be inferred from mutable connection state.
    /// Returns the resulting schema version on success.
    async fn apply_migrations(&self, namespace: &str, database: &str) -> Result<u32, MemoryError>;
}

/// A no-op `ApplyMigrations` impl useful only for tests that
/// exercise the state machine without actual DDL.
#[cfg(any(test, feature = "test-fixtures"))]
pub struct NoopMigrations;

#[cfg(any(test, feature = "test-fixtures"))]
#[async_trait::async_trait]
impl ApplyMigrations for NoopMigrations {
    async fn ensure_namespace(&self, _namespace: &str, _database: &str) -> Result<(), MemoryError> {
        Ok(())
    }
    async fn apply_migrations(
        &self,
        _namespace: &str,
        _database: &str,
    ) -> Result<u32, MemoryError> {
        // The apply_migrations contract is the new
        // schema_version after a successful run, not the
        // number of migrations applied. NoopMigrations is
        // the test fixture for the state machine; the real
        // DDL runner computes the target from the
        // migrations directory and the binary's
        // CURRENT_SCHEMA_VERSION.
        Ok(CURRENT_SCHEMA_VERSION)
    }
}

/// Production tenant migration adapter. It owns the privileged engine but
/// binds a fresh cloned connection to the immutable tenant namespace/database
/// for each provisioning pass. The existing stdio migration runner supplies
/// the base memory schema (001/006-039); the HTTP-only catalog adds durable
/// App Sessions, Tasks, outbox, and task artifacts (040-045).
pub struct SurrealTenantMigrations {
    engine: crate::http::registry::PrivilegedEngine,
    allow_remote_v4_index_rebuild: bool,
}

impl SurrealTenantMigrations {
    pub fn new(engine: crate::http::registry::PrivilegedEngine) -> Self {
        Self {
            engine,
            allow_remote_v4_index_rebuild: false,
        }
    }

    pub fn with_remote_v4_index_rebuild_ack(mut self, allow: bool) -> Self {
        self.allow_remote_v4_index_rebuild = allow;
        self
    }

    fn is_remote(&self) -> bool {
        matches!(
            self.engine,
            crate::http::registry::PrivilegedEngine::Remote(_)
        )
    }

    pub(crate) async fn preflight_target(
        &self,
        namespace: &str,
        database: &str,
    ) -> Result<(), MemoryError> {
        self.preflight_target_with_intent(
            namespace,
            database,
            crate::storage::v4_maintenance::V4CatalogIntent::Startup,
            crate::storage::v4_maintenance::RecoveryAuthorization::None,
        )
        .await
    }

    pub(crate) async fn preflight_target_for_maintenance(
        &self,
        namespace: &str,
        database: &str,
        recovery: crate::storage::v4_maintenance::RecoveryAuthorization,
    ) -> Result<(), MemoryError> {
        self.preflight_target_with_intent(
            namespace,
            database,
            crate::storage::v4_maintenance::V4CatalogIntent::PreStartMaintenance,
            recovery,
        )
        .await
    }

    async fn preflight_target_with_intent(
        &self,
        namespace: &str,
        database: &str,
        intent: crate::storage::v4_maintenance::V4CatalogIntent,
        recovery: crate::storage::v4_maintenance::RecoveryAuthorization,
    ) -> Result<(), MemoryError> {
        let client = self
            .bound_client(namespace, database)
            .await?
            .with_database_identity(database.to_owned());
        crate::storage::migrations::inspect_memory_catalog(&client, namespace)
            .await?
            .require_online()?;
        crate::storage::v4_maintenance::preflight_v4_catalog_with_recovery(
            &client,
            crate::storage::v4_maintenance::DatabaseRole::HttpTenant,
            self.is_remote(),
            self.allow_remote_v4_index_rebuild,
            intent,
            recovery,
        )
        .await?;
        Ok(())
    }

    pub(crate) async fn map_offline_binding(
        &self,
        binding: &crate::models::registry::NamespaceBinding,
        baseline: &serde_json::Value,
    ) -> Result<String, MemoryError> {
        use crate::operations::api::preserved_digest;
        use crate::storage::{
            BoundDbClient, map_identity_pages, migrations, v4_maintenance::RecoveryAuthorization,
        };
        let ns = &binding.namespace;
        let db = self.engine.bind_namespace(ns, &binding.database).await?;
        let current = db.inventory().await?;
        let invalid = || MemoryError::Unavailable("HTTP tenant checkpoint mismatch".into());
        let bound = BoundDbClient::new(db.clone(), ns);
        let before = if current
            .tables()
            .any(|(name, _)| name == "agent_upgrade_journal")
        {
            let row = bound
                .select_one("agent_upgrade_journal:primary")
                .await?
                .ok_or_else(invalid)?;
            let original: crate::storage::client::Inventory =
                serde_json::from_str(row["original"].as_str().ok_or_else(invalid)?)
                    .map_err(|_| invalid())?;
            if row["binding"] != *baseline
                || original.digest() != baseline["inventory_sha256"]
                || preserved_digest(&original, &original) != preserved_digest(&current, &original)
            {
                return Err(invalid());
            }
            original
        } else {
            if current.digest() != baseline["inventory_sha256"] {
                return Err(invalid());
            }
            // Starting another v4 maintenance attempt changes its durable ID.
            use crate::storage::v4_maintenance::V4MaintenancePort;
            if migrations::inspect_memory_catalog(&db, ns).await?.applied
                != migrations::versioned_migrations().len()
                || db.read_provenance().await?.is_none()
            {
                self.apply_migrations_for_maintenance(
                    ns,
                    &binding.database,
                    RecoveryAuthorization::None,
                )
                .await?;
            }
            self.preflight_target(ns, &binding.database).await?;
            let original = serde_json::to_string(&current).map_err(|_| invalid())?;
            bound.transaction_query("DEFINE TABLE agent_upgrade_journal SCHEMALESS;
                CREATE agent_upgrade_journal:primary SET binding=$binding, original=$original, phase='mapping';",
                Some(serde_json::json!({"binding":baseline,"original":original}))).await?;
            current
        };
        migrations::verify_schema_readiness(&db, ns).await?;
        let map = async || {
            map_identity_pages(&bound, true).await?;
            bound.verify_identity_links().await?;
            db.inventory().await
        };
        let mapped = map().await?;
        if preserved_digest(&before, &before) != preserved_digest(&mapped, &before)
            || map().await? != mapped
        {
            return Err(MemoryError::Unavailable(
                "HTTP mapping changed protected records".into(),
            ));
        }
        Ok(mapped.finalized().digest())
    }

    pub(crate) async fn apply_migrations_with_recovery(
        &self,
        namespace: &str,
        database: &str,
        recovery: crate::storage::v4_maintenance::RecoveryAuthorization,
    ) -> Result<u32, MemoryError> {
        self.apply_migrations_with_intent(
            namespace,
            database,
            recovery,
            crate::storage::v4_maintenance::V4CatalogIntent::Startup,
        )
        .await
    }

    pub(crate) async fn apply_migrations_for_maintenance(
        &self,
        namespace: &str,
        database: &str,
        recovery: crate::storage::v4_maintenance::RecoveryAuthorization,
    ) -> Result<u32, MemoryError> {
        self.apply_migrations_with_intent(
            namespace,
            database,
            recovery,
            crate::storage::v4_maintenance::V4CatalogIntent::PreStartMaintenance,
        )
        .await
    }

    async fn apply_migrations_with_intent(
        &self,
        namespace: &str,
        database: &str,
        recovery: crate::storage::v4_maintenance::RecoveryAuthorization,
        intent: crate::storage::v4_maintenance::V4CatalogIntent,
    ) -> Result<u32, MemoryError> {
        let client = Arc::new(
            self.bound_client(namespace, database)
                .await?
                .with_database_identity(database.to_owned()),
        );
        crate::storage::migrations::inspect_memory_catalog(&client, namespace)
            .await?
            .require_online()?;
        crate::storage::v4_maintenance::run_v4_catalog_maintenance_with_intent(
            client.as_ref(),
            crate::storage::v4_maintenance::DatabaseRole::HttpTenant,
            self.is_remote(),
            self.allow_remote_v4_index_rebuild,
            recovery,
            intent,
            || async {
                client.apply_migrations_impl(namespace).await?;
                const HTTP_MIGRATIONS: &[(&str, &str)] = &[
                    (
                        "040_app_sessions.surql",
                        include_str!("../../../migrations/040_app_sessions.surql"),
                    ),
                    (
                        "041_tenant_tasks.surql",
                        include_str!("../../../migrations/041_tenant_tasks.surql"),
                    ),
                    (
                        "042_tenant_change_event.surql",
                        include_str!("../../../migrations/042_tenant_change_event.surql"),
                    ),
                    (
                        "043_tenant_task_unique_fingerprint.surql",
                        include_str!(
                            "../../../migrations/043_tenant_task_unique_fingerprint.surql"
                        ),
                    ),
                    (
                        "044_task_artifacts.surql",
                        include_str!("../../../migrations/044_task_artifacts.surql"),
                    ),
                ];
                for (migration_name, sql) in HTTP_MIGRATIONS
                    .iter()
                    .chain(crate::storage::migrations::READY_HTTP_EXPANSIONS)
                {
                    if *migration_name != "042_tenant_change_event.surql" {
                        client.execute_migration_script(sql, namespace).await?;
                    } else {
                        // 042 predates retention. Only replay its DDL. The outbox
                        // owner initializes or advances the counter without ever
                        // resetting offsets that outlive the retained event log.
                        let (sequence, event) = sql
                            .split_once("UPSERT tenant_change_sequence:default SET value = 0;")
                            .ok_or_else(|| {
                                MemoryError::Storage("unexpected outbox initializer".into())
                            })?;
                        client
                            .execute_migration_script(&format!("{sequence}{event}"), namespace)
                            .await?;
                        let outbox_client: Arc<dyn crate::storage::client::DbClient> =
                            client.clone();
                        let outbox = crate::storage::client::BoundDbClient::new(
                            outbox_client,
                            namespace.to_owned(),
                        );
                        crate::platform::persistence::outbox::ensure_tenant_sequence(&outbox)
                            .await?;
                    }
                }
                Ok(())
            },
        )
        .await?;
        Ok(CURRENT_SCHEMA_VERSION)
    }

    async fn ensure_namespace_bound(
        &self,
        namespace: &str,
        database: &str,
    ) -> Result<(), MemoryError> {
        match &self.engine {
            crate::http::registry::PrivilegedEngine::Remote(db) => {
                crate::http::registry::storage::ensure_namespace(&**db, namespace, database).await
            }
            crate::http::registry::PrivilegedEngine::Local(db)
            | crate::http::registry::PrivilegedEngine::LocalMem(db) => {
                crate::http::registry::storage::ensure_namespace(&**db, namespace, database).await
            }
        }
    }

    async fn bound_client(
        &self,
        namespace: &str,
        database: &str,
    ) -> Result<crate::storage::client::SurrealDbClient, MemoryError> {
        self.bound_client_with_dimension(
            namespace,
            database,
            crate::config::DEFAULT_EMBEDDING_DIMENSION,
        )
        .await
    }

    async fn bound_client_with_dimension(
        &self,
        namespace: &str,
        database: &str,
        dimension: usize,
    ) -> Result<crate::storage::client::SurrealDbClient, MemoryError> {
        match &self.engine {
            crate::http::registry::PrivilegedEngine::Remote(db) => {
                let bound = (**db).clone();
                bound
                    .use_ns(namespace)
                    .use_db(database)
                    .await
                    .map_err(|error| {
                        MemoryError::Storage(format!("tenant bind failed: {error}"))
                    })?;
                Ok(
                    crate::storage::client::SurrealDbClient::from_prebound_remote_with_dimension(
                        bound, namespace, "info", dimension,
                    )
                    .with_database_identity(database.to_owned()),
                )
            }
            crate::http::registry::PrivilegedEngine::Local(db) => {
                let bound = (**db).clone();
                bound
                    .use_ns(namespace)
                    .use_db(database)
                    .await
                    .map_err(|error| {
                        MemoryError::Storage(format!("tenant bind failed: {error}"))
                    })?;
                Ok(
                    crate::storage::client::SurrealDbClient::from_prebound_with_dimension(
                        bound, namespace, "info", dimension,
                    )
                    .with_database_identity(database.to_owned()),
                )
            }
            crate::http::registry::PrivilegedEngine::LocalMem(db) => {
                let bound = (**db).clone();
                bound
                    .use_ns(namespace)
                    .use_db(database)
                    .await
                    .map_err(|error| {
                        MemoryError::Storage(format!("tenant bind failed: {error}"))
                    })?;
                Ok(
                    crate::storage::client::SurrealDbClient::from_prebound_mem_with_dimension(
                        bound, namespace, "info", dimension,
                    )
                    .with_database_identity(database.to_owned()),
                )
            }
        }
    }
}

#[async_trait::async_trait]
impl crate::provisioning::api::ReadySchemaUpgradePort for SurrealTenantMigrations {
    async fn upgrade_ready_schema(
        &self,
        binding: &crate::models::registry::NamespaceBinding,
        dimension: Option<usize>,
    ) -> Result<(), MemoryError> {
        if dimension == Some(0) {
            return Err(MemoryError::ConfigInvalid(
                "ready-schema embedding dimension must be greater than zero".to_owned(),
            ));
        }
        let dimension = dimension.unwrap_or(crate::config::DEFAULT_EMBEDDING_DIMENSION);
        let client = Arc::new(
            self.bound_client_with_dimension(&binding.namespace, &binding.database, dimension)
                .await?
                .with_database_identity(binding.database.clone()),
        );

        crate::storage::migrations::inspect_memory_catalog(&client, &binding.namespace)
            .await?
            .require_online()?;
        crate::storage::v4_maintenance::run_v4_catalog_maintenance(
            client.as_ref(),
            crate::storage::v4_maintenance::DatabaseRole::HttpTenant,
            self.is_remote(),
            self.allow_remote_v4_index_rebuild,
            crate::storage::v4_maintenance::RecoveryAuthorization::None,
            || async {
                // The base catalog is the leased migration runner. Its checksums and
                // per-migration leases make upgrades replayable across replicas and
                // after a process crash. It also verifies the base schema postconditions.
                client.apply_migrations_impl(&binding.namespace).await?;

                // Apply only additive HTTP expansions. Replaying 040-044 would repeat the immutable
                // 042 outbox initialization on every runtime activation.
                for (_, script) in crate::storage::migrations::READY_HTTP_EXPANSIONS {
                    client
                        .execute_migration_script(script, &binding.namespace)
                        .await?;
                }
                crate::storage::migrations::verify_schema_readiness(&client, &binding.namespace)
                    .await
            },
        )
        .await?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl ApplyMigrations for SurrealTenantMigrations {
    async fn ensure_namespace(&self, namespace: &str, database: &str) -> Result<(), MemoryError> {
        self.preflight_target(namespace, database).await?;
        self.ensure_namespace_bound(namespace, database).await
    }

    async fn apply_migrations(&self, namespace: &str, database: &str) -> Result<u32, MemoryError> {
        self.apply_migrations_with_recovery(
            namespace,
            database,
            crate::storage::v4_maintenance::RecoveryAuthorization::None,
        )
        .await
    }
}

/// Run one full provisioning pass for `tenant_id` under the
/// provided `lease`. Returns `Ok(())` when the Tenant is
/// `Ready`, the original error otherwise. The Tenant is
/// transitioned to `Failed` on every error path so a stale
/// worker can never leave a partially-migrated Tenant in
/// `Migrating`.
///
/// The fault injector is consulted after every durable
/// transition named by [`FaultPoint`]; the hit must fire
/// after the transition has committed so the next worker,
/// on a fresh process, sees the partial state and advances
/// it forward.
pub async fn provision_one(
    store: TenantAndProvisioning,
    tenant_id: &str,
    lease: ProvisioningLease,
    migrations: Arc<dyn ApplyMigrations>,
    fault_injector: Arc<dyn FaultInjector>,
) -> Result<(), MemoryError> {
    let mut tenant = store
        .find_tenant_by_id(tenant_id)
        .await?
        .ok_or_else(|| MemoryError::NotFound(format!("tenant {tenant_id}")))?;
    // Re-entry: if the tenant is already in a later state
    // (e.g. another worker already advanced it), we no-op
    // before any schema or state CAS. This is what makes
    // `ten_3` (Ready, schema=1) a benign no-op regardless
    // of the current binary's REPLICA_SCHEMA_RANGE.
    if tenant.status == TenantStatus::Ready {
        return Ok(());
    }
    // A suspended tenant is terminal for this worker: suspension is an
    // operator decision, never a provisioning stage. A tenant suspended
    // between the due-list read and this call must not produce a conflict
    // warning on every scheduler tick.
    if tenant.status == TenantStatus::Suspended {
        return Ok(());
    }

    // N/N-1 schema compatibility. A tenant whose
    // schema_version sits outside this replica's range is
    // skipped — the scheduler will pick it up on a
    // compatible replica, or the data plane will surface
    // the Unavailable (→503) until the tenant is migrated
    // forward.
    // A tenant that has never completed a migration: a fresh reservation, or
    // one whose worker died after the `Reserved -> NamespaceCreating`
    // transition but before `NamespaceCreating -> Migrating`. Its
    // `schema_version` is still 0, which is deliberately outside this
    // replica's N/N-1 window, so it must bypass that guard rather than be
    // skipped forever.
    let is_unprovisioned = matches!(
        tenant.status,
        TenantStatus::Reserved | TenantStatus::NamespaceCreating
    ) && tenant.schema_version == 0;
    if !is_unprovisioned && !REPLICA_SCHEMA_RANGE.contains(&tenant.schema_version) {
        return Err(MemoryError::Unavailable(format!(
            "tenant {tenant_id} schema_version {} outside replica range {:?}",
            tenant.schema_version, REPLICA_SCHEMA_RANGE
        )));
    }

    // The transition table lives in the provisioning context; this is the
    // narrow port it takes. One adapter for every transition below — the
    // store does not change under them.
    let lifecycle = crate::provisioning::api::TenantLifecycle::new(&*store);
    let retry_from = tenant.retry_stage;
    if tenant.status == TenantStatus::Reserved {
        transition_tenant_fenced(
            &lifecycle,
            tenant_id,
            tenant.version,
            TenantStatus::Reserved,
            TenantStatus::NamespaceCreating,
            &lease,
        )
        .await?;
    } else if tenant.status == TenantStatus::Failed {
        let stage = retry_from
            .ok_or_else(|| MemoryError::Validation("failed tenant has no retry stage".into()))?;
        transition_tenant_fenced(
            &lifecycle,
            tenant_id,
            tenant.version,
            TenantStatus::Failed,
            stage,
            &lease,
        )
        .await?;
    }

    tenant = store
        .find_tenant_by_id(tenant_id)
        .await?
        .ok_or_else(|| MemoryError::NotFound(format!("tenant {tenant_id}")))?;
    if tenant.status == TenantStatus::NamespaceCreating {
        transition_tenant_fenced(
            &lifecycle,
            tenant_id,
            tenant.version,
            TenantStatus::NamespaceCreating,
            TenantStatus::Migrating,
            &lease,
        )
        .await?;
    }

    tenant = store
        .find_tenant_by_id(tenant_id)
        .await?
        .ok_or_else(|| MemoryError::NotFound(format!("tenant {tenant_id}")))?;
    if tenant.status != TenantStatus::Migrating {
        return Err(MemoryError::Conflict(
            "tenant is no longer in Migrating state".into(),
        ));
    }
    let binding = tenant.namespace_binding.clone();
    let _fence = LeaseFence::from_lease(&lease);

    let migration_result = run_heartbeated(store.clone(), tenant_id, lease.clone(), async {
        migrations
            .ensure_namespace(&binding.namespace, &binding.database)
            .await?;
        // Hit after the namespace DDL is durable but before the
        // migration script runs; a crash here leaves the
        // namespace in place and the next worker re-applies.
        if let Err(transient) = fault_injector.hit(FaultPoint::NamespaceCreated) {
            // Release the lease so the next worker re-claims
            // and re-runs the migration scripts.
            if let Err(error) = store
                .provisioning
                .release_provisioning_lease(
                    tenant_id,
                    &lease.owner_id,
                    &lease.lease_id,
                    lease.fencing_generation,
                )
                .await
            {
                crate::logging::emit_best_effort_failure("http.lease.release_failed", &error);
            }
            return Err(transient);
        }
        let new_version = migrations
            .apply_migrations(&binding.namespace, &binding.database)
            .await?;
        Ok(new_version)
    })
    .await;

    let schema_version = match migration_result {
        Ok(version) => version,
        Err(error) => {
            // Best-effort failure transition. A `Transient`
            // error is the simulated crash boundary the
            // recovery test exercises; the durable state is
            // unchanged and the next worker re-runs the
            // migrations without operator intervention, so
            // we MUST NOT regress the tenant to `Failed`,
            // and we MUST release the lease so the next
            // scheduler tick re-claims the tenant
            // immediately. Non-transient errors (real
            // migration failures, connection errors) still
            // transition so a stale worker can never leave a
            // partially-migrated tenant stuck in
            // `Migrating`.
            if matches!(error, MemoryError::Transient(_)) || is_lease_loss(&error) {
                if let Err(release_error) = store
                    .provisioning
                    .release_provisioning_lease(
                        tenant_id,
                        &lease.owner_id,
                        &lease.lease_id,
                        lease.fencing_generation,
                    )
                    .await
                {
                    crate::logging::emit_best_effort_failure(
                        "http.lease.release_failed",
                        &release_error,
                    );
                }
            } else if let Ok(Some(failed)) = store.find_tenant_by_id(tenant_id).await
                && matches!(
                    failed.status,
                    TenantStatus::NamespaceCreating | TenantStatus::Migrating
                )
                && let Err(error) = transition_tenant_fenced(
                    &crate::provisioning::api::TenantLifecycle::new(&*store),
                    tenant_id,
                    failed.version,
                    failed.status,
                    TenantStatus::Failed,
                    &lease,
                )
                .await
            {
                crate::logging::emit_best_effort_failure("http.lease.release_failed", &error);
            }
            return Err(error);
        }
    };

    // Hit after the schema-version update is durable. The
    // `Migrating → Ready` CAS is the next transition; firing
    // here leaves the tenant at Migrating with the new
    // schema version, so the next worker re-reads it and
    // completes the Ready transition.
    if let Err(transient) = fault_injector.hit(FaultPoint::TenantMigrationsApplied) {
        // Transient: release the lease so the next worker
        // re-claims and finishes the Ready transition.
        if let Err(error) = store
            .provisioning
            .release_provisioning_lease(
                tenant_id,
                &lease.owner_id,
                &lease.lease_id,
                lease.fencing_generation,
            )
            .await
        {
            crate::logging::emit_best_effort_failure("http.lease.release_failed", &error);
        }
        return Err(transient);
    }

    // Persist the new schema_version with a fenced CAS.
    tenant = store
        .find_tenant_by_id(tenant_id)
        .await?
        .ok_or_else(|| MemoryError::NotFound(format!("tenant {tenant_id}")))?;
    let new_version = store
        .update_tenant_schema_version_fenced(
            tenant_id,
            tenant.version,
            schema_version,
            &lease.owner_id,
            &lease.lease_id,
            lease.fencing_generation,
        )
        .await?;
    transition_tenant_fenced(
        &lifecycle,
        tenant_id,
        new_version,
        TenantStatus::Migrating,
        TenantStatus::Ready,
        &lease,
    )
    .await?;
    // Hit after the `Ready` transition is committed. The lease
    // release that follows is best-effort, so we fire the hit
    // before it.
    fault_injector.hit(FaultPoint::TenantReadyCommitted)?;
    // Release the lease. Best-effort: a stale release is
    // surfaced as `Conflict`; the tenant is already Ready and
    // the operator can clear the lease via the next scheduler
    // sweep. We do not regress the Ready transition on a
    // release failure.
    if let Err(error) = store
        .provisioning
        .release_provisioning_lease(
            tenant_id,
            &lease.owner_id,
            &lease.lease_id,
            lease.fencing_generation,
        )
        .await
    {
        crate::http::logging::log_warn(
            "http.lease.release_failed",
            &format!("tenant {tenant_id}: {error}"),
        );
    }
    Ok(())
}

/// Scheduler tick: walk up to `limit` due tenants, claim a
/// fresh lease for each, and run `provision_one` while
/// heartbeating. A conflict (someone else claimed the lease
/// first, or the tenant moved to a terminal state in the
/// meantime) is recorded as a bounded warning and the
/// scheduler continues with the next row. Tenants are never
/// mutated directly by the scheduler: all state advances
/// happen through `provision_one`. The lease TTL is fixed at
/// 60 seconds; tests that need a shorter window use
/// [`run_due_provisioning_for`] directly.
pub async fn run_due_provisioning(
    registry: crate::http::registry::RegistryHandle,
    migrations: Arc<dyn ApplyMigrations>,
    fault_injector: Arc<dyn FaultInjector>,
) -> Result<(), MemoryError> {
    let store = TenantAndProvisioning::from_stores(registry.stores());
    run_due_provisioning_for(
        registry,
        store,
        migrations,
        fault_injector,
        100,
        chrono::Utc::now(),
        60,
    )
    .await
}

/// Test-friendly seam: walk up to `limit` due tenants. The
/// `now` parameter lets tests pin time without freezing
/// the clock. The `lease_ttl_secs` parameter lets recovery
/// tests shorten the lease window so the next worker can
/// re-claim without waiting for a 60-second TTL.
pub async fn run_due_provisioning_for(
    registry: crate::http::registry::RegistryHandle,
    store: TenantAndProvisioning,
    migrations: Arc<dyn ApplyMigrations>,
    fault_injector: Arc<dyn FaultInjector>,
    limit: usize,
    now: chrono::DateTime<chrono::Utc>,
    lease_ttl_secs: i64,
) -> Result<(), MemoryError> {
    let due = store.provisioning.list_due_provisioning(limit, now).await?;
    for tenant in due {
        let lease_id = uuid::Uuid::new_v4().to_string();
        let owner_id = crate::http::leases::scheduler::replica_id();
        let claim = match store
            .provisioning
            .claim_provisioning(&tenant.id, &owner_id, &lease_id, lease_ttl_secs)
            .await
        {
            Ok(Some(l)) => l,
            Ok(None) => {
                crate::http::logging::log_warn(
                    "http.lease.claim_terminal",
                    &format!("tenant {}: no lease to claim", tenant.id),
                );
                continue;
            }
            Err(MemoryError::Conflict(reason)) => {
                crate::http::logging::log_warn(
                    "http.lease.claim_conflict",
                    &format!("tenant {}: {reason}", tenant.id),
                );
                continue;
            }
            Err(other) => {
                crate::http::logging::log_warn(
                    "http.lease.claim_failed",
                    &format!("tenant {}: {other}", tenant.id),
                );
                continue;
            }
        };
        // Hit after the claim is durable. The next worker
        // sees the lease, calls `provision_one`, and observes
        // the tenant is already past `Reserved` because of
        // the `NamespaceCreating → Migrating` transition
        // that follows. We release the lease on transient
        // faults so the recovery tick can re-claim without
        // waiting for the TTL.
        if let Err(transient) = fault_injector.hit(FaultPoint::ProvisioningLeaseClaimed) {
            if let Err(error) = store
                .provisioning
                .release_provisioning_lease(
                    &tenant.id,
                    &owner_id,
                    &lease_id,
                    claim.fencing_generation,
                )
                .await
            {
                crate::logging::emit_best_effort_failure("http.lease.release_failed", &error);
            }
            return Err(transient);
        }
        // Re-derive a typed `ProvisioningLease` for the
        // claim so we can hand it to `provision_one`.
        let typed = ProvisioningLease {
            owner_id: claim.owner_id,
            lease_id: claim.lease_id,
            fencing_generation: claim.fencing_generation,
            expires_at: claim.expires_at,
            heartbeat_at: claim.heartbeat_at,
        };
        // The heartbeat helper runs at lease_ttl / 3; for
        // 60s leases that's ~20s, which is too long for a
        // scheduler tick. We use the bounded
        // `provision_one` (which already runs migrations
        // and then releases) and rely on the
        // `with_heartbeat` helper only when the work is
        // long-running. The current migration pass is
        // bounded; if it ever exceeds the lease window
        // the next scheduler tick will reclaim.
        let migration_result = provision_one(
            store.clone(),
            &tenant.id,
            typed,
            migrations.clone(),
            fault_injector.clone(),
        )
        .await;
        if let Err(error) = migration_result {
            crate::http::logging::log_warn(
                "http.lease.provision_failed",
                &format!("tenant {}: {error}", tenant.id),
            );
            // The tenant is in a failed state; the next
            // scheduler tick will skip it (no longer in
            // Reserved/Migrating/Suspended).
        }
        // The test path uses the in-memory store directly;
        // the production path uses the registry handle. We
        // hold both for symmetry with the spec.
        let _ = registry;
    }
    Ok(())
}

/// Losing a provisioning lease is an expected race with another worker (or
/// with a delayed heartbeat). Leave the tenant in its current stage so the
/// next scheduler pass can reclaim it; treating this as a permanent failure
/// would create a `Failed` tenant without a retry stage.
fn is_lease_loss(error: &MemoryError) -> bool {
    matches!(error, MemoryError::Conflict(reason) if reason == "provisioning lease lost")
}

/// Heartbeat the lease on a `lease_ttl / 3` cadence with
/// ±20% jitter while the body runs.
pub async fn run_heartbeated<F, T>(
    store: TenantAndProvisioning,
    tenant_id: &str,
    lease: ProvisioningLease,
    body: F,
) -> Result<T, MemoryError>
where
    F: std::future::Future<Output = Result<T, MemoryError>> + Send,
    T: Send + 'static,
{
    let ttl_secs = (lease.expires_at - lease.heartbeat_at).num_seconds().max(1);
    let base_interval = std::time::Duration::from_secs((ttl_secs / 3).max(1) as u64);
    // Apply ±20% jitter from the process clock without adding
    // another random-number dependency to this path.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    let span_ms = (base_interval.as_millis() / 5) as u64;
    let jitter_ms = if span_ms == 0 {
        0
    } else {
        nanos % (span_ms * 2)
    };
    let offset = jitter_ms.saturating_sub(span_ms);
    let interval_duration = base_interval + std::time::Duration::from_millis(offset);
    let mut interval = tokio::time::interval(interval_duration);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // Do not heartbeat synchronously before work starts: the lease
    // was just claimed and the first regular tick is bounded by the
    // lease interval. Subsequent ticks extend it or cancel the work.
    interval.tick().await;

    let heartbeat_cancel = tokio_util::sync::CancellationToken::new();
    let (lost_tx, mut lost_rx) = tokio::sync::oneshot::channel();
    let heartbeat_store = store.provisioning;
    let heartbeat_tenant = tenant_id.to_owned();
    let heartbeat_lease = lease;
    let heartbeat_cancel_task = heartbeat_cancel.clone();
    let heartbeat = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = heartbeat_cancel_task.cancelled() => break,
                _ = interval.tick() => {
                    let now = chrono::Utc::now();
                    let expiry = now + chrono::Duration::seconds(ttl_secs);
                    if heartbeat_lease
                        .heartbeat(&*heartbeat_store, &heartbeat_tenant, now, expiry)
                        .await
                        .is_err()
                    {
                        let _ = lost_tx.send(());
                        break;
                    }
                }
            }
        }
    });

    let result = crate::http::leases::await_body_or_lease_loss(body, &mut lost_rx).await;
    heartbeat_cancel.cancel();
    let _ = heartbeat.await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::registry::models::*;
    use crate::http::registry::storage::{
        AccountStore, InMemoryStore, ProvisioningStore, TenantStore,
    };
    use crate::platform::fault_injection::NoFaults;
    use crate::storage::client::DbClient;
    use chrono::Utc;

    /// Tests that just want to exercise the state machine
    /// without exercising the fault injector use this constant.
    fn no_faults() -> std::sync::Arc<dyn crate::platform::fault_injection::FaultInjector> {
        std::sync::Arc::new(NoFaults)
    }

    fn lease_for(tenant_id: &str) -> ProvisioningLease {
        ProvisioningLease {
            owner_id: "replica_a".into(),
            lease_id: format!("lease-{tenant_id}"),
            fencing_generation: 0,
            expires_at: Utc::now() + chrono::Duration::seconds(60),
            heartbeat_at: Utc::now(),
        }
    }

    async fn seed_reserved(store: &InMemoryStore, tenant: &Tenant) {
        let account = Account {
            id: "acct_1".into(),
            status: AccountStatus::Active,
            tenant_id: tenant.id.clone(),
            created_at: Utc::now(),
            display_name: None,
        };
        store.write_account(&account).await.unwrap();
        store.write_tenant(tenant).await.unwrap();
    }

    fn reserved_tenant(id: &str, namespace: &str) -> Tenant {
        Tenant {
            id: id.to_string(),
            status: TenantStatus::Reserved,
            namespace_binding: NamespaceBinding {
                namespace: namespace.to_string(),
                database: "memory".into(),
            },
            plan_version: 1,
            // The Reserved test fixture must sit inside
            // REPLICA_SCHEMA_RANGE so the N/N-1 gate in
            // provision_one does not bounce it. Real Reserved
            // tenants are N-1 (waiting to migrate to N).
            schema_version: CURRENT_SCHEMA_VERSION.saturating_sub(1),
            retry_stage: None,
            provisioning_lease: None,
            created_at: Utc::now(),
            version: 0,
        }
    }

    /// Seed a tenant with the supplied lease already attached
    /// (so `transition_tenant_fenced` does not see a missing lease).
    async fn seed_with_lease(store: &InMemoryStore, tenant_id: &str, lease: &ProvisioningLease) {
        let mut t = store.find_tenant_by_id(tenant_id).await.unwrap().unwrap();
        t.provisioning_lease = Some(ProvisioningLeaseState {
            owner_id: lease.owner_id.clone(),
            lease_id: lease.lease_id.clone(),
            expires_at: lease.expires_at,
            fencing_generation: lease.fencing_generation,
            heartbeat_at: lease.heartbeat_at,
        });
        store.write_tenant(&t).await.unwrap();
    }

    /// A provisioning store whose lease release always fails; everything else
    /// succeeds. It proves the discarded release failure is recorded while the
    /// caller still returns the original transient error.
    struct ReleaseFails;

    #[async_trait::async_trait]
    impl ProvisioningStore for ReleaseFails {
        async fn claim_provisioning(
            &self,
            _tenant_id: &str,
            _owner_id: &str,
            _lease_id: &str,
            _lease_ttl_secs: i64,
        ) -> Result<Option<ProvisioningLease>, MemoryError> {
            Ok(None)
        }

        async fn release_provisioning_lease(
            &self,
            _tenant_id: &str,
            _lease_owner_id: &str,
            _lease_id: &str,
            _fencing_generation: u64,
        ) -> Result<(), MemoryError> {
            Err(MemoryError::Storage("lease store unavailable".to_string()))
        }

        async fn heartbeat_provisioning(
            &self,
            _tenant_id: &str,
            _owner_id: &str,
            _lease_id: &str,
            _fencing_generation: u64,
            _heartbeat_at: chrono::DateTime<chrono::Utc>,
            _expires_at: chrono::DateTime<chrono::Utc>,
        ) -> Result<(), MemoryError> {
            Ok(())
        }

        async fn list_due_provisioning(
            &self,
            _limit: usize,
            _now: chrono::DateTime<chrono::Utc>,
        ) -> Result<Vec<Tenant>, MemoryError> {
            Ok(Vec::new())
        }

        async fn append_provisioning_event(
            &self,
            _tenant_id: &str,
            _stage: &str,
        ) -> Result<(), MemoryError> {
            Ok(())
        }
    }

    /// A lease release that fails is best-effort: provisioning still returns
    /// the original transient error, and the discarded release failure is
    /// recorded rather than lost.
    #[tokio::test]
    async fn a_failed_lease_release_is_logged() {
        let store = Arc::new(InMemoryStore::default());
        let tenant = reserved_tenant("ten_rel", "tns_ten_rel");
        seed_reserved(&store, &tenant).await;
        let lease = lease_for("ten_rel");
        seed_with_lease(&store, "ten_rel", &lease).await;
        let registry = crate::http::registry::RegistryStores::from_backend(store.clone());
        let sink = crate::logging::capture::install();

        let outcome = provision_one(
            TenantAndProvisioning {
                tenants: registry.tenants(),
                provisioning: Arc::new(ReleaseFails),
            },
            "ten_rel",
            lease,
            Arc::new(NoopMigrations),
            Arc::new(crate::platform::fault_injection::FailOnceAt::new(
                FaultPoint::NamespaceCreated,
            )),
        )
        .await;

        assert!(outcome.is_err(), "the simulated transient propagates");
        let recorded = sink.lines();
        assert!(
            recorded
                .iter()
                .any(|line| line.contains("op=http.lease.release_failed") && line.contains("WARN")),
            "the discarded release failure must be recorded: {recorded:?}"
        );
    }

    #[tokio::test]
    async fn provision_one_advances_reserved_to_ready() {
        let store = Arc::new(InMemoryStore::default());
        let tenant = Tenant {
            id: "ten_1".into(),
            status: TenantStatus::Reserved,
            namespace_binding: NamespaceBinding {
                namespace: "tns_ten_1".into(),
                database: "memory".into(),
            },
            plan_version: 1,
            schema_version: CURRENT_SCHEMA_VERSION.saturating_sub(1),
            retry_stage: None,
            provisioning_lease: None,
            created_at: Utc::now(),
            version: 0,
        };
        seed_reserved(&store, &tenant).await;
        let lease = lease_for("ten_1");
        seed_with_lease(&store, "ten_1", &lease).await;
        provision_one(
            TenantAndProvisioning::from_stores(
                &crate::http::registry::RegistryStores::from_backend(store.clone()),
            ),
            "ten_1",
            lease,
            Arc::new(NoopMigrations),
            no_faults(),
        )
        .await
        .expect("provision succeeds");
        let t = store.find_tenant_by_id("ten_1").await.unwrap().unwrap();
        assert_eq!(t.status, TenantStatus::Ready);
    }

    #[tokio::test]
    async fn provision_one_records_failure_on_migration_error() {
        struct FailingMigrations;
        #[async_trait::async_trait]
        impl ApplyMigrations for FailingMigrations {
            async fn ensure_namespace(&self, _n: &str, _d: &str) -> Result<(), MemoryError> {
                Ok(())
            }
            async fn apply_migrations(&self, _n: &str, _d: &str) -> Result<u32, MemoryError> {
                Err(MemoryError::Storage("simulated failure".into()))
            }
        }

        let store = Arc::new(InMemoryStore::default());
        let tenant = Tenant {
            id: "ten_2".into(),
            status: TenantStatus::Reserved,
            namespace_binding: NamespaceBinding {
                namespace: "tns_ten_2".into(),
                database: "memory".into(),
            },
            plan_version: 1,
            schema_version: CURRENT_SCHEMA_VERSION.saturating_sub(1),
            retry_stage: None,
            provisioning_lease: None,
            created_at: Utc::now(),
            version: 0,
        };
        seed_reserved(&store, &tenant).await;
        let lease = lease_for("ten_2");
        seed_with_lease(&store, "ten_2", &lease).await;
        let res = provision_one(
            TenantAndProvisioning::from_stores(
                &crate::http::registry::RegistryStores::from_backend(store.clone()),
            ),
            "ten_2",
            lease,
            Arc::new(FailingMigrations),
            no_faults(),
        )
        .await;
        assert!(res.is_err());
        let t = store.find_tenant_by_id("ten_2").await.unwrap().unwrap();
        assert_eq!(t.status, TenantStatus::Failed);
    }

    #[tokio::test]
    async fn provision_one_noop_when_already_ready() {
        let store = Arc::new(InMemoryStore::default());
        let tenant = Tenant {
            id: "ten_3".into(),
            status: TenantStatus::Ready,
            namespace_binding: NamespaceBinding {
                namespace: "tns_ten_3".into(),
                database: "memory".into(),
            },
            plan_version: 1,
            schema_version: 1,
            retry_stage: None,
            provisioning_lease: None,
            created_at: Utc::now(),
            version: 5,
        };
        seed_reserved(&store, &tenant).await;
        let lease = lease_for("ten_3");
        provision_one(
            TenantAndProvisioning::from_stores(
                &crate::http::registry::RegistryStores::from_backend(store.clone()),
            ),
            "ten_3",
            lease,
            Arc::new(NoopMigrations),
            no_faults(),
        )
        .await
        .expect("no-op succeeds");
    }

    #[tokio::test]
    async fn run_due_provisioning_claims_and_provisions_due_tenant() {
        use crate::http::registry::RegistryHandle;
        use crate::http::registry::storage::{InMemoryStore, TenantStore};
        let store = Arc::new(InMemoryStore::default());
        let registry = RegistryHandle::from_store(store.clone());
        let tenant = Tenant {
            id: "ten_due".into(),
            status: TenantStatus::Reserved,
            namespace_binding: NamespaceBinding {
                namespace: "tns_due".into(),
                database: "memory".into(),
            },
            plan_version: 1,
            schema_version: CURRENT_SCHEMA_VERSION.saturating_sub(1),
            retry_stage: None,
            provisioning_lease: None,
            created_at: Utc::now(),
            version: 0,
        };
        seed_reserved(&store, &tenant).await;
        run_due_provisioning_for(
            registry.clone(),
            TenantAndProvisioning::from_stores(
                &crate::http::registry::RegistryStores::from_backend(store.clone()),
            ),
            Arc::new(NoopMigrations),
            no_faults(),
            1,
            Utc::now(),
            60,
        )
        .await
        .expect("scheduler tick");
        let after = store
            .find_tenant_by_id("ten_due")
            .await
            .expect("read")
            .expect("present");
        assert_eq!(after.status, TenantStatus::Ready);
        assert!(after.provisioning_lease.is_none());
    }

    #[tokio::test]
    async fn replica_skips_tenant_outside_schema_range() {
        let store = Arc::new(InMemoryStore::default());
        // Place the tenant at a schema_version that sits
        // below REPLICA_SCHEMA_RANGE.start().
        let too_old = REPLICA_SCHEMA_RANGE.start().saturating_sub(1);
        let mut tenant = reserved_tenant("ten_old", "tns_old");
        tenant.schema_version = too_old;
        seed_reserved(&store, &tenant).await;
        let lease = lease_for("ten_old");
        seed_with_lease(&store, "ten_old", &lease).await;
        let result = provision_one(
            TenantAndProvisioning::from_stores(
                &crate::http::registry::RegistryStores::from_backend(store.clone()),
            ),
            "ten_old",
            lease,
            Arc::new(NoopMigrations),
            no_faults(),
        )
        .await;
        std::assert_matches!(
            result,
            Err(MemoryError::Unavailable(_)),
            "expected Unavailable for out-of-range schema, got: {result:?}"
        );
        // The tenant must remain in its original status;
        // provision_one must not advance it.
        let after = store
            .find_tenant_by_id("ten_old")
            .await
            .expect("read")
            .expect("present");
        assert_eq!(after.status, TenantStatus::Reserved);
    }

    #[tokio::test]
    async fn durable_tenant_adapter_provisions_real_surreal_schema() {
        use crate::http::registry::SurrealRegistryStore;
        let durable = Arc::new(
            SurrealRegistryStore::connect_in_memory("control", "registry")
                .await
                .expect("registry schema"),
        );
        let account = Account {
            id: "acct_durable_provision".into(),
            status: AccountStatus::Active,
            tenant_id: "ten_durable_provision".into(),
            created_at: Utc::now(),
            display_name: None,
        };
        let tenant = Tenant {
            id: account.tenant_id.clone(),
            status: TenantStatus::Reserved,
            namespace_binding: NamespaceBinding {
                namespace: "tns_durable_provision".into(),
                database: "memory".into(),
            },
            plan_version: 1,
            schema_version: 0,
            retry_stage: None,
            provisioning_lease: None,
            created_at: Utc::now(),
            version: 0,
        };
        durable
            .create_account_bundle(&account, &tenant, None)
            .await
            .expect("account bundle");
        let lease = durable
            .claim_provisioning(&tenant.id, "test", "lease_durable", 60)
            .await
            .expect("claim")
            .expect("lease");
        let adapter = Arc::new(SurrealTenantMigrations::new(durable.privileged_engine()));
        provision_one(
            TenantAndProvisioning::from_stores(
                &crate::http::registry::RegistryStores::from_backend(durable.clone()),
            ),
            &tenant.id,
            lease,
            adapter,
            no_faults(),
        )
        .await
        .expect("durable provisioning");
        let ready = crate::http::registry::RegistryStores::from_backend(durable.clone())
            .tenants()
            .find_tenant_by_id(&tenant.id)
            .await
            .expect("read tenant")
            .expect("tenant exists");
        assert_eq!(ready.status, TenantStatus::Ready);
        assert_eq!(ready.schema_version, CURRENT_SCHEMA_VERSION);
    }

    #[tokio::test]
    async fn tenant_maintenance_completes_after_the_full_http_catalog() {
        use crate::http::registry::SurrealRegistryStore;
        use serde_json::Value;

        let durable = SurrealRegistryStore::connect_in_memory("maintenance_control", "registry")
            .await
            .expect("registry schema");
        let adapter = SurrealTenantMigrations::new(durable.privileged_engine());
        let namespace = "tns_full_catalog_maintenance";
        let database = "memory";

        adapter
            .ensure_namespace(namespace, database)
            .await
            .expect("create tenant namespace");
        adapter
            .apply_migrations(namespace, database)
            .await
            .expect("apply complete base and HTTP catalogs");

        let client = adapter
            .bound_client(namespace, database)
            .await
            .expect("bind tenant client");
        let claim = client
            .query(
                "SELECT * FROM memory_v4_maintenance_claim:surrealdb_4_index_rebuild_v2;",
                None,
                namespace,
            )
            .await
            .expect("read completed maintenance claim");
        let claim: Vec<Value> = serde_json::from_value(claim).expect("decode maintenance claim");
        assert_eq!(claim[0]["role"], "http_tenant");
        assert_eq!(claim[0]["state"], "completed");

        let task_schema = client
            .query("INFO FOR TABLE tenant_task;", None, namespace)
            .await
            .expect("read final HTTP schema");
        assert!(task_schema.to_string().contains("kind"));
    }

    #[tokio::test]
    async fn migration_after_compatible_roll_marks_tenant_ready() {
        let store = Arc::new(InMemoryStore::default());
        // Place the tenant at REPLICA_SCHEMA_RANGE.start()
        // (i.e. one step behind current) so a single
        // provision_one call lands it on CURRENT_SCHEMA_VERSION.
        let mut tenant = reserved_tenant("ten_roll", "tns_roll");
        tenant.schema_version = *REPLICA_SCHEMA_RANGE.start();
        seed_reserved(&store, &tenant).await;
        let lease = lease_for("ten_roll");
        seed_with_lease(&store, "ten_roll", &lease).await;
        provision_one(
            TenantAndProvisioning::from_stores(
                &crate::http::registry::RegistryStores::from_backend(store.clone()),
            ),
            "ten_roll",
            lease,
            Arc::new(NoopMigrations),
            no_faults(),
        )
        .await
        .expect("provision succeeds on N-1");
        let after = store
            .find_tenant_by_id("ten_roll")
            .await
            .expect("read")
            .expect("present");
        assert_eq!(after.status, TenantStatus::Ready);
        assert_eq!(after.schema_version, CURRENT_SCHEMA_VERSION);
    }
}
