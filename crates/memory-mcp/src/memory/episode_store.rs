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

use super::api::{
    EvidenceWindow, IdentityEvidence, ObservationCandidate, ObservationProcessing, WindowAxis,
};
use crate::error::MemoryError;
use crate::knowledge::queries::{BASIS_VISIBLE, basis_check};
use crate::storage::{BoundDbClient, DbClient};

// Ingestion may precede commit. Migration and processing times cannot
// establish when the server first knew an unversioned observation.
const CREATION: &str = "SELECT VALUE recorded_at FROM knowledge_revision
    WHERE revision = $parent.known_revision AND operation_kind = 'episode_created'
    AND affected_record_ids[0] = $parent.episode_id";

// Only project public IDs after the dependency visibility check.
const SOURCE_LINKS: &str = "(SELECT VALUE target_source_id FROM agent_source_dependency
    WHERE source_id = $parent.public_id ORDER BY target_source_id)";

fn observation_candidate(
    row: &Value,
    public_id: &str,
) -> Result<ObservationCandidate, MemoryError> {
    let episode = row
        .as_object()
        .and_then(crate::memory::record_parsing::episode_from_record)
        .ok_or_else(|| MemoryError::Storage("source episode has invalid fields".into()))?;
    let based_on: Vec<String> = serde_json::from_value(row["source_info"]["based_on"].clone())
        .map_err(|_| MemoryError::Storage("invalid observation references".into()))?;
    if based_on
        .iter()
        .any(|id| !valid_source_id(id) && !valid_public_id(id, "claim_"))
    {
        return Err(MemoryError::Storage("invalid observation reference".into()));
    }
    let text = |key: &str| row[key].as_str().map(str::to_owned);
    Ok(ObservationCandidate {
        attribution: super::api::ObservationAttribution {
            based_on,
            interpretation: text("agent_interpretation"),
            interpretation_status: None,
            declared_origin: text("declared_origin"),
            source_ref: text("external_source_ref"),
        },
        recorded_at: recording(row)?,
        processing: None,
        source_id: public_id.to_owned(),
        episode,
    })
}

fn recording(row: &Value) -> Result<Option<chrono::DateTime<chrono::Utc>>, MemoryError> {
    serde_json::from_value(row["recorded_at"].clone())
        .map_err(|_| MemoryError::Storage("invalid observation recording time".into()))
}

pub(super) const AGENT_ENRICHMENT_VERSION: i64 = 1;

// Use the same selection for batch admission and the transaction's final check.
// Only IDs leave the database. Neither pass loads the referenced source text.
pub(super) const RAW_VISIBLE: &str = "array::len((SELECT VALUE revision FROM agent_claim_withdrawal WHERE source_episode_id = $parent.episode_id LIMIT 1)) = 0";
static ADMISSIBLE_BASIS: LazyLock<String> = LazyLock::new(|| basis_check("$__agent_source_refs"));

// Legacy episodes can lack an identity. A recorded withdrawal still applies
// to their claims. Check mapped sources and all declared ancestors as well.
pub(super) static WITHHELD_SOURCES: LazyLock<String> = LazyLock::new(|| {
    let withheld = crate::knowledge::queries::withheld_source("episode_id");
    format!("SELECT VALUE episode_id FROM $candidates WHERE {withheld}")
});

static VISIBLE_REFERENCES: LazyLock<String> = LazyLock::new(|| {
    let basis = BASIS_VISIBLE.as_str();
    format!(
        "SELECT VALUE public_id FROM agent_source_identity \
    WHERE withdrawal_revision IS NONE AND {RAW_VISIBLE} AND {basis} AND public_id IN $__agent_source_refs AND array::len((SELECT VALUE episode_id FROM episode \
    WHERE episode_id = $parent.episode_id AND (policy_tags IS NONE OR policy_tags IS NULL \
    OR policy_tags = [] OR policy_tags CONTAINSANY $allowed_tags) LIMIT 1)) = 1"
    )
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

// The source worker has no access to tagged, inactive or archived sources.
// Use the same predicate before NER and inside the conditional publication.
static ENRICHABLE_SOURCE: LazyLock<String> = LazyLock::new(|| {
    let basis = BASIS_VISIBLE.as_str();
    format!(
        "FROM type::record('episode', $key) WHERE episode_id = $episode \
    AND array::len((SELECT VALUE revision FROM agent_claim_withdrawal WHERE source_episode_id = $episode LIMIT 1)) = 0 AND source_type = 'observation' AND policy_tags = [] AND archived_at IS NONE \
    AND (status IS NONE OR status = 'active') \
    AND array::len((SELECT VALUE public_id FROM agent_source_identity \
        WHERE withdrawal_revision IS NONE AND episode_id = $episode AND public_id = $public AND {basis} LIMIT 1)) = 1"
    )
});

pub(crate) struct EnrichmentInput {
    pub(crate) content: String,
    bindings: Value,
}

// Register the exact task as a transaction dependency. A concurrent
// cancellation, renewal or generation change invalidates this commit.
fn lease_guard(lease: Option<super::api::RememberLease<'_>>, vars: &mut Value) -> &'static str {
    let Some(lease) = lease else {
        return "";
    };
    vars["__lease"] = json!(lease);
    "LET $__active = SELECT VALUE id FROM type::record('tenant_task', $__lease.task_id)
        WHERE tenant_id = $__lease.tenant_id AND kind = 'remember'
          AND params.owner = $__lease.actor AND lease_owner = $__lease.worker
          AND lease_generation = $__lease.generation AND lease_expiry > time::now()
          AND state = 'running' AND cancellation_intent = false FOR UPDATE;
     IF array::len($__active) != 1 { THROW 'remember task lease lost'; }; "
}

impl EpisodeStoreClient {
    pub(crate) async fn enrichment_input(
        &self,
        job: &crate::storage::EventProjectionJobRecord,
    ) -> Result<EnrichmentInput, MemoryError> {
        let unavailable = || MemoryError::Storage("source unavailable for enrichment".into());
        if job.processing_version != Some(AGENT_ENRICHMENT_VERSION) || job.event_id.is_some() {
            return Err(unavailable());
        }
        let public = job
            .job_id
            .strip_prefix(&format!("remember:v{AGENT_ENRICHMENT_VERSION}:"))
            .filter(|id| valid_source_id(id))
            .ok_or_else(unavailable)?;
        let episode = job.episode_id.as_deref().ok_or_else(unavailable)?;
        let key = episode.strip_prefix("episode:").ok_or_else(unavailable)?;
        let bindings = json!({"allowed_tags":[], "key": key, "public":public, "episode":episode, "job":job.job_id, "version": AGENT_ENRICHMENT_VERSION});
        let rows = self
            .db
            .query(
                &format!("SELECT VALUE content {}", ENRICHABLE_SOURCE.as_str()),
                Some(bindings.clone()),
            )
            .await?;
        let content = rows[0].as_str().ok_or_else(unavailable)?.to_owned();
        Ok(EnrichmentInput { content, bindings })
    }

    pub(crate) async fn publish_mentions(
        &self,
        source: EnrichmentInput,
        owner: &str,
        mentions: Vec<(usize, usize)>,
    ) -> Result<(), MemoryError> {
        let mut vars = source.bindings;
        vars["content"] = Value::String(source.content);
        vars["owner"] = json!(owner);
        vars["spans"] = json!(mentions);
        // Direct withdrawal updates this job. An upstream withdrawal only
        // changes its own job and the namespace revision clock. Register the
        // clock as a commit dependency for derived observations only.
        let rows = self.db.query(&format!(
            "UPDATE type::record('event_projection_job', $job) SET mentions = $spans, status = 'completed', completed_at = <string>time::now()
             WHERE status = 'leased' AND lease_owner = $owner AND type::datetime(lease_expires_at) > time::now()
             AND job_id = $job AND episode_id = $episode AND processing_version = $version AND event_id IS NONE
             AND array::len((SELECT VALUE episode_id {} AND content = $content FOR UPDATE)) = 1
             AND (array::len((SELECT VALUE target_source_id FROM agent_source_dependency WHERE source_id = $public LIMIT 1)) = 0
                  OR array::len((SELECT VALUE latest_revision FROM knowledge_revision_clock:active FOR UPDATE)) = 1)
             RETURN job_id", ENRICHABLE_SOURCE.as_str()
        ), Some(vars)).await?;
        if rows.as_array().is_some_and(|r| r.len() == 1) {
            Ok(())
        } else {
            Err(MemoryError::Storage(
                "source or lease unavailable at publication".into(),
            ))
        }
    }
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

/// A read-only binding to the same namespace and revision for IDs, aliases
/// and search. Current policy and withdrawal checks still apply on every call.
pub struct ObservationSnapshot<'a> {
    include_unversioned: bool,
    store: &'a EpisodeStoreClient,
    snapshot: crate::models::ContextSnapshot,
    window: Option<EvidenceWindow>,
}

impl ObservationSnapshot<'_> {
    pub(super) fn including_unversioned(mut self, enabled: bool) -> Self {
        self.include_unversioned = enabled;
        self
    }

    pub(super) fn read_revision(&self) -> crate::knowledge::api::ReadRevision {
        crate::knowledge::api::ReadRevision {
            number: self.snapshot.known_revision,
            include_unversioned: self.include_unversioned,
        }
    }

    /// One version-scoped lookup for already authorized, distinct sources.
    pub(super) async fn attach_current_processing<'a>(
        &self,
        sources: impl Iterator<Item = &'a mut super::api::ObservationCandidate>,
    ) -> Result<(), MemoryError> {
        self.store
            .attach_processing(
                sources
                    .map(|s| (s.episode.episode_id.as_str(), &mut s.processing))
                    .collect(),
            )
            .await
    }

    pub(super) async fn assertion_basis(
        &self,
        assertion: &super::episode_context_store::Assertion,
        tags: &[String],
    ) -> Result<Option<ObservationCandidate>, MemoryError> {
        self.store
            .select_visible_observation(&assertion.source, tags, Some(self), Some(assertion))
            .await?
            .map(|record| observation_candidate(&record, &assertion.source))
            .transpose()
    }

    pub(super) async fn visible_assertions(
        &self,
        lookup: super::episode_context_store::AssertionLookup,
        ids: &[&str],
        tags: &[String],
    ) -> Result<Vec<super::episode_context_store::Assertion>, MemoryError> {
        super::episode_context_store::visible_assertions(lookup, &self.store.db, ids, tags, self)
            .await
    }

    pub(super) async fn conflicts(
        &self,
        ids: Vec<&str>,
        tags: &[String],
    ) -> Result<(Vec<[super::api::ConflictQuote; 2]>, bool), MemoryError> {
        let Some(reader) = self.store.relations.as_deref().filter(|_| !ids.is_empty()) else {
            return Ok((vec![], false));
        };
        let mut vars = json!({"ids":ids,"allowed_tags":tags,"cutoff":self.snapshot.valid_at});
        let filter = temporal_filter(Some(self), &mut vars);
        super::episode_context_store::source_conflicts(
            &self.store.db,
            reader,
            self,
            tags,
            vars,
            &filter,
        )
        .await
    }

    pub fn with_window(
        mut self,
        axis: Option<WindowAxis>,
        from: Option<&str>,
        before: Option<&str>,
        query: &str,
    ) -> Result<Self, MemoryError> {
        self.window = Some(EvidenceWindow::resolve(axis, from, before, query)?);
        Ok(self)
    }

    pub(super) fn using_window(mut self, window: Option<EvidenceWindow>) -> Self {
        self.window = window;
        self
    }

    pub fn window(&self) -> Option<EvidenceWindow> {
        self.window
    }

    pub fn boundary(&self) -> &crate::models::ContextSnapshot {
        &self.snapshot
    }
}

impl EpisodeStoreClient {
    pub async fn observation_snapshot(
        &self,
        temporal: crate::models::TemporalContextQuery,
    ) -> Result<ObservationSnapshot<'_>, MemoryError> {
        let knowledge = crate::knowledge::KnowledgeStoreClient::from_bound(self.db.clone());
        let snapshot = super::api::resolve_snapshot(&knowledge, temporal).await?;
        Ok(self.pinned_observations(snapshot))
    }

    pub(super) fn pinned_observations(
        &self,
        snapshot: crate::models::ContextSnapshot,
    ) -> ObservationSnapshot<'_> {
        ObservationSnapshot {
            store: self,
            include_unversioned: false,
            window: None,
            snapshot,
        }
    }
}

trait ObservationScope: Send + Sync {
    fn store(&self) -> &EpisodeStoreClient;
    fn pinned(&self) -> Option<&ObservationSnapshot<'_>>;
}
impl ObservationScope for EpisodeStoreClient {
    fn store(&self) -> &EpisodeStoreClient {
        self
    }
    fn pinned(&self) -> Option<&ObservationSnapshot<'_>> {
        None
    }
}
impl ObservationScope for ObservationSnapshot<'_> {
    fn store(&self) -> &EpisodeStoreClient {
        self.store
    }
    fn pinned(&self) -> Option<&ObservationSnapshot<'_>> {
        Some(self)
    }
}

// A single dated occurrence can qualify a whole raw source. Never combine
// a query hit in one statement with a date in another. Day precision requires
// the complete UTC day to fit inside the requested interval.
const OCCURRENCE_DAY: &str = r"{
    LET $text = string::lowercase(string::trim(content));
    IF !string::matches($text, /^[a-zа-яё0-9 _-]+ (occurred on|happened on|произошло|произошла|произошел|произошёл) [0-9]{4}-[0-9]{2}-[0-9]{2}[.]?$/)
        OR string::matches($text, /(^| )(not|never|no|if|не|если)( |$)/) { RETURN false; };
    LET $day = string::split(string::split($text, '.')[0], ' ').last();
    IF !string::is_datetime($day) { RETURN false; };
    LET $start = type::datetime($day);
    RETURN ($window_from IS NULL OR $start >= type::datetime($window_from))
        AND ($window_before IS NULL OR $start + 1d <= type::datetime($window_before));
}";

fn temporal_filter(snapshot: Option<&ObservationSnapshot<'_>>, vars: &mut Value) -> String {
    let Some(view) = snapshot else {
        return "true".into();
    };
    vars["valid_at"] = json!(view.snapshot.valid_at);
    vars["known_revision"] = json!(view.snapshot.known_revision);
    vars["include_unversioned"] = json!(view.include_unversioned);
    let mut filter = super::queries::AT_REVISION.to_owned();
    let Some(window) = view.window else {
        return filter;
    };
    let instant = match window.axis {
        None => return filter,
        Some(WindowAxis::Event) => {
            vars["window_from"] = json!(window.from);
            vars["window_before"] = json!(window.before);
            return format!("{filter} AND {OCCURRENCE_DAY}");
        }
        Some(WindowAxis::Observation) => {
            filter.push_str(" AND t_ref IS NOT NONE AND t_ref IS NOT NULL");
            "t_ref"
        }
        Some(WindowAxis::Recording) => {
            // Apply both bounds in one lookup of the creation revision.
            filter.push_str(&format!(" AND array::len(({CREATION}"));
            "recorded_at"
        }
    };
    if let Some(from) = window.from {
        vars["window_from"] = json!(from);
        filter.push_str(&format!(" AND {instant} >= type::datetime($window_from)"));
    }
    if let Some(before) = window.before {
        vars["window_before"] = json!(before);
        filter.push_str(&format!(" AND {instant} < type::datetime($window_before)"));
    }
    if window.axis == Some(WindowAxis::Recording) {
        filter.push_str(" LIMIT 1)) = 1");
    }
    filter
}

#[async_trait::async_trait]
impl<T: ObservationScope> crate::memory::api::ObservationReader for T {
    async fn read_observation(
        &self,
        allowed_tags: &[String],
        public_id: &str,
    ) -> Result<Option<ObservationCandidate>, MemoryError> {
        let Some(record) = self
            .store()
            .select_visible_observation(public_id, allowed_tags, self.pinned(), None)
            .await?
        else {
            return Ok(None);
        };
        observation_candidate(&record, public_id).map(Some)
    }

    async fn load_processing(
        &self,
        episode_id: &str,
    ) -> Result<Option<ObservationProcessing>, MemoryError> {
        // Processing jobs are mutable and have no revisioned history.
        if self.pinned().is_some() {
            return Ok(None);
        }
        let mut state = None;
        self.store()
            .attach_processing([(episode_id, &mut state)].into())
            .await?;
        Ok(state)
    }
}

#[async_trait::async_trait]
impl<T: ObservationScope> crate::memory::api::ObservationSearch for T {
    async fn lookup_identities(
        &self,
        keys: &[&str],
        allowed_tags: &[String],
    ) -> Result<Vec<IdentityEvidence>, MemoryError> {
        let basis = BASIS_VISIBLE.as_str();
        let mut vars = json!({"keys": keys, "allowed_tags":allowed_tags});
        let filter = temporal_filter(self.pinned(), &mut vars);
        let rows = self.store().db.query(
            &format!("SELECT name_origin, identity_name AS name, identity_aliases AS aliases, (SELECT VALUE public_id FROM agent_source_identity WHERE episode_id = $parent.episode_id AND withdrawal_revision IS NONE LIMIT 1)[0] AS source_id
             FROM episode WHERE identity_keys CONTAINSANY $keys AND {RAW_VISIBLE} AND {filter}
             AND array::len((SELECT VALUE public_id FROM agent_source_identity WHERE episode_id = $parent.episode_id AND withdrawal_revision IS NONE AND {basis} LIMIT 1)) = 1
             AND (policy_tags IS NONE OR policy_tags IS NULL OR policy_tags = [] OR policy_tags CONTAINSANY $allowed_tags)
             ORDER BY source_id"),
            Some(vars)).await?;
        let bindings: Vec<IdentityEvidence> = serde_json::from_value(rows)
            .map_err(|_| MemoryError::Storage("invalid identity evidence".into()))?;
        if bindings
            .iter()
            .any(|binding| !valid_source_id(&binding.source_id))
        {
            return Err(MemoryError::Storage(
                "invalid identity evidence source".into(),
            ));
        }
        Ok(bindings)
    }

    async fn search_observations(
        &self,
        query: &str,
        allowed_tags: &[String],
        binding: Option<&IdentityEvidence>,
        literal: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ObservationCandidate>, MemoryError> {
        self.store()
            .search_agent_observations(query, allowed_tags, binding, literal, limit, self.pinned())
            .await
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

    /// Resolve a source identity within the bound namespace. The returned
    /// record is internal; callers must apply current visibility policy before
    /// disclosing any source data.
    pub async fn select_agent_observation(
        &self,
        public_id: &str,
    ) -> Result<Option<Value>, MemoryError> {
        self.select_visible_observation(public_id, &[], None, None)
            .await
    }

    async fn select_visible_observation(
        &self,
        public_id: &str,
        allowed_tags: &[String],
        snapshot: Option<&ObservationSnapshot<'_>>,
        assertion: Option<&super::episode_context_store::Assertion>,
    ) -> Result<Option<Value>, MemoryError> {
        if !valid_source_id(public_id) {
            return Ok(None);
        }
        let basis = BASIS_VISIBLE.as_str();
        let rows = self
            .db
            .query(
                &format!("SELECT episode_id, {SOURCE_LINKS} AS based_on, ({RAW_VISIBLE}) AS raw_visible FROM agent_source_identity WHERE withdrawal_revision IS NONE AND public_id = $public_id AND {basis} LIMIT 1"),
                Some(json!({"public_id": public_id,"allowed_tags":allowed_tags})),
            )
            .await?;
        let rows = rows.as_array().ok_or_else(|| {
            MemoryError::Storage("source identity lookup returned invalid rows".into())
        })?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        let sibling = if row["raw_visible"] == true {
            None
        } else {
            // Only a Knowledge-authorized, independent verbatim claim may
            // survive partial withdrawal. Never expose the mixed source.
            let Some(a) = assertion.filter(|a| {
                a.source == public_id && a.quote == a.content && !a.quote.trim().is_empty()
            }) else {
                return Ok(None);
            };
            Some(a)
        };
        let record_id = row
            .get("episode_id")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                MemoryError::Storage("source identity has invalid episode mapping".into())
            })?;
        crate::storage::require_record_kind(record_id, "episode")?;
        let key = record_id
            .strip_prefix("episode:")
            .ok_or_else(|| MemoryError::Storage("invalid episode mapping".into()))?;
        let mut vars = json!({"key":key});
        let filter = temporal_filter(snapshot, &mut vars);
        let source = self
            .db
            .query_rows(
                &format!("SELECT *, ({CREATION} LIMIT 1)[0] AS recorded_at FROM type::record('episode',$key) WHERE {filter}"),
                Some(vars),
            )
            .await?
            .into_iter()
            .next();
        let Some(mut source) = source else {
            if snapshot.is_some() {
                return Ok(None);
            }
            return Err(MemoryError::Storage(
                "source identity points to a missing episode".into(),
            ));
        };
        if source["episode_id"] != record_id {
            return Err(MemoryError::Storage("episode identity mismatch".into()));
        }
        if let Some(a) = sibling {
            if !source["content"]
                .as_str()
                .is_some_and(|body| body.lines().any(|line| line == a.quote))
            {
                return Ok(None);
            }
            source["content"] = json!(a.quote);
            source["source_info"] = json!({"based_on":[]});
            for key in [
                "agent_interpretation",
                "declared_origin",
                "external_source_ref",
            ] {
                source[key] = Value::Null;
            }
        } else {
            source["source_info"] = row.clone();
        }
        Ok(Some(source))
    }

    /// Internal lexical lookup under current source and dependency visibility.
    /// The caller still enforces the operation grant.
    async fn search_agent_observations(
        &self,
        query: &str,
        allowed_tags: &[String],
        binding: Option<&IdentityEvidence>,
        literal: Option<&str>,
        limit: usize,
        snapshot: Option<&ObservationSnapshot<'_>>,
    ) -> Result<Vec<ObservationCandidate>, MemoryError> {
        // A shared match is one source, not two independent pieces of evidence.
        let (predicate, score) = if literal.is_some() {
            (
                "(content @1@ $query OR content @2@ $literal)",
                "math::max([search::score(1) ?? 0, search::score(2) ?? 0])",
            )
        } else {
            ("content @1@ $query", "search::score(1)")
        };
        let mut vars = json!({
            "query": query, "literal":literal, "allowed_tags": allowed_tags,
            "unbound": binding.is_none(), "origin": binding.and_then(|b| b.name_origin.as_deref()), "limit": limit
        });
        let filter = temporal_filter(snapshot, &mut vars);
        // FTS statistics include later inserts. Only use term membership in
        // a pinned view, with a stable revision and identity ordering.
        let score = if snapshot.is_some() {
            "known_revision"
        } else {
            score
        };
        let basis = BASIS_VISIBLE.as_str();
        // Rank small references first. Only the bounded page needs full
        // episode content and creation timestamps. A dependency is not a vote.
        let sql = format!(
            "SELECT VALUE (SELECT *, $parent.source_info AS source_info,
                record::id(id) AS record_key, ({CREATION} LIMIT 1)[0] AS recorded_at FROM ONLY $parent.id)
             FROM (SELECT *, (array::len(source_info.based_on) > 0) AS derived FROM (
                SELECT id, episode_id, {score} AS score,
                    (SELECT public_id, {SOURCE_LINKS} AS based_on FROM agent_source_identity
                        WHERE episode_id = $parent.episode_id AND withdrawal_revision IS NONE AND {basis} LIMIT 1)[0] AS source_info
                FROM episode WHERE {predicate} AND {RAW_VISIBLE} AND {filter}
                AND ($unbound OR (name_origin ?? NULL) = $origin)
                AND (policy_tags IS NONE OR policy_tags IS NULL OR policy_tags = [] OR policy_tags CONTAINSANY $allowed_tags)
             ) WHERE source_info IS NOT NONE
             ORDER BY derived ASC, score DESC, episode_id ASC LIMIT $limit)"
        );
        let rows = self.db.query(&sql, Some(vars)).await?;
        let rows = rows
            .as_array()
            .ok_or_else(|| MemoryError::Storage("source search returned invalid rows".into()))?;
        let mut results = Vec::with_capacity(rows.len());
        for row in rows {
            let key = row["record_key"]
                .as_str()
                .ok_or_else(|| MemoryError::Storage("unsupported episode key".into()))?;
            if row["episode_id"] != format!("episode:{key}") {
                return Err(MemoryError::Storage("episode identity mismatch".into()));
            }
            let public_id = row["source_info"]["public_id"]
                .as_str()
                .filter(|id| valid_source_id(id))
                .ok_or_else(|| {
                    MemoryError::Storage("source episode has no identity mapping".into())
                })?;
            results.push(observation_candidate(row, public_id)?);
        }
        if snapshot.is_some() {
            return Ok(results);
        }
        let positions = results
            .iter_mut()
            .map(|candidate| {
                (
                    candidate.episode.episode_id.as_str(),
                    &mut candidate.processing,
                )
            })
            .collect();
        self.attach_processing(positions).await?;
        Ok(results)
    }

    /// One bounded lookup for the selected sources. Old lifecycle jobs have no
    /// processing version and cannot certify completion for an observation.
    async fn attach_processing(
        &self,
        mut positions: std::collections::HashMap<&str, &mut Option<ObservationProcessing>>,
    ) -> Result<(), MemoryError> {
        if positions.is_empty() {
            return Ok(());
        }
        let ids = positions.keys().copied().collect::<Vec<_>>();
        let rows = self.db.query(
            "SELECT episode_id, status, mentions FROM event_projection_job WHERE episode_id IN $ids AND processing_version = $version",
            Some(json!({"ids":ids, "version": AGENT_ENRICHMENT_VERSION})),
        ).await?;
        #[derive(serde::Deserialize)]
        struct JobState {
            episode_id: String,
            status: String,
            mentions: Option<Vec<(usize, usize)>>,
        }
        let states: Vec<JobState> = serde_json::from_value(rows)
            .map_err(|_| MemoryError::Storage("invalid observation processing rows".into()))?;
        for state in states {
            let slot = positions.remove(state.episode_id.as_str()).ok_or_else(|| {
                MemoryError::Storage("unexpected observation job identity".into())
            })?;
            *slot = Some(match state.status.as_str() {
                "pending" | "awaiting_policy" | "leased" => ObservationProcessing::Pending,
                "completed" => ObservationProcessing::Complete {
                    mentions: state.mentions.ok_or_else(|| {
                        MemoryError::Storage("missing observation processing output".into())
                    })?,
                },
                "dead_letter" => ObservationProcessing::Failed,
                _ => {
                    return Err(MemoryError::Storage(
                        "unknown observation processing status".into(),
                    ));
                }
            });
        }
        Ok(())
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

    fn prepare_agent_observation(
        record_id: &str,
        public_id: &str,
        content: Value,
    ) -> Result<
        (
            String,
            Value,
            crate::knowledge::revisions::KnowledgeRevisionMetadata,
        ),
        MemoryError,
    > {
        crate::storage::require_record_kind(record_id, "episode")?;
        let fields = content
            .as_object()
            .ok_or_else(|| MemoryError::Validation("episode must be an object".into()))?;
        if fields.keys().any(|key| {
            !matches!(
                key.as_str(),
                "episode_id"
                    | "source_type"
                    | "source_id"
                    | "content"
                    | "t_ref"
                    | "t_ingested"
                    | "policy_tags"
                    | "source_lineage"
                    | "source_group"
                    | "source_position"
                    | "agent_interpretation"
                    | "declared_origin"
                    | "external_source_ref"
                    | "valid_from_hint"
                    | "name_origin"
                    | "identity_name"
                    | "identity_aliases"
                    | "identity_keys"
            )
        }) {
            return Err(MemoryError::Validation(
                "episode contains an unsupported field".into(),
            ));
        }
        if content.get("episode_id").and_then(Value::as_str) != Some(record_id) {
            return Err(MemoryError::Validation(
                "episode identity does not match record id".into(),
            ));
        }
        if !valid_source_id(public_id) {
            return Err(MemoryError::Validation(
                "invalid public source identity".into(),
            ));
        }
        let (mutation_sql, mut variables, revision) = crate::knowledge::revisions::prepare_create(
            record_id,
            content,
            crate::memory::queries::EPISODE_TEMPORAL_FIELDS,
            crate::knowledge::revisions::KnowledgeRevisionKind::Episode,
        )?;
        let bindings = variables.as_object_mut().ok_or_else(|| {
            MemoryError::Storage("episode mutation bindings must be an object".into())
        })?;
        bindings.insert("__agent_public_id".into(), json!(public_id));
        bindings.insert("__agent_episode_id".into(), json!(record_id));
        let source_sql = format!(
            "{mutation_sql}; CREATE agent_source_identity SET public_id = $__agent_public_id, episode_id = $__agent_episode_id"
        );
        Ok((source_sql, variables, revision))
    }

    async fn read_committed_agent_observation(
        &self,
        record_id: &str,
        public_id: &str,
    ) -> Result<Value, MemoryError> {
        let mapping = self.db.query(
            "SELECT public_id, episode_id FROM agent_source_identity WHERE public_id = $public_id AND episode_id = $episode_id LIMIT 1",
            Some(json!({"public_id": public_id, "episode_id": record_id})),
        ).await?;
        if mapping.as_array().is_none_or(Vec::is_empty) {
            return Err(MemoryError::Conflict(
                "source identity does not match the committed episode".into(),
            ));
        }
        self.db
            .select_one(record_id)
            .await?
            .ok_or_else(|| MemoryError::Storage("committed observation is missing".into()))
    }

    /// Imports and watched files already have a stable episode identity.
    /// Publish an opaque source in the same revision without queuing a second job.
    pub(crate) async fn create_imported_source(
        &self,
        record_id: &str,
        content: Value,
    ) -> Result<(), MemoryError> {
        self.commit_source(record_id, &new_source_id(), content, None)
            .await
    }

    async fn commit_source(
        &self,
        record_id: &str,
        public_id: &str,
        content: Value,
        resource: Option<&str>,
    ) -> Result<(), MemoryError> {
        let (sql, variables, revision) =
            Self::prepare_agent_observation(record_id, public_id, content)?;
        if let Some(resource_id) = resource {
            #[cfg(feature = "streamable-http")]
            return self
                .commit_episode_with_event(sql, variables, revision, resource_id)
                .await;
            #[cfg(not(feature = "streamable-http"))]
            {
                let _ = (resource_id, revision);
                return Err(MemoryError::Unavailable("outbox unavailable".into()));
            }
        }
        let script = crate::knowledge::revisions::revision_transaction_script(&sql, "");
        self.db.transaction_query(&script, Some(variables)).await
    }

    /// Commit an episode and its agent-facing source identity.
    pub async fn create_agent_observation(
        &self,
        record_id: &str,
        public_id: &str,
        content: Value,
    ) -> Result<Value, MemoryError> {
        self.commit_source(record_id, public_id, content, None)
            .await?;
        self.read_committed_agent_observation(record_id, public_id)
            .await
    }

    /// Internal stdio-style item commit. Callers must reserve and authorize the
    /// request first. The transaction also schedules enrichment.
    pub async fn create_agent_observation_with_receipt(
        &self,
        request_id: &str,
        item_index: usize,
        record_id: &str,
        public_id: &str,
        content: Value,
    ) -> Result<AgentItemOutcome, MemoryError> {
        self.create_agent_item(AgentItemInput {
            request_id,
            item_index,
            record_id,
            public_id,
            content,
            references: SourceReferences {
                source_ids: &[],
                allowed_tags: &[],
            },
        })
        .await
    }

    pub(super) async fn visible_references(
        &self,
        ids: &std::collections::BTreeSet<&str>,
        allowed_tags: &[String],
    ) -> Result<std::collections::HashSet<String>, MemoryError> {
        if ids.is_empty() {
            return Ok(Default::default());
        }
        let rows = self
            .db
            .query(
                &VISIBLE_REFERENCES,
                Some(json!({
                    "__agent_source_refs": ids,
                    "allowed_tags": allowed_tags,
                })),
            )
            .await?;
        let invalid =
            || MemoryError::Storage("source reference lookup returned invalid rows".into());
        let mut visible: std::collections::HashSet<String> =
            serde_json::from_value(rows).map_err(|_| invalid())?;
        let claims = ids
            .iter()
            .filter(|id| valid_public_id(id, "claim_"))
            .collect::<Vec<_>>();
        if !claims.is_empty() {
            let check = basis_check("[public_id]");
            let rows=self.db.query(&format!("SELECT VALUE public_id FROM agent_assertion_identity WHERE public_id IN $ids AND {check}"),Some(json!({"ids":claims,"allowed_tags":allowed_tags}))).await?;
            visible.extend(serde_json::from_value::<Vec<String>>(rows).map_err(|_| invalid())?);
        }
        Ok(visible)
    }

    pub(super) async fn admissible_basis(
        &self,
        ids: &[String],
        tags: &[String],
    ) -> Result<bool, MemoryError> {
        let ids = ids.iter().collect::<std::collections::BTreeSet<_>>();
        let rows = self
            .db
            .query(
                &format!("RETURN [{}]", ADMISSIBLE_BASIS.as_str()),
                Some(json!({"__agent_source_refs":ids,"allowed_tags":tags})),
            )
            .await?;
        rows[0]
            .as_bool()
            .ok_or_else(|| MemoryError::Storage("invalid evidence check".into()))
    }

    /// Commit an item and its accessible source references in one transaction.
    pub async fn create_agent_item(
        &self,
        input: AgentItemInput<'_>,
    ) -> Result<AgentItemOutcome, MemoryError> {
        self.commit_agent_observation_with_receipt(input, None, None, None)
            .await
    }

    /// HTTP variant: commit the receipt and outbox event with the source.
    #[cfg(feature = "streamable-http")]
    pub async fn create_agent_observation_with_receipt_and_event(
        &self,
        request_id: &str,
        item_index: usize,
        record_id: &str,
        public_id: &str,
        content: Value,
        resource_id: &str,
    ) -> Result<AgentItemOutcome, MemoryError> {
        self.create_agent_item_with_event(
            AgentItemInput {
                request_id,
                item_index,
                record_id,
                public_id,
                content,
                references: SourceReferences {
                    source_ids: &[],
                    allowed_tags: &[],
                },
            },
            resource_id,
        )
        .await
    }

    /// HTTP commit uses the same item and reference checks as stdio.
    #[cfg(feature = "streamable-http")]
    pub async fn create_agent_item_with_event(
        &self,
        input: AgentItemInput<'_>,
        resource_id: &str,
    ) -> Result<AgentItemOutcome, MemoryError> {
        self.commit_agent_observation_with_receipt(input, Some(resource_id), None, None)
            .await
    }

    pub(super) async fn correction_target(
        &self,
        id: &str,
        lineage: &str,
        content: &str,
        start: Option<chrono::DateTime<chrono::Utc>>,
        request: &str,
        index: usize,
    ) -> Result<Option<crate::knowledge::claims::CorrectionTarget>, MemoryError> {
        let receipt = self.read_agent_item_outcome(request, index).await?;
        let replay = match &receipt {
            Some(
                AgentItemOutcome::Stored(source)
                | AgentItemOutcome::StoredWithWarning {
                    source_id: source, ..
                },
            ) => Some(source.as_str()),
            Some(AgentItemOutcome::Rejected(_) | AgentItemOutcome::Unfinished) => return Ok(None),
            None => None,
        };
        crate::knowledge::claims::CorrectionTarget::resolve(
            &self.db, id, lineage, content, start, replay,
        )
        .await
    }

    pub(super) async fn commit_agent_observation_with_receipt(
        &self,
        input: AgentItemInput<'_>,
        resource_id: Option<&str>,
        lease: Option<super::api::RememberLease<'_>>,
        correction: Option<crate::knowledge::claims::CorrectionTarget>,
    ) -> Result<AgentItemOutcome, MemoryError> {
        let AgentItemInput {
            request_id,
            item_index,
            record_id,
            public_id,
            content,
            references,
        } = input;
        let index = i64::try_from(item_index)
            .map_err(|_| MemoryError::Validation("item index is too large".into()))?;
        if let Some(outcome) = self
            .read_agent_item_outcome_index(request_id, index)
            .await?
        {
            return Ok(outcome);
        }
        let (source_sql, mut variables, mut revision) =
            Self::prepare_agent_observation(record_id, public_id, content)?;
        let bindings = variables.as_object_mut().ok_or_else(|| {
            MemoryError::Storage("episode mutation bindings must be an object".into())
        })?;
        bindings.insert("__agent_request_id".into(), json!(request_id));
        bindings.insert("__agent_item_index".into(), json!(index));
        let source_refs: std::collections::BTreeSet<&str> =
            references.source_ids.iter().map(String::as_str).collect();
        bindings.insert("__agent_source_refs".into(), json!(source_refs));
        bindings.insert("allowed_tags".into(), json!(references.allowed_tags));
        // The public source id is server-assigned and unique for an episode.  Its
        // restricted alphabet makes this versioned job identity unambiguous.
        bindings.insert(
            "__agent_job_id".into(),
            json!(format!("remember:v{AGENT_ENRICHMENT_VERSION}:{public_id}")),
        );
        bindings.insert(
            "__agent_job_version".into(),
            json!(AGENT_ENRICHMENT_VERSION),
        );
        bindings.insert(
            "__agent_job_created_at".into(),
            json!(chrono::Utc::now().to_rfc3339()),
        );
        bindings.insert(
            "__agent_job_max_attempts".into(),
            json!(crate::platform::durable_work::DEFAULT_MAX_ATTEMPTS),
        );
        bindings.insert(
            "__agent_job_status".into(),
            json!(if resource_id.is_some() {
                "awaiting_policy"
            } else {
                "pending"
            }),
        );
        let correction_sql = correction
            .map(|target| target.bind(bindings, &mut revision))
            .unwrap_or_default();
        let guard = lease_guard(lease, &mut variables);
        let admissible = ADMISSIBLE_BASIS.as_str();
        let mutation = format!(
            "{guard}LET $__request = SELECT VALUE request_id FROM agent_request WHERE request_id = $__agent_request_id LIMIT 1; \
             IF array::len($__request) != 1 {{ THROW 'agent request is missing'; }}; \
             LET $__receipt = SELECT VALUE request_id FROM agent_request_item WHERE request_id = $__agent_request_id AND item_index = $__agent_item_index LIMIT 1; \
             IF array::len($__receipt) != 0 {{ THROW 'agent item already committed'; }}; \
             IF array::len($__agent_source_refs) > 0 {{ \
                 IF !({admissible}) {{ THROW 'referenced source is unavailable'; }}; \
             }}; \
             {source_sql}; {correction_sql} \
             FOR $__ref IN $__agent_source_refs {{ CREATE agent_source_dependency SET source_id = $__agent_public_id, target_source_id = $__ref; }}; \
             CREATE agent_request_item SET request_id = $__agent_request_id, item_index = $__agent_item_index, source_id = $__agent_public_id; \
             CREATE type::record('event_projection_job', $__agent_job_id) SET job_id = $__agent_job_id, episode_id = $__agent_episode_id, processing_version = $__agent_job_version, status = $__agent_job_status, attempts = 0, max_attempts = $__agent_job_max_attempts, origin_kind = 'unknown', created_at = $__agent_job_created_at"
        );
        #[cfg(feature = "streamable-http")]
        let write = if let Some(resource_id) = resource_id {
            self.commit_episode_with_event(mutation, variables, revision, resource_id)
                .await
        } else {
            let script = crate::knowledge::revisions::revision_transaction_script_with_affected_ids(
                &mutation,
                "",
                &revision.affected_record_ids_sql,
            );
            self.db.transaction_query(&script, Some(variables)).await
        };
        #[cfg(not(feature = "streamable-http"))]
        let write = {
            let _ = resource_id;
            let script = crate::knowledge::revisions::revision_transaction_script_with_affected_ids(
                &mutation,
                "",
                &revision.affected_record_ids_sql,
            );
            self.db.transaction_query(&script, Some(variables)).await
        };
        if write.is_ok() {
            crate::observability::record_knowledge_write();
        }
        match self
            .read_agent_item_outcome_index(request_id, index)
            .await?
        {
            Some(outcome) => Ok(outcome),
            None => match write {
                Err(error) => Err(error),
                Ok(()) => Err(MemoryError::Storage(
                    "committed item receipt is missing".into(),
                )),
            },
        }
    }

    /// Persist a terminal rejection without creating a source or revision.
    /// Callers must reserve and authorize the request before this operation or replay.
    pub async fn reject_agent_observation(
        &self,
        request_id: &str,
        item_index: usize,
        rejection: ItemRejection,
    ) -> Result<AgentItemOutcome, MemoryError> {
        self.reject_with_lease(request_id, item_index, rejection, None)
            .await
    }

    pub(super) async fn reject_with_lease(
        &self,
        request_id: &str,
        item_index: usize,
        rejection: ItemRejection,
        lease: Option<super::api::RememberLease<'_>>,
    ) -> Result<AgentItemOutcome, MemoryError> {
        let index = i64::try_from(item_index)
            .map_err(|_| MemoryError::Validation("item index is too large".into()))?;
        if let Some(outcome) = self
            .read_agent_item_outcome_index(request_id, index)
            .await?
        {
            return Ok(outcome);
        }
        if rejection.code.trim().is_empty()
            || rejection.message.trim().is_empty()
            || rejection
                .field
                .as_ref()
                .is_some_and(|field| field.trim().is_empty())
        {
            return Err(MemoryError::Validation(
                "rejection details must not be blank".into(),
            ));
        }
        let mut variables = json!({"request_id":request_id, "item_index":index, "code":rejection.code, "message":rejection.message, "field":rejection.field});
        let guard = lease_guard(lease, &mut variables);
        let sql = "LET $__request = SELECT VALUE request_id FROM agent_request WHERE request_id = $request_id LIMIT 1; \
             IF array::len($__request) != 1 { THROW 'agent request is missing'; }; \
             LET $__receipt = SELECT VALUE request_id FROM agent_request_item WHERE request_id = $request_id AND item_index = $item_index LIMIT 1; \
             IF array::len($__receipt) != 0 { THROW 'agent item already committed'; }; \
             CREATE agent_request_item SET request_id = $request_id, item_index = $item_index, rejection_code = $code, rejection_message = $message, rejection_field = $field ?? NONE";
        let write = self
            .db
            .transaction_query(&format!("{guard}{sql}"), Some(variables))
            .await;

        match self
            .read_agent_item_outcome_index(request_id, index)
            .await?
        {
            Some(outcome) => Ok(outcome),
            None => match write {
                Err(error) => Err(error),
                Ok(()) => Err(MemoryError::Storage(
                    "committed item receipt is missing".into(),
                )),
            },
        }
    }

    /// Read a terminal outcome only after the caller has reauthorized the request.
    pub async fn read_agent_item_outcome(
        &self,
        request_id: &str,
        item_index: usize,
    ) -> Result<Option<AgentItemOutcome>, MemoryError> {
        let index = i64::try_from(item_index)
            .map_err(|_| MemoryError::Validation("item index is too large".into()))?;
        self.read_agent_item_outcome_index(request_id, index).await
    }

    async fn read_agent_item_outcome_index(
        &self,
        request_id: &str,
        item_index: i64,
    ) -> Result<Option<AgentItemOutcome>, MemoryError> {
        let rows = self.db.query(
            "SELECT source_id, rejection_code, rejection_message, rejection_field FROM agent_request_item WHERE request_id = $request_id AND item_index = $item_index LIMIT 1",
            Some(json!({"request_id": request_id, "item_index": item_index})),
        ).await?;
        let rows = rows.as_array().ok_or_else(|| {
            MemoryError::Storage("item receipt lookup returned invalid rows".into())
        })?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        let source_id = row.get("source_id").and_then(Value::as_str);
        let code = row.get("rejection_code").and_then(Value::as_str);
        let message = row.get("rejection_message").and_then(Value::as_str);
        let field = row.get("rejection_field").and_then(Value::as_str);
        match (source_id, code, message, field) {
            (Some(source_id), None, None, None) => {
                // A receipt attests a commit. Its caller checks current reference
                // access separately, including when masking a prior success.
                let state = self.db.query(&format!(
                    "SELECT VALUE (withdrawal_revision IS NONE AND {RAW_VISIBLE})
                     FROM agent_source_identity WHERE public_id = $id
                     AND array::len((SELECT VALUE episode_id FROM episode WHERE episode_id = $parent.episode_id LIMIT 1)) = 1 LIMIT 1"
                ), Some(json!({"id":source_id}))).await?;
                match state[0].as_bool() {
                    Some(true) => Ok(Some(AgentItemOutcome::Stored(source_id.to_owned()))),
                    Some(false) => Ok(Some(AgentItemOutcome::Rejected(ItemRejection {
                        code: "source_unavailable".into(),
                        message: "The stored source is unavailable.".into(),
                        field: None,
                    }))),
                    None => Err(MemoryError::Storage(
                        "item receipt points to a missing source".into(),
                    )),
                }
            }
            (None, Some(code), Some(message), field)
                if !code.trim().is_empty() && !message.trim().is_empty() =>
            {
                Ok(Some(AgentItemOutcome::Rejected(ItemRejection {
                    code: code.to_owned(),
                    message: message.to_owned(),
                    field: field.map(str::to_owned),
                })))
            }
            _ => Err(MemoryError::Storage(
                "item receipt has invalid outcome".into(),
            )),
        }
    }

    /// Commit an observation and its change event in the same transaction.
    #[cfg(feature = "streamable-http")]
    pub async fn create_agent_observation_with_event(
        &self,
        record_id: &str,
        public_id: &str,
        content: Value,
        resource_id: &str,
    ) -> Result<Value, MemoryError> {
        self.commit_source(record_id, public_id, content, Some(resource_id))
            .await?;
        self.read_committed_agent_observation(record_id, public_id)
            .await
    }

    /// Create an episode and publish its app invalidation in the same tenant
    /// transaction. This method is used only by the HTTP runtime; stdio keeps
    /// the historical direct-create path because its namespace has no outbox
    /// contract.
    #[cfg(feature = "streamable-http")]
    pub(crate) async fn create_with_event(
        &self,
        record_id: &str,
        content: Value,
        resource_id: &str,
    ) -> Result<(), MemoryError> {
        self.commit_source(record_id, &new_source_id(), content, Some(resource_id))
            .await
    }

    #[cfg(feature = "streamable-http")]
    async fn commit_episode_with_event(
        &self,
        mutation_sql: String,
        variables: Value,
        revision: crate::knowledge::revisions::KnowledgeRevisionMetadata,
        resource_id: &str,
    ) -> Result<(), MemoryError> {
        let mutation =
            crate::platform::persistence::outbox::TenantMutation::new(mutation_sql, variables)?;
        crate::platform::persistence::outbox::commit_revisioned_tenant_mutation_with_event(
            &self.db,
            mutation,
            crate::platform::persistence::outbox::TenantChangeEvent {
                sequence: 0,
                resource_id: resource_id.to_owned(),
                revision: 1,
                change_kind: "episode_created".into(),
                created_at: chrono::Utc::now(),
            },
            revision,
            &self.db.fault_injector,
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
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use crate::memory::episode_store::EpisodeStoreClient;
    use crate::shared::temporal::normalize_dt;
    use crate::storage::{DbClient, SurrealDbClient};

    async fn make_db() -> Arc<SurrealDbClient> {
        let db_name = format!(
            "episode_store_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let db_client = Arc::new(
            SurrealDbClient::connect_in_memory_with_namespaces(
                &db_name,
                &["org".to_string()],
                "warn",
            )
            .await
            .expect("connect in memory db"),
        );
        db_client
            .apply_migrations("org")
            .await
            .expect("apply migrations");
        #[cfg(feature = "streamable-http")]
        db_client
            .execute_migration_script(
                include_str!("../../migrations/042_tenant_change_event.surql"),
                "org",
            )
            .await
            .expect("apply HTTP outbox migration");
        db_client
    }

    async fn seed_fact(db_client: &Arc<SurrealDbClient>, fact_id: &str, invalidated: bool) {
        let now = normalize_dt(chrono::Utc::now());
        let embedding = vec![0.1f64; 1536];
        db_client
            .create(
                fact_id,
                json!({
                    "fact_id": fact_id,
                    "fact_type": "note",
                    "content": format!("content {fact_id}"),
                    "quote": format!("content {fact_id}"),
                    "source_episode": "episode:seed",
                    "t_valid": now,
                    "t_ingested": now,
                    "confidence": 0.9,
                    "index_keys": [],
                    "access_count": 0,
                    "entity_links": [],
                    "scope": "org",
                    "policy_tags": [],
                    "provenance": {"source_episode": "episode:seed"},
                    "embedding": embedding,
                    "embedding_provider": "legacy-test",
                    "embedding_model": "legacy-model",
                    "embedding_dimension": 1536,
                    "embedding_signature": Some("embsig:test"),
                    "embedding_updated_at": now,
                    "t_invalid": if invalidated {
                        Some(now)
                    } else {
                        None
                    },
                }),
                "org",
                crate::knowledge::queries::FACT_TEMPORAL_FIELDS,
            )
            .await
            .expect("seed fact should succeed");
    }

    #[cfg(feature = "streamable-http")]
    #[tokio::test]
    async fn lost_http_acknowledgement_recovers_the_committed_item_receipt() {
        use crate::memory::request_store::RequestStoreClient;
        use crate::platform::fault_injection::{FailOnceAt, FaultPoint};
        use crate::storage::BoundDbClient;

        let db = make_db().await;
        let request = RequestStoreClient::new(db.clone(), "org")
            .reserve_remember("owner", "retry", &json!({"items":[{"content":"original"}]}))
            .await
            .expect("reserve");
        let fault = Arc::new(FailOnceAt::new(FaultPoint::OutboxMutationCommitted));
        let mut bound = BoundDbClient::new(db.clone(), "org");
        bound.set_fault_injector(fault.clone());
        let outcome = EpisodeStoreClient::from_bound(bound)
            .create_agent_observation_with_receipt_and_event(
                &request,
                0,
                "episode:lost",
                "src_lost",
                json!({"episode_id":"episode:lost","source_type":"observation",
                       "source_id":"lost","content":"original","policy_tags":[],
                       "t_ingested":"2026-01-01T00:00:00Z"}),
                "ui://memory/apps/ingestion_review",
            )
            .await
            .expect("recover by request and position after commit");
        assert_eq!(fault.consumed(), 1);
        assert_eq!(outcome, super::AgentItemOutcome::Stored("src_lost".into()));
        let events = db
            .query(
                "SELECT VALUE change_kind FROM tenant_change_event",
                None,
                "org",
            )
            .await
            .expect("outbox");
        assert_eq!(events, json!(["episode_created"]));
    }

    #[cfg(feature = "streamable-http")]
    #[tokio::test]
    async fn create_with_event_commits_episode_revision_and_event_atomically() {
        let db_client = make_db().await;
        let store = EpisodeStoreClient::new(db_client.clone(), "org");
        let content = json!({
            "episode_id": "episode:outbox_test",
            "source_type": "inline",
            "source_id": "outbox_test",
            "content": "hello",
            "policy_tags": [],
            "t_ref": "2026-11-21T00:00:00Z",
            "t_ingested": "2026-11-21T00:00:00Z",
        });
        store
            .create_with_event(
                "episode:outbox_test",
                content.clone(),
                "ui://memory/apps/ingestion_review",
            )
            .await
            .expect("episode and event commit");
        store
            .create_with_event(
                "episode:outbox_test",
                content,
                "ui://memory/apps/ingestion_review",
            )
            .await
            .expect("repeat of the same episode commit is idempotent");
        let conflicting = store
            .create_with_event(
                "episode:outbox_test",
                json!({
                    "episode_id": "episode:outbox_test",
                    "source_type": "inline",
                    "source_id": "outbox_test",
                    "content": "different committed content",
                    "policy_tags": [],
                    "t_ref": "2026-11-21T00:00:00Z",
                    "t_ingested": "2026-11-21T00:00:00Z",
                }),
                "ui://memory/apps/ingestion_review",
            )
            .await;
        assert!(
            conflicting.is_err(),
            "same record id cannot be rewritten as a new create"
        );

        let episode = db_client
            .select_one("episode:outbox_test", "org")
            .await
            .expect("select episode")
            .expect("episode exists");
        assert_eq!(episode["content"], "hello");
        assert_eq!(episode["known_revision"], 1);
        let events = db_client
            .query(
                "SELECT * FROM tenant_change_event WHERE resource_id = $resource",
                Some(json!({"resource": "ui://memory/apps/ingestion_review"})),
                "org",
            )
            .await
            .expect("select event");
        let events: Vec<serde_json::Value> = serde_json::from_value(events).expect("parse events");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["change_kind"], "episode_created");
        let revisions = db_client
            .query(
                "SELECT revision, affected_record_ids FROM knowledge_revision",
                None,
                "org",
            )
            .await
            .expect("read commit ledger");
        assert_eq!(revisions.as_array().map(Vec::len), Some(1));
        assert_eq!(revisions[0]["revision"], 1);
        assert_eq!(
            revisions[0]["affected_record_ids"],
            json!(["episode:outbox_test"])
        );
        let clock = db_client
            .query(
                "SELECT VALUE latest_revision FROM knowledge_revision_clock:active LIMIT 1",
                None,
                "org",
            )
            .await
            .expect("read revision clock");
        assert_eq!(clock, json!([1]));
    }

    #[tokio::test]
    async fn count_episodes_returns_zero_for_empty_store() {
        let db_client = make_db().await;
        let store = EpisodeStoreClient::new(db_client, "org");

        let count = store.count_episodes().await.expect("count episodes");

        assert_eq!(count, 0);
    }

    async fn seed_episode(store: &EpisodeStoreClient, record_id: &str, t_ingested: &str) {
        store
            .create(
                record_id,
                json!({
                    "episode_id": record_id,
                    "source_type": "inline",
                    "source_id": record_id,
                    "content": format!("content {record_id}"),
                    "policy_tags": [],
                    "t_ref": "2026-01-01T00:00:00Z",
                    "t_ingested": t_ingested,
                }),
            )
            .await
            .expect("seed episode should succeed");
    }

    async fn mapped_source_fixture(public_id: &str) -> EpisodeStoreClient {
        let store = EpisodeStoreClient::new(make_db().await, "org");
        seed_episode(&store, "episode:old-one", "2026-01-01T00:00:00Z").await;
        store.db.query(
            "CREATE agent_source_identity SET public_id = $public_id, episode_id = 'episode:old-one'",
            Some(json!({"public_id": public_id})),
        ).await.expect("seed mapping");
        store
    }

    #[tokio::test]
    async fn source_integrity_search_preserves_existing_opaque_id() {
        use crate::memory::api::{PolicyTagVisibility, search_observations};
        let store = mapped_source_fixture("src_old").await;
        crate::storage::map_identity_pages(&store.db, false)
            .await
            .unwrap();
        let hits = search_observations(&store, &PolicyTagVisibility::new(vec![]), "content", 1)
            .await
            .unwrap()
            .items;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].source_id, "src_old");
    }

    #[tokio::test]
    async fn source_integrity_search_refuses_record_keys_in_public_ids() {
        use crate::memory::api::{PolicyTagVisibility, search_observations};
        let store = mapped_source_fixture("src_episode:old-one").await;
        let result =
            search_observations(&store, &PolicyTagVisibility::new(vec![]), "content", 1).await;
        assert!(matches!(result, Err(crate::MemoryError::Storage(_))));
    }

    #[tokio::test]
    async fn source_integrity_rejects_mismatched_addressed_episode() {
        let store = mapped_source_fixture("src_old").await;
        store
            .db
            .query(
                "UPDATE episode:⟨old-one⟩ SET episode_id = 'episode:other'",
                None,
            )
            .await
            .unwrap();
        let result = store.select_agent_observation("src_old").await;
        assert!(matches!(result, Err(crate::MemoryError::Storage(_))));
    }

    #[tokio::test]
    async fn source_integrity_conversion_refuses_embedded_record_key() {
        let store = mapped_source_fixture("src_episode:old-one").await;
        assert!(
            crate::storage::map_identity_pages(&store.db, false)
                .await
                .is_err()
        );
    }

    /// An empty store has never learned anything, which reads as absent.
    #[tokio::test]
    async fn newest_t_ingested_returns_none_for_empty_store() {
        let db_client = make_db().await;
        let store = EpisodeStoreClient::new(db_client, "org");

        let newest = store.newest_t_ingested().await.expect("newest t_ingested");

        assert_eq!(newest, None);
    }

    /// The newest ingest time across episodes, not an arbitrary row.
    #[tokio::test]
    async fn newest_t_ingested_returns_max_t_ingested() {
        let db_client = make_db().await;
        let store = EpisodeStoreClient::new(db_client.clone(), "org");
        seed_episode(&store, "episode:old", "2026-01-10T10:00:00Z").await;
        seed_episode(&store, "episode:new", "2026-03-10T10:00:00Z").await;
        seed_episode(&store, "episode:middle", "2026-02-10T10:00:00Z").await;

        let newest = store
            .newest_t_ingested()
            .await
            .expect("newest t_ingested")
            .expect("episodes were seeded");

        assert_eq!(
            newest,
            chrono::DateTime::parse_from_rfc3339("2026-03-10T10:00:00Z")
                .expect("literal is RFC 3339")
                .with_timezone(&chrono::Utc)
        );
    }

    #[tokio::test]
    async fn active_facts_by_episode_returns_empty_when_fact_table_missing() {
        let db_name = format!(
            "episode_store_unmigrated_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let db_client = Arc::new(
            SurrealDbClient::connect_in_memory_with_namespaces(
                &db_name,
                &["org".to_string()],
                "warn",
            )
            .await
            .expect("connect in memory db"),
        );
        let store =
            crate::knowledge::graph_store::KnowledgeGraphStore::new(db_client.clone(), "org");
        let cutoff = normalize_dt(chrono::Utc::now());

        let facts = store
            .select_active_facts_by_episode("episode:seed", &cutoff, 10)
            .await
            .expect("must not error on missing table");
        assert!(facts.is_empty());
    }

    #[tokio::test]
    async fn active_facts_by_episode_filters_invalidated_and_limits() {
        let db_client = make_db().await;
        seed_fact(&db_client, "fact:1", false).await;
        seed_fact(&db_client, "fact:2", true).await;
        seed_fact(&db_client, "fact:3", false).await;
        let store =
            crate::knowledge::graph_store::KnowledgeGraphStore::new(db_client.clone(), "org");
        let cutoff = normalize_dt(chrono::Utc::now() + chrono::Duration::seconds(1));

        let facts = store
            .select_active_facts_by_episode("episode:seed", &cutoff, 2)
            .await
            .expect("select active facts");
        let ids: Vec<&str> = facts
            .iter()
            .filter_map(|record| record.get("fact_id").and_then(|v| v.as_str()))
            .collect();
        // Invalidated fact:2 excluded; limit 2 caps the page.
        assert_eq!(ids, vec!["fact:1", "fact:3"]);
    }
}
