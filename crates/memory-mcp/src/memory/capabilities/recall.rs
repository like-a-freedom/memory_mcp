//! Source selection, visibility and addressed reads at a pinned snapshot.
use crate::error::MemoryError;
use crate::memory::api::{EvidenceWindow, WindowAxis, bounded_ids};
use chrono::{DateTime, Utc};

/// Internal source lookup; selection is always bound to the active namespace.
#[async_trait::async_trait]
pub trait ObservationReader: Send + Sync {
    async fn read_observation(
        &self,
        allowed_tags: &[String],
        public_id: &str,
    ) -> Result<Option<ObservationCandidate>, MemoryError>;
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
    IncompleteCitation,
    UnverifiedBasis,
    AmbiguousAxis,
    ExplicitOccurrenceDaysOnly,
    DatedObservationsOnly,
    AmbiguousSubject,
    Truncated,
    SourcePreview,
    /// The entire pinned selection consists of descriptive leads.
    PartialMatchesOnly,
    /// Discovery uses approximate clues, never proof that every term matched.
    SearchHints,
    /// Additional eligible sources did not fit the pinned selection.
    SelectionLimit,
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
    Overview,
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

/// Page presentation is separate from the public selection and resume contract.
pub struct RecallPageRequest {
    pub(crate) request: RecallRequest,
    pub(crate) page_size: Option<std::num::NonZeroU8>,
}

impl RecallPageRequest {
    /// Only a new overview can choose a size. A cursor already carries it.
    pub fn new(request: RecallRequest, page_size: Option<u8>) -> Result<Self, MemoryError> {
        let page_size = match page_size {
            None => None,
            Some(size)
                if matches!(
                    request,
                    RecallRequest::Select {
                        detail: RecallDetail::Overview,
                        ..
                    }
                ) && (1..=crate::memory::api::RECALL_SELECTION_LIMIT)
                    .contains(&usize::from(size)) =>
            {
                std::num::NonZeroU8::new(size)
            }
            Some(_) => return Err(MemoryError::Validation("invalid overview page size".into())),
        };
        Ok(Self { request, page_size })
    }
}

pub enum RecallSelector {
    /// Keep a nonempty strict selection unchanged.
    Query(String),
    /// Supplement only if no strict hit brings the terms together.
    AutomaticQuery(String),
    ExpandedQuery(String),
    /// Optional strict terms restrict discovery to the indicated subject.
    Hints {
        query: Option<String>,
        hints: String,
    },
    Ids(Vec<String>),
}

#[derive(PartialEq, Eq)]
pub(in crate::memory) enum ObservationMatch {
    OnMiss,
    Automatic,
    Include,
    /// With no constraint the search text itself supplies the clues.
    Hints(Option<String>),
}

impl RecallSelector {
    pub(crate) fn query_text(&self) -> Option<&str> {
        match self {
            Self::Query(q) | Self::AutomaticQuery(q) | Self::ExpandedQuery(q) => Some(q),
            Self::Hints { query, hints } => Some(query.as_deref().unwrap_or(hints)),
            Self::Ids(_) => None,
        }
    }

    pub(in crate::memory) fn observation_match(&self) -> ObservationMatch {
        match self {
            Self::Query(_) | Self::Ids(_) => ObservationMatch::OnMiss,
            Self::AutomaticQuery(_) => ObservationMatch::Automatic,
            Self::ExpandedQuery(_) => ObservationMatch::Include,
            Self::Hints { query, hints } => {
                ObservationMatch::Hints(query.as_ref().map(|_| hints.clone()))
            }
        }
    }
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

impl crate::memory::episode_store::ObservationSnapshot<'_> {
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
            read.limitations.push(SourceLimitation::SelectionLimit);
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
                crate::memory::episode_context_store::AssertionLookup::ById,
                &requested,
                visibility.allowed_tags(),
            )
            .await?;
        let mut observations = self
            .addressed_observations(ids, visibility.allowed_tags())
            .await?;
        // Preserve the request order, including holes and explicit repeats.
        let mut first = std::collections::HashMap::new();
        let mut positions: Vec<Option<RecalledObservation>> = Vec::with_capacity(ids.len());
        for (index, id) in ids.iter().enumerate() {
            let original = *first.entry(id).or_insert(index);
            if original != index {
                positions.push(positions[original].clone());
                continue;
            }
            let candidate = if let Some(a) = assertions.iter().find(|a| a.id == *id) {
                self.assertion_basis(a, visibility.allowed_tags())
                    .await?
                    .filter(|source| a.cites(&source.episode.content))
            } else {
                observations.remove(id)
            };
            positions.push(match candidate {
                Some(source) if visibility.may_read(&source.episode).await? => {
                    Some(RecalledObservation::from_candidate(source))
                }
                _ => None,
            });
        }
        let read = self.source_read(positions);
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
    pub partial_match: bool,
    pub attribution: ObservationAttribution,
    pub recorded_at: Option<DateTime<Utc>>,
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

    /// Continue a full page after whole-name verification discarded hits.
    /// A one-page adapter can decline continuation. Storage-backed adapters
    /// apply exclusions before ranking under the same visibility and cutoffs.
    async fn refill_named_observations(
        &self,
        _query: &str,
        _allowed_tags: &[String],
        _binding: &IdentityEvidence,
        _literal: Option<&str>,
        _limit: usize,
        _seen: &[String],
    ) -> Result<Vec<ObservationCandidate>, MemoryError> {
        Ok(Vec::new())
    }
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

    pub(in crate::memory) fn allowed_tags(&self) -> &[String] {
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
    /// The search admitted this source through descriptive fallback.
    /// Check individual details before relying on it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub partial_match: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<ClaimEvidence>,
    #[serde(skip_serializing_if = "ObservationAttribution::is_empty")]
    pub attribution: ObservationAttribution,
    #[serde(rename = "id")]
    pub source_id: String,
    pub content: String,
    /// Present for a shortened overview or other_matches item. Zero marks
    /// a clipped prefix. Positive offsets count skipped Unicode scalars.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_offset: Option<usize>,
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

impl crate::memory::episode_context_store::Assertion {
    pub(in crate::memory) fn cites(&self, content: &str) -> bool {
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

    pub(in crate::memory) fn render_claim(
        &mut self,
        assertion: &crate::memory::episode_context_store::Assertion,
    ) {
        self.evidence.push(ClaimEvidence {
            source_id: self.source_id.clone(),
            quote: assertion.quote.clone(),
        });
        self.source_id.clone_from(&assertion.id);
        self.content.clone_from(&assertion.content);
    }

    pub(in crate::memory) fn from_candidate(candidate: ObservationCandidate) -> Self {
        let ObservationCandidate {
            partial_match,
            mut attribution,
            source_id,
            episode,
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
            content: episode.content,
            preview_offset: None,
            partial_match,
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
    crate::memory::retrieval::select_visible_observations(search, visibility, query, limit).await
}

/// Resolve one source without distinguishing absent from inaccessible entries.
/// The caller must enforce the operation grant and withdrawal policy before
/// exposing this internal result through a transport.
pub async fn recall_observation(
    reader: &(impl ObservationReader + ?Sized),
    visibility: &(impl ObservationVisibility + ?Sized),
    public_id: &str,
) -> Result<Option<RecalledObservation>, MemoryError> {
    let Some(source) = visible_observation(reader, visibility, public_id).await? else {
        return Ok(None);
    };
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
