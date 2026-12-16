use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;

use super::{
    ClaimState, DEFAULT_REBUILD_TIMEOUT_SECS, DatabaseIdentity, DatabaseProvenance, DatabaseRole,
    IndexBuildState, IndexInspection, IndexProgress, MAINTENANCE_REVISION, MaintenanceKey,
    MaintenanceKeyRecord, MaintenanceOutcome, MaintenanceRecord, ManagedIndex,
    RecoveryAuthorization, ServerCompatibility, ServerVersion, V4CatalogIntent, V4MaintenancePort,
    classify_server_version, establish_database_provenance, managed_indexes_for_role,
    parse_server_version, preflight_v4_catalog, preflight_v4_catalog_with_intent,
    rebuild_timeout_from, registry_audit_index, run_v4_catalog_maintenance,
    run_v4_catalog_maintenance_with_intent,
};
use crate::error::MemoryError;

struct FakePort {
    state: Mutex<FakePortState>,
}

struct FakePortState {
    version: ServerVersion,
    database_is_empty: bool,
    database_empty_reads: usize,
    provenance: Option<DatabaseProvenance>,
    provenance_reads: usize,
    claim: Option<MaintenanceRecord>,
    fail_rebuild: bool,
    fail_post_rebuild_inspection: bool,
    fail_definition_on_post_catalog_inspection: Option<&'static str>,
    running_build: bool,
    failed_build_state: bool,
    unknown_build_state: bool,
    missing_until_catalog: Option<&'static str>,
    fail_completion_write: bool,
    start_build_when_claimed: bool,
    rebuild_calls: usize,
    inspections: HashMap<String, usize>,
    saved_records: Vec<MaintenanceRecord>,
    events: Vec<&'static str>,
}

impl FakePort {
    fn new(version: &str, provenance: Option<DatabaseProvenance>) -> Self {
        Self {
            state: Mutex::new(FakePortState {
                version: parse_server_version(version).expect("valid test version"),
                database_is_empty: false,
                database_empty_reads: 0,
                provenance,
                provenance_reads: 0,
                claim: None,
                fail_rebuild: false,
                fail_post_rebuild_inspection: false,
                fail_definition_on_post_catalog_inspection: None,
                running_build: false,
                failed_build_state: false,
                unknown_build_state: false,
                missing_until_catalog: None,
                fail_completion_write: false,
                start_build_when_claimed: false,
                rebuild_calls: 0,
                inspections: HashMap::new(),
                saved_records: Vec::new(),
                events: Vec::new(),
            }),
        }
    }

    fn with_preexisting_database() -> Self {
        Self::new("4.0.1", Some(DatabaseProvenance::PreExisting))
    }

    fn rebuild_calls(&self) -> usize {
        self.state.lock().expect("fake port mutex").rebuild_calls
    }

    fn preflight_reads(&self) -> (usize, usize) {
        let state = self.state.lock().expect("fake port mutex");
        (state.provenance_reads, state.database_empty_reads)
    }

    fn claim(&self) -> Option<MaintenanceRecord> {
        self.state.lock().expect("fake port mutex").claim.clone()
    }

    fn saved_records(&self) -> Vec<MaintenanceRecord> {
        self.state
            .lock()
            .expect("fake port mutex")
            .saved_records
            .clone()
    }

    fn set_fail_rebuild(&self, fail: bool) {
        self.state.lock().expect("fake port mutex").fail_rebuild = fail;
    }

    fn record_catalog(&self) {
        let mut state = self.state.lock().expect("fake port mutex");
        assert!(
            state
                .claim
                .as_ref()
                .is_some_and(|claim| claim.state == ClaimState::Active)
        );
        state.events.push("catalog");
        state.missing_until_catalog = None;
    }

    fn hide_index_until_catalog(&self, index_name: &'static str) {
        self.state
            .lock()
            .expect("fake port mutex")
            .missing_until_catalog = Some(index_name);
    }

    fn events(&self) -> Vec<&'static str> {
        self.state.lock().expect("fake port mutex").events.clone()
    }
}

async fn run_test_catalog_maintenance(
    port: &FakePort,
    role: DatabaseRole,
    recovery: RecoveryAuthorization,
) -> Result<MaintenanceOutcome, MemoryError> {
    run_v4_catalog_maintenance(port, role, false, false, recovery, || async { Ok(()) }).await
}

#[tokio::test]
async fn explicit_recovery_rebuilds_an_aborted_index_build() {
    // `INFO FOR INDEX` reports `aborted` after an interrupted local
    // builder. Ordinary startup must refuse, and the operator's explicit
    // recovery must be able to rebuild instead of dead-ending.
    let port = FakePort::with_preexisting_database();
    port.state
        .lock()
        .expect("fake port mutex")
        .failed_build_state = true;

    let error = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await
    .expect_err("an aborted server-side build blocks ordinary startup");
    assert!(error.to_string().contains("failed server-side build"));
    assert_eq!(port.rebuild_calls(), 0);

    let outcome = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::ConfirmNoPriorSubmitterCanResume,
    )
    .await
    .expect("explicit recovery rebuilds the aborted index");
    assert_eq!(outcome, MaintenanceOutcome::Completed);
    assert_eq!(
        port.rebuild_calls(),
        managed_indexes_for_role(DatabaseRole::PrimaryMemory).len()
    );
}

#[tokio::test]
async fn completed_upgrade_does_not_acquire_claim_when_embedding_index_is_missing() {
    let port = FakePort::with_preexisting_database();
    run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await
    .expect("initial upgrade");
    port.hide_index_until_catalog("fact_embedding_hnsw");
    let result = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await;
    assert!(
        result.is_err(),
        "missing embedding index must defer catalog maintenance"
    );
    assert_eq!(
        port.claim().expect("upgrade claim").state,
        ClaimState::Completed
    );
}

#[tokio::test]
async fn reembed_recovery_accepts_completed_http_tenant_catalog() {
    let port = FakePort::with_preexisting_database();
    run_test_catalog_maintenance(&port, DatabaseRole::HttpTenant, RecoveryAuthorization::None)
        .await
        .expect("initial tenant catalog");
    port.hide_index_until_catalog("fact_embedding_hnsw");
    super::preflight_reembed_recovery(&port, false, false)
        .await
        .expect("CLI can recover a tenant whose catalog completed");
}

#[tokio::test]
async fn reembed_recovery_rejects_incomplete_http_tenant_catalog() {
    let port = FakePort::with_preexisting_database();
    run_test_catalog_maintenance(&port, DatabaseRole::HttpTenant, RecoveryAuthorization::None)
        .await
        .expect("initial tenant catalog");
    port.state
        .lock()
        .expect("fake port mutex")
        .claim
        .as_mut()
        .expect("claim")
        .state = ClaimState::Active;
    port.hide_index_until_catalog("fact_embedding_hnsw");
    assert!(
        super::preflight_reembed_recovery(&port, false, false)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn reembed_recovery_rejects_registry_catalog() {
    let port = FakePort::with_preexisting_database();
    run_test_catalog_maintenance(&port, DatabaseRole::HttpTenant, RecoveryAuthorization::None)
        .await
        .expect("initial tenant catalog");
    port.state
        .lock()
        .expect("fake port mutex")
        .claim
        .as_mut()
        .expect("claim")
        .role = "registry".to_string();
    port.hide_index_until_catalog("fact_embedding_hnsw");
    assert!(
        super::preflight_reembed_recovery(&port, false, false)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn fresh_database_catalog_failure_leaves_a_retryable_maintenance_claim() {
    // The claim alone can be retried; the separate catalog coordination
    // lock still requires explicit recovery after an uncertain DDL error.
    let port = FakePort::new("4.0.1", None);
    port.state
        .lock()
        .expect("fake port mutex")
        .database_is_empty = true;

    let error = run_v4_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        false,
        false,
        RecoveryAuthorization::None,
        || async { Err(MemoryError::Storage("simulated catalog failure".into())) },
    )
    .await
    .expect_err("the catalog failure is reported");
    assert!(error.to_string().contains("simulated catalog failure"));
    assert_eq!(
        port.claim().expect("claim recorded").state,
        ClaimState::Failed
    );

    let outcome = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await
    .expect("a fresh database retries its own catalog without operator recovery");
    assert_eq!(outcome, MaintenanceOutcome::Completed);
}

#[test]
fn maintenance_timeout_honours_an_explicit_override() {
    assert_eq!(rebuild_timeout_from(Some("2700")), Duration::from_mins(45));
    for invalid in [Some("0"), Some("soon"), Some(" "), None] {
        assert_eq!(
            rebuild_timeout_from(invalid),
            Duration::from_secs(DEFAULT_REBUILD_TIMEOUT_SECS),
            "{invalid:?} must fall back to the documented default"
        );
    }
}

#[async_trait]
impl V4MaintenancePort for FakePort {
    async fn acquire_embedding_catalog_lock(&self, _wait: bool) -> Result<String, MemoryError> {
        Ok("fake-owner".into())
    }
    async fn release_embedding_catalog_lock(&self, _owner: &str) -> Result<(), MemoryError> {
        Ok(())
    }
    async fn recover_embedding_catalog_lock(&self) -> Result<(), MemoryError> {
        Ok(())
    }
    async fn server_version(&self) -> Result<ServerVersion, MemoryError> {
        Ok(self.state.lock().expect("fake port mutex").version.clone())
    }

    async fn database_identity(&self) -> Result<DatabaseIdentity, MemoryError> {
        Ok(DatabaseIdentity {
            namespace: "test_namespace".to_owned(),
            database: "test_database".to_owned(),
        })
    }

    async fn database_is_empty(&self) -> Result<bool, MemoryError> {
        let mut state = self.state.lock().expect("fake port mutex");
        state.database_empty_reads += 1;
        Ok(state.database_is_empty)
    }

    async fn read_provenance(&self) -> Result<Option<DatabaseProvenance>, MemoryError> {
        let mut state = self.state.lock().expect("fake port mutex");
        state.provenance_reads += 1;
        Ok(state.provenance.clone())
    }

    async fn create_provenance(&self, provenance: DatabaseProvenance) -> Result<bool, MemoryError> {
        let mut state = self.state.lock().expect("fake port mutex");
        if state.provenance.is_some() {
            return Ok(false);
        }
        state.provenance = Some(provenance);
        Ok(true)
    }

    async fn read_claim(
        &self,
        _key: &MaintenanceKey,
    ) -> Result<Option<MaintenanceRecord>, MemoryError> {
        Ok(self.state.lock().expect("fake port mutex").claim.clone())
    }

    async fn create_claim(&self, record: &MaintenanceRecord) -> Result<bool, MemoryError> {
        let mut state = self.state.lock().expect("fake port mutex");
        if state.claim.is_some() {
            return Ok(false);
        }
        state.events.push("claim");
        state.claim = Some(record.clone());
        if state.start_build_when_claimed {
            state.running_build = true;
        }
        Ok(true)
    }

    async fn replace_claim(
        &self,
        expected_attempt_id: &str,
        record: &MaintenanceRecord,
    ) -> Result<bool, MemoryError> {
        let mut state = self.state.lock().expect("fake port mutex");
        if state
            .claim
            .as_ref()
            .is_none_or(|claim| claim.attempt_id != expected_attempt_id)
        {
            return Ok(false);
        }
        state.claim = Some(record.clone());
        Ok(true)
    }

    async fn save_claim(
        &self,
        expected_attempt_id: &str,
        record: &MaintenanceRecord,
    ) -> Result<bool, MemoryError> {
        let mut state = self.state.lock().expect("fake port mutex");
        if state
            .claim
            .as_ref()
            .is_none_or(|claim| claim.attempt_id != expected_attempt_id)
            || (state.fail_completion_write && record.state == ClaimState::Completed)
        {
            return Ok(false);
        }
        state.claim = Some(record.clone());
        state.saved_records.push(record.clone());
        Ok(true)
    }

    async fn inspect_index(&self, index: ManagedIndex) -> Result<IndexInspection, MemoryError> {
        let mut state = self.state.lock().expect("fake port mutex");
        if state.missing_until_catalog == Some(index.name) {
            return Ok(IndexInspection {
                definition_matches: false,
                state: IndexBuildState::Missing,
            });
        }
        if state.fail_post_rebuild_inspection && state.rebuild_calls > 0 {
            return Err(MemoryError::Storage("inspection response lost".into()));
        }
        if state.running_build {
            return Ok(IndexInspection {
                definition_matches: true,
                state: IndexBuildState::Building,
            });
        }
        if state.failed_build_state {
            return Ok(IndexInspection {
                definition_matches: true,
                state: IndexBuildState::Failed,
            });
        }
        if state.unknown_build_state {
            return Ok(IndexInspection {
                definition_matches: true,
                state: IndexBuildState::Unknown,
            });
        }
        let failing_index = state.fail_definition_on_post_catalog_inspection;
        let inspected = state.inspections.entry(index.name.to_owned()).or_default();
        *inspected += 1;
        let inspection_count = *inspected;
        if failing_index == Some(index.name) && inspection_count == 5 {
            return Ok(IndexInspection {
                definition_matches: false,
                state: IndexBuildState::Missing,
            });
        }
        Ok(IndexInspection {
            definition_matches: true,
            state: IndexBuildState::Ready,
        })
    }

    async fn rebuild_index(&self, _index: ManagedIndex) -> Result<(), MemoryError> {
        let mut state = self.state.lock().expect("fake port mutex");
        state.events.push("rebuild");
        state.rebuild_calls += 1;
        if state.fail_rebuild {
            return Err(MemoryError::Storage(
                "response lost after submission".into(),
            ));
        }
        state.failed_build_state = false;
        Ok(())
    }
}

#[tokio::test]
async fn recovery_refuses_a_claim_owned_by_another_role() {
    let port = FakePort::with_preexisting_database();
    let key = MaintenanceKey {
        namespace: "test_namespace".to_owned(),
        database: "test_database".to_owned(),
        revision: MAINTENANCE_REVISION,
    };
    let old_claim = MaintenanceRecord {
        key: MaintenanceKeyRecord::from(&key),
        role: "registry".to_owned(),
        provenance: DatabaseProvenance::PreExisting,
        server_version: "4.0.1".to_owned(),
        owner_id: "old-owner".to_owned(),
        attempt_id: "old-attempt".to_owned(),
        state: ClaimState::Ambiguous,
        current_index: None,
        indexes: BTreeMap::new(),
        updated_at_ms: 1,
    };
    port.state.lock().expect("fake port mutex").claim = Some(old_claim);

    let error = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::ConfirmNoPriorSubmitterCanResume,
    )
    .await
    .expect_err("recovery must not change the role attached to an existing claim");

    assert!(error.to_string().contains("different role or provenance"));
    assert_eq!(port.rebuild_calls(), 0);
    assert_eq!(
        port.claim().expect("old claim remains").attempt_id,
        "old-attempt"
    );
}

#[tokio::test]
async fn startup_refuses_preexisting_provenance_without_completed_claim() {
    let port = FakePort::with_preexisting_database();

    let result = run_v4_catalog_maintenance_with_intent(
        &port,
        DatabaseRole::PrimaryMemory,
        false,
        false,
        RecoveryAuthorization::None,
        V4CatalogIntent::Startup,
        || async {
            port.record_catalog();
            Ok(())
        },
    )
    .await;

    let error = result.expect_err("normal startup must require completed pre-start maintenance");
    assert!(error.to_string().contains("pre-start maintenance command"));
    assert!(!port.events().contains(&"catalog"));
}

#[tokio::test]
async fn partial_catalog_failure_keeps_maintenance_claim_ambiguous() {
    let port = FakePort::with_preexisting_database();

    let result = run_v4_catalog_maintenance_with_intent(
        &port,
        DatabaseRole::PrimaryMemory,
        false,
        false,
        RecoveryAuthorization::None,
        V4CatalogIntent::PreStartMaintenance,
        || async {
            port.record_catalog();
            Err(MemoryError::Storage(
                "catalog stopped after partial DDL".into(),
            ))
        },
    )
    .await;

    assert!(result.is_err());
    assert_eq!(
        port.claim().expect("claim remains durable").state,
        ClaimState::Ambiguous,
        "a catalog can have applied some DDL before returning an error"
    );
}

#[test]
fn maintenance_attempt_id_contains_a_host_specific_nonce() {
    let first = super::new_attempt_id();
    let second = super::new_attempt_id();
    let nonce = first.rsplit('-').next().expect("nonce suffix");

    assert!(first.starts_with(&format!("{}-", std::process::id())));
    assert_eq!(nonce.len(), 16);
    assert!(nonce.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_ne!(first, second);
}

#[tokio::test]
async fn provenance_is_recorded_once_and_conflicts_fail_closed() {
    let port = FakePort::new("4.0.1", None);
    port.state
        .lock()
        .expect("fake port mutex")
        .database_is_empty = true;

    let compatibility = establish_database_provenance(&port, DatabaseProvenance::FreshV4)
        .await
        .expect("fresh v4 provenance is recorded");
    assert_eq!(compatibility, super::ServerCompatibility::V4Maintenance);
    assert_eq!(
        port.state.lock().expect("fake port mutex").provenance,
        Some(DatabaseProvenance::FreshV4)
    );

    let error = establish_database_provenance(&port, DatabaseProvenance::PreExisting)
        .await
        .expect_err("provenance cannot be overwritten by a conflicting startup classification");
    assert!(error.to_string().contains("conflicts"));
}

#[tokio::test]
async fn fresh_v4_provenance_is_not_recorded_for_a_nonempty_database() {
    let port = FakePort::new("4.0.1", None);

    let error = establish_database_provenance(&port, DatabaseProvenance::FreshV4)
        .await
        .expect_err("a nonempty database cannot be classified as fresh v4");

    assert!(error.to_string().contains("not empty"));
    assert_eq!(port.state.lock().expect("fake port mutex").provenance, None);
}

#[tokio::test]
async fn stable_surrealdb_3_skips_maintenance_without_provenance() {
    let port = FakePort::new("3.3.5", None);

    let outcome = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await
    .expect("stable SurrealDB 3.x uses the compatible path");

    assert_eq!(outcome, MaintenanceOutcome::SkippedLegacyCompatible);
    assert_eq!(port.rebuild_calls(), 0);
    assert!(port.claim().is_none());
}

#[tokio::test]
async fn preexisting_v4_database_rebuilds_each_managed_index_before_completion() {
    let port = FakePort::with_preexisting_database();
    let indexes = managed_indexes_for_role(DatabaseRole::PrimaryMemory);

    let outcome = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await
    .expect("pre-existing v4 database maintenance completes");

    assert_eq!(outcome, MaintenanceOutcome::Completed);
    assert_eq!(port.rebuild_calls(), indexes.len());
    let claim = port.claim().expect("durable completed claim");
    assert_eq!(claim.state, ClaimState::Completed);
    assert!(
        claim
            .indexes
            .values()
            .all(|state| *state == IndexProgress::Verified)
    );
    let saved = port.saved_records();
    assert!(saved.iter().any(|record| {
        record
            .indexes
            .values()
            .any(|state| *state == IndexProgress::Intent)
    }));
    assert!(saved.iter().any(|record| {
        record
            .indexes
            .values()
            .any(|state| *state == IndexProgress::Submitted)
    }));
}

#[tokio::test]
async fn rebuild_response_loss_blocks_automatic_takeover_until_operator_confirmation() {
    let port = FakePort::with_preexisting_database();
    port.state.lock().expect("fake port mutex").fail_rebuild = true;

    let error = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await
    .expect_err("a lost rebuild response is ambiguous");
    assert!(error.to_string().contains("uncertain result"));
    assert_eq!(port.rebuild_calls(), 1);
    let claim = port.claim().expect("ambiguous claim is durable");
    assert_eq!(claim.state, ClaimState::Ambiguous);
    assert_eq!(
        claim.indexes.get("edge_temporal_idx"),
        Some(&IndexProgress::Ambiguous)
    );

    port.set_fail_rebuild(false);
    let error = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await
    .expect_err("ordinary startup cannot take over an ambiguous claim");
    assert!(error.to_string().contains("incomplete"));
    assert_eq!(port.rebuild_calls(), 1);

    let outcome = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::ConfirmNoPriorSubmitterCanResume,
    )
    .await
    .expect("explicitly authorized recovery retries the uncertain index");
    assert_eq!(outcome, MaintenanceOutcome::Completed);
    assert_eq!(
        port.rebuild_calls(),
        1 + managed_indexes_for_role(DatabaseRole::PrimaryMemory).len()
    );
}

#[tokio::test]
async fn post_rebuild_inspection_error_is_ambiguous_not_a_failed_build() {
    let port = FakePort::with_preexisting_database();
    port.state
        .lock()
        .expect("fake port mutex")
        .fail_post_rebuild_inspection = true;

    let error = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await
    .expect_err("a lost postcondition query cannot prove index failure");

    assert!(error.to_string().contains("inspection failed"));
    let claim = port.claim().expect("ambiguous claim remains durable");
    assert_eq!(claim.state, ClaimState::Ambiguous);
    assert_eq!(
        claim.indexes.get("edge_temporal_idx"),
        Some(&IndexProgress::Ambiguous)
    );
    assert_eq!(port.rebuild_calls(), 1);
}

#[tokio::test]
async fn unknown_index_build_state_blocks_maintenance_before_claim() {
    let port = FakePort::with_preexisting_database();
    port.state
        .lock()
        .expect("fake port mutex")
        .unknown_build_state = true;

    let error = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await
    .expect_err("unknown build state must fail closed");

    assert!(
        error
            .to_string()
            .contains("unknown server-side build state")
    );
    assert!(port.claim().is_none());
    assert_eq!(port.rebuild_calls(), 0);
}

#[tokio::test]
async fn running_server_side_build_blocks_claim_and_new_rebuilds() {
    let port = FakePort::with_preexisting_database();
    port.state.lock().expect("fake port mutex").running_build = true;

    let error = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await
    .expect_err("active server work must block maintenance");

    assert!(error.to_string().contains("active server-side build"));
    assert!(port.claim().is_none());
    assert_eq!(port.rebuild_calls(), 0);
}

#[tokio::test]
async fn death_before_submission_requires_operator_authorized_recovery() {
    let port = FakePort::with_preexisting_database();
    let key = MaintenanceKey {
        namespace: "test_namespace".to_owned(),
        database: "test_database".to_owned(),
        revision: MAINTENANCE_REVISION,
    };
    let mut indexes = BTreeMap::new();
    indexes.insert("edge_temporal_idx".to_owned(), IndexProgress::Intent);
    port.state.lock().expect("fake port mutex").claim = Some(MaintenanceRecord {
        key: MaintenanceKeyRecord::from(&key),
        role: "primary_memory".to_owned(),
        provenance: DatabaseProvenance::PreExisting,
        server_version: "4.0.1".to_owned(),
        owner_id: "old-owner".to_owned(),
        attempt_id: "old-attempt".to_owned(),
        state: ClaimState::Active,
        current_index: Some("edge_temporal_idx".to_owned()),
        indexes,
        updated_at_ms: 1,
    });

    let error = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await
    .expect_err("a claim left before submission must not be taken over automatically");
    assert!(error.to_string().contains("active in another process"));
    assert_eq!(port.rebuild_calls(), 0);

    run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::ConfirmNoPriorSubmitterCanResume,
    )
    .await
    .expect("operator-authorized recovery proceeds");
    assert_eq!(
        port.rebuild_calls(),
        managed_indexes_for_role(DatabaseRole::PrimaryMemory).len()
    );
}

#[tokio::test]
async fn failed_completion_write_keeps_normal_startup_blocked() {
    let port = FakePort::with_preexisting_database();
    port.state
        .lock()
        .expect("fake port mutex")
        .fail_completion_write = true;

    let error = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await
    .expect_err("completion write failure cannot report readiness");
    assert!(error.to_string().contains("could not be durably recorded"));
    assert_eq!(
        port.rebuild_calls(),
        managed_indexes_for_role(DatabaseRole::PrimaryMemory).len()
    );
    assert_ne!(
        port.claim().expect("claim remains").state,
        ClaimState::Completed
    );

    let error = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await
    .expect_err("the incomplete claim blocks ordinary startup");
    assert!(error.to_string().contains("active in another process"));
}

#[tokio::test]
async fn failed_post_rebuild_definition_check_is_recorded_as_failed() {
    let port = FakePort::with_preexisting_database();
    port.state
        .lock()
        .expect("fake port mutex")
        .fail_definition_on_post_catalog_inspection = Some("edge_temporal_idx");

    let error = run_test_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        RecoveryAuthorization::None,
    )
    .await
    .expect_err("a changed managed-index definition must stop the rebuild");

    assert!(error.to_string().contains("does not match"));
    let claim = port.claim().expect("failed claim remains durable");
    assert_eq!(claim.state, ClaimState::Failed);
    assert_eq!(
        claim.indexes.get("edge_temporal_idx"),
        Some(&IndexProgress::Failed)
    );
    assert_eq!(port.rebuild_calls(), 0);
}

#[tokio::test]
async fn unparseable_server_versions_fail_closed() {
    let error = parse_server_version("version unavailable")
        .expect_err("an unparseable server version must fail closed");

    assert!(error.to_string().contains("version unavailable"));
}

#[tokio::test]
async fn v4_maintenance_refuses_a_database_without_recorded_provenance() {
    let port = FakePort::new("4.0.1", None);

    let error = run_v4_catalog_maintenance_with_intent(
        &port,
        DatabaseRole::Registry,
        false,
        false,
        RecoveryAuthorization::None,
        V4CatalogIntent::Startup,
        || async { Ok(()) },
    )
    .await
    .expect_err("missing provenance must block v4 startup");

    assert!(error.to_string().contains("provenance"));
}

#[test]
fn stable_surrealdb_3_uses_the_compatible_path() {
    let version = ServerVersion::new(3, false, "3.3.5");

    assert_eq!(
        classify_server_version(&version).unwrap(),
        ServerCompatibility::LegacyCompatible
    );
}

#[test]
fn stable_surrealdb_4_requires_v4_maintenance() {
    let version = ServerVersion::new(4, false, "4.0.1");

    assert_eq!(
        classify_server_version(&version).unwrap(),
        ServerCompatibility::V4Maintenance
    );
}

#[test]
fn prerelease_and_future_major_versions_fail_closed() {
    let prerelease = ServerVersion::new(4, true, "4.1.0-beta.1");
    let future_major = ServerVersion::new(5, false, "5.0.0");

    assert!(classify_server_version(&prerelease).is_err());
    assert!(classify_server_version(&future_major).is_err());
}

#[tokio::test]
async fn schema_catalog_runs_under_an_exclusive_claim_before_index_rebuilds() {
    let port = FakePort::with_preexisting_database();

    let outcome = run_v4_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        false,
        false,
        RecoveryAuthorization::None,
        || async {
            port.record_catalog();
            Ok(())
        },
    )
    .await
    .expect("catalog and v4 maintenance should complete");

    assert_eq!(outcome, MaintenanceOutcome::Completed);
    assert_eq!(port.events().first(), Some(&"claim"));
    assert_eq!(port.events().get(1), Some(&"catalog"));
    assert_eq!(port.events().get(2), Some(&"rebuild"));
    assert_eq!(
        port.claim().expect("durable claim").state,
        ClaimState::Completed
    );
}

#[tokio::test]
async fn active_server_build_blocks_catalog_before_claim_or_mutation() {
    let port = FakePort::with_preexisting_database();
    port.state.lock().expect("fake port mutex").running_build = true;
    let catalog_ran = std::sync::atomic::AtomicBool::new(false);

    let error = run_v4_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        false,
        false,
        RecoveryAuthorization::None,
        || async {
            catalog_ran.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        },
    )
    .await
    .expect_err("an existing server-side build must block catalog mutation");

    assert!(error.to_string().contains("active server-side build"));
    assert!(!catalog_ran.load(std::sync::atomic::Ordering::SeqCst));
    assert!(port.events().is_empty());
    assert!(port.claim().is_none());
    assert_eq!(port.rebuild_calls(), 0);
}

#[tokio::test]
async fn server_build_starting_after_preflight_blocks_catalog_mutation() {
    let port = FakePort::with_preexisting_database();
    port.state
        .lock()
        .expect("fake port mutex")
        .start_build_when_claimed = true;
    let catalog_ran = std::sync::atomic::AtomicBool::new(false);

    let error = run_v4_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        false,
        false,
        RecoveryAuthorization::None,
        || async {
            catalog_ran.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        },
    )
    .await
    .expect_err("a build that starts after preflight must block the catalog");

    assert!(!catalog_ran.load(std::sync::atomic::Ordering::SeqCst));
    assert!(error.to_string().contains("active server-side build"));
    assert_eq!(
        port.claim().expect("claim remains durable").state,
        ClaimState::Failed
    );
}

#[tokio::test]
async fn unknown_server_build_state_blocks_catalog_before_claim_or_mutation() {
    let port = FakePort::with_preexisting_database();
    port.state
        .lock()
        .expect("fake port mutex")
        .unknown_build_state = true;
    let catalog_ran = std::sync::atomic::AtomicBool::new(false);

    let error = run_v4_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        false,
        false,
        RecoveryAuthorization::None,
        || async {
            catalog_ran.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        },
    )
    .await
    .expect_err("an unknown server-side build state must fail closed");

    assert!(
        error
            .to_string()
            .contains("unknown server-side build state")
    );
    assert!(!catalog_ran.load(std::sync::atomic::Ordering::SeqCst));
    assert!(port.events().is_empty());
    assert!(port.claim().is_none());
    assert_eq!(port.rebuild_calls(), 0);
}

#[tokio::test]
async fn competing_startup_reports_active_maintenance_without_suggesting_takeover() {
    let port = FakePort::with_preexisting_database();
    let identity = DatabaseIdentity {
        namespace: "test_namespace".into(),
        database: "test_database".into(),
    };
    let key = MaintenanceKey::new(identity);
    let version = parse_server_version("4.0.1").expect("valid test version");
    let claim = super::new_claim(
        &key,
        DatabaseRole::HttpTenant,
        DatabaseProvenance::PreExisting,
        &version,
        managed_indexes_for_role(DatabaseRole::HttpTenant),
    );
    port.state.lock().expect("fake port mutex").claim = Some(claim);
    let catalog_ran = std::sync::atomic::AtomicBool::new(false);

    let error = run_v4_catalog_maintenance(
        &port,
        DatabaseRole::HttpTenant,
        false,
        false,
        RecoveryAuthorization::None,
        || async {
            catalog_ran.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        },
    )
    .await
    .expect_err("a competing startup must not take the active claim");

    assert!(error.to_string().contains("active in another process"));
    assert!(!error.to_string().contains("recover-ambiguous"));
    assert!(!catalog_ran.load(std::sync::atomic::Ordering::SeqCst));
}

#[tokio::test]
async fn partial_catalog_failure_requires_explicit_ambiguous_recovery() {
    let port = FakePort::with_preexisting_database();

    let first = run_v4_catalog_maintenance(
        &port,
        DatabaseRole::HttpTenant,
        false,
        false,
        RecoveryAuthorization::None,
        || async { Err(MemoryError::Storage("catalog interrupted".into())) },
    )
    .await;
    assert!(
        first.is_err(),
        "the interrupted catalog remains unavailable"
    );
    assert_eq!(
        port.claim().expect("durable claim").state,
        ClaimState::Ambiguous
    );

    let ordinary_retry = run_v4_catalog_maintenance(
        &port,
        DatabaseRole::HttpTenant,
        false,
        false,
        RecoveryAuthorization::None,
        || async { Ok(()) },
    )
    .await;
    assert!(
        ordinary_retry.is_err(),
        "startup cannot take over ambiguous DDL"
    );

    let retry = run_v4_catalog_maintenance(
        &port,
        DatabaseRole::HttpTenant,
        false,
        false,
        RecoveryAuthorization::ConfirmNoPriorSubmitterCanResume,
        || async { Ok(()) },
    )
    .await;

    assert!(retry.is_ok(), "explicit recovery may retry the catalog");
    assert_eq!(
        port.claim().expect("durable claim").state,
        ClaimState::Completed
    );
}

#[tokio::test]
async fn corrected_definition_allows_retry_after_a_known_pre_rebuild_failure() {
    let port = FakePort::with_preexisting_database();
    port.state
        .lock()
        .expect("fake port mutex")
        .fail_definition_on_post_catalog_inspection = Some("edge_temporal_idx");

    let first = run_v4_catalog_maintenance(
        &port,
        DatabaseRole::HttpTenant,
        false,
        false,
        RecoveryAuthorization::None,
        || async { Ok(()) },
    )
    .await;
    assert!(
        first.is_err(),
        "the bad definition must fail the first attempt"
    );

    let retry = run_v4_catalog_maintenance(
        &port,
        DatabaseRole::HttpTenant,
        false,
        false,
        RecoveryAuthorization::None,
        || async { Ok(()) },
    )
    .await;

    assert!(retry.is_ok(), "a now-ready definition is safe to retry");
    assert_eq!(
        port.claim().expect("durable claim").state,
        ClaimState::Completed
    );
}

#[tokio::test]
async fn completed_claim_allows_catalog_to_restore_a_missing_managed_index() {
    let port = FakePort::with_preexisting_database();
    run_v4_catalog_maintenance(
        &port,
        DatabaseRole::HttpTenant,
        false,
        false,
        RecoveryAuthorization::None,
        || async { Ok(()) },
    )
    .await
    .expect("initial catalog and maintenance");

    port.hide_index_until_catalog("fact_t_valid");
    let outcome = run_v4_catalog_maintenance(
        &port,
        DatabaseRole::HttpTenant,
        false,
        false,
        RecoveryAuthorization::None,
        || async {
            port.record_catalog();
            Ok(())
        },
    )
    .await
    .expect("the catalog should restore the missing index before verification");

    assert_eq!(outcome, MaintenanceOutcome::Completed);
    assert_eq!(
        port.claim().expect("completed claim").state,
        ClaimState::Completed
    );
}

#[tokio::test]
async fn completed_claim_does_not_bypass_remote_catalog_acknowledgement() {
    let port = FakePort::with_preexisting_database();
    run_v4_catalog_maintenance(
        &port,
        DatabaseRole::HttpTenant,
        false,
        false,
        RecoveryAuthorization::None,
        || async { Ok(()) },
    )
    .await
    .expect("initial catalog and maintenance");
    let catalog_ran = std::sync::atomic::AtomicBool::new(false);

    let error = run_v4_catalog_maintenance(
        &port,
        DatabaseRole::HttpTenant,
        true,
        false,
        RecoveryAuthorization::None,
        || async {
            catalog_ran.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        },
    )
    .await
    .expect_err("a completed local claim must not authorize remote schema changes");

    assert!(
        error
            .to_string()
            .contains("SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD")
    );
    assert!(!catalog_ran.load(std::sync::atomic::Ordering::SeqCst));
}

#[tokio::test]
async fn remote_v4_catalog_is_refused_before_claim_or_catalog_without_acknowledgement() {
    let port = FakePort::with_preexisting_database();
    let catalog_ran = std::sync::atomic::AtomicBool::new(false);

    let error = run_v4_catalog_maintenance(
        &port,
        DatabaseRole::PrimaryMemory,
        true,
        false,
        RecoveryAuthorization::None,
        || async {
            catalog_ran.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        },
    )
    .await
    .expect_err("remote v4 mutation requires operator acknowledgement");

    assert!(
        error
            .to_string()
            .contains("SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD")
    );
    assert!(!catalog_ran.load(std::sync::atomic::Ordering::SeqCst));
    assert!(port.events().is_empty());
    assert!(port.claim().is_none());
}

#[tokio::test]
async fn stable_surrealdb_3_preflight_allows_the_legacy_catalog_without_v4_mutations() {
    let port = FakePort::new("3.3.5", None);

    let compatibility = preflight_v4_catalog(&port, DatabaseRole::HttpTenant, true, false)
        .await
        .expect("stable SurrealDB 3 is compatible without v4 maintenance");

    assert_eq!(compatibility, ServerCompatibility::LegacyCompatible);
    assert!(port.events().is_empty());
}

#[tokio::test]
async fn remote_v4_preflight_refuses_before_any_durable_write_without_acknowledgement() {
    let port = FakePort::with_preexisting_database();

    let error = preflight_v4_catalog(&port, DatabaseRole::HttpTenant, true, false)
        .await
        .expect_err("remote v4 requires the maintenance-window acknowledgement");

    assert!(
        error
            .to_string()
            .contains("SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD")
    );
    assert!(port.events().is_empty());
    assert!(port.claim().is_none());
}

#[tokio::test]
async fn v4_preflight_rejects_unknown_provenance_without_mutating_the_database() {
    let port = FakePort::new("4.0.1", None);

    let error = preflight_v4_catalog(&port, DatabaseRole::PrimaryMemory, false, false)
        .await
        .expect_err("nonempty v4 databases need durable provenance before catalog changes");

    assert!(error.to_string().contains("migration provenance"));
    assert!(port.events().is_empty());
    assert!(port.claim().is_none());
}

#[tokio::test]
async fn prestart_preflight_rejects_active_build_before_any_catalog_write() {
    let port = FakePort::with_preexisting_database();
    port.state.lock().expect("fake port mutex").running_build = true;

    let error = preflight_v4_catalog_with_intent(
        &port,
        DatabaseRole::PrimaryMemory,
        false,
        false,
        V4CatalogIntent::PreStartMaintenance,
    )
    .await
    .expect_err("preflight must reject an active managed index build");

    assert!(error.to_string().contains("active server-side build"));
    assert!(port.events().is_empty());
    assert_eq!(port.rebuild_calls(), 0);
}

#[tokio::test]
async fn prestart_preflight_rejects_claim_for_another_role_before_catalog_write() {
    let port = FakePort::with_preexisting_database();
    let key = MaintenanceKey {
        namespace: "test_namespace".to_owned(),
        database: "test_database".to_owned(),
        revision: MAINTENANCE_REVISION,
    };
    port.state.lock().expect("fake port mutex").claim = Some(MaintenanceRecord {
        key: MaintenanceKeyRecord::from(&key),
        role: "registry".to_owned(),
        provenance: DatabaseProvenance::PreExisting,
        server_version: "4.0.1".to_owned(),
        owner_id: "old-owner".to_owned(),
        attempt_id: "old-attempt".to_owned(),
        state: ClaimState::Ambiguous,
        current_index: None,
        indexes: BTreeMap::new(),
        updated_at_ms: 1,
    });

    let error = super::preflight_v4_catalog_with_recovery(
        &port,
        DatabaseRole::PrimaryMemory,
        false,
        false,
        V4CatalogIntent::PreStartMaintenance,
        RecoveryAuthorization::ConfirmNoPriorSubmitterCanResume,
    )
    .await
    .expect_err("operator recovery must not bypass a claim belonging to another role");

    assert!(error.to_string().contains("different role or provenance"));
    assert!(port.events().is_empty());
    assert_eq!(
        port.claim().expect("claim remains").attempt_id,
        "old-attempt"
    );
}

#[tokio::test]
async fn explicit_prestart_preflight_reads_unknown_provenance_without_mutating() {
    let port = FakePort::new("4.0.1", None);

    let compatibility = preflight_v4_catalog_with_intent(
        &port,
        DatabaseRole::PrimaryMemory,
        false,
        false,
        V4CatalogIntent::PreStartMaintenance,
    )
    .await
    .expect("explicit pre-start maintenance may inspect an existing database");

    assert_eq!(compatibility, ServerCompatibility::V4Maintenance);
    assert_eq!(port.preflight_reads(), (1, 1));
    assert!(port.events().is_empty());
    assert!(port.claim().is_none());
}

#[tokio::test]
async fn explicit_prestart_maintenance_marks_an_unrecorded_nonempty_v4_as_preexisting() {
    let port = FakePort::new("4.0.1", None);

    let outcome = super::run_v4_catalog_maintenance_with_intent(
        &port,
        DatabaseRole::PrimaryMemory,
        false,
        false,
        RecoveryAuthorization::None,
        super::V4CatalogIntent::PreStartMaintenance,
        || async {
            port.record_catalog();
            Ok(())
        },
    )
    .await
    .expect("explicit pre-start intent admits an unrecorded existing database");

    assert_eq!(outcome, MaintenanceOutcome::Completed);
    assert_eq!(
        port.state.lock().expect("fake port mutex").provenance,
        Some(DatabaseProvenance::PreExisting)
    );
    assert_eq!(port.events().first(), Some(&"claim"));
    assert_eq!(port.events().get(1), Some(&"catalog"));
    assert_eq!(
        port.rebuild_calls(),
        managed_indexes_for_role(DatabaseRole::PrimaryMemory).len()
    );
    assert_eq!(
        port.claim().map(|claim| claim.state),
        Some(ClaimState::Completed)
    );
}

#[test]
fn the_memory_manifest_contains_only_the_audited_rebuild_indexes() {
    let expected = [
        "edge_temporal_idx",
        "fact_t_valid",
        "episode_t_ref",
        "edge_t_valid",
        "claim_relation_left_active_idx",
        "claim_relation_right_active_idx",
        "claim_job_lease_idx",
        "inbox_revision_state_lease",
        "entity_aliases",
        "community_members",
        "community_summary_search",
        "fact_embedding_hnsw",
    ];

    for role in [DatabaseRole::PrimaryMemory, DatabaseRole::HttpTenant] {
        let actual: Vec<_> = managed_indexes_for_role(role)
            .iter()
            .map(|index| index.name)
            .collect();
        assert_eq!(actual, expected);
    }
}

#[test]
fn maintenance_revision_advances_when_the_rebuild_manifest_changes() {
    assert_eq!(MAINTENANCE_REVISION, "surrealdb_4_index_rebuild_v2");
}

#[test]
fn registry_datetime_index_is_audited_but_not_rebuilt() {
    let index = registry_audit_index();

    assert_eq!(index.name, "idx_audit_event_account");
    assert_eq!(index.table, "audit_event");
    assert!(managed_indexes_for_role(DatabaseRole::Registry).is_empty());
}

#[tokio::test]
async fn remote_startup_waits_for_the_current_owner_to_finish_without_taking_over() {
    let port = FakePort::with_preexisting_database();
    let role = DatabaseRole::PrimaryMemory;
    run_v4_catalog_maintenance(
        &port,
        role,
        false,
        false,
        RecoveryAuthorization::None,
        || async { Ok(()) },
    )
    .await
    .expect("seed completed catalog");
    let completed = port.claim().expect("completed claim");
    let mut active = completed.clone();
    active.state = ClaimState::Active;
    port.state.lock().expect("port").claim = Some(active);
    let events = port.events();
    let check = preflight_v4_catalog(&port, role, true, true);
    tokio::pin!(check);
    tokio::select! {
        biased;
        result = &mut check => panic!("startup must wait for the active claim: {result:?}"),
        () = std::future::ready(()) => {}
    }
    port.state.lock().expect("port").claim = Some(completed);
    tokio::time::timeout(Duration::from_secs(2), check)
        .await
        .expect("bounded wait")
        .expect("owner finished");
    assert_eq!(port.events(), events);
}
