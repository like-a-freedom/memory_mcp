//! Memory bounded context — public interface.
//!
//! Memory owns episode ingestion, recall and assembly,
//! explanation, lifecycle and procedures. Source episodes and
//! provenance survive derived-knowledge changes.
//!
//! Use cases here take the narrow ports a consumer actually
//! needs rather than a shared service container: an ingest
//! caller needs [`IngestionPort`] and nothing else, and a
//! resolve caller needs [`EntityResolutionPort`] plus
//! [`RateLimitPort`]. The policy that a refused caller never
//! reaches the resolver lives in the use case, not in a
//! container.

pub(crate) use super::continuation::RecallPayload;
pub use super::continuation::{RecallPages, SourcePage};
pub(crate) use super::projection::project_local;
#[cfg(feature = "streamable-http")]
pub(crate) use super::projection::project_tenant_source;
pub use super::retrieval::{EvidenceWindow, WindowAxis};
pub use super::visible_graph::VisibleGraph;
pub use crate::memory::capabilities::retract::{
    RetractAuthority, RetractOutcome, WithdrawalStore, retract,
};
use chrono::{DateTime, Utc};

use crate::error::MemoryError;
pub use crate::memory::capabilities::remember::{
    BatchPosition, BatchWriter, IdentityAssertion, RememberAuthority, RememberBatch, RememberItem,
    RememberLease, SubmittedBatch, remember_batch,
};
use crate::memory::lifecycle_workers::LifecycleHandles;
use crate::models::{
    AssembledContextItem, ContextAssemblyResult, ExtractResult, TemporalContextQuery,
};

/// Episode ingestion dependency.
#[async_trait::async_trait]
pub trait IngestionPort: Send + Sync {
    /// Persist source material as an episode and return its ID.
    ///
    /// The whole request travels through the port, including the
    /// caller identity, because the rate-limit charge is part of
    /// ingestion and must not be duplicated by a caller that also
    /// wants the access policy applied.
    async fn ingest_episode(
        &self,
        request: crate::models::IngestRequest,
        access: Option<crate::models::AccessPayload>,
    ) -> Result<String, MemoryError>;
}

/// Durable admission of an original observation.
#[async_trait::async_trait]
pub trait ObservationWriter: Send + Sync {
    async fn write_observation(
        &self,
        content: &str,
        access: Option<crate::models::AccessPayload>,
    ) -> Result<String, MemoryError>;
}

/// Resolve visibility once before computing either side, including counts.
pub async fn visible_diff(
    db: crate::storage::BoundDbClient,
    request: crate::knowledge::diff_types::DiffRequest,
) -> Result<crate::knowledge::diff_types::DiffView, MemoryError> {
    let mut facts = crate::knowledge::KnowledgeStoreClient::from_bound(db.clone())
        .scan_facts()
        .await?;
    let sources = super::EpisodeContextStore::from_bound(db);
    sources
        .retain_visible_sources(
            &mut facts,
            &crate::models::AccessPayload::default(),
            |row| row["source_episode"].as_str().unwrap_or_default(),
        )
        .await?;
    Ok(crate::knowledge::diff::build_diff(&facts, request))
}

/// A stored app session cannot grant access to previously rendered source text.
pub(crate) async fn inspect_source_record(
    sources: &super::EpisodeContextStore,
    record: crate::storage::RecordLookup,
) -> Result<Option<serde_json::Value>, MemoryError> {
    let Some(record) = record else {
        return Ok(None);
    };
    let Some(source) = record
        .get("source_episode")
        .or_else(|| record.get("episode_id"))
        .and_then(serde_json::Value::as_str)
        .filter(|id| !id.is_empty())
    else {
        return Ok(None);
    };
    let withheld = sources
        .withheld_sources(
            std::iter::once(source),
            &crate::models::AccessPayload::default(),
        )
        .await?;
    Ok(withheld
        .is_empty()
        .then_some(serde_json::Value::Object(record)))
}

/// The first accepted observation and its assigned durable source identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationReceipt {
    pub index: usize,
    pub source_id: String,
}

/// Internal source lookup; selection is always bound to the active namespace.
#[async_trait::async_trait]
pub trait ObservationReader: Send + Sync {
    async fn read_observation(
        &self,
        allowed_tags: &[String],
        public_id: &str,
    ) -> Result<Option<ObservationCandidate>, MemoryError>;

    /// Only resolve job state after the source passes the visibility check.
    async fn load_processing(
        &self,
        episode_id: &str,
    ) -> Result<Option<ObservationProcessing>, MemoryError>;
}

/// The source of a name assertion is distinct from the source of an attribute.
#[derive(
    schemars::JsonSchema, Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize,
)]
pub struct IdentityEvidence {
    #[serde(skip_serializing)]
    pub(crate) name_origin: Option<String>,
    pub source_id: String,
    pub name: String,
    pub aliases: Vec<String>,
}

/// Evidence belongs to the query, even when no attribute can be selected.
#[derive(schemars::JsonSchema, Debug, PartialEq, Eq, serde::Serialize)]
pub enum SubjectMatch {
    Unbound,
    Resolved {
        matched: String,
        bindings: Vec<IdentityEvidence>,
    },
    Ambiguous(Vec<IdentityEvidence>),
}

#[derive(Debug, PartialEq, Eq)]
pub struct ObservationSelection {
    pub items: Vec<RecalledObservation>,
    pub subject: SubjectMatch,
}

/// Scope limitations describe the selector, never the number or existence
/// of records that the caller cannot see.
#[derive(schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceLimitation {
    UnversionedSources,
    UnversionedProcessing,
    ProcessingPending,
    ProcessingFailed,
    IncompleteCitation,
    UnverifiedBasis,
    AmbiguousAxis,
    ExplicitOccurrenceDaysOnly,
    DatedObservationsOnly,
    AmbiguousSubject,
    Truncated,
}

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub struct ConflictQuote {
    pub source_id: String,
    pub claim_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    serde::Deserialize,
    serde::Serialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RecallDetail {
    Brief,
    #[default]
    Standard,
    Full,
}

pub enum RecallRequest {
    Resume(String),
    Select {
        selector: RecallSelector,
        detail: RecallDetail,
        boundary: RecallBoundary,
        window: Option<EvidenceWindow>,
    },
}

pub enum RecallSelector {
    Query(String),
    Ids(Vec<String>),
}
pub enum RecallBoundary {
    Snapshot(String),
    Times {
        valid_at: Option<DateTime<Utc>>,
        known_at: Option<DateTime<Utc>>,
    },
}

impl From<Option<&str>> for RecallBoundary {
    fn from(snapshot: Option<&str>) -> Self {
        match snapshot {
            Some(key) => Self::Snapshot(key.into()),
            None => Self::Times {
                valid_at: None,
                known_at: None,
            },
        }
    }
}

pub struct ObservationExcerpt<'a> {
    pub source_id: &'a str,
    pub content: &'a str,
    pub attribution: &'a ObservationAttribution,
    pub processing: Option<&'a ObservationProcessing>,
    pub observed_at: Option<DateTime<Utc>>,
    pub recorded_at: Option<DateTime<Utc>>,
    /// Unicode scalar offset within the original source.
    pub next_offset: Option<usize>,
}

pub struct SourceView<'a> {
    pub items: Vec<Option<ObservationExcerpt<'a>>>,
    pub subject: Option<&'a SubjectMatch>,
    pub conflicts: &'a [[ConflictQuote; 2]],
    pub snapshot: &'a crate::models::ContextSnapshot,
    pub effective_window: Option<EvidenceWindow>,
    pub limitations: Vec<SourceLimitation>,
}

/// Any limitation makes coverage partial. An unapplied range is never
/// returned as an effective filter, even when candidates were found.
#[derive(Debug)]
pub struct SourceRead<T> {
    pub conflicts: Vec<[ConflictQuote; 2]>,
    pub selection: T,
    pub snapshot: crate::models::ContextSnapshot,
    pub effective_window: Option<EvidenceWindow>,
    pub limitations: Vec<SourceLimitation>,
}

impl super::episode_store::ObservationSnapshot<'_> {
    fn source_read<T>(&self, selection: T) -> SourceRead<T> {
        let mut limitations = vec![SourceLimitation::UnversionedSources];
        if let Some(window) = self.window() {
            match window.axis {
                None => limitations.push(SourceLimitation::AmbiguousAxis),
                Some(WindowAxis::Event) => {
                    limitations.push(SourceLimitation::ExplicitOccurrenceDaysOnly)
                }
                Some(WindowAxis::Observation) => {
                    limitations.push(SourceLimitation::DatedObservationsOnly)
                }
                Some(WindowAxis::Recording) => {}
            }
        }
        SourceRead {
            conflicts: vec![],
            selection,
            snapshot: self.boundary().clone(),
            effective_window: self.window().filter(|w| w.axis.is_some()),
            limitations,
        }
    }

    async fn attach_conflicts<T>(
        &self,
        mut read: SourceRead<T>,
        visibility: &PolicyTagVisibility,
        sources: impl FnOnce(&mut T) -> Vec<&mut RecalledObservation>,
    ) -> Result<SourceRead<T>, MemoryError> {
        let visible = sources(&mut read.selection);
        // Disclose only dependencies already returned to this reader.
        if visible.iter().any(|s| !s.attribution.based_on.is_empty()) {
            read.limitations.push(SourceLimitation::UnverifiedBasis);
        }
        let ids = visible.iter().map(|s| s.source_id.as_str()).collect();
        let (pairs, truncated) = self.conflicts(ids, visibility.allowed_tags()).await?;
        if pairs.iter().flatten().any(|side| side.quote.is_none()) {
            read.limitations.push(SourceLimitation::IncompleteCitation);
        }
        for source in visible {
            source.check_interpretation(&pairs);
        }
        read.conflicts = pairs;
        if truncated && !read.limitations.contains(&SourceLimitation::Truncated) {
            read.limitations.push(SourceLimitation::Truncated);
        }
        Ok(read)
    }

    pub async fn search_sources(
        &self,
        visibility: &PolicyTagVisibility,
        query: &str,
        limit: usize,
    ) -> Result<SourceRead<ObservationSelection>, MemoryError> {
        if limit == 0 {
            return Err(MemoryError::Validation(
                "source limit must be positive".into(),
            ));
        }
        let selection =
            search_observations(self, visibility, query, limit.saturating_add(1)).await?;
        let mut read = self.source_read(selection);
        if matches!(read.selection.subject, SubjectMatch::Ambiguous(_)) {
            read.limitations.push(SourceLimitation::AmbiguousSubject);
        }
        if read.selection.items.len() > limit {
            read.selection.items.truncate(limit);
            read.limitations.push(SourceLimitation::Truncated);
        }
        self.attach_conflicts(read, visibility, |selected| {
            selected.items.iter_mut().collect()
        })
        .await
    }

    pub async fn read_sources(
        &self,
        visibility: &PolicyTagVisibility,
        ids: &[String],
    ) -> Result<SourceRead<Vec<Option<RecalledObservation>>>, MemoryError> {
        self.addressed_sources(visibility, ids, false).await
    }

    pub(super) async fn addressed_sources(
        &self,
        visibility: &PolicyTagVisibility,
        ids: &[String],
        live_processing: bool,
    ) -> Result<SourceRead<Vec<Option<RecalledObservation>>>, MemoryError> {
        if ids.is_empty() || !bounded_ids(ids) {
            return Err(MemoryError::Validation(
                "invalid addressed selection".into(),
            ));
        }
        let requested: Vec<_> = ids
            .iter()
            .map(String::as_str)
            .filter(|id| id.starts_with("claim_"))
            .collect();
        let assertions = self
            .visible_assertions(
                super::episode_context_store::AssertionLookup::ById,
                &requested,
                visibility.allowed_tags(),
            )
            .await?;
        let mut first = std::collections::HashMap::new();
        let mut sources = Vec::with_capacity(ids.len());
        for (index, id) in ids.iter().enumerate() {
            let source = if *first.entry(id).or_insert(index) == index {
                if let Some(a) = assertions.iter().find(|a| a.id == *id) {
                    match self.assertion_basis(a, visibility.allowed_tags()).await? {
                        Some(candidate)
                            if a.cites(&candidate.episode.content)
                                && visibility.may_read(&candidate.episode).await? =>
                        {
                            Some(candidate)
                        }
                        _ => None,
                    }
                } else {
                    visible_observation(self, visibility, id).await?
                }
            } else {
                None
            };
            sources.push(source);
        }
        if live_processing {
            self.attach_current_processing(
                sources
                    .iter_mut()
                    .zip(ids)
                    .filter_map(|(source, id)| source.as_mut().filter(|s| s.source_id == *id)),
            )
            .await?;
        }
        // Move each body once and only clone it for an explicit repeated position.
        let mut positions: Vec<Option<RecalledObservation>> = Vec::with_capacity(ids.len());
        for (index, source) in sources.into_iter().enumerate() {
            let original = first[&ids[index]];
            positions.push(if original == index {
                source.map(RecalledObservation::from_candidate)
            } else {
                positions[original].clone()
            });
        }
        let mut read = self.source_read(positions);
        if !live_processing {
            read.limitations
                .push(SourceLimitation::UnversionedProcessing);
        } else {
            for (source, id) in read.selection.iter().zip(ids) {
                let Some(source) = source.as_ref().filter(|s| s.source_id == *id) else {
                    continue;
                };
                let limitation = match source.processing {
                    Some(ObservationProcessing::Pending) => SourceLimitation::ProcessingPending,
                    Some(ObservationProcessing::Failed) => SourceLimitation::ProcessingFailed,
                    Some(ObservationProcessing::Complete { .. }) => continue,
                    None => SourceLimitation::UnversionedProcessing,
                };
                if !read.limitations.contains(&limitation) {
                    read.limitations.push(limitation)
                }
            }
        }
        let mut read = self
            .attach_conflicts(read, visibility, |selected| {
                selected.iter_mut().flatten().collect()
            })
            .await?;
        for (id, position) in ids.iter().zip(&mut read.selection) {
            if let Some(source) = position
                && let Some(assertion) = assertions.iter().find(|a| a.id == *id)
            {
                source.render_claim(assertion);
            }
        }
        Ok(read)
    }
}

/// A storage candidate is still subject to the current source-visibility policy.
pub struct ObservationCandidate {
    pub attribution: ObservationAttribution,
    pub recorded_at: Option<DateTime<Utc>>,
    pub processing: Option<ObservationProcessing>,
    pub source_id: String,
    pub episode: crate::models::Episode,
}

#[async_trait::async_trait]
pub trait ObservationSearch: Send + Sync {
    async fn lookup_identities(
        &self,
        keys: &[&str],
        allowed_tags: &[String],
    ) -> Result<Vec<IdentityEvidence>, MemoryError>;

    async fn search_observations(
        &self,
        query: &str,
        allowed_tags: &[String],
        binding: Option<&IdentityEvidence>,
        literal: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ObservationCandidate>, MemoryError>;
}

pub(crate) fn valid_retry_key(key: &str) -> bool {
    !key.trim().is_empty() && key.len() <= 512
}

pub(crate) fn valid_withdrawal_reason(reason: &str) -> bool {
    !reason.trim().is_empty() && reason.len() <= 4096
}

/// Bound every receipt position before queue admission or reservation.
pub(crate) fn bounded_observations(mut sizes: impl ExactSizeIterator<Item = usize>) -> bool {
    (1..=64).contains(&sizes.len()) && sizes.all(|bytes| bytes <= 256 * 1024)
}

/// Bound work and the maximum echoed ID bytes before processing a selection.
pub(crate) fn bounded_ids(ids: &[String]) -> bool {
    ids.len() <= 64
        && ids
            .iter()
            .all(|id| !id.trim().is_empty() && id.len() <= 128)
}

/// Trusted, caller-specific source visibility decision.
#[async_trait::async_trait]
pub trait ObservationVisibility: Send + Sync {
    /// Unknown policies grant no tagged ancestors.
    fn basis_tags(&self) -> &[String] {
        &[]
    }

    async fn may_read(&self, source: &crate::models::Episode) -> Result<bool, MemoryError>;
}

/// Applies the existing source-tag policy to an explicitly trusted tag set.
/// Operation grants and durable withdrawal are separate required checks.
pub struct PolicyTagVisibility {
    access: crate::models::AccessPayload,
}

impl PolicyTagVisibility {
    pub fn new(allowed_tags: Vec<String>) -> Self {
        Self {
            access: crate::models::AccessPayload {
                allowed_tags: Some(allowed_tags),
                ..Default::default()
            },
        }
    }

    pub(super) fn allowed_tags(&self) -> &[String] {
        self.access.allowed_tags.as_deref().unwrap_or_default()
    }
}

#[async_trait::async_trait]
impl ObservationVisibility for PolicyTagVisibility {
    fn basis_tags(&self) -> &[String] {
        self.allowed_tags()
    }

    async fn may_read(&self, source: &crate::models::Episode) -> Result<bool, MemoryError> {
        let tags: Vec<&str> = source.policy_tags.iter().map(String::as_str).collect();
        Ok(crate::memory::retrieval::filtering::policy_tags_allowed(
            &tags,
            &self.access,
        ))
    }
}

/// Background processing is independent of source durability.
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationProcessing {
    Pending,
    /// First exact match per name as half-open UTF-8 byte ranges in the source.
    Complete {
        mentions: Vec<(usize, usize)>,
    },
    Failed,
}

/// Textual grounding only. No status turns agent commentary into evidence.
#[derive(schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InterpretationStatus {
    Unverified,
    Verbatim,
    ConflictsWithSource,
}

/// Submitted context, separate from the verbatim observation. Never
/// interpret a declared origin or external reference as verified authority.
#[derive(schemars::JsonSchema, Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct ObservationAttribution {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub based_on: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interpretation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interpretation_status: Option<InterpretationStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declared_origin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
}

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ClaimEvidence {
    pub source_id: String,
    pub quote: String,
}

/// Addressed source output, excluding storage identifiers and policy metadata.
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RecalledObservation {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<ClaimEvidence>,
    #[serde(skip_serializing_if = "ObservationAttribution::is_empty")]
    pub attribution: ObservationAttribution,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub processing: Option<ObservationProcessing>,
    #[serde(rename = "id")]
    pub source_id: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observed_at: Option<DateTime<Utc>>,
    /// Absent when a legacy episode has no verifiable creation revision.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recorded_at: Option<DateTime<Utc>>,
}

impl ObservationAttribution {
    fn is_empty(&self) -> bool {
        self.based_on.is_empty()
            && self.interpretation.is_none()
            && self.declared_origin.is_none()
            && self.source_ref.is_none()
    }
}

impl super::episode_context_store::Assertion {
    pub(super) fn cites(&self, content: &str) -> bool {
        !self.quote.trim().is_empty() && content.contains(&self.quote)
    }
}

impl RecalledObservation {
    fn check_interpretation(&mut self, pairs: &[[ConflictQuote; 2]]) {
        let Some(text) = self.attribution.interpretation.as_deref() else {
            return;
        };
        // Require an explicit visible conflict and exact opposing quote.
        // Overlapping names and lexical negation prove nothing.
        if pairs.iter().any(|pair| {
            pair.iter().any(|side| {
                side.source_id == self.source_id && side.quote.as_deref().is_some_and(|q| q != text)
            }) && pair
                .iter()
                .any(|side| side.source_id != self.source_id && side.quote.as_deref() == Some(text))
        }) {
            self.attribution.interpretation_status =
                Some(InterpretationStatus::ConflictsWithSource);
        }
    }

    pub(super) fn render_claim(&mut self, assertion: &super::episode_context_store::Assertion) {
        self.evidence.push(ClaimEvidence {
            source_id: self.source_id.clone(),
            quote: assertion.quote.clone(),
        });
        self.source_id.clone_from(&assertion.id);
        self.content.clone_from(&assertion.content);
        self.processing = None;
    }

    pub(super) fn from_candidate(candidate: ObservationCandidate) -> Self {
        let ObservationCandidate {
            mut attribution,
            source_id,
            episode,
            processing,
            recorded_at,
        } = candidate;
        attribution.interpretation_status = attribution.interpretation.as_deref().map(|text| {
            if episode.content == text || episode.content.lines().any(|line| line == text) {
                InterpretationStatus::Verbatim
            } else {
                InterpretationStatus::Unverified
            }
        });
        Self {
            evidence: vec![],
            attribution,
            source_id,
            processing,
            content: episode.content,
            observed_at: episode.t_ref,
            recorded_at,
        }
    }
}

/// Search currently visible sources. Operation grants, withdrawal and historical
/// selection must be enforced before this internal use case is exposed.
pub async fn search_observations(
    search: &(impl ObservationSearch + ?Sized),
    visibility: &PolicyTagVisibility,
    query: &str,
    limit: usize,
) -> Result<ObservationSelection, MemoryError> {
    if query.trim().is_empty() || limit == 0 {
        return Err(MemoryError::Validation(
            "search query and limit must not be empty".into(),
        ));
    }
    super::retrieval::select_visible_observations(search, visibility, query, limit).await
}

/// Resolve one source without distinguishing absent from inaccessible entries.
/// The caller must enforce the operation grant and withdrawal policy before
/// exposing this internal result through a transport.
pub async fn recall_observation(
    reader: &(impl ObservationReader + ?Sized),
    visibility: &(impl ObservationVisibility + ?Sized),
    public_id: &str,
) -> Result<Option<RecalledObservation>, MemoryError> {
    let Some(mut source) = visible_observation(reader, visibility, public_id).await? else {
        return Ok(None);
    };
    source.processing = reader.load_processing(&source.episode.episode_id).await?;
    Ok(Some(RecalledObservation::from_candidate(source)))
}

async fn visible_observation(
    reader: &(impl ObservationReader + ?Sized),
    visibility: &(impl ObservationVisibility + ?Sized),
    public_id: &str,
) -> Result<Option<ObservationCandidate>, MemoryError> {
    let Some(source) = reader
        .read_observation(visibility.basis_tags(), public_id)
        .await?
    else {
        return Ok(None);
    };
    if !visibility.may_read(&source.episode).await? {
        return Ok(None);
    }
    Ok(Some(source))
}

/// Admit one source observation.
pub async fn remember_observation(
    writer: &(impl ObservationWriter + ?Sized),
    content: &str,
    access: Option<crate::models::AccessPayload>,
) -> Result<ObservationReceipt, MemoryError> {
    if content.trim().is_empty() {
        return Err(MemoryError::Validation(
            "observation content must not be blank".into(),
        ));
    }
    let source_id = writer.write_observation(content, access).await?;
    Ok(ObservationReceipt {
        index: 0,
        source_id,
    })
}

/// Token-bucket access policy.
pub trait RateLimitPort: Send + Sync {
    /// Charge one access to `caller`, or refuse it.
    fn check(&self, caller: Option<&str>) -> Result<(), MemoryError>;
}

/// Knowledge-owned entity resolution, injected into memory.
#[async_trait::async_trait]
pub trait EntityResolutionPort: Send + Sync {
    /// Resolve a candidate to a canonical entity ID, reporting
    /// whether the entity was created.
    async fn resolve_or_create(
        &self,
        candidate: crate::models::EntityCandidate,
    ) -> Result<(String, bool), MemoryError>;
}

/// Resolve one entity candidate.
#[derive(Debug, Clone)]
pub struct ResolveCommand {
    pub candidate: crate::models::EntityCandidate,
    pub caller_id: Option<String>,
}

/// Resolve an entity candidate through the injected ports.
///
/// The rate limit is charged first, so a refused caller never
/// reaches the resolver and never triggers a write.
pub async fn resolve_entity(
    resolver: &(impl EntityResolutionPort + ?Sized),
    rate_limit: &(impl RateLimitPort + ?Sized),
    command: &ResolveCommand,
) -> Result<(String, bool), MemoryError> {
    rate_limit.check(command.caller_id.as_deref())?;
    resolver.resolve_or_create(command.candidate.clone()).await
}

/// Ingest one episode through the injected port.
///
/// The rate-limit charge lives inside the ingestion port rather than
/// here, so a caller that also enforces the access policy would
/// debit the shared bucket twice.
pub async fn ingest_episode(
    ingestion: &(impl IngestionPort + ?Sized),
    request: crate::models::IngestRequest,
    access: Option<crate::models::AccessPayload>,
) -> Result<String, MemoryError> {
    ingestion.ingest_episode(request, access).await
}

/// Recall dependency: the multi-tier retrieval pipeline.
#[async_trait::async_trait]
pub trait ContextRetrievalPort: Send + Sync {
    /// Retrieve the context items for a query.
    async fn retrieve(
        &self,
        command: &RecallCommand,
    ) -> Result<Vec<AssembledContextItem>, MemoryError>;
}

/// Assemble context for one query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecallCommand {
    pub query: String,
    pub budget: i32,
    pub caller_id: Option<String>,
}

/// Recall context through the injected retrieval port.
///
/// The access policy is charged first, so a rate-limited caller
/// never runs the (read-heavy) retrieval pipeline.
pub async fn recall_context(
    retrieval: &(impl ContextRetrievalPort + ?Sized),
    rate_limit: &(impl RateLimitPort + ?Sized),
    command: &RecallCommand,
) -> Result<Vec<AssembledContextItem>, MemoryError> {
    rate_limit.check(command.caller_id.as_deref())?;
    retrieval.retrieve(command).await
}

/// Revision-bounded recall dependency.
#[async_trait::async_trait]
pub trait TemporalContextRetrievalPort: Send + Sync {
    async fn retrieve_temporal(
        &self,
        request: &crate::models::AssembleContextRequest,
        temporal: TemporalContextQuery,
    ) -> Result<ContextAssemblyResult, MemoryError>;
}

pub(super) async fn resolve_snapshot(
    store: &crate::knowledge::KnowledgeStoreClient,
    temporal: TemporalContextQuery,
) -> Result<crate::models::ContextSnapshot, MemoryError> {
    let captured_now = crate::shared::temporal::now();
    let valid_at = temporal.valid_at.unwrap_or(captured_now);
    let (known_at, known_revision) = match (temporal.known_revision, temporal.known_at) {
        (None, Some(at)) => (at, store.revision_at(at).await?),
        (revision, _) => {
            // An omitted knowledge bound means the committed head. The
            // database's monotone commit clock may lead the caller's clock.
            let revision = match revision {
                Some(exact) => exact,
                None => store.latest_revision().await?,
            };
            (
                store.recorded_at_revision(revision, captured_now).await?,
                revision,
            )
        }
    };

    Ok(crate::models::ContextSnapshot {
        valid_at,
        known_at,
        known_revision,
    })
}

/// Recall input that preserves the independent validity and knowledge axes.
pub struct TemporalRecallCommand {
    pub request: crate::models::AssembleContextRequest,
    pub temporal: TemporalContextQuery,
}

/// Enters historical recall after charging the same caller rate limit as the
/// current retrieval path.
pub async fn recall_temporal_context(
    retrieval: &(impl TemporalContextRetrievalPort + ?Sized),
    rate_limit: &(impl RateLimitPort + ?Sized),
    command: &TemporalRecallCommand,
) -> Result<ContextAssemblyResult, MemoryError> {
    let access = crate::models::AccessPayload::from_payload(command.request.access.clone());
    rate_limit.check(access.and_then(|payload| payload.caller_id).as_deref())?;
    retrieval
        .retrieve_temporal(&command.request, command.temporal)
        .await
}

/// Extraction dependency: entities, facts and relationships from
/// a stored episode.
#[async_trait::async_trait]
pub trait EpisodeExtractionPort: Send + Sync {
    /// Whether the episode exists.
    async fn episode_exists(&self, episode_id: &str) -> Result<bool, MemoryError>;

    /// Extract from a known-present episode, returning the result
    /// together with the source episode the caller needs for
    /// audit logging.
    async fn extract(&self, command: &ExtractCommand<'_>) -> Result<ExtractedEpisode, MemoryError>;
}

/// An extraction result plus the episode it was derived from.
#[derive(Debug, Clone, Default)]
pub struct ExtractedEpisode {
    /// The source episode, when the owner could load it.
    pub episode: Option<crate::models::Episode>,
    pub result: ExtractResult,
}

/// Extract entities and facts from one episode.
#[derive(Debug, Clone)]
pub struct ExtractCommand<'a> {
    pub episode_id: String,
    /// Caller-supplied NER labels; `None` uses the default
    /// extractor configuration.
    pub zero_shot_labels: Option<&'a [String]>,
    pub caller_id: Option<String>,
}

/// Extract from an episode through the injected port.
///
/// Order is deliberate: the access policy is charged, the
/// episode is verified, and only then is extraction run. A
/// refused caller or a missing episode never runs the (model
/// backed) extractor.
pub async fn extract_from_episode(
    extraction: &(impl EpisodeExtractionPort + ?Sized),
    rate_limit: &(impl RateLimitPort + ?Sized),
    command: &ExtractCommand<'_>,
) -> Result<ExtractedEpisode, MemoryError> {
    rate_limit.check(command.caller_id.as_deref())?;

    if !extraction.episode_exists(&command.episode_id).await? {
        return Err(MemoryError::NotFound("episode_id not found".into()));
    }

    extraction.extract(command).await
}

/// Whether a canonical record exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredRecord {
    Present,
    Absent,
}

/// Explanation dependency: provenance citation for assembled
/// context items.
#[async_trait::async_trait]
pub trait ExplanationPort: Send + Sync {
    /// Explain one context pack, citing sources.
    async fn explain(
        &self,
        request: crate::models::ExplainRequest,
    ) -> Result<Vec<crate::models::ExplainItem>, MemoryError>;
}

/// Explain a context pack through the injected port.
///
/// The rate limit is charged first so a refused caller cannot
/// trigger the (read-heavy) provenance pipeline.
pub async fn explain_context(
    explanation: &(impl ExplanationPort + ?Sized),
    rate_limit: &(impl RateLimitPort + ?Sized),
    request: crate::models::ExplainRequest,
    caller_id: Option<String>,
) -> Result<Vec<crate::models::ExplainItem>, MemoryError> {
    rate_limit.check(caller_id.as_deref())?;
    explanation.explain(request).await
}

/// Invalidate one fact.
///
/// `t_invalid` is the caller-supplied valid time; the
/// transaction time stays server-owned.
#[derive(Debug, Clone)]
pub struct InvalidationRequest {
    pub fact_id: String,
    pub t_invalid: DateTime<Utc>,
    pub reason: String,
    pub caller_id: Option<String>,
}

/// Invalidate one fact by closing its bi-temporal validity.
///
/// This is the single owner of the close decision: the port
/// carries the close out, and the policy that decides *what*
/// gets closed and in which order lives here.
#[async_trait::async_trait]
pub trait InvalidationPort: Send + Sync {
    /// Look up a record to verify it exists.
    async fn find_record(&self, record_id: &str) -> Result<StoredRecord, MemoryError>;

    /// Close a fact and all derived claim projections in one visibility
    /// boundary. The caller supplies valid time; the storage owner assigns
    /// transaction time and the knowledge revision.
    async fn close_fact_and_claims(
        &self,
        fact_id: &str,
        t_invalid: DateTime<Utc>,
        reason: &str,
    ) -> Result<(), MemoryError>;

    /// Drop the assembled-context cache.
    async fn invalidate_assembled_context(&self) -> Result<(), MemoryError>;
}

/// Invalidate one fact.
///
/// Order is deliberate and observable: rate limit, target kind,
/// record-id shape, existence check, atomic fact-and-claim close,
/// cache invalidation.
///
/// The target kind is checked here rather than in a store: this
/// use case is what states that invalidation applies to facts, and
/// that invariant must hold no matter which store answers the
/// existence check. A record id naming any other kind is refused
/// before the close owner is reached, so a caller's string can
/// never select a different aggregate's table.
pub async fn invalidate_fact(
    port: &(impl InvalidationPort + ?Sized),
    rate_limit: &(impl RateLimitPort + ?Sized),
    request: &InvalidationRequest,
) -> Result<(), MemoryError> {
    rate_limit.check(request.caller_id.as_deref())?;

    crate::storage::require_record_kind(&request.fact_id, "fact")?;

    if port.find_record(&request.fact_id).await? == StoredRecord::Absent {
        return Err(MemoryError::NotFound("fact_id not found".into()));
    }

    port.close_fact_and_claims(&request.fact_id, request.t_invalid, &request.reason)
        .await?;
    port.invalidate_assembled_context().await?;
    Ok(())
}

/// Run one memory-owned confidence-decay pass using its narrow lifecycle handles.
pub async fn run_decay(
    handles: &LifecycleHandles<'_>,
    threshold: f64,
    half_life_days: f64,
) -> Result<usize, MemoryError> {
    crate::memory::lifecycle_workers::decay::run_decay_pass(handles, threshold, half_life_days)
        .await
}

/// Run one memory-owned episode archival pass using its narrow lifecycle handles.
pub async fn run_archival(
    handles: &LifecycleHandles<'_>,
    age_days: u32,
) -> Result<usize, MemoryError> {
    crate::memory::lifecycle_workers::archival::run_archival_pass(handles, age_days).await
}

/// Rebuild communities through the knowledge-owned graph store.
pub async fn rebuild_communities(handles: &LifecycleHandles<'_>) -> Result<usize, MemoryError> {
    crate::memory::lifecycle_workers::run_community_rebuild_pass(handles).await
}

/// Run one memory-owned stock-level pass using its narrow lifecycle handles.
pub async fn run_stock(
    handles: &LifecycleHandles<'_>,
) -> Result<crate::memory::lifecycle_types::StockLevels, MemoryError> {
    crate::memory::lifecycle_workers::stock::run_stock_pass(handles).await
}

/// Filesystem discovery dependencies. Snapshot tokens describe metadata, never content.
#[async_trait::async_trait]
pub trait InboxReconciliationPort: Send + Sync {
    /// Enumerate regular source files without following links.
    async fn snapshot(&self) -> Vec<(std::path::PathBuf, String)>;
    /// Run the durable candidate pipeline; false leaves the file pending.
    async fn discover(&self, path: &std::path::Path) -> bool;
    /// Stop discovery between files.
    fn cancelled(&self) -> bool;
}

/// Reconcile dropped watcher events without rereading unchanged files.
pub async fn reconcile_inbox(
    port: &impl InboxReconciliationPort,
    observed: &mut std::collections::HashMap<std::path::PathBuf, String>,
) {
    let snapshot = port.snapshot().await;
    if port.cancelled() {
        return;
    }
    let present = snapshot
        .iter()
        .map(|(path, _)| path.clone())
        .collect::<std::collections::HashSet<_>>();
    for (path, fingerprint) in snapshot {
        if port.cancelled() {
            return;
        }
        if observed.get(&path) == Some(&fingerprint) {
            continue;
        }
        if port.discover(&path).await {
            // A concurrent rewrite must remain visible on the next scan. Recording
            // post-read metadata would acknowledge bytes discovery never consumed.
            observed.insert(path, fingerprint);
        }
    }
    if !port.cancelled() {
        observed.retain(|path, _| present.contains(path));
    }
}

#[cfg(test)]
mod inbox_reconciliation_tests {
    use super::*;
    use std::sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };
    struct Source {
        files: Mutex<Vec<(std::path::PathBuf, String)>>,
        calls: AtomicUsize,
        rewrite: AtomicBool,
        stopped: AtomicBool,
    }
    impl Source {
        fn new(rewrite: bool) -> Self {
            Self {
                files: Mutex::new(vec![("note.txt".into(), "A".into())]),
                calls: AtomicUsize::new(0),
                rewrite: AtomicBool::new(rewrite),
                stopped: AtomicBool::new(false),
            }
        }
    }
    #[async_trait::async_trait]
    impl InboxReconciliationPort for Source {
        async fn snapshot(&self) -> Vec<(std::path::PathBuf, String)> {
            self.files.lock().expect("files").clone()
        }
        async fn discover(&self, _: &std::path::Path) -> bool {
            self.calls.fetch_add(1, Ordering::Relaxed);
            // The durable read has completed before the next revision arrives.
            if self.rewrite.swap(false, Ordering::Relaxed) {
                self.files.lock().expect("files")[0].1 = "B".into();
            }
            true
        }
        fn cancelled(&self) -> bool {
            self.stopped.load(Ordering::Relaxed)
        }
    }
    #[tokio::test]
    async fn a_rewrite_after_read_remains_pending_for_the_next_scan() {
        let source = Source::new(true);
        let mut observed = std::collections::HashMap::new();
        reconcile_inbox(&source, &mut observed).await;
        reconcile_inbox(&source, &mut observed).await;
        assert_eq!(
            source.calls.load(Ordering::Relaxed),
            2,
            "revision B must not be acknowledged by the read of A"
        );
    }
    #[tokio::test]
    async fn unchanged_source_is_discovered_once_without_watcher_events() {
        let source = Source::new(false);
        let mut observed = std::collections::HashMap::new();
        reconcile_inbox(&source, &mut observed).await;
        reconcile_inbox(&source, &mut observed).await;
        assert_eq!(source.calls.load(Ordering::Relaxed), 1);
    }
    #[tokio::test]
    async fn renamed_directory_is_discovered_as_new_source_lineage() {
        let source = Source::new(false);
        let mut observed = std::collections::HashMap::new();
        reconcile_inbox(&source, &mut observed).await;
        source.files.lock().expect("files")[0].0 = "renamed/note.txt".into();
        reconcile_inbox(&source, &mut observed).await;
        assert_eq!(source.calls.load(Ordering::Relaxed), 2);
        assert!(observed.contains_key(std::path::Path::new("renamed/note.txt")));
        assert!(!observed.contains_key(std::path::Path::new("note.txt")));
    }
    #[tokio::test]
    async fn cancellation_does_not_start_discovery_or_discard_previous_state() {
        let source = Source::new(false);
        let mut observed = std::collections::HashMap::new();
        reconcile_inbox(&source, &mut observed).await;
        source.stopped.store(true, Ordering::Relaxed);
        source.files.lock().expect("files").clear();
        reconcile_inbox(&source, &mut observed).await;
        assert_eq!(source.calls.load(Ordering::Relaxed), 1);
        assert!(observed.contains_key(std::path::Path::new("note.txt")));
    }
}

#[cfg(test)]
mod observation_admission_tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Writer {
        contents: Mutex<Vec<String>>,
    }

    #[async_trait::async_trait]
    impl ObservationWriter for Writer {
        async fn write_observation(
            &self,
            content: &str,
            _access: Option<crate::models::AccessPayload>,
        ) -> Result<String, MemoryError> {
            self.contents
                .lock()
                .expect("writer lock")
                .push(content.to_owned());
            Ok("source:test".into())
        }
    }

    struct FailingWriter;

    #[async_trait::async_trait]
    impl ObservationWriter for FailingWriter {
        async fn write_observation(
            &self,
            _content: &str,
            _access: Option<crate::models::AccessPayload>,
        ) -> Result<String, MemoryError> {
            Err(MemoryError::Storage("write failed".into()))
        }
    }

    #[tokio::test]
    async fn failed_write_is_not_acknowledged() {
        let result = remember_observation(&FailingWriter, "source", None).await;
        assert!(matches!(result, Err(MemoryError::Storage(_))));
    }

    #[tokio::test]
    async fn blank_observation_is_rejected_before_any_write() {
        let writer = Writer::default();
        let result = remember_observation(&writer, "  \n\t", None).await;
        assert!(matches!(result, Err(MemoryError::Validation(_))));
        assert!(writer.contents.lock().expect("writer lock").is_empty());
    }

    #[tokio::test]
    async fn valid_observation_preserves_text_and_returns_assigned_identity() {
        let writer = Writer::default();
        let original = "  café\n";
        let result = remember_observation(&writer, original, None)
            .await
            .expect("accepted");
        assert_eq!(
            result,
            ObservationReceipt {
                index: 0,
                source_id: "source:test".into()
            }
        );
        assert_eq!(
            *writer.contents.lock().expect("writer lock"),
            vec![original]
        );
    }
}

#[cfg(test)]
mod addressed_observation_tests {
    use super::*;

    struct Reader(Option<crate::models::Episode>);

    #[async_trait::async_trait]
    impl ObservationReader for Reader {
        async fn load_processing(
            &self,
            _: &str,
        ) -> Result<Option<ObservationProcessing>, MemoryError> {
            Ok(None)
        }

        async fn read_observation(
            &self,
            _: &[String],
            id: &str,
        ) -> Result<Option<ObservationCandidate>, MemoryError> {
            Ok(self.0.clone().map(|episode| ObservationCandidate {
                attribution: Default::default(),
                recorded_at: None,
                episode,
                source_id: id.to_owned(),
                processing: None,
            }))
        }
    }

    struct Visibility(bool);
    #[async_trait::async_trait]
    impl ObservationVisibility for Visibility {
        async fn may_read(&self, _source: &crate::models::Episode) -> Result<bool, MemoryError> {
            Ok(self.0)
        }
    }

    fn source() -> crate::models::Episode {
        crate::models::Episode {
            episode_id: "episode:private-internal-id".into(),
            source_type: "observation".into(),
            source_id: "internal-source".into(),
            content: "original".into(),
            t_ref: None,
            t_ingested: chrono::Utc::now(),
            scope: String::new(),
            visibility_scope: String::new(),
            policy_tags: vec!["private".into()],
            source_lineage: None,
            source_context: None,
        }
    }

    #[tokio::test]
    async fn search_rechecks_visibility_before_returning_a_storage_candidate() {
        struct Search;
        #[async_trait::async_trait]
        impl ObservationSearch for Search {
            async fn lookup_identities(
                &self,
                _: &[&str],
                _: &[String],
            ) -> Result<Vec<IdentityEvidence>, MemoryError> {
                Ok(vec![])
            }
            async fn search_observations(
                &self,
                _: &str,
                _: &[String],
                _: Option<&IdentityEvidence>,
                _: Option<&str>,
                _: usize,
            ) -> Result<Vec<ObservationCandidate>, MemoryError> {
                Ok(vec![ObservationCandidate {
                    attribution: Default::default(),
                    recorded_at: None,
                    processing: None,
                    source_id: "src_private".into(),
                    episode: source(),
                }])
            }
        }
        let results = search_observations(
            &Search,
            &PolicyTagVisibility::new(vec!["public".into()]),
            "original",
            1,
        )
        .await
        .expect("search")
        .items;
        assert!(results.is_empty());
    }

    #[tokio::test]
    async fn blank_search_is_rejected_before_storage_access() {
        struct Search;
        #[async_trait::async_trait]
        impl ObservationSearch for Search {
            async fn lookup_identities(
                &self,
                _: &[&str],
                _: &[String],
            ) -> Result<Vec<IdentityEvidence>, MemoryError> {
                Ok(vec![])
            }
            async fn search_observations(
                &self,
                _: &str,
                _: &[String],
                _: Option<&IdentityEvidence>,
                _: Option<&str>,
                _: usize,
            ) -> Result<Vec<ObservationCandidate>, MemoryError> {
                panic!("blank query must not access storage")
            }
        }
        let result =
            search_observations(&Search, &PolicyTagVisibility::new(vec![]), " \n", 1).await;
        assert!(matches!(result, Err(MemoryError::Validation(_))));
    }

    #[tokio::test]
    async fn addressed_read_preserves_unknown_time_and_returns_public_identity() {
        let result = recall_observation(&Reader(Some(source())), &Visibility(true), "src_public")
            .await
            .expect("read")
            .expect("available");
        assert_eq!(result.source_id, "src_public");
        assert_eq!(result.content, "original");
        assert_eq!(result.observed_at, None);
    }

    #[tokio::test]
    async fn restricted_and_missing_sources_have_the_same_outcome() {
        let restricted =
            recall_observation(&Reader(Some(source())), &Visibility(false), "src_public")
                .await
                .expect("restricted lookup");
        let absent = recall_observation(&Reader(None), &Visibility(false), "src_public")
            .await
            .expect("missing lookup");
        assert_eq!(restricted, absent);
    }

    #[tokio::test]
    async fn visibility_failure_never_returns_source_content() {
        struct Unavailable;
        #[async_trait::async_trait]
        impl ObservationVisibility for Unavailable {
            async fn may_read(&self, _: &crate::models::Episode) -> Result<bool, MemoryError> {
                Err(MemoryError::Storage("visibility unavailable".into()))
            }
        }
        let result = recall_observation(&Reader(Some(source())), &Unavailable, "src_public").await;
        assert!(matches!(result, Err(MemoryError::Storage(_))));
    }
}
