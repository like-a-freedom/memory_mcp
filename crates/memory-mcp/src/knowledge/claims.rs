//! Narrow claim storage capability over SurrealDB.

use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{self, Value};
use sha2::{Digest, Sha256};

use super::api::ReadRevision;
use super::queries::READABLE_TAGS;
use crate::error::MemoryError;
use crate::models::claim::{Claim, ClaimIdentityVersion, ClaimJob, ClaimRelation};
use crate::models::{EpisodeId, FactId};
use crate::shared::temporal::normalize_dt;
use crate::storage::{BoundDbClient, DbClient};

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

/// A conservative identity for the same attributed assertion across projection versions.
/// Changes in evidence, interpretation, scope or time deliberately produce a different key.
fn stable_assertion_key(claim: &Claim) -> Result<String, MemoryError> {
    if claim.derivation.source_fact_id != claim.source_fact_id
        || claim.derivation.source_episode_id != claim.source_episode_id
        || claim.derivation.extractor_fingerprint != claim.extractor_fingerprint
    {
        return Err(MemoryError::Storage("inconsistent claim derivation".into()));
    }
    let mut basis = serde_json::json!({
        "version": 1,
        "source_fact_id": claim.source_fact_id,
        "source_episode_id": claim.source_episode_id,
        "namespace": claim.namespace,
        "scope": claim.scope,
        "project": claim.project,
        "project_identity": claim.project_identity,
        "policy_tags": claim.policy_tags,
        "schema_family": claim.schema_family,
        "schema_version": claim.schema_version,
        "subject_key": claim.subject_key,
        "comparison_key": claim.comparison_key,
        "qualifiers": claim.qualifiers,
        "value": claim.value,
        "cardinality": claim.cardinality,
        "observed_at": claim.observed_at,
        "valid_from": claim.valid_from,
        "valid_to": claim.valid_to,
        "validity_source": claim.validity_source,
        "source_lineage": claim.source_lineage,
        "source_span": claim.source_span,
    });
    basis.sort_all_objects();
    Ok(format!(
        "v1:{}",
        hex::encode(Sha256::digest(basis.to_string().as_bytes()))
    ))
}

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

/// Resolve an immutable projection, then recheck its access dependencies both
/// at commit and before disclosing the winning attempt (including on replay).
pub(crate) async fn withdraw_assertion(
    db: &BoundDbClient,
    public: &str,
    reason: &str,
    tags: &[String],
    attempt: &str,
    processing_version: i64,
) -> Result<Value, MemoryError> {
    use serde_json::json;
    let links = db.query(
        "SELECT VALUE claim_id FROM agent_assertion_projection WHERE public_id = $public ORDER BY claim_id LIMIT 1",
        Some(json!({"public":public}))).await?;
    let Some(id) = links[0].as_str() else {
        return Ok(json!([]));
    };
    let Some(key) = id.strip_prefix("claim:").filter(|s| !s.is_empty()) else {
        return Ok(json!([]));
    };
    let rows = db.query("SELECT *, (SELECT VALUE assertion_key FROM agent_assertion_identity WHERE public_id = $public LIMIT 1)[0] AS basis
        FROM type::record('claim', $key) WHERE claim_id = $id", Some(json!({"key":key,"id":id,"public":public}))).await?;
    let Some(row) = rows.get(0) else {
        return Ok(json!([]));
    };
    let claim: Claim = serde_json::from_value(row.clone())
        .map_err(|_| MemoryError::Storage("invalid withdrawal target".into()))?;
    if claim.namespace != db.namespace() || row["basis"] != stable_assertion_key(&claim)? {
        return Ok(json!([]));
    }
    let (Some(episode), Some(fact)) = (
        claim.source_episode_id.as_ref().strip_prefix("episode:"),
        claim.source_fact_id.as_ref().strip_prefix("fact:"),
    ) else {
        return Ok(json!([]));
    };
    let vars = json!({
        "public":public,"id_key":key,"projection":id,"basis":row["basis"],"tags":tags,
        "episode_key":episode,"fact_key":fact,"episode":claim.source_episode_id,"fact":claim.source_fact_id,
        "subject":claim.subject_key,"dimension":claim.comparison_key_hash,
        "reason":reason,"attempt":attempt,"version":processing_version,
        "__knowledge_revision_key":format!("claim_withdrawn:{public}"),
        "__knowledge_revision_kind":"claim_withdrawn","__knowledge_revision_record_id":public
    });
    let authorized = |lock: &str| {
        let visible = "(policy_tags IS NONE OR policy_tags IS NULL OR policy_tags = [] OR policy_tags CONTAINSANY $tags)";
        format!("array::len((SELECT VALUE episode_id FROM type::record('episode',$episode_key)
            WHERE episode_id = $episode AND {visible} {lock})) = 1
            AND array::len((SELECT VALUE fact_id FROM type::record('fact',$fact_key)
            WHERE fact_id = $fact AND source_episode = $episode AND {visible} {lock})) = 1
            AND array::len((SELECT VALUE claim_id FROM type::record('claim',$id_key)
            WHERE claim_id = $projection AND source_episode_id = $episode AND source_fact_id = $fact
            AND subject_key = $subject AND comparison_key_hash = $dimension AND {visible} {lock})) = 1
            AND (SELECT VALUE assertion_key FROM agent_assertion_identity WHERE public_id = $public LIMIT 1) = [$basis]
            AND (SELECT VALUE public_id FROM agent_assertion_projection WHERE claim_id = $projection LIMIT 1) = [$public]")
    };
    let revision = super::revisions::revision_transaction_script(
        "CREATE type::record('agent_claim_withdrawal',$public) SET source_episode_id = $episode,
         subject_key = $subject, comparison_key_hash = $dimension, reason = $reason,
         attempt = $attempt, revision = $__knowledge_revision, withdrawn_at = $__recorded_at;
         UPDATE event_projection_job SET status = 'withdrawn', lease_owner = NONE, lease_expires_at = NONE
           WHERE episode_id = $episode AND processing_version = $version AND event_id IS NONE",
        "",
    );
    db.transaction_query(
        &format!("IF {} {{ {revision} }}", authorized("FOR UPDATE")),
        Some(vars.clone()),
    )
    .await?;
    db.query(
        &format!(
            "SELECT VALUE attempt FROM type::record('agent_claim_withdrawal',$public) WHERE {}",
            authorized("")
        ),
        Some(vars),
    )
    .await
}

/// A single immutable projection identified by the public assertion and its
/// verified original source. Only Knowledge constructs this mutation.
pub(crate) struct CorrectionTarget {
    vars: serde_json::Map<String, Value>,
    pub(crate) start: chrono::DateTime<chrono::Utc>,
}

impl CorrectionTarget {
    const LINKS: &str = "SELECT VALUE claim_id FROM agent_assertion_projection WHERE public_id = $__correction_id LIMIT 2";
    const FACT: &str = "SELECT VALUE fact_id FROM type::record('fact', $__prior_fact_key)
        WHERE fact_id = $__prior_fact AND source_episode = $__prior_episode
        AND policy_tags = [] AND t_invalid IS NONE AND t_invalid_ingested IS NONE";
    const SOURCE: &str = "SELECT VALUE content FROM type::record('episode', $__prior_episode_key) WHERE episode_id = $__prior_episode
        AND source_lineage = $__lineage AND policy_tags = [] AND archived_at IS NONE
        AND (status IS NONE OR status = 'active')
        AND array::len((SELECT VALUE public_id FROM agent_source_identity WHERE episode_id = $__prior_episode
                        AND withdrawal_revision IS NOT NONE LIMIT 1)) = 0";

    pub(crate) async fn resolve(
        db: &BoundDbClient,
        public_id: &str,
        lineage: &str,
        content: &str,
        start: Option<chrono::DateTime<chrono::Utc>>,
        replay: Option<&str>,
    ) -> Result<Option<Self>, MemoryError> {
        if lineage.trim().is_empty() || !public_id.starts_with("claim_") {
            return Ok(None);
        }
        let mut vars = serde_json::Map::new();
        vars.insert("__correction_id".into(), Value::from(public_id));
        vars.insert("__lineage".into(), Value::from(lineage));
        let ids = db
            .query(Self::LINKS, Some(Value::Object(vars.clone())))
            .await?;
        let Some([Value::String(id)]) = ids.as_array().map(Vec::as_slice) else {
            return Ok(None);
        };
        let Some(key) = id.strip_prefix("claim:").filter(|k| !k.is_empty()) else {
            return Ok(None);
        };
        vars.insert("__prior_key".into(), Value::from(key));
        vars.insert("__prior_id".into(), Value::from(id.as_str()));
        vars.insert("__prior_receipt".into(), serde_json::json!(replay));
        let support = ACTIVE_SUPPORT.as_str();
        let rows=db.query(&format!("SELECT *, (SELECT VALUE assertion_key FROM agent_assertion_identity WHERE public_id = $__correction_id LIMIT 1)[0] AS basis
             FROM type::record('claim', $__prior_key)
             WHERE claim_id = $__prior_id AND source_lineage = $__lineage AND policy_tags = [] AND known_revision IS NOT NONE
             AND ((closed_revision IS NONE AND t_invalid_ingested IS NONE AND corrected_by IS NONE)
                 OR ($__prior_receipt IS NOT NULL AND corrected_by = $__prior_receipt)) AND {support}"),Some(Value::Object(vars.clone()))).await?;
        let Some(row) = rows.get(0) else {
            return Ok(None);
        };
        let claim: Claim = serde_json::from_value(row.clone())
            .map_err(|_| MemoryError::Storage("invalid correction target".into()))?;
        if row["basis"] != stable_assertion_key(&claim)? || claim.namespace != db.namespace() {
            return Ok(None);
        }
        let Some(valid_from) = claim.valid_from else {
            return Ok(None);
        };
        if start.is_some_and(|t| t != valid_from) || claim.valid_to.is_some() {
            return Ok(None);
        }
        let (Some(episode), Some(fact)) = (
            claim.source_episode_id.as_ref().strip_prefix("episode:"),
            claim.source_fact_id.as_ref().strip_prefix("fact:"),
        ) else {
            return Ok(None);
        };
        vars.insert("__prior_episode_key".into(), Value::from(episode));
        vars.insert("__prior_fact_key".into(), Value::from(fact));
        vars.insert(
            "__prior_fact".into(),
            serde_json::json!(claim.source_fact_id),
        );
        vars.insert(
            "__prior_episode".into(),
            serde_json::json!(claim.source_episode_id),
        );
        vars.insert("__prior_revision".into(), row["known_revision"].clone());
        vars.insert("__prior_basis".into(), row["basis"].clone());
        let originals = db
            .query(
                &format!("{} AND array::len(({})) = 1", Self::SOURCE, Self::FACT),
                Some(Value::Object(vars.clone())),
            )
            .await?;
        let Some(original) = originals.get(0).and_then(Value::as_str) else {
            return Ok(None);
        };
        if !super::api::matches_correction_slot(&claim, original, content) {
            return Ok(None);
        }
        vars.insert("__prior_text".into(), Value::from(original));
        Ok(Some(Self {
            vars,
            start: valid_from,
        }))
    }

    pub(crate) fn bind(
        self,
        bindings: &mut serde_json::Map<String, Value>,
        revision: &mut super::revisions::KnowledgeRevisionMetadata,
    ) -> String {
        bindings.extend(self.vars);
        revision.affected_record_ids_sql = "[$__knowledge_revision_record_id, $__prior_id]".into();
        let support = ACTIVE_SUPPORT.as_str();
        format!("LET $__links = ({}); LET $__originals = ({} FOR UPDATE); LET $__facts = ({} FOR UPDATE);
             IF $__facts != [$__prior_fact] OR $__links != [$__prior_id] OR $__originals != [$__prior_text]
                OR (SELECT VALUE assertion_key FROM agent_assertion_identity WHERE public_id = $__correction_id LIMIT 1) != [$__prior_basis]
                {{ THROW 'correction target unavailable'; }};
             LET $__corrected = UPDATE type::record('claim', $__prior_key)
               SET corrected_by = $__agent_public_id, closed_revision = $__knowledge_revision, t_invalid_ingested = $__recorded_at
               WHERE claim_id = $__prior_id AND known_revision = $__prior_revision AND source_episode_id = $__prior_episode
                 AND source_lineage = $__lineage AND policy_tags = [] AND closed_revision IS NONE AND t_invalid_ingested IS NONE AND corrected_by IS NONE AND {support} RETURN claim_id;
             IF array::len($__corrected) != 1 {{ THROW 'correction target unavailable'; }};",Self::LINKS,Self::SOURCE,Self::FACT)
    }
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

    const IDENTITY_SQL: &str = "\
            FOR $mapping IN $__assertion_mappings { LET $__assertion_claim = SELECT VALUE claim_id FROM type::record('claim', $mapping.record_key); \
            IF array::len($__assertion_claim) != 1 OR $__assertion_claim[0] != $mapping.claim_id { THROW 'claim projection is unavailable'; }; \
            LET $__assertion_matches = SELECT VALUE public_id FROM agent_assertion_identity WHERE assertion_key = $mapping.key LIMIT 1; \
            IF array::len($__assertion_matches) = 0 { \
                CREATE agent_assertion_identity SET public_id = $mapping.new_id, assertion_key = $mapping.key; \
            }; \
            LET $__assertion_identity = SELECT VALUE public_id FROM agent_assertion_identity WHERE assertion_key = $mapping.key LIMIT 1; \
            IF array::len($__assertion_identity) != 1 { THROW 'assertion identity is unavailable'; }; \
            LET $__assertion_link = SELECT VALUE public_id FROM agent_assertion_projection WHERE claim_id = $mapping.claim_id LIMIT 1; \
            IF array::len($__assertion_link) = 0 { \
                CREATE agent_assertion_projection SET claim_id = $mapping.claim_id, public_id = $__assertion_identity[0]; \
            } ELSE { \
                IF $__assertion_link[0] != $__assertion_identity[0] { THROW 'claim projection identity conflict'; }; \
            }; };";

    fn assertion_mapping(claim_id: &str, key: &str) -> Result<Value, MemoryError> {
        let record_key = claim_id
            .strip_prefix("claim:")
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                MemoryError::Storage("claim projection has an invalid record id".into())
            })?;
        Ok(serde_json::json!({
            "key":key, "claim_id":claim_id, "record_key":record_key,
            "new_id":format!("claim_{}", uuid::Uuid::new_v4().simple())
        }))
    }

    pub(crate) async fn map_existing_assertions(&self, journal: bool) -> Result<(), MemoryError> {
        let mut after = None::<String>;
        loop {
            let sql = if after.is_some() {
                "SELECT *, record::id(id) AS record_key FROM claim WHERE id > type::record('claim', $after) ORDER BY id LIMIT 128"
            } else {
                "SELECT *, record::id(id) AS record_key FROM claim ORDER BY id LIMIT 128"
            };
            let page = self
                .db
                .query(sql, Some(serde_json::json!({"after":after})))
                .await?;
            let Value::Array(rows) = page else {
                return Err(MemoryError::Storage("invalid claim page".into()));
            };
            if rows.is_empty() {
                return Ok(());
            }
            let mut mappings = Vec::with_capacity(rows.len());
            for mut row in rows {
                let Value::String(key) = row["record_key"].take() else {
                    return Err(MemoryError::Storage("unsupported claim key".into()));
                };
                let claim: Claim = serde_json::from_value(row)
                    .map_err(|_| MemoryError::Storage("invalid historical claim".into()))?;
                if key.is_empty() || claim.claim_id.as_ref() != format!("claim:{key}") {
                    return Err(MemoryError::Storage("claim identity mismatch".into()));
                }
                mappings.push(Self::assertion_mapping(
                    claim.claim_id.as_ref(),
                    &stable_assertion_key(&claim)?,
                )?);
                after = Some(key);
            }
            self.db
                .commit_mapping_page(
                    journal,
                    "claim",
                    after.as_deref(),
                    Self::IDENTITY_SQL,
                    serde_json::json!({"__assertion_mappings":mappings}),
                )
                .await?;
        }
    }

    /// Keep a projection and its stable public identity in the same commit.
    async fn persist_claim(&self, claim: &Claim) -> Result<(), MemoryError> {
        let key = stable_assertion_key(claim)?;
        let claim_id = claim.claim_id.as_ref();
        let content = Self::serialize(claim)?;
        let (mutation, mut vars, _) = crate::knowledge::revisions::prepare_create(
            claim_id,
            content,
            crate::knowledge::queries::CLAIM_TEMPORAL_FIELDS,
            crate::knowledge::revisions::KnowledgeRevisionKind::Claim,
        )?;
        let bindings = vars.as_object_mut().ok_or_else(|| {
            MemoryError::Storage("claim projection bindings are not an object".into())
        })?;
        bindings.insert(
            "__assertion_mappings".into(),
            Value::Array(vec![Self::assertion_mapping(claim_id, &key)?]),
        );

        if self.claim_matches_existing(claim_id, &key).await? {
            return self
                .db
                .transaction_query(Self::IDENTITY_SQL, Some(vars))
                .await;
        }

        let revision_sql = crate::knowledge::revisions::revision_transaction_script(&mutation, "");
        let script = format!("{revision_sql}; {}", Self::IDENTITY_SQL);
        match self.db.transaction_query(&script, Some(vars.clone())).await {
            Ok(()) => Ok(()),
            Err(error) if is_already_exists_error(&error) => {
                if self.claim_matches_existing(claim_id, &key).await? {
                    self.db
                        .transaction_query(Self::IDENTITY_SQL, Some(vars))
                        .await
                } else {
                    Err(error)
                }
            }
            Err(error) => Err(error),
        }
    }

    async fn claim_matches_existing(&self, claim_id: &str, key: &str) -> Result<bool, MemoryError> {
        let Some(value) = self.db.select_one(claim_id).await? else {
            return Ok(false);
        };
        let existing: Claim = serde_json::from_value(value).map_err(|error| {
            MemoryError::Storage(format!("existing claim deserialization: {error}"))
        })?;
        if existing.claim_id.as_ref() != claim_id || stable_assertion_key(&existing)? != key {
            return Err(MemoryError::Conflict(
                "claim projection identity conflict".into(),
            ));
        }
        Ok(true)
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

    async fn select_temporal_claims_by_facts(
        &self,
        fact_ids: &[FactId],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<Claim>, MemoryError> {
        if fact_ids.is_empty() || limit == 0 {
            return Ok(vec![]);
        }
        let ids = fact_ids.iter().map(ToString::to_string).collect::<Vec<_>>();
        let transaction_visibility = if known_revision.is_some() {
            REVISION_VISIBLE_CLAIM.clone()
        } else {
            "(t_ingested IS NONE OR t_ingested IS NULL OR t_ingested <= type::datetime($cutoff)) \
             AND (t_invalid_ingested IS NONE OR t_invalid_ingested IS NULL OR t_invalid_ingested > type::datetime($cutoff))".to_string()
        };
        let support = ACTIVE_SUPPORT.as_str();
        let readable_claim = READABLE_CLAIM.as_str();
        let sql = format!(
            "SELECT * FROM claim WHERE source_fact_id IN $fact_ids \
             AND {support} AND ({transaction_visibility}) \
             AND {CLAIM_VALID_AT} AND {readable_claim} \
             ORDER BY source_fact_id ASC, claim_id ASC LIMIT $limit"
        );
        let result = self
            .db
            .query(
                &sql,
                Some(serde_json::json!({
                    "fact_ids": ids,
                    "cutoff": cutoff,
                    "known_revision": known_revision.map(|r|r.number),
                    "include_unversioned":known_revision.is_some_and(|r|r.include_unversioned),
                    "allowed_tags": allowed_tags,
                    "limit": limit,
                })),
            )
            .await?;
        Self::deserialize_vec(result)
            .into_iter()
            .map(|value| {
                serde_json::from_value(value)
                    .map_err(|error| MemoryError::Storage(format!("claim deser: {error}")))
            })
            .collect()
    }

    async fn select_temporal_claims_by_ids(
        &self,
        claim_ids: &[String],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<RelationClaim>, MemoryError> {
        if claim_ids.is_empty() || limit == 0 {
            return Ok(vec![]);
        }
        let transaction_visibility = if known_revision.is_some() {
            REVISION_VISIBLE_CLAIM.clone()
        } else {
            "(t_ingested IS NONE OR t_ingested IS NULL OR t_ingested <= type::datetime($cutoff)) \
             AND (t_invalid_ingested IS NONE OR t_invalid_ingested IS NULL OR t_invalid_ingested > type::datetime($cutoff))".to_string()
        };
        let support = ACTIVE_SUPPORT.as_str();
        let readable_claim = READABLE_CLAIM.as_str();
        let sql = format!(
            "SELECT *, array::len((SELECT VALUE public_id FROM agent_source_identity
                WHERE episode_id = $parent.source_episode_id AND array::len((SELECT VALUE source_id
                    FROM agent_source_dependency WHERE source_id = $parent.public_id LIMIT 1)) > 0 LIMIT 1)) > 0 AS derived
             FROM claim WHERE claim_id IN $claim_ids \
             AND {support} AND ({transaction_visibility}) \
             AND {CLAIM_VALID_AT} AND {readable_claim} \
             ORDER BY claim_id ASC LIMIT $limit"
        );
        let result = self
            .db
            .query(
                &sql,
                Some(serde_json::json!({
                    "claim_ids": claim_ids,
                    "cutoff": cutoff,
                    "known_revision": known_revision.map(|r|r.number),
                    "include_unversioned":known_revision.is_some_and(|r|r.include_unversioned),
                    "allowed_tags": allowed_tags,
                    "limit": limit,
                })),
            )
            .await?;
        Self::deserialize_vec(result)
            .into_iter()
            .map(|value| {
                serde_json::from_value(value)
                    .map_err(|error| MemoryError::Storage(format!("claim deser: {error}")))
            })
            .collect()
    }

    async fn select_temporal_relations_by_claim_ids(
        &self,
        claim_ids: &[String],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<ClaimRelation>, MemoryError> {
        if claim_ids.is_empty() || limit == 0 {
            return Ok(vec![]);
        }
        let transaction_visibility = if known_revision.is_some() {
            let facts = revision_visible_fact_ids();
            format!(
                "{PROJECTION_AT_REVISION} \
                 AND (closed_revision IS NONE OR closed_revision > $known_revision \
                      OR (left_fact_id IN ({facts}) \
                          AND right_fact_id IN ({facts})))"
            )
        } else {
            "(t_ingested IS NONE OR t_ingested IS NULL OR t_ingested <= type::datetime($cutoff)) \
             AND (t_invalid_ingested IS NONE OR t_invalid_ingested IS NULL OR t_invalid_ingested > type::datetime($cutoff))".to_string()
        };
        let active = if known_revision.is_some() {
            "corrected_by IS NONE OR closed_revision > $known_revision"
        } else {
            "corrected_by IS NONE OR t_invalid_ingested > type::datetime($cutoff)"
        };
        let readable_claim = READABLE_CLAIM.as_str();
        let endpoints = eligible_relation(&format!("({active}) AND {readable_claim}"));
        // A scheduled successor may already be known. Exclude its relation before
        // LIMIT until the change takes effect. An absent counterpart alone is
        // insufficient evidence of a future change (it might be restricted).
        let sql = format!(
            "SELECT * FROM claim_relation \
             WHERE (left_claim_id IN $claim_ids OR right_claim_id IN $claim_ids) \
             AND ({transaction_visibility}) AND {READABLE_TAGS} AND {endpoints} \
             AND (outcome != 'supersession' OR successor_claim_id IS NONE \
                  OR array::len((SELECT VALUE claim_id FROM type::record('claim', string::slice($parent.successor_claim_id, 6)) \
                       WHERE claim_id = $parent.successor_claim_id AND valid_from > type::datetime($cutoff))) = 0) \
             ORDER BY claim_relation_id ASC LIMIT $limit"
        );
        let result = self
            .db
            .query(
                &sql,
                Some(serde_json::json!({
                    "claim_ids": claim_ids,
                    "cutoff": cutoff,
                    "known_revision": known_revision.map(|r|r.number),
                    "include_unversioned":known_revision.is_some_and(|r|r.include_unversioned),
                    "allowed_tags": allowed_tags,
                    "limit": limit,
                })),
            )
            .await?;
        Self::deserialize_vec(result)
            .into_iter()
            .map(|value| {
                serde_json::from_value(value)
                    .map_err(|error| MemoryError::Storage(format!("relation deser: {error}")))
            })
            .collect()
    }

    async fn select_temporal_facts_by_ids(
        &self,
        fact_ids: &[String],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<TemporalCounterpartFact>, MemoryError> {
        if fact_ids.is_empty() || limit == 0 {
            return Ok(vec![]);
        }
        let sql = if known_revision.is_some() {
            format!(
                "SELECT fact_id, policy_tags FROM fact WHERE fact_id IN $fact_ids AND {READABLE_TAGS} \
             AND {FACT_AT_REVISION}
             ORDER BY fact_id ASC LIMIT $limit"
            )
        } else {
            let visibility = crate::shared::temporal::visibility_clause("$cutoff");
            format!(
                "SELECT fact_id, policy_tags FROM fact WHERE fact_id IN $fact_ids AND {READABLE_TAGS} AND {visibility} ORDER BY fact_id ASC LIMIT $limit"
            )
        };
        let result = self
            .db
            .query(
                &sql,
                Some(serde_json::json!({
                    "fact_ids": fact_ids,
                    "cutoff": cutoff,
                    "known_revision": known_revision.map(|r|r.number),
                    "include_unversioned":known_revision.is_some_and(|r|r.include_unversioned),
                    "allowed_tags": allowed_tags,
                    "limit": limit,
                })),
            )
            .await?;
        Self::deserialize_vec(result)
            .into_iter()
            .map(|value| {
                serde_json::from_value(value).map_err(|error| {
                    MemoryError::Storage(format!("counterpart metadata deser: {error}"))
                })
            })
            .collect()
    }
}

#[async_trait]
impl TemporalRelationReadStore for SurrealClaimStore {
    async fn claims_by_facts_at(
        &self,
        fact_ids: &[FactId],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<Claim>, MemoryError> {
        self.select_temporal_claims_by_facts(fact_ids, cutoff, known_revision, allowed_tags, limit)
            .await
    }

    async fn claims_by_ids_at(
        &self,
        claim_ids: &[String],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<RelationClaim>, MemoryError> {
        self.select_temporal_claims_by_ids(claim_ids, cutoff, known_revision, allowed_tags, limit)
            .await
    }

    async fn relations_by_claim_ids_at(
        &self,
        claim_ids: &[String],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<ClaimRelation>, MemoryError> {
        self.select_temporal_relations_by_claim_ids(
            claim_ids,
            cutoff,
            known_revision,
            allowed_tags,
            limit,
        )
        .await
    }

    async fn facts_by_ids_at(
        &self,
        fact_ids: &[String],
        cutoff: &str,
        known_revision: Option<ReadRevision>,
        allowed_tags: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<TemporalCounterpartFact>, MemoryError> {
        self.select_temporal_facts_by_ids(fact_ids, cutoff, known_revision, allowed_tags, limit)
            .await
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
mod tests {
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
        let leased =
            serde_json::from_value::<Vec<serde_json::Value>>(leased_count).unwrap_or_default();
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

    #[test]
    fn assertion_identity_survives_reprojection_with_another_extractor() {
        let original = fact_claim("one", "fact:one", "episode:one");
        let mut rebuilt = original.clone();
        rebuilt.claim_id = crate::models::ClaimId::from_raw("claim:rebuilt".to_string());
        rebuilt.extractor_fingerprint =
            crate::models::claim::ExtractorFingerprint::compute(2, "new-extractor");
        rebuilt.derivation.extractor_fingerprint = rebuilt.extractor_fingerprint.clone();
        rebuilt.t_ingested += chrono::Duration::seconds(1);

        assert_eq!(
            stable_assertion_key(&original).unwrap(),
            stable_assertion_key(&rebuilt).unwrap()
        );
    }

    #[test]
    fn assertion_identity_v1_encoding_remains_compatible() {
        let mut claim = fact_claim("one", "fact:one", "episode:one");
        claim.observed_at = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
            .expect("fixed time")
            .to_utc();
        assert_eq!(
            stable_assertion_key(&claim).unwrap(),
            "v1:a8a231893db3d113f1b7b4f208cd0548de96ce1c3fcbd644dfcaa80eb7301905"
        );
    }

    #[test]
    fn assertion_identity_does_not_merge_different_subjects_from_one_fact() {
        let original = fact_claim("one", "fact:one", "episode:one");
        let mut other = original.clone();
        other.subject_key = "entity:other".to_string();

        assert_ne!(
            stable_assertion_key(&original).unwrap(),
            stable_assertion_key(&other).unwrap()
        );
    }

    // Integration: this exercises the actual claim writer and isolated SurrealDB.
    // Embedded integration. Project the same budget with a different extractor
    // and a different fact id after withdrawal, retaining the original episode.
    #[tokio::test]
    async fn withdrawn_budget_stays_hidden_across_rebuild_without_erasing_location_or_witness() {
        use crate::memory::api::{RetractOutcome, WithdrawalStore};
        let db = Arc::new(
            crate::storage::SurrealDbClient::connect_in_memory("withdrawal", "org", "error")
                .await
                .expect("open"),
        );
        db.apply_migrations("org").await.expect("migrate");
        let store = SurrealClaimStore::new(db.clone(), "org");
        let episodes = crate::storage::EpisodeStoreClient::new(db, "org");
        store.db.query("CREATE episode:report SET episode_id='episode:report', source_type='document', source_id='report', content='budget and location', t_ingested=time::now(), policy_tags=[]",None).await.expect("episode");
        seed_fact(
            &store,
            &test_fact(
                "fact:report",
                "episode:report",
                "budget and location",
                chrono::DateTime::UNIX_EPOCH,
                &[],
            ),
        )
        .await;
        let budget = fact_claim("budget", "fact:report", "episode:report");
        seed_claims(&store, vec![budget.clone()]).await;
        let ids = store
            .db
            .query("SELECT VALUE public_id FROM agent_assertion_identity", None)
            .await
            .expect("public id");
        let public = ids[0].as_str().expect("public id");
        let mut witness = budget.clone();
        witness.claim_id = crate::models::ClaimId::from_raw("claim:witness".into());
        witness.source_fact_id = FactId::from("fact:witness");
        witness.derivation.source_fact_id = witness.source_fact_id.clone();
        witness.source_episode_id = EpisodeId::from("episode:witness");
        witness.derivation.source_episode_id = witness.source_episode_id.clone();
        seed_claims(
            &store,
            vec![
                fact_claim("location", "fact:report", "episode:report"),
                witness,
            ],
        )
        .await;
        // A worker has already computed both projections from the old input.
        let mut rebuilt = budget.clone();
        rebuilt.claim_id = crate::models::ClaimId::from_raw("claim:rebuilt".into());
        rebuilt.extractor_fingerprint =
            crate::models::claim::ExtractorFingerprint::compute(2, "rebuild");
        rebuilt.derivation.extractor_fingerprint = rebuilt.extractor_fingerprint.clone();
        let mut split = rebuilt.clone();
        split.claim_id = crate::models::ClaimId::from_raw("claim:split".into());
        split.source_fact_id = FactId::from("fact:split");
        split.derivation.source_fact_id = split.source_fact_id.clone();
        assert_eq!(
            episodes
                .withdraw(public, "wrong amount", &[])
                .await
                .expect("withdraw"),
            RetractOutcome::Retracted
        );
        // The extractor changed how it identifies the same subject. A new
        // slot alone cannot authorize an ambiguous rematch after withdrawal.
        let mut renamed = rebuilt.clone();
        renamed.claim_id = crate::models::ClaimId::from_raw("claim:renamed".into());
        renamed.subject_key = "entity:budget-v2".into();
        renamed.subject.subject_key = renamed.subject_key.clone();
        renamed.slot_fingerprint = "test:renamed".into();
        seed_claims(&store, vec![rebuilt, split, renamed]).await;
        let audit = store.db.query(
            "SELECT VALUE claim_id FROM claim WHERE claim_id IN ['claim:budget','claim:rebuilt','claim:renamed','claim:split'] ORDER BY claim_id",
            None,
        ).await.expect("audit");
        assert_eq!(
            audit,
            serde_json::json!([
                "claim:budget",
                "claim:rebuilt",
                "claim:renamed",
                "claim:split"
            ])
        );
        let facts = [
            FactId::from("fact:report"),
            FactId::from("fact:witness"),
            FactId::from("fact:split"),
        ];
        let visible = store
            .select_claims_for_facts(ClaimsForFactsQuery { fact_ids: &facts })
            .await
            .expect("active");
        let mut ids = visible
            .iter()
            .map(|c| c.claim_id.as_ref())
            .collect::<Vec<_>>();
        ids.sort();
        assert_eq!(ids, ["claim:location", "claim:witness"]);
        let past = store
            .claims_by_facts_at(
                &facts,
                "2030-01-01T00:00:00Z",
                Some(crate::knowledge::api::ReadRevision::exact(1)),
                None,
                10,
            )
            .await
            .expect("snapshot");
        assert!(
            past.is_empty(),
            "old snapshot must enforce the current withdrawal"
        );
        assert_eq!(
            episodes
                .withdraw(public, "retry", &[])
                .await
                .expect("replay"),
            RetractOutcome::AlreadyRetracted
        );
    }

    #[tokio::test]
    async fn rebuilt_claims_keep_one_public_identity_and_both_projection_links() {
        let store = embedded_claim_store().await;
        let original = fact_claim("one", "fact:one", "episode:one");
        let mut rebuilt = original.clone();
        rebuilt.claim_id = crate::models::ClaimId::from_raw("claim:rebuilt".to_string());
        rebuilt.extractor_fingerprint =
            crate::models::claim::ExtractorFingerprint::compute(2, "new-extractor");
        rebuilt.derivation.extractor_fingerprint = rebuilt.extractor_fingerprint.clone();
        rebuilt.t_ingested += chrono::Duration::seconds(1);

        seed_claims(&store, vec![original, rebuilt]).await;

        let identities = store
            .db
            .query("SELECT public_id FROM agent_assertion_identity", None)
            .await
            .expect("identities");
        let links = store
            .db
            .query(
                "SELECT claim_id, public_id FROM agent_assertion_projection ORDER BY claim_id",
                None,
            )
            .await
            .expect("projection links");
        let identities = identities.as_array().expect("identity rows");
        let links = links.as_array().expect("projection rows");
        assert_eq!(identities.len(), 1);
        assert_eq!(links.len(), 2);
        let public_id = identities[0]["public_id"].as_str().expect("public id");
        assert!(public_id.starts_with("claim_"));
        assert!(!public_id.contains(':'));
        assert_eq!(links[0]["public_id"], identities[0]["public_id"]);
        assert_eq!(links[1]["public_id"], identities[0]["public_id"]);
        assert_ne!(links[0]["claim_id"], links[1]["claim_id"]);
    }

    // Integration: the projection and its public identity persist across a SurrealKV reopen.
    #[tokio::test]
    async fn rebuilt_claim_keeps_public_identity_after_surreal_kv_restart() {
        async fn open(path: &std::path::Path) -> Arc<crate::storage::SurrealDbClient> {
            let raw = surrealdb::Surreal::new::<surrealdb::engine::local::SurrealKv>(
                path.to_string_lossy().to_string(),
            )
            .await
            .expect("open isolated SurrealKV");
            raw.use_ns("org")
                .use_db("memory")
                .await
                .expect("bind database");
            let db = Arc::new(crate::storage::SurrealDbClient::from_prebound(
                raw, "org", "error",
            ));
            db.apply_migrations("org").await.expect("apply migrations");
            db
        }

        let directory = tempfile::tempdir().expect("temporary database");
        let db = open(directory.path()).await;
        let store = SurrealClaimStore::new(db.clone(), "org");
        let original = fact_claim("one", "fact:one", "episode:one");
        seed_claims(&store, vec![original.clone()]).await;
        let identity_before = store
            .db
            .query("SELECT VALUE public_id FROM agent_assertion_identity", None)
            .await
            .expect("read original identity");
        assert_eq!(identity_before.as_array().expect("identity rows").len(), 1);
        drop(store);
        db.shutdown().await.expect("close first database");
        drop(db);

        let db = open(directory.path()).await;
        let store = SurrealClaimStore::new(db.clone(), "org");
        let mut rebuilt = original;
        rebuilt.claim_id = crate::models::ClaimId::from_raw("claim:rebuilt".to_string());
        rebuilt.extractor_fingerprint =
            crate::models::claim::ExtractorFingerprint::compute(2, "new-extractor");
        rebuilt.derivation.extractor_fingerprint = rebuilt.extractor_fingerprint.clone();
        seed_claims(&store, vec![rebuilt]).await;
        let identity_after = store
            .db
            .query("SELECT VALUE public_id FROM agent_assertion_identity", None)
            .await
            .expect("read identity after restart");
        let links = store
            .db
            .query(
                "SELECT public_id FROM agent_assertion_projection ORDER BY claim_id",
                None,
            )
            .await
            .expect("read projection links after restart");
        assert_eq!(identity_after, identity_before);
        let links = links.as_array().expect("projection rows");
        assert_eq!(links.len(), 2);
        assert_eq!(links[0]["public_id"], identity_before[0]);
        assert_eq!(links[1]["public_id"], identity_before[0]);
        drop(store);
        db.shutdown().await.expect("close reopened database");
    }

    // Integration: independent clients observe absent projections before racing to commit.
    #[tokio::test]
    async fn concurrent_reprojections_converge_on_one_assertion_identity() {
        use surrealdb::engine::local::Mem;
        let root = surrealdb::Surreal::new::<Mem>(())
            .await
            .expect("shared engine");
        let left = root.clone();
        left.use_ns("org")
            .use_db("memory")
            .await
            .expect("bind left");
        let right = root.clone();
        right
            .use_ns("org")
            .use_db("memory")
            .await
            .expect("bind right");
        let left = Arc::new(crate::storage::SurrealDbClient::from_prebound_mem(
            left, "org", "error",
        ));
        let right = Arc::new(crate::storage::SurrealDbClient::from_prebound_mem(
            right, "org", "error",
        ));
        left.apply_migrations("org").await.expect("migrate");
        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let wrapped = |inner: Arc<dyn DbClient>| -> Arc<dyn DbClient> {
            Arc::new(QueryCountingDbClient {
                inner,
                query_count: Arc::new(AtomicUsize::new(0)),
                absent_claim_barrier: Some(barrier.clone()),
            })
        };
        let first = SurrealClaimStore::new(wrapped(left), "org");
        let second = SurrealClaimStore::new(wrapped(right), "org");
        let original = fact_claim("one", "fact:one", "episode:one");
        let mut rebuilt = original.clone();
        rebuilt.claim_id = crate::models::ClaimId::from_raw("claim:rebuilt".to_string());
        rebuilt.extractor_fingerprint =
            crate::models::claim::ExtractorFingerprint::compute(2, "new-extractor");
        rebuilt.derivation.extractor_fingerprint = rebuilt.extractor_fingerprint.clone();

        let (first_result, second_result) =
            tokio::time::timeout(std::time::Duration::from_secs(10), async {
                tokio::join!(
                    first.persist_projection(PersistProjectionRequest {
                        claims: vec![original],
                        jobs: vec![]
                    }),
                    second.persist_projection(PersistProjectionRequest {
                        claims: vec![rebuilt],
                        jobs: vec![]
                    }),
                )
            })
            .await
            .expect("concurrent writes finish");
        first_result.expect("first projection");
        second_result.expect("second projection");
        let identities = first
            .db
            .query("SELECT public_id FROM agent_assertion_identity", None)
            .await
            .expect("identities");
        let links = first
            .db
            .query("SELECT public_id FROM agent_assertion_projection", None)
            .await
            .expect("links");
        assert_eq!(identities.as_array().expect("identity rows").len(), 1);
        let links = links.as_array().expect("link rows");
        assert_eq!(links.len(), 2);
        assert_eq!(links[0]["public_id"], links[1]["public_id"]);
    }

    // Integration: equal assertions from independent source facts remain separate evidence.
    #[tokio::test]
    async fn independent_sources_keep_distinct_assertion_identities() {
        let store = embedded_claim_store().await;
        let original = fact_claim("one", "fact:one", "episode:one");
        let mut independent = original.clone();
        independent.claim_id = crate::models::ClaimId::from_raw("claim:two".to_string());
        independent.source_fact_id = FactId::from("fact:two");
        independent.source_episode_id = EpisodeId::from("episode:two");
        independent.derivation.source_fact_id = independent.source_fact_id.clone();
        independent.derivation.source_episode_id = independent.source_episode_id.clone();

        seed_claims(&store, vec![original, independent]).await;

        let identities = store
            .db
            .query("SELECT public_id FROM agent_assertion_identity", None)
            .await
            .expect("identities");
        assert_eq!(identities.as_array().expect("identity rows").len(), 2);
    }

    #[tokio::test]
    async fn assertion_lineage_refuses_inconsistent_historical_derivation() {
        let store = embedded_claim_store().await;
        let mut claim = fact_claim("old", "fact:one", "episode:one");
        claim.derivation.source_fact_id = FactId::from("fact:other");
        store
            .db
            .create(
                "claim:old",
                SurrealClaimStore::serialize(&claim).unwrap(),
                crate::knowledge::queries::CLAIM_TEMPORAL_FIELDS,
            )
            .await
            .unwrap();
        assert!(
            crate::storage::map_identity_pages(&store.db, false)
                .await
                .is_err()
        );
        assert_eq!(
            store
                .db
                .query("SELECT * FROM agent_assertion_projection", None)
                .await
                .unwrap(),
            serde_json::json!([])
        );
    }

    #[tokio::test]
    async fn assertion_lineage_split_keeps_original_link_and_separates_new_facts() {
        let store = embedded_claim_store().await;
        let original = fact_claim("old", "fact:whole", "episode:one");
        seed_claims(&store, vec![original.clone()]).await;
        let links = || async {
            store
                .db
                .query(
                    "SELECT claim_id, public_id FROM agent_assertion_projection ORDER BY claim_id",
                    None,
                )
                .await
                .unwrap()
        };
        let before = links().await;
        let split = |suffix: &str| {
            let mut child = original.clone();
            child.claim_id = crate::models::ClaimId::from_raw(format!("claim:part-{suffix}"));
            child.source_fact_id = FactId::from(format!("fact:part-{suffix}").as_str());
            child.derivation.source_fact_id = child.source_fact_id.clone();
            child
        };
        seed_claims(&store, vec![split("a"), split("b")]).await;
        let after = links().await;
        let rows = after.as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0], before[0]);
        assert_eq!(
            rows.iter()
                .map(|r| r["public_id"].as_str().unwrap())
                .collect::<std::collections::HashSet<_>>()
                .len(),
            3
        );
    }

    // Integration: a projection ID collision must not transfer an identity.
    #[tokio::test]
    async fn colliding_claim_id_cannot_be_attached_to_a_different_assertion() {
        let store = embedded_claim_store().await;
        let original = fact_claim("one", "fact:one", "episode:one");
        let mut conflicting = original.clone();
        conflicting.subject_key = "entity:other".to_string();
        seed_claims(&store, vec![original]).await;

        let result = store
            .persist_projection(PersistProjectionRequest {
                claims: vec![conflicting],
                jobs: vec![],
            })
            .await;

        assert!(result.is_err());
        let identities = store
            .db
            .query("SELECT public_id FROM agent_assertion_identity", None)
            .await
            .expect("identities");
        assert_eq!(identities.as_array().expect("identity rows").len(), 1);
    }

    // Integration: a corrupted claim-id field must not be linked as another record.
    #[tokio::test]
    async fn mismatched_stored_claim_id_refuses_identity_replay() {
        let store = embedded_claim_store().await;
        let claim = fact_claim("one", "fact:one", "episode:one");
        seed_claims(&store, vec![claim.clone()]).await;
        store
            .db
            .query("UPDATE claim:one SET claim_id = 'claim:other'", None)
            .await
            .expect("corrupt fixture");

        let result = store
            .persist_projection(PersistProjectionRequest {
                claims: vec![claim],
                jobs: vec![],
            })
            .await;

        assert!(result.is_err());
    }

    // Integration: historical mapping must preserve source bytes, unknown history and old links.
    #[tokio::test]
    async fn offline_identity_mapping_replays_without_rewriting_history() {
        let store = embedded_claim_store().await;
        store.db.query("CREATE episode:⟨old-one⟩ SET episode_id='episode:old-one', source_type='document', source_id='legacy', content='  café ', t_ingested=time::now(), policy_tags=['private']",None).await.expect("legacy episode");
        let claim = fact_claim("old-one", "fact:one", "episode:old-one");
        store
            .db
            .create(
                "claim:old-one",
                SurrealClaimStore::serialize(&claim).unwrap(),
                crate::knowledge::queries::CLAIM_TEMPORAL_FIELDS,
            )
            .await
            .unwrap();
        let before = store
            .db
            .select_one("episode:old-one")
            .await
            .unwrap()
            .unwrap();
        let snapshot = || async {
            store.db.query("RETURN [(SELECT VALUE public_id FROM agent_source_identity), (SELECT VALUE public_id FROM agent_assertion_projection)]", None).await.unwrap()
        };
        store.db.query("DEFINE TABLE agent_upgrade_journal SCHEMALESS; CREATE agent_upgrade_journal:primary SET phase='schema'",None).await.unwrap();
        crate::storage::map_identity_pages(&store.db, true)
            .await
            .unwrap();
        let ids = snapshot().await;
        assert!(ids[0][0].as_str().unwrap().starts_with("src_v1_"));
        assert!(ids[1][0].as_str().unwrap().starts_with("claim_"));
        crate::storage::map_identity_pages(&store.db, true)
            .await
            .unwrap();
        let progress = store
            .db
            .select_one("agent_upgrade_journal:primary")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(progress["phase"], "claim");
        assert_eq!(progress["last_key"], "old-one");
        assert_eq!(snapshot().await, ids);
        assert_eq!(
            store
                .db
                .select_one("episode:old-one")
                .await
                .unwrap()
                .unwrap(),
            before
        );
        assert_eq!(
            store
                .db
                .query("SELECT * FROM knowledge_revision", None)
                .await
                .unwrap(),
            serde_json::json!([])
        );
    }

    #[tokio::test]
    async fn offline_identity_mapping_resumes_after_second_page_failure() {
        let store = embedded_claim_store().await;
        let ids = (0..129)
            .map(|id| format!("old-{id:03}"))
            .collect::<Vec<_>>();
        store.db.query("FOR $key IN $keys {
            CREATE type::record('episode', $key) SET episode_id='episode:' + $key,
            source_type='document', source_id=$key, content='same', t_ingested=time::now(), policy_tags=[];
        }",Some(serde_json::json!({"keys":ids}))).await.unwrap();
        store.db.query("DEFINE FIELD OVERWRITE episode_id ON agent_source_identity TYPE string ASSERT $value != 'episode:old-128'",None).await.unwrap();
        assert!(
            crate::storage::map_identity_pages(&store.db, false)
                .await
                .is_err()
        );
        let snapshot = || async {
            store
                .db
                .query(
                    "SELECT episode_id, public_id FROM agent_source_identity ORDER BY episode_id",
                    None,
                )
                .await
                .unwrap()
        };
        let first = snapshot().await;
        assert_eq!(first.as_array().unwrap().len(), 128);
        store
            .db
            .query(
                "DEFINE FIELD OVERWRITE episode_id ON agent_source_identity TYPE string",
                None,
            )
            .await
            .unwrap();
        crate::storage::map_identity_pages(&store.db, false)
            .await
            .unwrap();
        let all = snapshot().await;
        let rows = all.as_array().unwrap();
        assert_eq!(rows.len(), 129);
        assert_eq!(&rows[..128], first.as_array().unwrap());
        assert_eq!(rows[128]["episode_id"], "episode:old-128");
    }

    #[tokio::test]
    async fn offline_identity_mapping_rejects_misdirected_episode() {
        let store = embedded_claim_store().await;
        store.db.query("CREATE episode:one SET episode_id='episode:other', source_type='document', source_id='legacy', content='private', t_ingested=time::now(), policy_tags=[]",None).await.unwrap();
        assert!(
            crate::storage::map_identity_pages(&store.db, false)
                .await
                .is_err()
        );
        assert_eq!(
            store
                .db
                .query("SELECT * FROM agent_source_identity", None)
                .await
                .unwrap(),
            serde_json::json!([])
        );
    }

    // Integration: a previously persisted projection can acquire its mapping on replay.
    #[tokio::test]
    async fn legacy_claim_replay_creates_identity_without_another_revision() {
        let store = embedded_claim_store().await;
        let mut claim = fact_claim("legacy", "fact:one", "episode:one");
        claim.value = crate::models::claim::ClaimValue::Text(
            crate::models::claim::NormalizedText::new("attributed source text"),
        );
        crate::knowledge::revisions::create(
            &store.db,
            claim.claim_id.as_ref(),
            SurrealClaimStore::serialize(&claim).expect("serialize claim"),
            crate::knowledge::queries::CLAIM_TEMPORAL_FIELDS,
            crate::knowledge::revisions::KnowledgeRevisionKind::Claim,
        )
        .await
        .expect("persist preexisting projection");

        seed_claims(&store, vec![claim.clone()]).await;
        seed_claims(&store, vec![claim]).await;

        let revisions = store
            .db
            .query("SELECT * FROM knowledge_revision", None)
            .await
            .expect("revisions");
        let identities = store
            .db
            .query("SELECT * FROM agent_assertion_identity", None)
            .await
            .expect("identities");
        let links = store
            .db
            .query("SELECT * FROM agent_assertion_projection", None)
            .await
            .expect("links");
        assert_eq!(revisions.as_array().expect("revision rows").len(), 1);
        assert_eq!(identities.as_array().expect("identity rows").len(), 1);
        assert_eq!(links.as_array().expect("link rows").len(), 1);
    }

    // Integration: replay cannot revive a previously invalidated projection.
    #[tokio::test]
    async fn invalidated_claim_replay_keeps_its_invalidation() {
        let store = embedded_claim_store().await;
        let claim = fact_claim("invalidated", "fact:one", "episode:one");
        seed_claims(&store, vec![claim.clone()]).await;
        store
            .db
            .query(
                "UPDATE claim:invalidated SET t_invalid_ingested = d'2026-01-02T00:00:00Z'",
                None,
            )
            .await
            .expect("invalidate projection");

        seed_claims(&store, vec![claim]).await;

        let stored = store
            .db
            .select_one("claim:invalidated")
            .await
            .expect("read projection")
            .expect("projection exists");
        assert!(
            stored
                .get("t_invalid_ingested")
                .is_some_and(|value| !value.is_null())
        );
    }

    // Integration: identical projections in separate Surreal namespaces never share an identity.
    #[tokio::test]
    async fn assertion_identity_is_isolated_by_bound_namespace() {
        use surrealdb::engine::local::Mem;
        let root = surrealdb::Surreal::new::<Mem>(())
            .await
            .expect("shared engine");
        let first = root.clone();
        first
            .use_ns("one")
            .use_db("memory")
            .await
            .expect("bind one");
        let second = root.clone();
        second
            .use_ns("two")
            .use_db("memory")
            .await
            .expect("bind two");
        let first = Arc::new(crate::storage::SurrealDbClient::from_prebound_mem(
            first, "one", "error",
        ));
        let second = Arc::new(crate::storage::SurrealDbClient::from_prebound_mem(
            second, "two", "error",
        ));
        first.apply_migrations("one").await.expect("migrate one");
        second.apply_migrations("two").await.expect("migrate two");
        let one = SurrealClaimStore::new(first, "one");
        let two = SurrealClaimStore::new(second, "two");
        let claim = fact_claim("one", "fact:one", "episode:one");
        seed_claims(&one, vec![claim.clone()]).await;
        let before = two
            .db
            .query("SELECT public_id FROM agent_assertion_identity", None)
            .await
            .expect("other namespace");
        assert!(before.as_array().expect("identity rows").is_empty());

        seed_claims(&two, vec![claim]).await;
        let left = one
            .db
            .query("SELECT public_id FROM agent_assertion_identity", None)
            .await
            .expect("first identity");
        let right = two
            .db
            .query("SELECT public_id FROM agent_assertion_identity", None)
            .await
            .expect("second identity");
        assert_ne!(left[0]["public_id"], right[0]["public_id"]);
    }

    // Integration: a failed identity write cannot publish a claim or revision.
    #[tokio::test]
    async fn assertion_identity_failure_rolls_back_claim_and_revision() {
        let store = embedded_claim_store().await;
        store.db.query("DEFINE FIELD OVERWRITE assertion_key ON agent_assertion_identity TYPE string ASSERT false", None).await.expect("inject failure");
        let result = store
            .persist_projection(PersistProjectionRequest {
                claims: vec![fact_claim("one", "fact:one", "episode:one")],
                jobs: vec![],
            })
            .await;

        assert!(result.is_err());
        assert!(
            store
                .db
                .select_one("claim:one")
                .await
                .expect("claim lookup")
                .is_none()
        );
        let revisions = store
            .db
            .query("SELECT * FROM knowledge_revision", None)
            .await
            .expect("revisions");
        assert!(revisions.as_array().expect("revision rows").is_empty());
    }

    // Integration: failure after creating the identity must roll it back as well.
    #[tokio::test]
    async fn assertion_link_failure_rolls_back_claim_identity_and_revision() {
        let store = embedded_claim_store().await;
        store.db.query("DEFINE FIELD OVERWRITE public_id ON agent_assertion_projection TYPE string ASSERT false", None).await.expect("inject failure");
        let result = store
            .persist_projection(PersistProjectionRequest {
                claims: vec![fact_claim("one", "fact:one", "episode:one")],
                jobs: vec![],
            })
            .await;

        assert!(result.is_err());
        assert!(
            store
                .db
                .select_one("claim:one")
                .await
                .expect("claim lookup")
                .is_none()
        );
        let identities = store
            .db
            .query("SELECT * FROM agent_assertion_identity", None)
            .await
            .expect("identities");
        let revisions = store
            .db
            .query("SELECT * FROM knowledge_revision", None)
            .await
            .expect("revisions");
        assert!(identities.as_array().expect("identity rows").is_empty());
        assert!(revisions.as_array().expect("revision rows").is_empty());
    }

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
            provenance: crate::models::Provenance::extraction(
                episode_id, "test", episode_id, "test",
            ),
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
    async fn withdrawn_counterpart_cannot_consume_the_only_relation_slot() {
        let store = embedded_claim_store().await;
        seed_claims(
            &store,
            vec![
                fact_claim("base", "fact:base", "episode:base"),
                fact_claim("hidden", "fact:hidden", "episode:hidden"),
                fact_claim("open", "fact:open", "episode:open"),
            ],
        )
        .await;
        for (name, other) in [("a", "hidden"), ("b", "open")] {
            let mut relation = fact_relation(
                name,
                "base",
                other,
                crate::models::claim::ClaimRelationOutcome::Supersession,
                Some("base"),
                Some(other),
                None,
            );
            relation.left_fact_id = Some(FactId::from("fact:base"));
            relation.right_fact_id = Some(FactId::from(format!("fact:{other}")));
            relation.schema_family = Some(crate::models::claim::ClaimSchemaFamily::Attribute);
            seed_relation(&store, &relation).await;
        }
        store.db.query("CREATE agent_source_identity SET public_id='src_hidden',episode_id='episode:hidden',withdrawal_revision=1",None).await.expect("withdraw");
        let facts = [FactId::from("fact:base")];
        let historical = store
            .relations_by_claim_ids_at(
                &["claim:base".into()],
                "2030-01-01T00:00:00Z",
                None,
                None,
                1,
            )
            .await
            .expect("snapshot");
        assert_eq!(historical.len(), 1);
        assert_eq!(historical[0].right_claim_id.as_ref(), "claim:open");
        let current = store
            .select_relations_for_facts(RelationsForFactsQuery { fact_ids: &facts })
            .await
            .expect("current");
        assert_eq!(current.len(), 1);
        assert_eq!(current[0].right_claim_id.as_ref(), "claim:open");
        let counts = store.count_active_relations().await.expect("counts");
        assert_eq!(counts.len(), 1);
        assert_eq!(counts[0].count, 1);
    }

    #[tokio::test]
    async fn maps_supersession_direction_to_facts() {
        let store = embedded_claim_store().await;
        // The relation's left claim is the *newer* one, so a reader that derived
        // direction from the unordered storage columns would swap the pair.
        seed_claims(
            &store,
            vec![
                fact_claim("old", "fact:old", "ep:old"),
                fact_claim("new", "fact:new", "ep:new"),
            ],
        )
        .await;
        seed_relation(
            &store,
            &fact_relation(
                "sup",
                "new",
                "old",
                crate::models::claim::ClaimRelationOutcome::Supersession,
                Some("old"),
                Some("new"),
                None,
            ),
        )
        .await;

        let result = read_temporal_relations_for_facts(
            &store,
            vec![FactId::from("fact:old"), FactId::from("fact:new")],
        )
        .await;
        let relations = &result.relations;

        assert_eq!(relations.len(), 1, "exactly one relation expected");
        assert_eq!(
            relations[0].outcome,
            crate::models::claim::ClaimRelationOutcome::Supersession
        );
        assert_eq!(
            relations[0].predecessor_fact_id,
            Some(FactId::from("fact:old")),
            "predecessor is the fact whose claim lost"
        );
        assert_eq!(
            relations[0].successor_fact_id,
            Some(FactId::from("fact:new")),
            "successor is the fact whose claim replaced it"
        );
        assert!(relations[0].participants.iter().any(|participant| {
            participant.fact_id == FactId::from("fact:old")
                && participant.source_episode_id == EpisodeId::from("ep:old")
        }));
        assert!(relations[0].participants.iter().any(|participant| {
            participant.fact_id == FactId::from("fact:new")
                && participant.source_episode_id == EpisodeId::from("ep:new")
        }));
    }

    #[tokio::test]
    async fn excludes_invalidated_relations() {
        let store = embedded_claim_store().await;
        seed_claims(
            &store,
            vec![
                fact_claim("old2", "fact:old2", "ep:old2"),
                fact_claim("new2", "fact:new2", "ep:new2"),
            ],
        )
        .await;
        seed_relation(
            &store,
            &fact_relation(
                "retracted",
                "old2",
                "new2",
                crate::models::claim::ClaimRelationOutcome::Supersession,
                Some("old2"),
                Some("new2"),
                Some(chrono::Utc::now()),
            ),
        )
        .await;

        let result = read_temporal_relations_for_facts(
            &store,
            vec![FactId::from("fact:old2"), FactId::from("fact:new2")],
        )
        .await;
        let relations = &result.relations;

        assert!(
            relations.is_empty(),
            "a relation whose t_invalid_ingested is set must not demote anything"
        );
    }

    // Distinct values for the same subject and applicable interval.
    fn competing_claim(name: &str, value: i64) -> Claim {
        let mut claim = fact_claim(name, &format!("fact:{name}"), &format!("ep:{name}"));
        claim.subject_key = "entity:shared".into();
        claim.subject.subject_key = claim.subject_key.clone();
        claim.slot_fingerprint = "test:test:__none__:1:entity:shared".into();
        claim.value = crate::models::claim::ClaimValue::Integer(value);
        claim.valid_from = Some(chrono::DateTime::UNIX_EPOCH);
        claim
    }

    #[tokio::test]
    async fn omits_direction_for_undirected_outcomes() {
        let store = embedded_claim_store().await;
        seed_claims(
            &store,
            vec![competing_claim("a", 1), competing_claim("b", 2)],
        )
        .await;
        seed_relation(
            &store,
            &fact_relation(
                "contra",
                "a",
                "b",
                crate::models::claim::ClaimRelationOutcome::Contradiction,
                Some("a"),
                Some("b"),
                None,
            ),
        )
        .await;

        let result = read_temporal_relations_for_facts(
            &store,
            vec![FactId::from("fact:a"), FactId::from("fact:b")],
        )
        .await;
        let relations = &result.relations;

        assert_eq!(relations.len(), 1, "the contradiction is still reported");
        assert_eq!(
            relations[0].outcome,
            crate::models::claim::ClaimRelationOutcome::Contradiction
        );
        assert_eq!(
            relations[0].predecessor_fact_id, None,
            "Contradiction has no winner, so no direction"
        );
        assert_eq!(relations[0].successor_fact_id, None);
    }

    #[tokio::test]
    async fn ignores_relations_for_absent_facts() {
        let store = embedded_claim_store().await;
        seed_claims(
            &store,
            vec![
                fact_claim("c", "fact:c", "ep:c"),
                fact_claim("d", "fact:d", "ep:d"),
            ],
        )
        .await;
        seed_relation(
            &store,
            &fact_relation(
                "unrelated",
                "c",
                "d",
                crate::models::claim::ClaimRelationOutcome::Supersession,
                Some("c"),
                Some("d"),
                None,
            ),
        )
        .await;

        let result =
            read_temporal_relations_for_facts(&store, vec![FactId::from("fact:absent")]).await;
        let relations = &result.relations;

        assert!(
            relations.is_empty(),
            "a fact id the query does not drive must not produce a phantom entry"
        );
    }

    #[tokio::test]
    async fn derived_claim_loses_support_at_all_read_boundaries_after_ancestor_withdrawal() {
        let store = embedded_claim_store().await;
        seed_claims(
            &store,
            vec![fact_claim("budget", "fact:copy", "episode:copy")],
        )
        .await;
        store.db.query("CREATE episode:origin SET episode_id='episode:origin', source_type='document', source_id='origin', content='source', t_ingested=time::now(), policy_tags=[];
            CREATE agent_source_identity SET public_id='src_origin',episode_id='episode:origin';
            CREATE agent_source_identity SET public_id='src_copy',episode_id='episode:copy';
            CREATE agent_source_dependency SET source_id='src_copy',target_source_id='src_origin'",None).await.expect("basis");
        let facts = [FactId::from("fact:copy")];
        let read = || store.select_claims_for_facts(ClaimsForFactsQuery { fact_ids: &facts });
        assert_eq!(read().await.expect("before").len(), 1);
        let cutoff = normalize_dt(chrono::DateTime::UNIX_EPOCH);
        let ids = ["claim:budget".into()];
        let snapshot = || {
            store.claims_by_ids_at(
                &ids,
                &cutoff,
                Some(crate::knowledge::api::ReadRevision::exact(1)),
                None,
                1,
            )
        };
        assert_eq!(snapshot().await.expect("prior").len(), 1);
        store.db.query("UPDATE agent_source_identity SET withdrawal_revision=2,withdrawal_reason='retired' WHERE public_id='src_origin'",None).await.expect("withdraw");
        assert!(read().await.expect("current").is_empty());
        assert!(snapshot().await.expect("audit cutoff").is_empty());
    }

    // Embedded integration fixture. A still-open fact cannot resurrect its
    // corrected claim through the revision fallback used for succession.
    #[tokio::test]
    async fn correction_revision_preserves_sibling_and_preceding_snapshot() {
        let store = embedded_claim_store().await;
        let when = chrono::DateTime::UNIX_EPOCH;
        seed_fact(
            &store,
            &test_fact(
                "fact:report",
                "episode:report",
                "budget and location",
                when,
                &[],
            ),
        )
        .await;
        seed_claims(
            &store,
            vec![
                fact_claim("budget", "fact:report", "episode:report"),
                fact_claim("location", "fact:report", "episode:report"),
            ],
        )
        .await;
        store.db.query("UPDATE fact:report SET known_revision=1;
            UPDATE claim:budget SET corrected_by='src_fix', closed_revision=3, t_invalid_ingested=time::now()",None).await.expect("correction boundary");
        let facts = [FactId::from("fact:report")];
        let cutoff = normalize_dt(when);
        let before = store
            .claims_by_facts_at(
                &facts,
                &cutoff,
                Some(crate::knowledge::api::ReadRevision::exact(2)),
                None,
                10,
            )
            .await
            .expect("preceding snapshot");
        assert_eq!(before.len(), 2);
        let after = store
            .claims_by_facts_at(
                &facts,
                &cutoff,
                Some(crate::knowledge::api::ReadRevision::exact(3)),
                None,
                10,
            )
            .await
            .expect("corrected snapshot");
        assert_eq!(
            after
                .iter()
                .map(|c| c.claim_id.as_ref())
                .collect::<Vec<_>>(),
            ["claim:location"]
        );
        let addressed = store
            .claims_by_ids_at(
                &["claim:budget".into()],
                &cutoff,
                Some(crate::knowledge::api::ReadRevision::exact(3)),
                None,
                1,
            )
            .await
            .expect("addressed lookup");
        assert!(addressed.is_empty());
    }

    #[tokio::test]
    async fn temporal_relation_reads_apply_relation_ingestion_cutoff() {
        use chrono::TimeZone;

        let store = embedded_claim_store().await;
        let ingested = chrono::Utc.with_ymd_and_hms(2026, 1, 10, 0, 0, 0).unwrap();
        let invalidated = chrono::Utc.with_ymd_and_hms(2026, 1, 20, 0, 0, 0).unwrap();
        let before_invalidation = chrono::Utc.with_ymd_and_hms(2026, 1, 15, 0, 0, 0).unwrap();
        let after_invalidation = chrono::Utc.with_ymd_and_hms(2026, 1, 25, 0, 0, 0).unwrap();

        let mut predecessor = fact_claim("historical-old", "fact:historical-old", "ep:old");
        predecessor.t_ingested = ingested;
        let mut successor = fact_claim("historical-new", "fact:historical-new", "ep:new");
        successor.t_ingested = ingested;
        seed_claims(&store, vec![predecessor, successor]).await;

        let mut relation = fact_relation(
            "historical",
            "historical-old",
            "historical-new",
            crate::models::claim::ClaimRelationOutcome::Supersession,
            Some("historical-old"),
            Some("historical-new"),
            Some(invalidated),
        );
        relation.t_ingested = ingested;
        relation.evaluated_at = ingested;
        seed_relation(&store, &relation).await;
        seed_fact(
            &store,
            &test_fact("fact:historical-old", "ep:old", "old fact", ingested, &[]),
        )
        .await;
        seed_fact(
            &store,
            &test_fact("fact:historical-new", "ep:new", "new fact", ingested, &[]),
        )
        .await;

        let before_ingestion = crate::knowledge::api::temporal_relations_from_store(
            &store,
            crate::knowledge::api::TemporalRelationsQuery {
                fact_ids: vec![FactId::from("fact:historical-old")],
                known_revision: None,
                cutoff: chrono::Utc.with_ymd_and_hms(2026, 1, 5, 0, 0, 0).unwrap(),
                policy_tags: None,
                counterpart_limit: 32,
                max_relation_depth: 1,
            },
        )
        .await
        .expect("pre-ingestion relation query succeeds");
        assert!(before_ingestion.relations.is_empty());
        assert!(before_ingestion.counterpart_facts.is_empty());

        let before = crate::knowledge::api::temporal_relations_from_store(
            &store,
            crate::knowledge::api::TemporalRelationsQuery {
                fact_ids: vec![FactId::from("fact:historical-old")],
                known_revision: None,
                cutoff: before_invalidation,
                policy_tags: None,
                counterpart_limit: 32,
                max_relation_depth: 1,
            },
        )
        .await
        .expect("historical relation query succeeds");
        assert_eq!(before.relations.len(), 1);
        assert_eq!(before.counterpart_facts.len(), 1);
        assert_eq!(
            before.relations[0].successor_fact_id,
            Some(FactId::from("fact:historical-new"))
        );

        let after = crate::knowledge::api::temporal_relations_from_store(
            &store,
            crate::knowledge::api::TemporalRelationsQuery {
                fact_ids: vec![FactId::from("fact:historical-old")],
                known_revision: None,
                cutoff: after_invalidation,
                policy_tags: None,
                counterpart_limit: 32,
                max_relation_depth: 1,
            },
        )
        .await
        .expect("current relation query succeeds");
        assert!(after.relations.is_empty());
        assert!(after.counterpart_facts.is_empty());
    }

    #[tokio::test]
    async fn temporal_relation_reads_do_not_hydrate_policy_denied_counterparts() {
        use chrono::TimeZone;

        let store = embedded_claim_store().await;
        let cutoff = chrono::Utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).unwrap();
        let mut predecessor = fact_claim("visible-old", "fact:visible-old", "ep:visible-old");
        predecessor.t_ingested = cutoff;
        let mut successor = fact_claim("private-new", "fact:private-new", "ep:private-new");
        successor.t_ingested = cutoff;
        successor.policy_tags = vec!["private".to_string()];
        let mut public_claim_private_fact = fact_claim(
            "public-claim-private-fact",
            "fact:private-fact",
            "ep:private-fact",
        );
        public_claim_private_fact.t_ingested = cutoff;
        seed_claims(
            &store,
            vec![predecessor, successor, public_claim_private_fact],
        )
        .await;

        seed_fact(
            &store,
            &test_fact(
                "fact:visible-old",
                "ep:visible-old",
                "visible source fact",
                cutoff,
                &[],
            ),
        )
        .await;
        seed_fact(
            &store,
            &test_fact(
                "fact:private-fact",
                "ep:private-fact",
                "private fact-level counterpart content",
                cutoff,
                &["private"],
            ),
        )
        .await;
        seed_fact(
            &store,
            &test_fact(
                "fact:private-new",
                "ep:private-new",
                "private counterpart content",
                cutoff,
                &["private"],
            ),
        )
        .await;
        let mut relation = fact_relation(
            "policy-filtered",
            "visible-old",
            "private-new",
            crate::models::claim::ClaimRelationOutcome::Supersession,
            Some("visible-old"),
            Some("private-new"),
            None,
        );
        relation.t_ingested = cutoff;
        relation.evaluated_at = cutoff;
        seed_relation(&store, &relation).await;
        let mut fact_denied_relation = fact_relation(
            "fact-policy-filtered",
            "visible-old",
            "public-claim-private-fact",
            crate::models::claim::ClaimRelationOutcome::Supersession,
            Some("visible-old"),
            Some("public-claim-private-fact"),
            None,
        );
        fact_denied_relation.t_ingested = cutoff;
        fact_denied_relation.evaluated_at = cutoff;
        seed_relation(&store, &fact_denied_relation).await;

        let result = crate::knowledge::api::temporal_relations_from_store(
            &store,
            crate::knowledge::api::TemporalRelationsQuery {
                fact_ids: vec![FactId::from("fact:visible-old")],
                known_revision: None,
                cutoff,
                policy_tags: Some(vec!["public".to_string()]),
                counterpart_limit: 32,
                max_relation_depth: 1,
            },
        )
        .await
        .expect("policy-filtered relation query succeeds");

        // A private successor cannot reveal its existence through a
        // one-sided supersession, an unresolved ID or a truncation flag.
        assert!(result.counterpart_facts.is_empty());
        assert!(result.relations.is_empty());
        assert!(result.unresolved_fact_ids.is_empty());
        assert!(!result.truncated);
    }

    #[tokio::test]
    async fn temporal_relation_hydration_caps_counterparts_and_batches_database_reads() {
        use chrono::TimeZone;

        let (store, query_count) = embedded_counting_claim_store().await;
        let cutoff = chrono::Utc.with_ymd_and_hms(2026, 3, 1, 0, 0, 0).unwrap();
        let mut root = competing_claim("batch-root", 0);
        root.t_ingested = cutoff;
        let mut claims = vec![root];
        let mut relations = Vec::new();
        let mut facts = Vec::new();

        for index in 0..33 {
            let suffix = format!("{index:02}");
            let claim_id = format!("batch-counterpart-{suffix}");
            let fact_id = format!("fact:{claim_id}");
            let episode_id = format!("ep:{claim_id}");
            let mut claim = competing_claim(&claim_id, index + 1);
            claim.t_ingested = cutoff;
            claims.push(claim);

            let mut relation = fact_relation(
                &format!("batch-relation-{suffix}"),
                "batch-root",
                &claim_id,
                crate::models::claim::ClaimRelationOutcome::Contradiction,
                None,
                None,
                None,
            );
            relation.t_ingested = cutoff;
            relation.evaluated_at = cutoff;
            relations.push(relation);
            facts.push(test_fact(
                &fact_id,
                &episode_id,
                &format!("counterpart content {suffix}"),
                cutoff,
                &[],
            ));
        }

        seed_claims(&store, claims).await;
        for relation in &relations {
            seed_relation(&store, relation).await;
        }
        for fact in &facts {
            seed_fact(&store, fact).await;
        }
        query_count.store(0, Ordering::SeqCst);

        let result = crate::knowledge::api::temporal_relations_from_store(
            &store,
            crate::knowledge::api::TemporalRelationsQuery {
                fact_ids: vec![FactId::from("fact:batch-root")],
                known_revision: None,
                cutoff,
                policy_tags: None,
                counterpart_limit: 100,
                max_relation_depth: 1,
            },
        )
        .await
        .expect("batch relation read succeeds");

        assert_eq!(
            result.counterpart_facts.len(),
            crate::knowledge::api::TEMPORAL_RELATION_MAX_COUNTERPARTS
        );
        assert!(result.truncated, "overflow must be explicit");
        let statuses = crate::knowledge::api::temporal_evidence_status_by_fact(
            &result,
            &[FactId::from("fact:batch-root")],
        );
        assert_eq!(
            statuses["fact:batch-root"],
            crate::models::SnapshotEvidenceStatus::Conflicting,
            "a partial scan cannot erase an already verified contradiction"
        );
        assert_eq!(query_count.load(Ordering::SeqCst), 4);
    }

    #[tokio::test]
    async fn temporal_relation_reader_withholds_rows_below_evidence_stage() {
        use chrono::TimeZone;

        let store = embedded_claim_store().await;
        let cutoff = chrono::Utc.with_ymd_and_hms(2026, 4, 1, 0, 0, 0).unwrap();
        let mut predecessor = fact_claim("stage-old", "fact:stage-old", "ep:stage-old");
        predecessor.t_ingested = cutoff;
        let mut successor = fact_claim("stage-new", "fact:stage-new", "ep:stage-new");
        successor.t_ingested = cutoff;
        seed_claims(&store, vec![predecessor, successor]).await;
        seed_fact(
            &store,
            &test_fact("fact:stage-old", "ep:stage-old", "old", cutoff, &[]),
        )
        .await;
        seed_fact(
            &store,
            &test_fact("fact:stage-new", "ep:stage-new", "new", cutoff, &[]),
        )
        .await;
        let mut relation = fact_relation(
            "stage-gated",
            "stage-old",
            "stage-new",
            crate::models::claim::ClaimRelationOutcome::Supersession,
            Some("stage-old"),
            Some("stage-new"),
            None,
        );
        relation.t_ingested = cutoff;
        relation.evaluated_at = cutoff;
        seed_relation(&store, &relation).await;

        let db = Arc::clone(&store.db.db);
        let shadow_reader =
            crate::knowledge::api::SurrealRelationReader::new(Arc::clone(&db), "org", false);
        let shadow = crate::knowledge::api::RelationReadPort::temporal_relations(
            &shadow_reader,
            crate::knowledge::api::TemporalRelationsQuery {
                fact_ids: vec![FactId::from("fact:stage-old")],
                known_revision: None,
                cutoff,
                policy_tags: None,
                counterpart_limit: 32,
                max_relation_depth: 1,
            },
        )
        .await
        .expect("shadow stage read succeeds");
        assert!(shadow.relations.is_empty());
        assert!(shadow.counterpart_facts.is_empty());

        let enabled_reader = crate::knowledge::api::SurrealRelationReader::new(db, "org", true);
        let enabled = crate::knowledge::api::RelationReadPort::temporal_relations(
            &enabled_reader,
            crate::knowledge::api::TemporalRelationsQuery {
                fact_ids: vec![FactId::from("fact:stage-old")],
                known_revision: None,
                cutoff,
                policy_tags: None,
                counterpart_limit: 32,
                max_relation_depth: 1,
            },
        )
        .await
        .expect("evidence stage read succeeds");
        assert_eq!(enabled.relations.len(), 1);
        assert_eq!(enabled.counterpart_facts.len(), 1);
    }

    #[tokio::test]
    async fn temporal_relation_traversal_stops_at_four_hops() {
        use chrono::TimeZone;

        let (store, query_count) = embedded_counting_claim_store().await;
        let cutoff = chrono::Utc.with_ymd_and_hms(2026, 5, 1, 0, 0, 0).unwrap();
        let mut claims = Vec::new();
        let mut facts = Vec::new();
        let mut relations = Vec::new();
        for index in 0..6 {
            let name = format!("depth-{index}");
            let fact_id = format!("fact:{name}");
            let episode_id = format!("ep:{name}");
            let mut claim = competing_claim(&name, index);
            claim.t_ingested = cutoff;
            claims.push(claim);
            facts.push(test_fact(&fact_id, &episode_id, &name, cutoff, &[]));
        }
        for index in 0..5 {
            let mut relation = fact_relation(
                &format!("depth-edge-{index}"),
                &format!("depth-{index}"),
                &format!("depth-{}", index + 1),
                crate::models::claim::ClaimRelationOutcome::Contradiction,
                None,
                None,
                None,
            );
            relation.t_ingested = cutoff;
            relation.evaluated_at = cutoff;
            relations.push(relation);
        }

        seed_claims(&store, claims).await;
        for fact in &facts {
            seed_fact(&store, fact).await;
        }
        for relation in &relations {
            seed_relation(&store, relation).await;
        }
        query_count.store(0, Ordering::SeqCst);

        let result = crate::knowledge::api::temporal_relations_from_store(
            &store,
            crate::knowledge::api::TemporalRelationsQuery {
                fact_ids: vec![FactId::from("fact:depth-0")],
                known_revision: None,
                cutoff,
                policy_tags: None,
                counterpart_limit: 32,
                max_relation_depth: 12,
            },
        )
        .await
        .expect("bounded-depth relation read succeeds");

        assert_eq!(
            result.counterpart_facts.len(),
            crate::knowledge::api::TEMPORAL_RELATION_MAX_DEPTH
        );
        assert_eq!(
            result.relations.len(),
            crate::knowledge::api::TEMPORAL_RELATION_MAX_DEPTH
        );
        assert!(result.truncated);
        assert_eq!(
            query_count.load(Ordering::SeqCst),
            crate::knowledge::api::TEMPORAL_RELATION_MAX_DEPTH * 4
        );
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
}
