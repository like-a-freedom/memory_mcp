//! Concrete store for the episode table: episode reads and writes.
//!
//! Replaces direct `DbClient` consumption in `service/episode/`.
//! The store owns its queries; SQL for episode-domain reads lives here
//! rather than on the universal `DbClient`.
//!
//! The episode write also composes the source identity, receipt and projection
//! job in one transaction. The `edge`, `fact`,
//! `entity` and `community` reads and the edge write used to sit on
//! this store too; they are knowledge's canonical tables and now live
//! in [`crate::knowledge::graph_store::KnowledgeGraphStore`]. What
//! remains is the one deliberate exception the store doc records:
//! `select_episodes_via_entity`-style joins that span both owners stay
//! in [`crate::memory::episode_context_store`], which is memory's
//! retrieval read.

use std::sync::{Arc, LazyLock};

use serde_json::{Value, json};

use crate::error::MemoryError;
use crate::storage::{BoundDbClient, DbClient};

mod observations;
mod writes;

pub use observations::ObservationSnapshot;

// Retained only to fence pre-cutover jobs during withdrawal.
const AGENT_ENRICHMENT_VERSION: i64 = 1;

// Use the same selection for batch admission and the transaction's final check.
// Only IDs leave the database. Neither pass loads the referenced source text.
pub(super) const RAW_VISIBLE: &str = "array::len((SELECT VALUE revision FROM agent_claim_withdrawal WHERE source_episode_id = $parent.episode_id LIMIT 1)) = 0";

// Legacy episodes can lack an identity. A recorded withdrawal still applies
// to their claims. Check mapped sources and all declared ancestors as well.
pub(super) static WITHHELD_SOURCES: LazyLock<String> = LazyLock::new(|| {
    let withheld = crate::knowledge::queries::withheld_source("episode_id");
    format!("SELECT VALUE episode_id FROM $candidates WHERE {withheld}")
});

/// The version describes the durable mapping. Callers treat the whole ID as opaque.
pub(super) fn new_source_id() -> String {
    format!("src_v1_{}", uuid::Uuid::new_v4().simple())
}

pub(super) fn valid_source_id(id: &str) -> bool {
    valid_public_id(id, "src_")
}

fn valid_public_id(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix).is_some_and(|suffix| {
        !suffix.is_empty()
            && suffix
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    })
}

/// A terminal rejection determined by the item validation use case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRejection {
    pub code: String,
    pub message: String,
    pub field: Option<String>,
}

/// The immutable result of one reserved request position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentItemOutcome {
    /// This position was never started and has no terminal receipt.
    Unfinished,
    Stored(String),
    StoredWithWarning {
        source_id: String,
        warning: &'static str,
    },
    Rejected(ItemRejection),
}

/// Source references and caller-specific tags resolved by trusted admission.
pub struct SourceReferences<'a> {
    pub source_ids: &'a [String],
    pub allowed_tags: &'a [String],
}

/// One admitted item. The request owner and operation must already be authorized.
pub struct AgentItemInput<'a> {
    pub request_id: &'a str,
    pub item_index: usize,
    pub record_id: &'a str,
    pub public_id: &'a str,
    pub content: Value,
    pub references: SourceReferences<'a>,
}

#[derive(Clone)]
pub struct EpisodeStoreClient {
    relations: Option<Arc<dyn crate::knowledge::api::RelationReadPort>>,
    db: BoundDbClient,
}

#[async_trait::async_trait]
impl super::api::WithdrawalStore for EpisodeStoreClient {
    async fn withdraw(
        &self,
        id: &str,
        reason: &str,
        tags: &[String],
    ) -> Result<super::api::RetractOutcome, MemoryError> {
        use super::api::RetractOutcome;
        let attempt = uuid::Uuid::new_v4().to_string();
        let rows = if id.starts_with("claim_") {
            crate::knowledge::claims::withdraw_assertion(
                &self.db,
                id,
                reason,
                tags,
                &attempt,
                AGENT_ENRICHMENT_VERSION,
            )
            .await?
        } else if valid_source_id(id) {
            const TARGET: &str = "FROM agent_source_identity WHERE public_id = $public
            AND array::len((SELECT VALUE episode_id FROM episode WHERE episode_id = $parent.episode_id
            AND (policy_tags IS NONE OR policy_tags IS NULL OR policy_tags = [] OR policy_tags CONTAINSANY $tags) LIMIT 1)) = 1";

            let mutation = "UPDATE $target[0].id SET withdrawal_attempt = $attempt, withdrawal_revision = $__knowledge_revision,
                withdrawn_at = $__recorded_at, withdrawal_reason = $reason;
            UPDATE type::record('event_projection_job', $job) SET status = 'withdrawn', lease_owner = NONE, lease_expires_at = NONE
                WHERE episode_id = $target[0].episode_id AND event_id IS NONE";
            let revision = crate::knowledge::revisions::revision_transaction_script(mutation, "");
            let sql = format!(
            "LET $target = SELECT id, episode_id {TARGET} AND withdrawal_revision IS NONE LIMIT 1;
             IF array::len($target) = 1 {{ {revision} }}"
        );
            self.db
                .transaction_query(
                    &sql,
                    Some(json!({
                        "public":id,"tags":tags,"reason":reason,"attempt":attempt,
                        "job":format!("remember:v{AGENT_ENRICHMENT_VERSION}:{id}"),
                        "__knowledge_revision_key":format!("source_withdrawn:{id}"),
                        "__knowledge_revision_kind":"source_withdrawn",
                        "__knowledge_revision_record_id":id
                    })),
                )
                .await?;
            self.db.query(&format!("SELECT VALUE withdrawal_attempt {TARGET} AND withdrawal_revision IS NOT NONE LIMIT 1"),Some(json!({"public":id,"tags":tags}))).await?
        } else {
            return Ok(RetractOutcome::Unavailable);
        };
        match rows.as_array().map(Vec::as_slice) {
            Some([]) => Ok(RetractOutcome::Unavailable),
            Some([Value::String(winner)]) if winner == &attempt => Ok(RetractOutcome::Retracted),
            Some([Value::String(_)]) => Ok(RetractOutcome::AlreadyRetracted),
            _ => Err(MemoryError::Storage("invalid withdrawal receipt".into())),
        }
    }
}

impl EpisodeStoreClient {
    pub fn new(db: Arc<dyn DbClient>, namespace: impl Into<String>) -> Self {
        Self::from_bound(BoundDbClient::new(db, namespace))
    }

    pub(crate) fn from_bound(db: BoundDbClient) -> Self {
        Self {
            db,
            relations: None,
        }
    }

    pub(super) fn bound_for_recall(&self) -> BoundDbClient {
        self.db.clone()
    }

    pub(crate) fn with_relations(
        mut self,
        reader: Arc<dyn crate::knowledge::api::RelationReadPort>,
    ) -> Self {
        self.relations = Some(reader);
        self
    }

    pub async fn select_one(&self, record_id: &str) -> Result<Option<Value>, MemoryError> {
        self.db.select_one(record_id).await
    }

    /// Returns an episode record, refusing any id that does not
    /// name an episode.
    pub async fn select_episode(&self, record_id: &str) -> Result<Option<Value>, MemoryError> {
        crate::storage::require_record_kind(record_id, "episode")?;
        self.db.select_one(record_id).await
    }

    pub(crate) async fn map_existing_sources(&self, journal: bool) -> Result<(), MemoryError> {
        let mut after = None::<String>;
        loop {
            let sql = if after.is_some() {
                "SELECT id, record::id(id) AS record_key, episode_id FROM episode WHERE id > type::record('episode', $after) ORDER BY id LIMIT 128"
            } else {
                "SELECT id, record::id(id) AS record_key, episode_id FROM episode ORDER BY id LIMIT 128"
            };
            let page = self.db.query(sql, Some(json!({"after":after}))).await?;
            let rows = page
                .as_array()
                .ok_or_else(|| MemoryError::Storage("invalid episode page".into()))?;
            if rows.is_empty() {
                return Ok(());
            }
            let mut mappings = Vec::with_capacity(rows.len());
            for row in rows {
                let key = row["record_key"]
                    .as_str()
                    .filter(|key| !key.is_empty())
                    .ok_or_else(|| MemoryError::Storage("unsupported episode key".into()))?;
                let episode_id = format!("episode:{key}");
                if row["episode_id"] != episode_id {
                    return Err(MemoryError::Storage("episode identity mismatch".into()));
                }
                mappings.push(json!({"episode_id":episode_id, "public_id":new_source_id()}));
                after = Some(key.to_owned());
            }
            self.db.commit_mapping_page(journal,"episode",after.as_deref(),
                "FOR $item IN $mappings {
                    LET $existing = SELECT VALUE public_id FROM agent_source_identity WHERE episode_id = $item.episode_id;
                    IF array::len($existing) = 0 {
                        CREATE agent_source_identity CONTENT $item;
                    } ELSE IF array::len($existing) != 1 OR !string::matches($existing[0], /^src_[A-Za-z0-9_]+$/) {
                        THROW 'invalid source identity';
                    };
                }", json!({"mappings":mappings})).await?;
        }
    }

    /// Returns the total number of episodes in the bound Active Namespace.
    pub async fn count_episodes(&self) -> Result<i32, MemoryError> {
        let result = self
            .db
            .query("SELECT count() FROM episode GROUP ALL", None)
            .await?;
        Ok(result
            .as_array()
            .and_then(|rows| rows.first())
            .and_then(|row| row.get("count"))
            .and_then(Value::as_i64)
            .unwrap_or(0) as i32)
    }

    /// Returns the newest episode ingest time in the bound Active Namespace.
    ///
    /// The freshness clock is memory-only, so a restart wipes it; the store
    /// still knows when knowledge last landed, and startup restores the clock
    /// from this. `t_ingested` defaults to the write moment, so its maximum
    /// is that moment in the common case. `None` when no episode was ever
    /// stored, which reads as absent rather than as knowledge from the epoch.
    ///
    /// Ordered, not aggregated: `math::max` is numeric-only and reads null
    /// over these strings, while every write goes through `normalize_dt` —
    /// fixed-width RFC 3339 — so lexicographic order is chronological order.
    pub async fn newest_t_ingested(
        &self,
    ) -> Result<Option<chrono::DateTime<chrono::Utc>>, MemoryError> {
        let result = self
            .db
            .query(
                "SELECT t_ingested FROM episode ORDER BY t_ingested DESC LIMIT 1",
                None,
            )
            .await?;
        Ok(result
            .as_array()
            .and_then(|rows| rows.first())
            .and_then(|row| row.get("t_ingested"))
            .and_then(Value::as_str)
            .and_then(crate::shared::temporal::parse_iso))
    }

    pub async fn create(&self, record_id: &str, content: Value) -> Result<Value, MemoryError> {
        crate::knowledge::revisions::create(
            &self.db,
            record_id,
            content,
            crate::memory::queries::EPISODE_TEMPORAL_FIELDS,
            crate::knowledge::revisions::KnowledgeRevisionKind::Episode,
        )
        .await
    }

    pub async fn update(&self, record_id: &str, content: Value) -> Result<Value, MemoryError> {
        self.db
            .update(
                record_id,
                content,
                crate::memory::queries::EPISODE_TEMPORAL_FIELDS,
            )
            .await
    }

    /// Update an episode, refusing any record id that is not
    /// episode-scoped.
    ///
    /// The generic [`Self::update`] derives its table from the
    /// record id string, so a `fact:…` id passed to an episode
    /// write would silently write a different owner's table.
    /// This method closes that hole at the owner boundary.
    pub async fn update_episode(
        &self,
        record_id: &str,
        content: Value,
    ) -> Result<Value, MemoryError> {
        crate::storage::require_record_kind(record_id, "episode")?;
        self.db
            .update(
                record_id,
                content,
                crate::memory::queries::EPISODE_TEMPORAL_FIELDS,
            )
            .await
    }

    /// Episodes that are old enough to archive and are not
    /// already archived, oldest first.
    ///
    /// Memory-owned: this is the lifecycle read over the
    /// `episode` table.
    pub async fn select_episodes_for_archival(
        &self,
        cutoff: &str,
        limit: i32,
    ) -> Result<Vec<Value>, MemoryError> {
        let sql = "SELECT episode_id, t_ref FROM episode WHERE status != 'archived' \
                   AND t_ref < type::datetime($cutoff) ORDER BY t_ref ASC LIMIT $limit";
        let vars = json!({ "cutoff": cutoff, "limit": limit });
        self.db.query_rows(sql, Some(vars)).await
    }

    /// Persists an entity extraction projection row (the CREATE
    /// statement lives in the owning store, not in the service layer).
    ///
    /// `record_body` is the two-part `episode-key:projection-suffix` body;
    /// `⟨...⟩` keeps it a single id string. `type::datetime(...)` mirrors the
    /// query builder's temporal-field handling: SurrealDB does not coerce
    /// RFC3339 strings into `datetime`-typed schema fields.
    pub async fn create_extraction_projection(
        &self,
        record_body: &str,
        vars: Value,
    ) -> Result<(), MemoryError> {
        let sql = format!(
            "CREATE entity_extraction_projection:⟨{record_body}⟩ SET \
             episode_id = $episode_id, \
             t_ingested = type::datetime($t_ingested), t_created = type::datetime($t_created), \
             fingerprint = $fingerprint, entity_ids = $entity_ids RETURN *"
        );
        self.db.query(&sql, Some(vars)).await?;
        Ok(())
    }

    /// Finds episodes by the stable source identity used by both legacy and
    /// scope-free episode IDs. The caller decides how many matches are safe.
    pub async fn select_by_source_identity(
        &self,
        source_type: &str,
        source_id: &str,
        t_ref: &str,
        limit: i32,
    ) -> Result<Vec<Value>, MemoryError> {
        let sql = "SELECT * FROM episode WHERE source_type = $source_type AND source_id = $source_id AND t_ref = type::datetime($t_ref) ORDER BY episode_id ASC LIMIT $limit";
        let vars = json!({
            "source_type": source_type,
            "source_id": source_id,
            "t_ref": t_ref,
            "limit": limit,
        });
        self.db.query_rows(sql, Some(vars)).await
    }
}

#[cfg(test)]
mod tests;
