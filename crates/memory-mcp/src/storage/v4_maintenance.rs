use std::collections::BTreeMap;
use std::future::Future;
use std::hash::BuildHasher;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::MemoryError;

mod version;
#[cfg(test)]
use super::migrations::managed_indexes::registry_audit_index;
pub(crate) use super::migrations::managed_indexes::{
    DatabaseRole, ManagedIndex, managed_indexes_for_role,
};
pub(crate) use version::{
    ServerCompatibility, ServerVersion, classify_server_version, parse_server_version,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DatabaseProvenance {
    FreshV4,
    PreExisting,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DatabaseIdentity {
    pub(crate) namespace: String,
    pub(crate) database: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MaintenanceKey {
    pub(crate) namespace: String,
    pub(crate) database: String,
    pub(crate) revision: &'static str,
}

impl MaintenanceKey {
    fn new(identity: DatabaseIdentity) -> Self {
        Self {
            namespace: identity.namespace,
            database: identity.database,
            revision: MAINTENANCE_REVISION,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ClaimState {
    Active,
    Ambiguous,
    Failed,
    Completed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum IndexProgress {
    Pending,
    Intent,
    Submitted,
    Verified,
    Ambiguous,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct MaintenanceRecord {
    pub(crate) key: MaintenanceKeyRecord,
    pub(crate) role: String,
    pub(crate) provenance: DatabaseProvenance,
    pub(crate) server_version: String,
    pub(crate) owner_id: String,
    pub(crate) attempt_id: String,
    pub(crate) state: ClaimState,
    pub(crate) current_index: Option<String>,
    pub(crate) indexes: BTreeMap<String, IndexProgress>,
    pub(crate) updated_at_ms: u128,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct MaintenanceKeyRecord {
    pub(crate) namespace: String,
    pub(crate) database: String,
    pub(crate) revision: String,
}

impl From<&MaintenanceKey> for MaintenanceKeyRecord {
    fn from(key: &MaintenanceKey) -> Self {
        Self {
            namespace: key.namespace.clone(),
            database: key.database.clone(),
            revision: key.revision.to_owned(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IndexBuildState {
    Ready,
    Building,
    Failed,
    Missing,
    Unknown,
}

/// Interpret the `building` object of a SurrealDB `INFO FOR INDEX` row.
///
/// SurrealDB 4 reports `started`, `cleaning`, `indexing`, `ready`,
/// `aborted` and `error`. Its `active` field describes the caller's own
/// compaction pass rather than durable build state, so it says nothing
/// about whether a build is running.
pub(crate) fn index_build_state_from_info(
    info: Option<&serde_json::Map<String, serde_json::Value>>,
) -> IndexBuildState {
    use serde_json::Value;

    let building = info
        .and_then(|info| info.get("building"))
        .and_then(Value::as_object);
    let status = building
        .and_then(|building| building.get("status"))
        .or_else(|| info.and_then(|info| info.get("status").or_else(|| info.get("state"))))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_ascii_lowercase();
    match status.as_str() {
        "ready" | "complete" | "completed" => IndexBuildState::Ready,
        "started" | "cleaning" | "indexing" | "building" | "pending" | "initializing" => {
            IndexBuildState::Building
        }
        "aborted" | "failed" | "error" => IndexBuildState::Failed,
        _ => IndexBuildState::Unknown,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct IndexInspection {
    pub(crate) definition_matches: bool,
    pub(crate) state: IndexBuildState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecoveryAuthorization {
    None,
    ConfirmNoPriorSubmitterCanResume,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum V4CatalogIntent {
    Startup,
    PreStartMaintenance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MaintenanceOutcome {
    SkippedLegacyCompatible,
    Completed,
}

pub(crate) const MAINTENANCE_REVISION: &str = "surrealdb_4_index_rebuild_v2";
/// Default bound for one maintenance rebuild or catalog script (which
/// can contain multiple rebuilds). SurrealDB 4 blocks the statement
/// until the index is ready again, so a large store legitimately needs
/// longer than a minute; operators can raise it with
/// `SURREALDB_V4_MAINTENANCE_TIMEOUT_SECS`.
pub(crate) const DEFAULT_REBUILD_TIMEOUT_SECS: u64 = 1800;
const REBUILD_TIMEOUT_ENV: &str = "SURREALDB_V4_MAINTENANCE_TIMEOUT_SECS";
const REBUILD_POLL_INTERVAL: Duration = Duration::from_millis(100);

fn rebuild_timeout_from(raw: Option<&str>) -> Duration {
    raw.and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|secs| *secs > 0)
        .map(Duration::from_secs)
        .unwrap_or_else(|| Duration::from_secs(DEFAULT_REBUILD_TIMEOUT_SECS))
}

pub(super) fn rebuild_timeout() -> Duration {
    rebuild_timeout_from(std::env::var(REBUILD_TIMEOUT_ENV).ok().as_deref())
}

#[async_trait]
pub(crate) trait V4MaintenancePort: Send + Sync {
    async fn acquire_embedding_catalog_lock(&self, _wait: bool) -> Result<String, MemoryError> {
        Err(MemoryError::Unavailable(
            "database adapter cannot coordinate catalog and reembedding".into(),
        ))
    }
    async fn release_embedding_catalog_lock(&self, _owner: &str) -> Result<(), MemoryError> {
        Err(MemoryError::Unavailable(
            "database adapter cannot release catalog coordination".into(),
        ))
    }
    async fn recover_embedding_catalog_lock(&self) -> Result<(), MemoryError> {
        Err(MemoryError::Unavailable(
            "database adapter cannot recover catalog coordination".into(),
        ))
    }
    async fn server_version(&self) -> Result<ServerVersion, MemoryError>;
    async fn database_identity(&self) -> Result<DatabaseIdentity, MemoryError>;
    async fn database_is_empty(&self) -> Result<bool, MemoryError>;
    async fn read_provenance(&self) -> Result<Option<DatabaseProvenance>, MemoryError>;
    async fn create_provenance(&self, provenance: DatabaseProvenance) -> Result<bool, MemoryError>;
    async fn read_claim(
        &self,
        key: &MaintenanceKey,
    ) -> Result<Option<MaintenanceRecord>, MemoryError>;
    async fn create_claim(&self, record: &MaintenanceRecord) -> Result<bool, MemoryError>;
    async fn replace_claim(
        &self,
        expected_attempt_id: &str,
        record: &MaintenanceRecord,
    ) -> Result<bool, MemoryError>;
    async fn save_claim(
        &self,
        expected_attempt_id: &str,
        record: &MaintenanceRecord,
    ) -> Result<bool, MemoryError>;
    async fn inspect_index(&self, index: ManagedIndex) -> Result<IndexInspection, MemoryError>;
    async fn rebuild_index(&self, index: ManagedIndex) -> Result<(), MemoryError>;
}

pub(crate) async fn establish_database_provenance<P: V4MaintenancePort>(
    port: &P,
    provenance: DatabaseProvenance,
) -> Result<ServerCompatibility, MemoryError> {
    let version = port.server_version().await?;
    match classify_server_version(&version)? {
        ServerCompatibility::LegacyCompatible => Ok(ServerCompatibility::LegacyCompatible),
        ServerCompatibility::V4Maintenance => {
            match port.read_provenance().await? {
                Some(existing) if existing == provenance => {}
                Some(_) => {
                    return Err(MemoryError::Unavailable(
                        "database provenance conflicts with the durable pre-migration record"
                            .into(),
                    ));
                }
                None => {
                    if provenance == DatabaseProvenance::FreshV4
                        && !port.database_is_empty().await?
                    {
                        return Err(MemoryError::Unavailable(
                            "cannot record fresh SurrealDB 4 provenance for a database that is not empty; run the pre-start maintenance command after restoring or migrating the database".into(),
                        ));
                    }
                    if !port.create_provenance(provenance.clone()).await? {
                        let existing = port.read_provenance().await?;
                        if existing != Some(provenance) {
                            return Err(MemoryError::Unavailable(
                                "another process recorded conflicting database provenance".into(),
                            ));
                        }
                    }
                }
            }
            Ok(ServerCompatibility::V4Maintenance)
        }
    }
}

#[cfg(test)]
pub(crate) async fn preflight_v4_catalog<P: V4MaintenancePort>(
    port: &P,
    role: DatabaseRole,
    is_remote: bool,
    allow_remote_v4_index_rebuild: bool,
) -> Result<ServerCompatibility, MemoryError> {
    preflight_v4_catalog_with_intent(
        port,
        role,
        is_remote,
        allow_remote_v4_index_rebuild,
        V4CatalogIntent::Startup,
    )
    .await
}

#[cfg(test)]
pub(crate) async fn preflight_v4_catalog_with_intent<P: V4MaintenancePort>(
    port: &P,
    role: DatabaseRole,
    is_remote: bool,
    allow_remote_v4_index_rebuild: bool,
    intent: V4CatalogIntent,
) -> Result<ServerCompatibility, MemoryError> {
    preflight_v4_catalog_with_recovery(
        port,
        role,
        is_remote,
        allow_remote_v4_index_rebuild,
        intent,
        RecoveryAuthorization::None,
    )
    .await
}

pub(crate) async fn preflight_v4_catalog_with_recovery<P: V4MaintenancePort>(
    port: &P,
    role: DatabaseRole,
    is_remote: bool,
    allow_remote_v4_index_rebuild: bool,
    intent: V4CatalogIntent,
    recovery: RecoveryAuthorization,
) -> Result<ServerCompatibility, MemoryError> {
    preflight_v4_catalog_inner(
        port,
        role,
        is_remote,
        allow_remote_v4_index_rebuild,
        intent,
        recovery,
        false,
    )
    .await
}

pub(crate) async fn preflight_reembed_recovery<P: V4MaintenancePort>(
    port: &P,
    is_remote: bool,
    allow_remote_v4_index_rebuild: bool,
) -> Result<ServerCompatibility, MemoryError> {
    preflight_v4_catalog_inner(
        port,
        DatabaseRole::PrimaryMemory,
        is_remote,
        allow_remote_v4_index_rebuild,
        V4CatalogIntent::Startup,
        RecoveryAuthorization::None,
        true,
    )
    .await
}

async fn preflight_v4_catalog_inner<P: V4MaintenancePort>(
    port: &P,
    role: DatabaseRole,
    is_remote: bool,
    allow_remote_v4_index_rebuild: bool,
    intent: V4CatalogIntent,
    recovery: RecoveryAuthorization,
    allow_missing_embedding_index: bool,
) -> Result<ServerCompatibility, MemoryError> {
    let version = port.server_version().await?;
    let compatibility = classify_server_version(&version)?;
    if compatibility == ServerCompatibility::LegacyCompatible {
        return Ok(compatibility);
    }

    if is_remote && !allow_remote_v4_index_rebuild {
        return Err(MemoryError::ConfigInvalid(
            "remote SurrealDB 4 catalog changes require SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD=true after all datastore-sharing nodes are on v4 and older writers are paused".into(),
        ));
    }

    let identity = port.database_identity().await?;
    let provenance = match port.read_provenance().await? {
        Some(provenance) => provenance,
        None => {
            let database_is_empty = port.database_is_empty().await?;
            if intent == V4CatalogIntent::Startup && !database_is_empty {
                return Err(MemoryError::Unavailable(
                    "SurrealDB 4 database has no recorded migration provenance; run the pre-start maintenance command before applying schema changes".into(),
                ));
            }
            if database_is_empty {
                DatabaseProvenance::FreshV4
            } else {
                DatabaseProvenance::PreExisting
            }
        }
    };

    let key = MaintenanceKey::new(identity);
    let mut prior_claim = port.read_claim(&key).await?;
    if is_remote && intent == V4CatalogIntent::Startup && recovery == RecoveryAuthorization::None {
        for delay in super::coordination::startup_backoff() {
            if !prior_claim.as_ref().is_some_and(|claim| {
                claim.state == ClaimState::Active && claim.role == role_name(role)
            }) {
                break;
            }
            tokio::time::sleep(delay).await;
            prior_claim = port.read_claim(&key).await?;
        }
    }
    if let Some(claim) = &prior_claim {
        // A CLI recovery may target a SaaS tenant: both memory roles have the
        // same managed index catalog. Admit only an already completed tenant
        // claim on this recovery-only path; ordinary catalog startup and other
        // roles continue to require an exact role match.
        let completed_tenant_reembed_recovery = allow_missing_embedding_index
            && role == DatabaseRole::PrimaryMemory
            && claim.role == "http_tenant"
            && claim.state == ClaimState::Completed;
        if (claim.role != role_name(role) && !completed_tenant_reembed_recovery)
            || claim.provenance != provenance
        {
            let message = if claim.state == ClaimState::Completed {
                "completed SurrealDB 4 maintenance record does not match the active database role or provenance"
            } else {
                "incomplete SurrealDB 4 maintenance claim belongs to a different role or provenance; refusing recovery"
            };
            return Err(MemoryError::Unavailable(message.into()));
        }
        if intent == V4CatalogIntent::Startup && provenance == DatabaseProvenance::PreExisting {
            match claim.state {
                ClaimState::Completed => {}
                ClaimState::Active => {
                    return Err(MemoryError::Unavailable(
                        "SurrealDB 4 maintenance is active in another process; wait for it to finish and retry".into(),
                    ));
                }
                _ => return Err(recovery_required_error()),
            }
        }
        if claim.state == ClaimState::Active && recovery == RecoveryAuthorization::None {
            return Err(MemoryError::Unavailable(
                "SurrealDB 4 maintenance is active in another process; wait for it to finish and retry. If that process stopped, verify no server-side index build is running before using explicit ambiguous recovery".into(),
            ));
        }
        if matches!(claim.state, ClaimState::Ambiguous | ClaimState::Failed)
            && recovery == RecoveryAuthorization::None
            && !failed_claim_is_safe_to_retry(
                port,
                claim,
                role,
                &provenance,
                managed_indexes_for_role(role),
            )
            .await?
        {
            return Err(recovery_required_error());
        }
    } else if intent == V4CatalogIntent::Startup && provenance == DatabaseProvenance::PreExisting {
        return Err(MemoryError::Unavailable(
            "SurrealDB 4 pre-existing database has no completed maintenance claim; run the pre-start maintenance command before applying schema changes".into(),
        ));
    }

    for index in managed_indexes_for_role(role) {
        let inspection = port.inspect_index(*index).await?;
        match inspection.state {
            IndexBuildState::Missing
                if allow_missing_embedding_index && index.name != "fact_embedding_hnsw" =>
            {
                return Err(MemoryError::Unavailable(format!(
                    "index `{}` is missing or incompatible; complete catalog maintenance before reembedding",
                    index.name
                )));
            }
            IndexBuildState::Missing
                if index.name == "fact_embedding_hnsw"
                    && !allow_missing_embedding_index
                    && prior_claim
                        .as_ref()
                        .is_some_and(|claim| claim.state == ClaimState::Completed) =>
            {
                return Err(MemoryError::Unavailable(
                    "fact embedding index is missing; wait for reembedding or repair before applying the schema catalog".into(),
                ));
            }
            IndexBuildState::Building => {
                return Err(MemoryError::Unavailable(format!(
                    "index `{}` has an active server-side build; wait for it to finish before applying the schema catalog",
                    index.name
                )));
            }
            IndexBuildState::Failed if recovery == RecoveryAuthorization::None => {
                return Err(MemoryError::Unavailable(format!(
                    "index `{}` has a failed server-side build; resolve it before applying the schema catalog, or rerun the pre-start maintenance command with explicit ambiguous-recovery confirmation to rebuild it",
                    index.name
                )));
            }
            IndexBuildState::Unknown if recovery == RecoveryAuthorization::None => {
                return Err(MemoryError::Unavailable(format!(
                    "index `{}` has an unknown server-side build state; inspect it before applying the schema catalog, or rerun the pre-start maintenance command with explicit ambiguous-recovery confirmation",
                    index.name
                )));
            }
            IndexBuildState::Ready if !inspection.definition_matches => {
                return Err(index_definition_error(index));
            }
            _ => {}
        }
    }

    Ok(compatibility)
}

#[cfg(any(test, feature = "streamable-http"))]
pub(crate) async fn run_v4_catalog_maintenance<P, F, Fut>(
    port: &P,
    role: DatabaseRole,
    is_remote: bool,
    allow_remote_v4_index_rebuild: bool,
    recovery: RecoveryAuthorization,
    apply_catalog: F,
) -> Result<MaintenanceOutcome, MemoryError>
where
    P: V4MaintenancePort,
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<(), MemoryError>>,
{
    run_v4_catalog_maintenance_with_intent(
        port,
        role,
        is_remote,
        allow_remote_v4_index_rebuild,
        recovery,
        V4CatalogIntent::PreStartMaintenance,
        apply_catalog,
    )
    .await
}

pub(crate) async fn run_v4_catalog_maintenance_with_intent<P, F, Fut>(
    port: &P,
    role: DatabaseRole,
    is_remote: bool,
    allow_remote_v4_index_rebuild: bool,
    recovery: RecoveryAuthorization,
    intent: V4CatalogIntent,
    apply_catalog: F,
) -> Result<MaintenanceOutcome, MemoryError>
where
    P: V4MaintenancePort,
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<(), MemoryError>>,
{
    #[cfg(any(test, feature = "streamable-http"))]
    if role == DatabaseRole::Registry {
        let compatibility = preflight_v4_catalog_with_recovery(
            port,
            role,
            is_remote,
            allow_remote_v4_index_rebuild,
            intent,
            recovery,
        )
        .await?;
        return run_v4_catalog_maintenance_locked(
            port,
            role,
            compatibility,
            recovery,
            intent,
            apply_catalog,
        )
        .await;
    }

    // Explicit recovery must be able to clear a lock left by a reembed that
    // stopped after dropping the index. Check remote authorization first;
    // the operator's confirmation requires all prior submitters to be stopped.
    if recovery == RecoveryAuthorization::ConfirmNoPriorSubmitterCanResume {
        let version = port.server_version().await?;
        let compatibility = classify_server_version(&version)?;
        if compatibility == ServerCompatibility::V4Maintenance
            && is_remote
            && !allow_remote_v4_index_rebuild
        {
            return Err(MemoryError::ConfigInvalid(
                "remote SurrealDB 4 catalog changes require SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD=true after all datastore-sharing nodes are on v4 and older writers are paused".into(),
            ));
        }
        port.recover_embedding_catalog_lock().await?;
    }

    // Perform authorization and non-mutating checks before acquiring the lock.
    preflight_v4_catalog_with_recovery(
        port,
        role,
        is_remote,
        allow_remote_v4_index_rebuild,
        intent,
        recovery,
    )
    .await?;
    let wait =
        is_remote && intent == V4CatalogIntent::Startup && recovery == RecoveryAuthorization::None;
    let owner = port.acquire_embedding_catalog_lock(wait).await?;
    let compatibility = match preflight_v4_catalog_with_recovery(
        port,
        role,
        is_remote,
        allow_remote_v4_index_rebuild,
        intent,
        recovery,
    )
    .await
    {
        Ok(compatibility) => compatibility,
        Err(error) => {
            port.release_embedding_catalog_lock(&owner).await?;
            return Err(error);
        }
    };
    let result = run_v4_catalog_maintenance_locked(
        port,
        role,
        compatibility,
        recovery,
        intent,
        apply_catalog,
    )
    .await;
    // On any uncertain error retain the lock: a server-side DDL operation may
    // still be active even after the client stopped waiting for its response.
    if result.is_ok() {
        port.release_embedding_catalog_lock(&owner).await?;
    }
    result
}

async fn run_v4_catalog_maintenance_locked<P, F, Fut>(
    port: &P,
    role: DatabaseRole,
    compatibility: ServerCompatibility,
    recovery: RecoveryAuthorization,
    intent: V4CatalogIntent,
    apply_catalog: F,
) -> Result<MaintenanceOutcome, MemoryError>
where
    P: V4MaintenancePort,
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<(), MemoryError>>,
{
    if compatibility == ServerCompatibility::LegacyCompatible {
        apply_catalog().await?;
        return Ok(MaintenanceOutcome::SkippedLegacyCompatible);
    }

    let version = port.server_version().await?;
    let identity = port.database_identity().await?;
    let key = MaintenanceKey::new(identity);
    let provenance = match port.read_provenance().await? {
        Some(provenance) => provenance,
        None if port.database_is_empty().await? => DatabaseProvenance::FreshV4,
        None if intent == V4CatalogIntent::PreStartMaintenance => DatabaseProvenance::PreExisting,
        None => {
            return Err(MemoryError::Unavailable(
                "SurrealDB 4 database has no recorded migration provenance; run the pre-start maintenance command before applying schema changes".into(),
            ));
        }
    };
    let prior_claim = port.read_claim(&key).await?;
    if intent == V4CatalogIntent::Startup && provenance == DatabaseProvenance::PreExisting {
        match prior_claim.as_ref().map(|claim| claim.state) {
            Some(ClaimState::Completed) => {}
            Some(ClaimState::Active) => {
                return Err(MemoryError::Unavailable(
                    "SurrealDB 4 maintenance is active in another process; wait for it to finish and retry".into(),
                ));
            }
            Some(_) => return Err(recovery_required_error()),
            None => {
                return Err(MemoryError::Unavailable(
                    "SurrealDB 4 pre-existing database has no completed maintenance claim; run the pre-start maintenance command before applying schema changes".into(),
                ));
            }
        }
    }
    establish_database_provenance(port, provenance.clone()).await?;
    let indexes = managed_indexes_for_role(role);
    for index in indexes {
        let inspection = port.inspect_index(*index).await?;
        match inspection.state {
            IndexBuildState::Building => {
                return Err(MemoryError::Unavailable(format!(
                    "index `{}` has an active server-side build; wait for it to finish before applying the schema catalog",
                    index.name
                )));
            }
            IndexBuildState::Failed if recovery == RecoveryAuthorization::None => {
                return Err(MemoryError::Unavailable(format!(
                    "index `{}` has a failed server-side build; resolve it before applying the schema catalog, or rerun the pre-start maintenance command with explicit ambiguous-recovery confirmation to rebuild it",
                    index.name
                )));
            }
            IndexBuildState::Unknown if recovery == RecoveryAuthorization::None => {
                return Err(MemoryError::Unavailable(format!(
                    "index `{}` has an unknown server-side build state; inspect it before applying the schema catalog, or rerun the pre-start maintenance command with explicit ambiguous-recovery confirmation",
                    index.name
                )));
            }
            IndexBuildState::Ready if !inspection.definition_matches => {
                return Err(index_definition_error(index));
            }
            _ => {}
        }
    }

    let mut claim = match prior_claim {
        Some(existing) if existing.state == ClaimState::Completed => {
            verify_completed_claim_identity(&existing, role, &provenance)?;
            let mut claim = new_claim(&key, role, provenance.clone(), &version, indexes);
            for (name, progress) in existing.indexes {
                if progress == IndexProgress::Verified {
                    claim.indexes.insert(name, progress);
                }
            }
            if !port.replace_claim(&existing.attempt_id, &claim).await? {
                return Err(MemoryError::Unavailable(
                    "completed maintenance claim changed before catalog admission; no schema changes were applied".into(),
                ));
            }
            claim
        }
        Some(existing) => {
            if existing.state == ClaimState::Active && recovery == RecoveryAuthorization::None {
                return Err(MemoryError::Unavailable(
                    "SurrealDB 4 maintenance is active in another process; wait for it to finish and retry. If that process stopped, verify no server-side index build is running before using explicit ambiguous recovery".into(),
                ));
            }
            let safe_retry = if recovery == RecoveryAuthorization::ConfirmNoPriorSubmitterCanResume
            {
                false
            } else {
                failed_claim_is_safe_to_retry(port, &existing, role, &provenance, indexes).await?
            };
            if recovery != RecoveryAuthorization::ConfirmNoPriorSubmitterCanResume && !safe_retry {
                return Err(recovery_required_error());
            }
            if existing.role != role_name(role) || existing.provenance != provenance {
                return Err(MemoryError::Unavailable(
                    "incomplete SurrealDB 4 maintenance claim belongs to a different role or provenance; refusing recovery".into(),
                ));
            }
            let mut claim = new_claim(&key, role, provenance.clone(), &version, indexes);
            for (name, progress) in existing.indexes {
                if progress == IndexProgress::Verified {
                    claim.indexes.insert(name, progress);
                }
            }
            if !port.replace_claim(&existing.attempt_id, &claim).await? {
                return Err(MemoryError::Unavailable(
                    "maintenance claim changed before catalog admission; no schema changes were applied".into(),
                ));
            }
            claim
        }
        None => {
            let mut claim = new_claim(&key, role, provenance.clone(), &version, indexes);
            if provenance == DatabaseProvenance::FreshV4 {
                for progress in claim.indexes.values_mut() {
                    *progress = IndexProgress::Verified;
                }
            }
            if !port.create_claim(&claim).await? {
                return Err(MemoryError::Unavailable(
                    "another submitter acquired the SurrealDB 4 maintenance claim; no schema changes were applied".into(),
                ));
            }
            claim
        }
    };

    for index in indexes {
        let inspection = match port.inspect_index(*index).await {
            Ok(inspection) => inspection,
            Err(error) => {
                mark_claim_failed_before_catalog(port, &mut claim).await?;
                return Err(MemoryError::Unavailable(format!(
                    "index `{}` could not be inspected after acquiring the maintenance claim ({error}); no schema catalog was applied",
                    index.name
                )));
            }
        };
        let error = match inspection.state {
            IndexBuildState::Building => Some(format!(
                "index `{}` has an active server-side build",
                index.name
            )),
            IndexBuildState::Failed if recovery == RecoveryAuthorization::None => Some(format!(
                "index `{}` has a failed server-side build",
                index.name
            )),
            IndexBuildState::Unknown if recovery == RecoveryAuthorization::None => Some(format!(
                "index `{}` has an unknown server-side build state",
                index.name
            )),
            IndexBuildState::Ready if !inspection.definition_matches => {
                Some(index_definition_error(index).to_string())
            }
            IndexBuildState::Ready | IndexBuildState::Missing => None,
            // A failed or unknown build is rebuilt under explicit recovery.
            IndexBuildState::Failed | IndexBuildState::Unknown => None,
        };
        if let Some(error) = error {
            mark_claim_failed_before_catalog(port, &mut claim).await?;
            return Err(MemoryError::Unavailable(format!(
                "{error}; no schema catalog was applied"
            )));
        }
    }

    if let Err(error) = apply_catalog().await {
        if provenance == DatabaseProvenance::FreshV4 {
            // A fresh database has no legacy index data, but catalog DDL may
            // still be running on the server after the client reports failure.
            mark_claim_failed_before_catalog(port, &mut claim).await?;
            return Err(MemoryError::Unavailable(format!(
                "schema catalog failed on a fresh SurrealDB 4 database ({error}); verify no prior submitter or server-side DDL can resume before explicit maintenance recovery"
            )));
        }
        claim.state = ClaimState::Ambiguous;
        claim.current_index = None;
        claim.updated_at_ms = now_ms();
        if !port.save_claim(&claim.attempt_id, &claim).await? {
            return Err(MemoryError::Unavailable(format!(
                "schema catalog may have applied partially ({error}) and its ambiguous outcome could not be durably recorded; keep readiness closed"
            )));
        }
        return Err(MemoryError::Unavailable(format!(
            "schema catalog may have applied partially ({error}); readiness remains closed. Stop prior submitters, inspect the database, then rerun the pre-start maintenance command with explicit ambiguous-recovery confirmation"
        )));
    }

    for index in indexes {
        let inspection = match port.inspect_index(*index).await {
            Ok(inspection) => inspection,
            Err(error) => {
                mark_claim_ambiguous(port, &mut claim, index.name).await?;
                return Err(MemoryError::Unavailable(format!(
                    "index `{}` could not be inspected after the schema catalog ({error}); keep readiness closed",
                    index.name
                )));
            }
        };
        if !inspection.definition_matches || inspection.state == IndexBuildState::Missing {
            mark_claim_failed(port, &mut claim, index.name).await?;
            return Err(index_definition_error(index));
        }
        match inspection.state {
            IndexBuildState::Ready => {}
            // An interrupted build is rebuilt below under explicit recovery;
            // ordinary startup still refuses it.
            IndexBuildState::Failed | IndexBuildState::Unknown
                if recovery == RecoveryAuthorization::ConfirmNoPriorSubmitterCanResume => {}
            IndexBuildState::Failed => {
                mark_claim_failed(port, &mut claim, index.name).await?;
                return Err(MemoryError::Unavailable(format!(
                    "index `{}` reports a failed build after the schema catalog; keep readiness closed",
                    index.name
                )));
            }
            IndexBuildState::Building | IndexBuildState::Unknown => {
                mark_claim_ambiguous(port, &mut claim, index.name).await?;
                return Err(MemoryError::Unavailable(format!(
                    "index `{}` has active or unknown server-side build state after the schema catalog; keep readiness closed",
                    index.name
                )));
            }
            IndexBuildState::Missing => {
                mark_claim_failed(port, &mut claim, index.name).await?;
                return Err(index_definition_error(index));
            }
        }
    }

    if provenance == DatabaseProvenance::FreshV4 {
        for progress in claim.indexes.values_mut() {
            *progress = IndexProgress::Verified;
        }
        claim.state = ClaimState::Completed;
        claim.current_index = None;
        claim.updated_at_ms = now_ms();
        if !port.save_claim(&claim.attempt_id, &claim).await? {
            return Err(MemoryError::Unavailable(
                "fresh-v4 catalog completion could not be durably recorded; keep readiness closed"
                    .into(),
            ));
        }
    } else {
        execute_maintenance(port, claim, indexes).await?;
    }

    Ok(MaintenanceOutcome::Completed)
}

async fn execute_maintenance<P: V4MaintenancePort>(
    port: &P,
    mut claim: MaintenanceRecord,
    indexes: &[ManagedIndex],
) -> Result<(), MemoryError> {
    for index in indexes {
        if claim.indexes.get(index.name) == Some(&IndexProgress::Verified) {
            continue;
        }
        claim.current_index = Some(index.name.to_owned());
        claim
            .indexes
            .insert(index.name.to_owned(), IndexProgress::Intent);
        persist_claim(port, &mut claim).await?;

        let inspection = port.inspect_index(*index).await?;
        if !inspection.definition_matches || inspection.state == IndexBuildState::Missing {
            mark_claim_failed(port, &mut claim, index.name).await?;
            return Err(index_definition_error(index));
        }
        if matches!(
            inspection.state,
            IndexBuildState::Building | IndexBuildState::Unknown
        ) {
            mark_claim_ambiguous(port, &mut claim, index.name).await?;
            return Err(MemoryError::Unavailable(format!(
                "index `{}` has active or unknown server-side build state; no rebuild was submitted",
                index.name
            )));
        }

        claim
            .indexes
            .insert(index.name.to_owned(), IndexProgress::Submitted);
        persist_claim(port, &mut claim).await?;
        let rebuild = tokio::time::timeout(rebuild_timeout(), port.rebuild_index(*index)).await;
        match rebuild {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                mark_claim_ambiguous(port, &mut claim, index.name).await?;
                return Err(MemoryError::Unavailable(format!(
                    "REBUILD INDEX `{}` returned an uncertain result ({error}); readiness remains closed. Stop prior submitters, confirm no server-side build is active, then rerun the maintenance command with explicit ambiguous-recovery confirmation",
                    index.name
                )));
            }
            Err(_) => {
                mark_claim_ambiguous(port, &mut claim, index.name).await?;
                return Err(MemoryError::Unavailable(format!(
                    "REBUILD INDEX `{}` timed out; the server may still be working. Stop prior submitters, confirm no server-side build is active, then rerun the maintenance command with explicit ambiguous-recovery confirmation",
                    index.name
                )));
            }
        }

        match wait_for_index_ready(port, *index, rebuild_timeout()).await {
            Ok(()) => {
                claim
                    .indexes
                    .insert(index.name.to_owned(), IndexProgress::Verified);
                claim.current_index = None;
                persist_claim(port, &mut claim).await?;
            }
            Err(IndexWaitFailure::State(IndexBuildState::Failed)) => {
                mark_claim_failed(port, &mut claim, index.name).await?;
                return Err(MemoryError::Unavailable(format!(
                    "index `{}` reported a failed build after rebuild; readiness remains closed",
                    index.name
                )));
            }
            Err(failure) => {
                mark_claim_ambiguous(port, &mut claim, index.name).await?;
                return Err(MemoryError::Unavailable(format!(
                    "index `{}` could not be verified after rebuild ({failure}); readiness remains closed",
                    index.name
                )));
            }
        }
    }

    claim.current_index = None;
    claim.state = ClaimState::Completed;
    claim.updated_at_ms = now_ms();
    port.save_claim(&claim.attempt_id, &claim).await?.ok_or_else(|| MemoryError::Unavailable(
        "the maintenance result could not be durably recorded; the index outcome is ambiguous and readiness remains closed".into(),
    ))
}

enum IndexWaitFailure {
    State(IndexBuildState),
    Inspection(MemoryError),
}

impl std::fmt::Display for IndexWaitFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::State(state) => write!(formatter, "state: {state:?}"),
            Self::Inspection(error) => write!(formatter, "inspection failed: {error}"),
        }
    }
}

async fn wait_for_index_ready<P: V4MaintenancePort>(
    port: &P,
    index: ManagedIndex,
    timeout: Duration,
) -> Result<(), IndexWaitFailure> {
    let deadline = Instant::now() + timeout;
    loop {
        let inspection = port
            .inspect_index(index)
            .await
            .map_err(IndexWaitFailure::Inspection)?;
        if !inspection.definition_matches || inspection.state == IndexBuildState::Missing {
            return Err(IndexWaitFailure::State(IndexBuildState::Missing));
        }
        match inspection.state {
            IndexBuildState::Ready => return Ok(()),
            IndexBuildState::Failed => {
                return Err(IndexWaitFailure::State(IndexBuildState::Failed));
            }
            IndexBuildState::Building if Instant::now() < deadline => {
                tokio::time::sleep(REBUILD_POLL_INTERVAL).await;
            }
            IndexBuildState::Building => {
                return Err(IndexWaitFailure::State(IndexBuildState::Building));
            }
            IndexBuildState::Missing => {
                return Err(IndexWaitFailure::State(IndexBuildState::Missing));
            }
            IndexBuildState::Unknown => {
                return Err(IndexWaitFailure::State(IndexBuildState::Unknown));
            }
        }
    }
}

async fn failed_claim_is_safe_to_retry<P: V4MaintenancePort>(
    port: &P,
    record: &MaintenanceRecord,
    role: DatabaseRole,
    provenance: &DatabaseProvenance,
    indexes: &[ManagedIndex],
) -> Result<bool, MemoryError> {
    if record.state != ClaimState::Failed
        || record.role != role_name(role)
        || &record.provenance != provenance
    {
        return Ok(false);
    }
    let Some(index_name) = record.current_index.as_deref() else {
        return Ok(true);
    };
    let Some(index) = indexes.iter().find(|index| index.name == index_name) else {
        return Ok(false);
    };
    let inspection = port.inspect_index(*index).await?;
    Ok(inspection.definition_matches && inspection.state == IndexBuildState::Ready)
}

fn verify_completed_claim_identity(
    record: &MaintenanceRecord,
    role: DatabaseRole,
    provenance: &DatabaseProvenance,
) -> Result<(), MemoryError> {
    if record.role != role_name(role) || &record.provenance != provenance {
        return Err(MemoryError::Unavailable(
            "completed SurrealDB 4 maintenance record does not match the active database role or provenance".into(),
        ));
    }
    Ok(())
}

async fn persist_claim<P: V4MaintenancePort>(
    port: &P,
    claim: &mut MaintenanceRecord,
) -> Result<(), MemoryError> {
    claim.updated_at_ms = now_ms();
    port.save_claim(&claim.attempt_id, claim)
        .await?
        .ok_or_else(|| {
            MemoryError::Unavailable(
        "maintenance claim ownership changed; refusing to submit or record further index work"
            .into(),
    )
        })
}

async fn mark_claim_failed_before_catalog<P: V4MaintenancePort>(
    port: &P,
    claim: &mut MaintenanceRecord,
) -> Result<(), MemoryError> {
    claim.state = ClaimState::Failed;
    claim.current_index = None;
    persist_claim(port, claim).await
}

async fn mark_claim_ambiguous<P: V4MaintenancePort>(
    port: &P,
    claim: &mut MaintenanceRecord,
    index_name: &str,
) -> Result<(), MemoryError> {
    claim.state = ClaimState::Ambiguous;
    claim.current_index = Some(index_name.to_owned());
    claim
        .indexes
        .insert(index_name.to_owned(), IndexProgress::Ambiguous);
    persist_claim(port, claim).await
}

async fn mark_claim_failed<P: V4MaintenancePort>(
    port: &P,
    claim: &mut MaintenanceRecord,
    index_name: &str,
) -> Result<(), MemoryError> {
    claim.state = ClaimState::Failed;
    claim.current_index = Some(index_name.to_owned());
    claim
        .indexes
        .insert(index_name.to_owned(), IndexProgress::Failed);
    persist_claim(port, claim).await
}

fn new_claim(
    key: &MaintenanceKey,
    role: DatabaseRole,
    provenance: DatabaseProvenance,
    version: &ServerVersion,
    indexes: &[ManagedIndex],
) -> MaintenanceRecord {
    let attempt_id = new_attempt_id();
    MaintenanceRecord {
        key: MaintenanceKeyRecord::from(key),
        role: role_name(role).to_owned(),
        provenance,
        server_version: version.display.clone(),
        owner_id: format!("pid-{}", std::process::id()),
        attempt_id,
        state: ClaimState::Active,
        current_index: None,
        indexes: indexes
            .iter()
            .map(|index| (index.name.to_owned(), IndexProgress::Pending))
            .collect(),
        updated_at_ms: now_ms(),
    }
}

pub(crate) fn new_attempt_id() -> String {
    static NEXT_ATTEMPT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static HASHER: std::sync::OnceLock<std::collections::hash_map::RandomState> =
        std::sync::OnceLock::new();
    let sequence = NEXT_ATTEMPT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let timestamp = now_ms();
    let process_id = std::process::id();
    let nonce = HASHER
        .get_or_init(std::hash::RandomState::new)
        .hash_one((process_id, timestamp, sequence));
    format!("{process_id}-{timestamp}-{sequence}-{nonce:016x}")
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or_default(|duration| duration.as_millis())
}

fn role_name(role: DatabaseRole) -> &'static str {
    match role {
        DatabaseRole::PrimaryMemory => "primary_memory",
        #[cfg(any(test, feature = "streamable-http"))]
        DatabaseRole::HttpTenant => "http_tenant",
        #[cfg(any(test, feature = "streamable-http"))]
        DatabaseRole::Registry => "registry",
    }
}

fn recovery_required_error() -> MemoryError {
    MemoryError::Unavailable(
        "an incomplete SurrealDB 4 maintenance claim exists; readiness remains closed. Stop prior submitters and confirm no server-side rebuild is active before using --recover-ambiguous --confirm-no-prior-submitter-can-resume".into(),
    )
}

fn index_definition_error(index: &ManagedIndex) -> MemoryError {
    MemoryError::Unavailable(format!(
        "managed index `{}` on table `{}` is missing or does not match the expected definition; no rebuild was accepted",
        index.name, index.table
    ))
}

#[cfg(test)]
mod tests;
