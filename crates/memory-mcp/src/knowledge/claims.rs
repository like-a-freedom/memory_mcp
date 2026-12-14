//! Narrow claim storage capability over SurrealDB.

use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{self, Value};

use super::api::ReadRevision;
use super::queries::READABLE_TAGS;
use crate::error::MemoryError;
use crate::models::claim::{Claim, ClaimIdentityVersion, ClaimJob, ClaimRelation};
use crate::models::{EpisodeId, FactId};
use crate::shared::temporal::normalize_dt;
use crate::storage::{BoundDbClient, DbClient};

mod correction;
mod projection;
mod temporal;

pub(crate) use correction::{CorrectionTarget, withdraw_assertion};
use projection::stable_assertion_key;

// Unversioned facts have no reliable closure revision. A known invalidity
// still bounds their use today. A revisioned row follows its pinned history.
const FACT_AT_REVISION: &str = "t_valid <= type::datetime($cutoff) AND (
    (known_revision IS NOT NONE AND known_revision <= $known_revision
     AND (closed_revision IS NONE OR closed_revision > $known_revision
          OR t_invalid IS NONE OR t_invalid > type::datetime($cutoff)))
    OR ($include_unversioned AND known_revision IS NONE
        AND (t_invalid IS NONE OR t_invalid > type::datetime($cutoff))
        AND (t_invalid_ingested IS NONE OR closed_revision > $known_revision)))";

pub(crate) fn revision_visible_fact_ids() -> String {
    format!("SELECT VALUE fact_id FROM fact WHERE {FACT_AT_REVISION}")
}

const PROJECTION_AT_REVISION: &str =
    "((known_revision IS NOT NONE AND known_revision <= $known_revision)
    OR ($include_unversioned AND known_revision IS NONE
        AND (t_invalid_ingested IS NONE OR closed_revision > $known_revision)))";

static REVISION_VISIBLE_CLAIM: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let facts = revision_visible_fact_ids();
    format!(
        "{PROJECTION_AT_REVISION} \
                 AND (closed_revision IS NONE OR closed_revision > $known_revision \
                      OR (corrected_by IS NONE AND source_fact_id IN ({facts})))"
    )
});

/// A revision-visible assertion with a readable, still active basis.
pub(crate) static VISIBLE_ASSERTION: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "({}) AND ({}) AND {CLAIM_VALID_AT} AND {}",
        *REVISION_VISIBLE_CLAIM, *ACTIVE_SUPPORT, *READABLE_CLAIM
    )
});

// Filter both endpoints before relation and counterpart limits. A denied
// successor must not leave a one-sided relation on its visible predecessor.
static READABLE_CLAIM: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!("($allowed_tags IS NULL OR ({READABLE_TAGS}
        AND array::len((SELECT VALUE fact_id FROM fact WHERE fact_id = $parent.source_fact_id
            AND {READABLE_TAGS} LIMIT 1)) = 1
        AND array::len((SELECT VALUE episode_id FROM episode WHERE episode_id = $parent.source_episode_id
            AND !{READABLE_TAGS} LIMIT 1)) = 0))")
});

// A known ambiguity must not become an unbounded interval. Preserve
// the open endpoints of legacy claims without that explicit marker.
const CLAIM_VALID_AT: &str = "validity_source != 'unknown'
    AND (valid_from IS NONE OR valid_from IS NULL OR valid_from <= type::datetime($cutoff))
    AND (valid_to IS NONE OR valid_to IS NULL OR valid_to > type::datetime($cutoff))";

// A newly derived slot from a partially withdrawn episode is ambiguous.
// Only proven pre-withdrawal siblings can continue to serve as evidence.
// Both commits use the same namespace revision clock, including on rebuild.
static ACTIVE_SUPPORT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let basis = super::queries::BASIS_VISIBLE.as_str();
    format!("array::len((SELECT VALUE revision FROM agent_claim_withdrawal
        WHERE source_episode_id = $parent.source_episode_id
        AND ((subject_key = $parent.subject_key AND comparison_key_hash = $parent.comparison_key_hash)
            OR $parent.known_revision IS NONE OR revision <= $parent.known_revision) LIMIT 1)) = 0
        AND array::len((SELECT VALUE public_id FROM agent_source_identity
        WHERE episode_id = $parent.source_episode_id AND (withdrawal_revision IS NOT NONE OR !({basis})) LIMIT 1)) = 0")
});

// A surviving endpoint alone must not disclose a withdrawn counterpart
// or let its relation displace a visible one at the page boundary.
fn eligible_relation(endpoints: &str) -> String {
    let support = ACTIVE_SUPPORT.as_str();
    format!(
        "(SELECT VALUE claim_id FROM
        type::record('claim', string::slice($parent.left_claim_id, 6)),
        type::record('claim', string::slice($parent.right_claim_id, 6))
        WHERE ({endpoints}) AND {support})
        CONTAINSALL [left_claim_id, right_claim_id]"
    )
}

fn current_relation() -> String {
    let endpoints = eligible_relation("corrected_by IS NONE");
    format!("(t_invalid_ingested IS NONE OR t_invalid_ingested IS NULL) AND {endpoints}")
}

/// True when the error reports a duplicate deterministic record ID. A claim
/// replay still verifies the stored assertion before treating it as identical.
fn is_already_exists_error(err: &MemoryError) -> bool {
    matches!(
        err,
        MemoryError::Storage(message)
            if crate::storage::is_record_already_exists_error(message)
    )
}

// ─── ClaimStore Trait ─────────────────────────────────────────────────────────

/// Narrow storage capability for the claim reconciliation pipeline.
#[async_trait]
pub(crate) trait ClaimStore: Send + Sync {
    async fn ensure_projection_job(&self, job: &ClaimJob) -> Result<(), MemoryError>;

    async fn lease_next_job(
        &self,
        request: LeaseJobRequest<'_>,
    ) -> Result<Option<ClaimJob>, MemoryError>;

    async fn persist_projection(
        &self,
        request: PersistProjectionRequest,
    ) -> Result<(), MemoryError>;

    async fn select_candidates_page(
        &self,
        query: ClaimCandidateQuery<'_>,
    ) -> Result<Vec<Claim>, MemoryError>;

    async fn select_claims_for_facts(
        &self,
        query: ClaimsForFactsQuery<'_>,
    ) -> Result<Vec<Claim>, MemoryError>;

    async fn select_relations_for_facts(
        &self,
        query: RelationsForFactsQuery<'_>,
    ) -> Result<Vec<ClaimRelation>, MemoryError>;

    async fn count_active_relations(&self) -> Result<Vec<ActiveRelationCount>, MemoryError>;

    async fn select_facts_for_backfill(
        &self,
        query: BackfillFactQuery<'_>,
    ) -> Result<Vec<serde_json::Value>, MemoryError>;

    async fn retract_fact_and_claims(
        &self,
        request: RetractFactAndClaimsRequest<'_>,
    ) -> Result<(), MemoryError>;

    /// Atomically commit relation versions and update job cursor.
    async fn commit_reconciliation_page(
        &self,
        request: CommitReconciliationPageRequest<'_>,
    ) -> Result<(), MemoryError>;
}

#[derive(Deserialize)]
pub(crate) struct RelationClaim {
    #[serde(flatten)]
    pub claim: Claim,
    pub derived: bool,
}

/// Bounded storage reads used by the knowledge-owned temporal relation use case.
/// Each method is set-based; callers cannot issue caller-named table reads.
#[async_trait]
pub(crate) trait TemporalRelationReadStore: Send + Sync {
    async fn claims_by_facts_at(
        &self,
        fact_ids: &[FactId],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<Claim>, MemoryError>;

    async fn claims_by_ids_at(
        &self,
        claim_ids: &[String],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<RelationClaim>, MemoryError>;

    async fn relations_by_claim_ids_at(
        &self,
        claim_ids: &[String],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<ClaimRelation>, MemoryError>;

    async fn facts_by_ids_at(
        &self,
        fact_ids: &[String],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<TemporalCounterpartFact>, MemoryError>;
}

/// Minimal persisted metadata needed to decide whether a counterpart may be
/// traversed. Relation reads must not hydrate or deserialize fact content.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct TemporalCounterpartFact {
    pub fact_id: FactId,
    #[serde(default)]
    pub policy_tags: Vec<String>,
}

// ─── Request/Response Types ───────────────────────────────────────────────────

/// Lease request for the next pending job.
pub(crate) struct LeaseJobRequest<'a> {
    pub lease_owner: &'a str,
    pub lease_duration: std::time::Duration,
}

/// Persist projection output (claims + jobs).
pub(crate) struct PersistProjectionRequest {
    pub claims: Vec<Claim>,
    pub jobs: Vec<ClaimJob>,
}

/// Query for candidate claims in a slot.
pub(crate) struct ClaimCandidateQuery<'a> {
    pub slot_fingerprint: &'a str,
    pub identity_version: ClaimIdentityVersion,
    pub after_claim_id: Option<&'a crate::models::ClaimId>,
    pub limit: usize,
}

/// Query for claims belonging to specific facts.
pub(crate) struct ClaimsForFactsQuery<'a> {
    pub fact_ids: &'a [FactId],
}

/// Query for relations involving specific facts.
pub(crate) struct RelationsForFactsQuery<'a> {
    pub fact_ids: &'a [FactId],
}

/// One reconciliation relation, resolved to the facts each side's claim came
/// from. This is what the read path consumes: the direction the evaluator
/// recorded (`predecessor` / `successor`), already projected onto fact ids so
/// no caller has to join claim data itself.
///
/// `predecessor_fact_id` is the fact whose claim lost; `successor_fact_id` is
/// the fact whose claim replaced it. Both are `None` for outcomes with no
/// direction (`Contradiction`, `TemporalAmbiguity`), and both are `None` when
/// the corresponding claim's source fact is outside the queried set.
#[derive(Debug, Clone)]
pub(crate) struct RelationForFact {
    pub relation_id: String,
    pub outcome: crate::models::claim::ClaimRelationOutcome,
    pub reason_code: String,
    pub evaluator_version: String,
    pub predecessor_fact_id: Option<FactId>,
    pub successor_fact_id: Option<FactId>,
    /// Relation participants among the facts explicitly included in the read.
    /// A counterpart outside that set is deliberately not hydrated here.
    pub participants: Vec<RelationParticipant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RelationParticipant {
    pub claim_id: crate::models::ClaimId,
    pub fact_id: FactId,
    pub source_episode_id: EpisodeId,
}

/// Result of a [`ClaimStore::select_relations_by_fact`] call.
///
/// Both halves come out of the same read because they answer one question for
/// the caller: *what does this pack of facts look like to the claim layer?*
/// Splitting them would cost a second identical claim lookup.
#[derive(Debug, Clone, Default)]
pub(crate) struct RelationsByFactResult {
    /// Relations whose claims are sourced from the queried facts.
    pub relations: Vec<RelationForFact>,
    /// The claims of each queried fact, grouped by fact id. A fact in the query
    /// with no claims is absent rather than present-and-empty, so a caller can
    /// tell "no claims" from "not queried".
    pub claims_by_fact: std::collections::HashMap<FactId, Vec<String>>,
}

/// Count of active relations grouped by schema family and outcome.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ActiveRelationCount {
    pub schema_family: Option<String>,
    pub outcome: Option<String>,
    pub count: i64,
}

/// Query for facts eligible for backfill.
pub(crate) struct BackfillFactQuery<'a> {
    pub after_fact_id: Option<&'a FactId>,
    pub limit: usize,
}

/// Request to retract a fact and all its claims/relations.
pub(crate) struct RetractFactAndClaimsRequest<'a> {
    pub fact_id: &'a FactId,
    pub retract_reason: &'a str,
}

/// Job counters for reconciliation page commits.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct JobCounters {
    pub processed: u64,
    pub succeeded: u64,
    pub skipped: u64,
    pub failed: u64,
}

/// Commit one reconciliation page with cursor update.
pub(crate) struct CommitReconciliationPageRequest<'a> {
    pub job_id: &'a crate::models::ClaimJobId,
    pub expected_lease_owner: &'a str,
    pub relations: &'a [crate::models::claim::ClaimRelation],
    pub next_cursor: Option<&'a crate::models::ClaimId>,
    pub completed: bool,
    pub counters: JobCounters,
}

// ─── SurrealClaimStore ────────────────────────────────────────────────────────

/// SurrealDB-backed claim store.
pub(crate) struct SurrealClaimStore {
    db: BoundDbClient,
}

impl SurrealClaimStore {
    pub fn new(db: Arc<dyn DbClient>, namespace: impl Into<String>) -> Self {
        Self {
            db: BoundDbClient::new(db, namespace),
        }
    }

    fn serialize<T: serde::Serialize>(value: &T) -> Result<serde_json::Value, MemoryError> {
        serde_json::to_value(value)
            .map_err(|e| MemoryError::Storage(format!("serialization failed: {e}")))
    }

    fn deserialize_vec(value: serde_json::Value) -> Vec<serde_json::Value> {
        match value {
            serde_json::Value::Array(arr) => arr,
            _ => vec![],
        }
    }

    fn extract_first(value: serde_json::Value) -> Option<serde_json::Value> {
        match value {
            serde_json::Value::Array(mut arr) if !arr.is_empty() => Some(arr.remove(0)),
            _ => None,
        }
    }

    fn candidate_query_sql(after_claim_id: bool) -> String {
        let cursor = if after_claim_id {
            "AND claim_id > $after"
        } else {
            ""
        };
        let support = ACTIVE_SUPPORT.as_str();
        format!("SELECT * FROM claim WHERE slot_fingerprint = $slot_fp AND corrected_by IS NONE
            AND (identity_version = $identity_version OR ($identity_version = 'legacy' AND identity_version IS NONE))
            {cursor} AND {support} ORDER BY claim_id LIMIT $limit")
    }
}

#[async_trait]
impl ClaimStore for SurrealClaimStore {
    async fn ensure_projection_job(&self, job: &ClaimJob) -> Result<(), MemoryError> {
        let content = Self::serialize(job)?;
        // `UPSERT` with a record ID inserts the job or replaces its fields;
        // SurrealDB's `UPDATE` silently no-ops on a missing record and
        // `CONTENT`-style writes reject JSON nulls on SCHEMAFULL `option<>`
        // fields, so the SET-assignment builder is used instead.
        let (sql, vars) = crate::storage::build_upsert_query(
            job.job_id.as_ref(),
            content,
            crate::knowledge::queries::CLAIM_JOB_TEMPORAL_FIELDS,
        )?;
        self.db.query(&sql, Some(vars)).await?;
        Ok(())
    }

    async fn lease_next_job(
        &self,
        request: LeaseJobRequest<'_>,
    ) -> Result<Option<ClaimJob>, MemoryError> {
        let expires = chrono::Utc::now() + request.lease_duration;
        // Atomically find one pending/expired job and lease it. SurrealDB 3.2
        // rejects ORDER BY inside a subquery used as an UPDATE target, and
        // UPDATE itself has no ORDER BY clause, so no ordering is applied;
        // claim-job processing order is not semantically significant (each
        // job reconciles an independent slot). The SCHEMAFULL `option<datetime>`
        // fields require explicit `type::datetime` coercion of bound vars.
        let sql = "UPDATE (SELECT id FROM claim_job \
                   WHERE status = 'pending' \
                   AND (lease_expires_at IS NONE OR lease_expires_at < time::now()) \
                   LIMIT 1) \
                   SET status = 'leased', lease_owner = $owner, \
                   lease_expires_at = type::datetime($expires), started_at = type::datetime($now) RETURN BEFORE";
        let vars = serde_json::json!({
            "owner": request.lease_owner,
            "expires": normalize_dt(expires),
            "now": normalize_dt(chrono::Utc::now()),
        });
        let result = self.db.query(sql, Some(vars)).await?;
        match Self::extract_first(result) {
            Some(v) => serde_json::from_value(v)
                .map(Some)
                .map_err(|e| MemoryError::Storage(format!("job deser: {e}"))),
            None => Ok(None),
        }
    }

    async fn persist_projection(
        &self,
        request: PersistProjectionRequest,
    ) -> Result<(), MemoryError> {
        for claim in &request.claims {
            self.persist_claim(claim).await?;
        }
        for job in &request.jobs {
            let content = serde_json::to_value(job)
                .map_err(|e| MemoryError::Storage(format!("serialize job: {e}")))?;
            if let Err(err) = self
                .db
                .create(
                    job.job_id.as_ref(),
                    content,
                    crate::knowledge::queries::CLAIM_JOB_TEMPORAL_FIELDS,
                )
                .await
                && !is_already_exists_error(&err)
            {
                return Err(MemoryError::Storage(format!("persist job: {err}")));
            }
        }
        Ok(())
    }

    async fn select_candidates_page(
        &self,
        query: ClaimCandidateQuery<'_>,
    ) -> Result<Vec<Claim>, MemoryError> {
        if query.limit == 0 {
            return Ok(vec![]);
        }
        let sql = Self::candidate_query_sql(query.after_claim_id.is_some());
        let identity_version = match query.identity_version {
            ClaimIdentityVersion::Legacy => "legacy",
            ClaimIdentityVersion::V2 => "v2",
        };
        let mut vars = serde_json::json!({
            "slot_fp": query.slot_fingerprint,
            "identity_version": identity_version,
            "limit": query.limit,
        });
        if let Some(after) = query.after_claim_id {
            let Some(vars) = vars.as_object_mut() else {
                return Err(MemoryError::Storage(
                    "claim pagination variables must be a JSON object".to_string(),
                ));
            };
            vars.insert("after".to_string(), Value::String(after.to_string()));
        }
        let result = self.db.query(&sql, Some(vars)).await?;
        let records = Self::deserialize_vec(result);
        records
            .into_iter()
            .map(|v| {
                serde_json::from_value(v)
                    .map_err(|e| MemoryError::Storage(format!("claim deser: {e}")))
            })
            .collect()
    }

    async fn select_claims_for_facts(
        &self,
        q: ClaimsForFactsQuery<'_>,
    ) -> Result<Vec<Claim>, MemoryError> {
        let fact_ids: Vec<&str> = q.fact_ids.iter().map(|f| f.as_ref()).collect();
        let support = ACTIVE_SUPPORT.as_str();
        let sql = format!(
            "SELECT * FROM claim WHERE source_fact_id IN $fact_ids AND corrected_by IS NONE AND {support}"
        );
        let vars = serde_json::json!({"fact_ids": fact_ids});
        let result = self.db.query(&sql, Some(vars)).await?;
        let records = Self::deserialize_vec(result);
        records
            .into_iter()
            .map(|v| {
                serde_json::from_value(v)
                    .map_err(|e| MemoryError::Storage(format!("claim deser: {e}")))
            })
            .collect()
    }

    async fn select_relations_for_facts(
        &self,
        q: RelationsForFactsQuery<'_>,
    ) -> Result<Vec<ClaimRelation>, MemoryError> {
        let fact_ids: Vec<&str> = q.fact_ids.iter().map(|f| f.as_ref()).collect();
        let sql = format!(
            "SELECT * FROM claim_relation WHERE (left_fact_id IN $fact_ids OR right_fact_id IN $fact_ids) AND {}",
            current_relation()
        );
        let vars = serde_json::json!({"fact_ids": fact_ids});
        let result = self.db.query(&sql, Some(vars)).await?;
        let records = Self::deserialize_vec(result);
        records
            .into_iter()
            .map(|v| {
                serde_json::from_value(v)
                    .map_err(|e| MemoryError::Storage(format!("relation deser: {e}")))
            })
            .collect()
    }

    async fn count_active_relations(&self) -> Result<Vec<ActiveRelationCount>, MemoryError> {
        let sql = format!(
            "SELECT schema_family, outcome, count() AS count FROM claim_relation WHERE {} GROUP BY schema_family, outcome",
            current_relation()
        );
        let result = self.db.query(&sql, None).await?;
        let records = Self::deserialize_vec(result);
        records
            .into_iter()
            .map(|v| {
                serde_json::from_value(v)
                    .map_err(|e| MemoryError::Storage(format!("count deser: {e}")))
            })
            .collect()
    }

    async fn select_facts_for_backfill(
        &self,
        q: BackfillFactQuery<'_>,
    ) -> Result<Vec<serde_json::Value>, MemoryError> {
        if q.limit == 0 {
            return Ok(vec![]);
        }
        let sql = match q.after_fact_id {
            Some(_) => {
                "SELECT fact_id FROM fact WHERE fact_id IS NOT NONE AND fact_id > $after ORDER BY fact_id LIMIT $limit"
            }
            None => {
                "SELECT fact_id FROM fact WHERE fact_id IS NOT NONE ORDER BY fact_id LIMIT $limit"
            }
        };
        let mut vars = serde_json::json!({"limit": q.limit});
        if let Some(after) = q.after_fact_id {
            let Some(vars) = vars.as_object_mut() else {
                return Err(MemoryError::Storage(
                    "fact backfill variables must be a JSON object".to_string(),
                ));
            };
            vars.insert("after".to_string(), Value::String(after.to_string()));
        }
        let result = self.db.query(sql, Some(vars)).await?;
        Ok(Self::deserialize_vec(result))
    }

    async fn retract_fact_and_claims(
        &self,
        request: RetractFactAndClaimsRequest<'_>,
    ) -> Result<(), MemoryError> {
        // ADR-0039: the bi-temporal close owner is the single place that
        // composes close SQL. Retraction delegates the whole close (fact +
        // derived claims) to it, so both bi-temporal fields are always closed
        // together and the reason is persisted.
        crate::knowledge::CloseStoreClient::from_bound(self.db.clone())
            .retract_fact_and_claims(request.fact_id.as_ref(), request.retract_reason)
            .await
    }

    async fn commit_reconciliation_page(
        &self,
        request: CommitReconciliationPageRequest<'_>,
    ) -> Result<(), MemoryError> {
        // Execute each statement independently — embedded SurrealDB's
        // transaction support is unreliable across mixed UPDATE statements,
        // and relation persistence must not be coupled to job-counter updates
        // (a failed job update leaves the relation uncommitted, which breaks
        // `extract`'s contradiction detection).
        let mut vars: serde_json::Map<String, Value> = serde_json::Map::new();
        vars.insert(
            "job_id".to_string(),
            Value::String(request.job_id.to_string()),
        );
        vars.insert(
            "owner".to_string(),
            Value::String(request.expected_lease_owner.to_string()),
        );

        for relation in request.relations.iter() {
            // Use `create` instead of `UPDATE ... CONTENT` — embedded SurrealDB's
            // UPDATE-with-CONTENT path has been observed to silently no-op when
            // the record doesn't exist yet, which drops relations and breaks
            // contradiction detection in `extract`.
            let record_id = relation.claim_relation_id.as_ref();
            let content = Self::serialize(relation)?;
            crate::knowledge::revisions::create(
                &self.db,
                record_id,
                content,
                crate::knowledge::queries::CLAIM_RELATION_TEMPORAL_FIELDS,
                crate::knowledge::revisions::KnowledgeRevisionKind::ClaimRelation,
            )
            .await
            .map_err(|e| MemoryError::Storage(format!("persist relation: {e}")))?;
        }

        // Update job counters and cursor
        let cursor_update = match request.next_cursor {
            Some(c) => {
                vars.insert("cursor".to_string(), Value::String(c.to_string()));
                "cursor = $cursor,"
            }
            None => "",
        };
        let processed = request.counters.processed;
        let succeeded = request.counters.succeeded;
        let skipped = request.counters.skipped;
        let failed = request.counters.failed;

        if request.completed {
            vars.insert(
                "now".to_string(),
                Value::String(normalize_dt(chrono::Utc::now())),
            );
            let sql = format!(
                "UPDATE claim_job:⟨{}⟩ SET status = 'completed', {cursor_update} processed += {processed}, \
                 succeeded += {succeeded}, skipped += {skipped}, failed += {failed}, \
                 completed_at = time::now(), updated_at = time::now() \
                 WHERE lease_owner = $owner",
                request.job_id.body()
            );
            self.db
                .query(&sql, Some(Value::Object(vars.clone())))
                .await?;
        } else {
            let sql = format!(
                "UPDATE claim_job:⟨{}⟩ SET status = 'running', {cursor_update} processed += {processed}, \
                 succeeded += {succeeded}, skipped += {skipped}, failed += {failed}, \
                 updated_at = time::now() \
                 WHERE lease_owner = $owner",
                request.job_id.body()
            );
            self.db.query(&sql, Some(Value::Object(vars))).await?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests;
