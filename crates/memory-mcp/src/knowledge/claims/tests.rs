use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use super::*;
use crate::models::claim::ClaimIdentityVersion;
use async_trait::async_trait;

#[test]
fn already_exists_error_is_treated_as_idempotent() {
    let err = MemoryError::Storage(
            "SurrealDB query statement errors:\nstatement 0: Database record `claim:abc` already exists"
                .to_string(),
        );
    assert!(is_already_exists_error(&err));
}

#[test]
fn unrelated_storage_error_is_not_tolerated() {
    let err = MemoryError::Storage("some other storage failure".to_string());
    assert!(!is_already_exists_error(&err));
}

fn pending_job(job_id: &str) -> ClaimJob {
    let now = chrono::Utc::now();
    ClaimJob {
        job_id: crate::models::ClaimJobId::from_raw(job_id.to_string()),
        kind: crate::models::claim::ClaimJobKind::Extract,
        namespace: "org".to_string(),
        source_fact_id: None,
        claim_id: None,
        extractor_fingerprint: crate::models::claim::ExtractorFingerprint::compute(1, "test"),
        evaluator_fingerprint: None,
        status: crate::models::claim::ClaimJobState::Pending,
        cursor: None,
        lease_owner: None,
        lease_expires_at: None,
        processed: 0,
        succeeded: 0,
        skipped: 0,
        failed: 0,
        retry_count: 0,
        last_error: None,
        created_at: now,
        started_at: None,
        updated_at: now,
        completed_at: None,
    }
}

async fn embedded_claim_store() -> SurrealClaimStore {
    let db = Arc::new(
        crate::storage::SurrealDbClient::connect_in_memory_with_namespaces(
            "claim_lease_test",
            &["org".to_string()],
            "error",
        )
        .await
        .expect("embedded db"),
    );
    db.apply_migrations("org").await.expect("migrations");
    SurrealClaimStore::new(db, "org")
}

struct QueryCountingDbClient {
    inner: Arc<dyn DbClient>,
    query_count: Arc<AtomicUsize>,
    absent_claim_barrier: Option<Arc<tokio::sync::Barrier>>,
}

#[async_trait]
impl DbClient for QueryCountingDbClient {
    async fn select_one(
        &self,
        record_id: &str,
        namespace: &str,
    ) -> Result<Option<Value>, MemoryError> {
        let record = self.inner.select_one(record_id, namespace).await?;
        if record.is_none()
            && record_id.starts_with("claim:")
            && let Some(barrier) = &self.absent_claim_barrier
        {
            barrier.wait().await;
        }
        Ok(record)
    }

    async fn select_table(
        &self,
        table: crate::storage::table_scope::OwnedTable,
        namespace: &str,
    ) -> Result<Vec<Value>, MemoryError> {
        self.inner.select_table(table, namespace).await
    }

    async fn create(
        &self,
        record_id: &str,
        content: Value,
        namespace: &str,
        temporal_fields: &[&str],
    ) -> Result<Value, MemoryError> {
        self.inner
            .create(record_id, content, namespace, temporal_fields)
            .await
    }

    async fn update(
        &self,
        record_id: &str,
        content: Value,
        namespace: &str,
        temporal_fields: &[&str],
    ) -> Result<Value, MemoryError> {
        self.inner
            .update(record_id, content, namespace, temporal_fields)
            .await
    }

    async fn query(
        &self,
        sql: &str,
        vars: Option<Value>,
        namespace: &str,
    ) -> Result<Value, MemoryError> {
        self.query_count.fetch_add(1, Ordering::SeqCst);
        self.inner.query(sql, vars, namespace).await
    }

    async fn transaction_query(
        &self,
        sql: &str,
        vars: Option<Value>,
        namespace: &str,
    ) -> Result<(), MemoryError> {
        self.inner.transaction_query(sql, vars, namespace).await
    }

    async fn apply_migrations(&self, namespace: &str) -> Result<(), MemoryError> {
        self.inner.apply_migrations(namespace).await
    }
}

async fn embedded_counting_claim_store() -> (SurrealClaimStore, Arc<AtomicUsize>) {
    let db = Arc::new(
        crate::storage::SurrealDbClient::connect_in_memory_with_namespaces(
            "claim_temporal_relation_test",
            &["org".to_string()],
            "error",
        )
        .await
        .expect("embedded db"),
    );
    db.apply_migrations("org").await.expect("migrations");
    let query_count = Arc::new(AtomicUsize::new(0));
    let db_client: Arc<dyn DbClient> = Arc::new(QueryCountingDbClient {
        inner: db,
        query_count: Arc::clone(&query_count),
        absent_claim_barrier: None,
    });
    (SurrealClaimStore::new(db_client, "org"), query_count)
}

#[tokio::test]
async fn ensure_projection_job_upserts_idempotently() {
    let store = embedded_claim_store().await;
    store
        .ensure_projection_job(&pending_job("claim_job:job-a"))
        .await
        .expect("first upsert");
    store
        .ensure_projection_job(&pending_job("claim_job:job-a"))
        .await
        .expect("second upsert is idempotent");

    let rows = store
        .db
        .query("SELECT count() AS cnt FROM claim_job", None)
        .await
        .expect("count jobs");
    let count = serde_json::from_value::<Vec<serde_json::Value>>(rows)
        .unwrap_or_default()
        .first()
        .and_then(|r| r.get("cnt").and_then(|c| c.as_i64()))
        .unwrap_or(0);
    assert_eq!(count, 1, "upsert must not duplicate the job");
}

#[tokio::test]
async fn lease_next_job_leases_exactly_one_pending_job() {
    let store = embedded_claim_store().await;

    store
        .ensure_projection_job(&pending_job("claim_job:lease-1"))
        .await
        .expect("seed job 1");
    store
        .ensure_projection_job(&pending_job("claim_job:lease-2"))
        .await
        .expect("seed job 2");

    let first = store
        .lease_next_job(LeaseJobRequest {
            lease_owner: "worker-1",
            lease_duration: std::time::Duration::from_secs(30),
        })
        .await
        .expect("lease first job")
        .expect("expected one leased job");
    // RETURN BEFORE yields the pre-lease state.
    assert_eq!(first.status, crate::models::claim::ClaimJobState::Pending);
    assert_eq!(first.lease_owner, None);

    // The persisted record is now leased by worker-1.
    let leased_count = store
            .db
            .query(
                "SELECT count() AS cnt FROM claim_job WHERE status = 'leased' AND lease_owner = 'worker-1'",
                None,
            )
            .await
            .expect("count leased");
    let leased = serde_json::from_value::<Vec<serde_json::Value>>(leased_count).unwrap_or_default();
    assert_eq!(
        leased
            .first()
            .and_then(|r| r.get("cnt").and_then(|c| c.as_i64()))
            .unwrap_or(0),
        1,
        "exactly one job must be leased"
    );

    // The other job remains pending and can be leased by a second worker.
    let second = store
        .lease_next_job(LeaseJobRequest {
            lease_owner: "worker-2",
            lease_duration: std::time::Duration::from_secs(30),
        })
        .await
        .expect("lease second job")
        .expect("expected the second job");
    assert_eq!(second.status, crate::models::claim::ClaimJobState::Pending);
    assert_ne!(second.job_id, first.job_id, "must lease the other job");

    // No jobs left pending: a third lease finds nothing.
    let none = store
        .lease_next_job(LeaseJobRequest {
            lease_owner: "worker-3",
            lease_duration: std::time::Duration::from_secs(30),
        })
        .await
        .expect("third lease");
    assert!(none.is_none());
}

#[derive(Clone, Default)]
struct NamespaceRecorder {
    namespaces: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl DbClient for NamespaceRecorder {
    async fn select_one(
        &self,
        _record_id: &str,
        namespace: &str,
    ) -> Result<Option<Value>, MemoryError> {
        self.namespaces
            .lock()
            .expect("recorder lock")
            .push(namespace.to_string());
        Ok(None)
    }

    async fn select_table(
        &self,
        _table: crate::storage::table_scope::OwnedTable,
        namespace: &str,
    ) -> Result<Vec<Value>, MemoryError> {
        self.namespaces
            .lock()
            .expect("recorder lock")
            .push(namespace.to_string());
        Ok(Vec::new())
    }

    async fn create(
        &self,
        _record_id: &str,
        _content: Value,
        namespace: &str,
        _temporal_fields: &[&str],
    ) -> Result<Value, MemoryError> {
        self.namespaces
            .lock()
            .expect("recorder lock")
            .push(namespace.to_string());
        Ok(Value::Null)
    }

    async fn update(
        &self,
        _record_id: &str,
        _content: Value,
        namespace: &str,
        _temporal_fields: &[&str],
    ) -> Result<Value, MemoryError> {
        self.namespaces
            .lock()
            .expect("recorder lock")
            .push(namespace.to_string());
        Ok(Value::Null)
    }

    async fn query(
        &self,
        _sql: &str,
        _vars: Option<Value>,
        namespace: &str,
    ) -> Result<Value, MemoryError> {
        self.namespaces
            .lock()
            .expect("recorder lock")
            .push(namespace.to_string());
        Ok(Value::Array(Vec::new()))
    }

    async fn apply_migrations(&self, namespace: &str) -> Result<(), MemoryError> {
        self.namespaces
            .lock()
            .expect("recorder lock")
            .push(namespace.to_string());
        Ok(())
    }
}

#[tokio::test]
async fn claim_store_routes_historical_job_metadata_to_startup_namespace() {
    let recorder = Arc::new(NamespaceRecorder::default());
    let store = SurrealClaimStore::new(recorder.clone(), "main");

    store
        .select_candidates_page(ClaimCandidateQuery {
            slot_fingerprint: "v2:slot",
            identity_version: ClaimIdentityVersion::V2,
            after_claim_id: None,
            limit: 1,
        })
        .await
        .expect("candidate lookup should succeed");

    assert_eq!(
        recorder
            .namespaces
            .lock()
            .expect("recorder lock")
            .as_slice(),
        ["main"]
    );
}

#[test]
fn candidate_lookup_is_versioned_and_namespace_bound() {
    let query = ClaimCandidateQuery {
        slot_fingerprint: "v2:slot",
        identity_version: ClaimIdentityVersion::V2,
        after_claim_id: None,
        limit: 10,
    };
    let sql = SurrealClaimStore::candidate_query_sql(query.after_claim_id.is_some());

    assert!(sql.contains("slot_fingerprint = $slot_fp"));
    assert!(sql.contains("identity_version = $identity_version"));
    assert!(sql.contains("identity_version IS NONE"));
    assert!(!sql.contains("scope ="));
    assert!(!sql.contains("project ="));
    assert_eq!(query.identity_version, ClaimIdentityVersion::V2);
}

#[test]
fn legacy_relation_partition_fields_are_optional_on_deserialize() {
    let raw = serde_json::json!({
        "claim_relation_id": "claim_relation:r",
        "left_claim_id": "claim:l",
        "right_claim_id": "claim:r",
        "pair_fingerprint": "pair",
        "outcome": "duplicate",
        "predecessor_claim_id": null,
        "successor_claim_id": null,
        "reason_code": "duplicate",
        "evidence": {"reason_code": "duplicate", "description": null},
        "evaluator_version": "test",
        "context_fingerprint": "ctx",
        "evaluated_at": "2026-08-13T00:00:00Z",
        "supersedes_relation_id": null,
        "policy_tags": [],
        "t_ingested": "2026-08-13T00:00:00Z",
        "t_invalid_ingested": null
    });

    let relation: ClaimRelation = serde_json::from_value(raw).unwrap();
    assert_eq!(relation.scope, None);
    assert_eq!(relation.project, None);
}

#[test]
fn latest_registered_migration_is_expected() {
    // This test exists so that appending to the catalog is a deliberate act:
    // a new migration changes what "last" is, and whoever adds one updates
    // the expectation here. It names the file, not a number, because the
    // numbering has two series (base profile and SaaS-only) and the
    // catalog entry is chosen by position, not by count.
    let migrations = crate::storage::migrations::versioned_migrations();
    let last = migrations.last().unwrap();
    assert_eq!(last.file_name, "057_fact_access_isolation.surql");
}

#[test]
fn migration_038_defines_claim_source_span() {
    let migrations = crate::storage::migrations::versioned_migrations();
    let migration = migrations
        .iter()
        .find(|entry| entry.file_name == "038_claim_source_span.surql");
    assert!(migration.is_some());
    assert!(migration.is_some_and(|entry| {
        entry
            .sql
            .contains("DEFINE FIELD source_span ON claim TYPE option<array>")
    }));
}

#[test]
fn migration_033_defines_identity_version() {
    let migrations = crate::storage::migrations::versioned_migrations();
    let migration = migrations
        .iter()
        .find(|entry| entry.file_name == "033_claim_identity_version.surql");
    assert!(migration.is_some());
    assert!(migration.is_some_and(|entry| {
        entry
            .sql
            .contains("DEFINE FIELD OVERWRITE identity_version ON claim")
    }));
}

#[test]
fn migration_030_is_registered_once() {
    let migrations = crate::storage::migrations::versioned_migrations();
    let count = migrations
        .iter()
        .filter(|m| m.file_name == "030_claim_reconciliation_hardening.surql")
        .count();
    assert_eq!(count, 1, "030 should be registered exactly once");
}

#[test]
fn migration_030_defines_new_fields_and_indexes() {
    let migrations = crate::storage::migrations::versioned_migrations();
    let m030 = migrations
        .iter()
        .find(|m| m.file_name == "030_claim_reconciliation_hardening.surql")
        .expect("030 not found");
    let sql = m030.sql;
    assert!(sql.contains("DEFINE FIELD schema_family ON claim_relation"));
    assert!(sql.contains("DEFINE FIELD left_fact_id ON claim_relation"));
    assert!(sql.contains("DEFINE FIELD right_fact_id ON claim_relation"));
    assert!(sql.contains("claim_relation_left_fact_active_idx"));
    assert!(sql.contains("claim_relation_right_fact_active_idx"));
    assert!(sql.contains("claim_relation_schema_outcome_active_idx"));
}

#[test]
fn migration_029_is_still_registered() {
    let migrations = crate::storage::migrations::versioned_migrations();
    let has_029 = migrations
        .iter()
        .any(|m| m.file_name == "029_claim_reconciliation.surql");
    assert!(has_029, "029 should still be registered");
}

#[test]
fn migration_029_is_registered_once() {
    let migrations = crate::storage::migrations::versioned_migrations();
    let count = migrations
        .iter()
        .filter(|m| m.file_name == "029_claim_reconciliation.surql")
        .count();
    assert_eq!(count, 1, "029 should be registered exactly once");
}

#[test]
fn migration_029_defines_all_five_tables() {
    let migrations = crate::storage::migrations::versioned_migrations();
    let m029 = migrations
        .iter()
        .find(|m| m.file_name == "029_claim_reconciliation.surql")
        .expect("029 not found");
    let sql = m029.sql;
    assert!(sql.contains("DEFINE TABLE claim SCHEMAFULL"));
    assert!(sql.contains("DEFINE TABLE claim_relation SCHEMAFULL"));
    assert!(sql.contains("DEFINE TABLE claim_job SCHEMAFULL"));
    assert!(sql.contains("DEFINE TABLE claim_key_alias SCHEMAFULL"));
    assert!(sql.contains("DEFINE TABLE claim_policy SCHEMAFULL"));
}

#[test]
fn migration_029_defines_expected_indexes() {
    let migrations = crate::storage::migrations::versioned_migrations();
    let m029 = migrations
        .iter()
        .find(|m| m.file_name == "029_claim_reconciliation.surql")
        .expect("029 not found");
    let sql = m029.sql;
    assert!(sql.contains("claim_slot_cursor_idx"));
    assert!(sql.contains("claim_source_projection_idx"));
    assert!(sql.contains("claim_relation_left_active_idx"));
    assert!(sql.contains("claim_relation_right_active_idx"));
    assert!(sql.contains("claim_relation_context_idx"));
    assert!(sql.contains("claim_job_lease_idx"));
    assert!(sql.contains("claim_job_fact_idx"));
    assert!(sql.contains("claim_alias_lookup_idx"));
    assert!(sql.contains("claim_policy_lookup_idx"));
    assert!(sql.contains("fact_claim_backfill_cursor_idx"));
}

#[test]
fn migration_029_adds_invalidation_reason_to_fact() {
    let migrations = crate::storage::migrations::versioned_migrations();
    let m029 = migrations
        .iter()
        .find(|m| m.file_name == "029_claim_reconciliation.surql")
        .expect("029 not found");
    assert!(
        m029.sql
            .contains("DEFINE FIELD invalidation_reason ON fact")
    );
}

#[tokio::test]
async fn surreal_claim_store_implements_trait() {
    // Verify the trait is object-safe and can be used as dyn
    let _check: Option<&dyn ClaimStore> = None;
}

// ─── select_relations_by_fact ─────────────────────────────────────────────

/// A claim whose source fact is `fact_id`. Mirrors the shape
/// `claims_policy/reconcile.rs` builds in its own tests.
fn fact_claim(claim: &str, fact_id: &str, episode_id: &str) -> Claim {
    use crate::models::claim::{
        ClaimCardinality, ClaimSchemaFamily, ClaimSchemaRef, ClaimSlot, ClaimValiditySource,
        ClaimValue, ComparisonKey, ComparisonKeyHash, ExtractorFingerprint, PolicyFingerprint,
        QualifierHash,
    };

    let schema = ClaimSchemaRef {
        family: ClaimSchemaFamily::Attribute,
        version: std::num::NonZeroU16::MIN,
    };
    let mut components = std::collections::BTreeMap::new();
    components.insert("dim".to_string(), "test".to_string());
    let key = ComparisonKey::new(schema, components).unwrap();
    let comparison_key_hash = ComparisonKeyHash::compute(&key);
    let qualifiers = std::collections::BTreeMap::new();
    let qualifier_hash = QualifierHash::compute(&qualifiers);
    let scope = "test";
    let access_policy_fingerprint = PolicyFingerprint::compute(scope, None, &[]);

    Claim {
        identity_version: ClaimIdentityVersion::Legacy,
        claim_id: crate::models::ClaimId::from_raw(format!("claim:{claim}")),
        namespace: "org".to_string(),
        source_fact_id: FactId::from(fact_id),
        source_episode_id: EpisodeId::from(episode_id),
        scope: Some(scope.to_string()),
        project: None,
        project_identity: Some("__none__".to_string()),
        policy_tags: vec![],
        access_policy_fingerprint: access_policy_fingerprint.clone(),
        schema_family: ClaimSchemaFamily::Attribute,
        schema_version: 1,
        subject: ClaimSlot {
            identity_version: ClaimIdentityVersion::Legacy,
            namespace: "org".to_string(),
            scope: Some(scope.to_string()),
            project_identity: Some("__none__".to_string()),
            access_policy_fingerprint: access_policy_fingerprint.clone(),
            schema_ref: schema,
            subject_key: format!("entity:{claim}"),
            comparison_key_hash: comparison_key_hash.clone(),
            qualifier_hash: qualifier_hash.clone(),
        },
        subject_key: format!("entity:{claim}"),
        comparison_key: key,
        comparison_key_hash,
        qualifiers,
        qualifier_hash,
        slot_fingerprint: format!("test:{scope}:__none__:1:entity:{claim}"),
        value: ClaimValue::Integer(1),
        cardinality: ClaimCardinality::SingleValued,
        observed_at: chrono::Utc::now(),
        valid_from: None,
        valid_to: None,
        validity_source: ClaimValiditySource::Explicit,
        source_lineage: None,
        source_span: None,
        derivation: crate::models::claim::ClaimDerivation {
            source_fact_id: FactId::from(fact_id),
            source_episode_id: EpisodeId::from(episode_id),
            extractor_fingerprint: ExtractorFingerprint::compute(1, "test"),
        },
        extractor_fingerprint: ExtractorFingerprint::compute(1, "test"),
        t_ingested: chrono::Utc::now(),
        t_invalid_ingested: None,
    }
}

mod identity;
mod temporal;

/// A relation row. `left_fact_id` / `right_fact_id` are left `None` so the
/// tests prove direction comes from `claim.source_fact_id`, not from the
/// denormalized columns.
fn fact_relation(
    name: &str,
    left: &str,
    right: &str,
    outcome: crate::models::claim::ClaimRelationOutcome,
    predecessor: Option<&str>,
    successor: Option<&str>,
    t_invalid_ingested: Option<chrono::DateTime<chrono::Utc>>,
) -> ClaimRelation {
    use crate::models::claim::{ClaimRelationEvidence, ReconciliationContextFingerprint};

    ClaimRelation {
        claim_relation_id: crate::models::ClaimRelationId::from_raw(format!(
            "claim_relation:{name}"
        )),
        left_claim_id: crate::models::ClaimId::from_raw(format!("claim:{left}")),
        right_claim_id: crate::models::ClaimId::from_raw(format!("claim:{right}")),
        pair_fingerprint: format!("{left}:{right}"),
        outcome,
        predecessor_claim_id: predecessor
            .map(|c| crate::models::ClaimId::from_raw(format!("claim:{c}"))),
        successor_claim_id: successor
            .map(|c| crate::models::ClaimId::from_raw(format!("claim:{c}"))),
        reason_code: outcome.to_string(),
        evidence: ClaimRelationEvidence {
            reason_code: outcome.to_string(),
            description: None,
        },
        evaluator_version: "test".to_string(),
        context_fingerprint: ReconciliationContextFingerprint::compute(
            "test",
            "attribute",
            "alias",
            "policy",
        ),
        evaluated_at: chrono::Utc::now(),
        supersedes_relation_id: None,
        scope: None,
        project: None,
        policy_tags: vec![],
        t_ingested: chrono::Utc::now(),
        t_invalid_ingested,
        schema_family: None,
        schema_version: None,
        left_fact_id: None,
        right_fact_id: None,
    }
}

async fn seed_claims(store: &SurrealClaimStore, claims: Vec<Claim>) {
    store
        .persist_projection(PersistProjectionRequest {
            claims,
            jobs: vec![],
        })
        .await
        .expect("seed claims");
}

async fn seed_relation(store: &SurrealClaimStore, relation: &ClaimRelation) {
    let content = SurrealClaimStore::serialize(relation).expect("serialize relation");
    store
        .db
        .create(
            relation.claim_relation_id.as_ref(),
            content,
            crate::knowledge::queries::CLAIM_RELATION_TEMPORAL_FIELDS,
        )
        .await
        .expect("seed relation");
}

fn test_fact(
    fact_id: &str,
    episode_id: &str,
    content: &str,
    at: chrono::DateTime<chrono::Utc>,
    policy_tags: &[&str],
) -> crate::models::Fact {
    crate::models::Fact {
        fact_id: fact_id.to_string(),
        fact_type: "explicit".to_string(),
        content: content.to_string(),
        quote: content.to_string(),
        source_episode: episode_id.to_string(),
        t_valid: at,
        t_ingested: at,
        t_invalid: None,
        t_invalid_ingested: None,
        confidence: 1.0,
        index_keys: vec![],
        access_count: 0,
        last_accessed: None,
        entity_links: vec![],
        scope: "org".to_string(),
        policy_tags: policy_tags.iter().map(|tag| tag.to_string()).collect(),
        provenance: crate::models::Provenance::extraction(episode_id, "test", episode_id, "test"),
        ft_score: 0.0,
    }
}

async fn seed_fact(store: &SurrealClaimStore, fact: &crate::models::Fact) {
    let mut content = SurrealClaimStore::serialize(fact).expect("serialize fact");
    if let Some(object) = content.as_object_mut() {
        object.remove("ft_score");
    }
    store
        .db
        .create(
            &fact.fact_id,
            content,
            crate::knowledge::queries::FACT_TEMPORAL_FIELDS,
        )
        .await
        .expect("seed fact");
}

async fn read_temporal_relations_for_facts(
    store: &SurrealClaimStore,
    fact_ids: Vec<FactId>,
) -> RelationsByFactResult {
    let cutoff = chrono::Utc::now() + chrono::Duration::hours(1);
    let batch = crate::knowledge::api::temporal_relations_from_store(
        store,
        crate::knowledge::api::TemporalRelationsQuery {
            fact_ids: fact_ids.clone(),
            known_revision: None,
            cutoff,
            policy_tags: None,
            counterpart_limit: 32,
            max_relation_depth: 1,
        },
    )
    .await
    .expect("temporal relation query succeeds");
    crate::knowledge::api::visible_temporal_relations_for_facts(&batch, &fact_ids)
}

#[tokio::test]
async fn fact_backfill_reads_only_the_cursor_and_projection_key() {
    let db = crate::service::mock_db::MockDbClient::new().expect_query_with(
        |sql| sql.contains("FROM fact"),
        |sql, vars| {
            assert!(sql.contains("SELECT fact_id FROM fact"), "{sql}");
            assert!(!sql.contains("SELECT *"), "{sql}");
            assert!(sql.contains("fact_id > $after ORDER BY fact_id LIMIT $limit"));
            let vars = vars.expect("bound cursor variables");
            assert_eq!(vars["after"], "fact:cursor");
            assert_eq!(vars["limit"], 4);
            Ok(serde_json::json!([{"fact_id": "fact:next"}]))
        },
    );
    let store = SurrealClaimStore::new(Arc::new(db), "org");
    let cursor = FactId::from("fact:cursor");

    let rows = store
        .select_facts_for_backfill(BackfillFactQuery {
            after_fact_id: Some(&cursor),
            limit: 4,
        })
        .await
        .expect("select backfill page");

    assert_eq!(rows, vec![serde_json::json!({"fact_id": "fact:next"})]);
}

#[tokio::test]
async fn fact_backfill_first_page_reads_only_the_projection_key() {
    let db = crate::service::mock_db::MockDbClient::new().expect_query_with(
        |sql| sql.contains("FROM fact"),
        |sql, vars| {
            assert_eq!(
                sql,
                "SELECT fact_id FROM fact WHERE fact_id IS NOT NONE ORDER BY fact_id LIMIT $limit"
            );
            let vars = vars.expect("first-page variables");
            assert_eq!(vars["limit"], 3);
            assert!(vars.get("after").is_none());
            Ok(serde_json::json!([{"fact_id": "fact:first"}]))
        },
    );
    let store = SurrealClaimStore::new(Arc::new(db), "org");

    let rows = store
        .select_facts_for_backfill(BackfillFactQuery {
            after_fact_id: None,
            limit: 3,
        })
        .await
        .expect("select first backfill page");

    assert_eq!(rows, vec![serde_json::json!({"fact_id": "fact:first"})]);
}
