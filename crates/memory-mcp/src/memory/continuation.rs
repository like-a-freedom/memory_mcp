//! Pinned selection and continuation. Never cache source bodies.
mod handles;
mod page;
mod selection;
mod shared;
#[cfg(test)]
mod tests;
use super::api::{
    EvidenceWindow, PolicyTagVisibility, RecallBoundary, RecallDetail, RecallPageRequest,
    RecallRequest, RecallSelector, RecalledObservation, SourceLimitation, SourceRead, SubjectMatch,
};
use super::episode_store::EpisodeStoreClient;
use crate::error::MemoryError;
use crate::models::ContextSnapshot;
use handles::Handles;
pub(crate) use page::RecallPayload;
pub use page::SourcePage;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

type Addressed = SourceRead<Vec<Option<RecalledObservation>>>;
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Cursor {
    window: Option<EvidenceWindow>,
    query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hints: Option<String>,
    selection_truncated: bool,
    // Older handles recorded truncation without knowing its cause.
    #[serde(default)]
    selection_limit: bool,
    // Strict hits precede the optional descriptive suffix. Addressed
    // rehydration cannot infer how the original search found them.
    partial_from: Option<usize>,
    snapshot: String,
    ids: Vec<String>,
    detail: RecallDetail,
    digest: [u8; 32],
    index: usize,
    offset: usize,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
enum Handle {
    Snapshot {
        boundary: ContextSnapshot,
        include_unversioned: bool,
    },
    Cursor(Cursor),
    // Older readers ignore unknown fields inside Cursor. A distinct variant
    // makes them reject this handle instead of silently exceeding the cap.
    SizedOverview(Cursor, std::num::NonZeroU8),
}

/// Stdio keeps handles in its runtime. CLI invocations and HTTP replicas
/// share encrypted handles through the already-bound database.
pub struct RecallPages {
    store: EpisodeStoreClient,
    handles: Handles,
}
const TTL: Duration = Duration::from_mins(15);
const PER_OWNER: usize = 64;
const CAP: usize = 512;
fn invalid_cursor() -> MemoryError {
    MemoryError::Validation("cursor_invalidated".into())
}
fn invalid_snapshot() -> MemoryError {
    MemoryError::Validation("snapshot_invalidated".into())
}

fn validate_selection(owner: &str, ids: &[String]) -> Result<(), MemoryError> {
    if owner.trim().is_empty() || owner.len() > 512 || !super::api::bounded_ids(ids) {
        return Err(MemoryError::Validation("invalid recall selection".into()));
    }
    Ok(())
}

fn validate_search(owner: &str, text: &str, required: Option<&str>) -> Result<(), MemoryError> {
    validate_selection(owner, &[])?;
    if text.trim().is_empty()
        || required.is_some_and(|q| q.trim().is_empty())
        || text.len().saturating_add(required.map_or(0, str::len)) > 4096
    {
        return Err(MemoryError::Validation("invalid recall query".into()));
    }
    Ok(())
}

impl RecallPages {
    pub fn new(store: EpisodeStoreClient) -> Self {
        Self::with_clock(store, Instant::now)
    }
    pub fn with_clock(
        store: EpisodeStoreClient,
        now: impl Fn() -> Instant + Send + Sync + 'static,
    ) -> Self {
        Self {
            store,
            handles: Handles::local(now),
        }
    }
    pub(crate) fn for_tenant(store: EpisodeStoreClient, tenant: &str) -> Self {
        let handles = Handles::Shared(shared::TenantHandles::new(store.bound_for_recall(), tenant));
        Self { store, handles }
    }
    #[cfg(feature = "streamable-http")]
    pub(crate) async fn retire(&self) -> Result<(), MemoryError> {
        self.handles.retire().await
    }

    pub async fn search(
        &self,
        owner: &str,
        access: &PolicyTagVisibility,
        query: &str,
        detail: RecallDetail,
        snapshot: Option<&str>,
    ) -> Result<SourcePage, MemoryError> {
        self.recall(
            owner,
            access,
            RecallRequest::Select {
                selector: RecallSelector::AutomaticQuery(query.into()),
                detail,
                boundary: snapshot.into(),
                window: None,
            },
        )
        .await
    }

    pub async fn recall(
        &self,
        owner: &str,
        access: &PolicyTagVisibility,
        request: RecallRequest,
    ) -> Result<SourcePage, MemoryError> {
        self.recall_page(owner, access, RecallPageRequest::new(request, None)?)
            .await
    }

    /// Read a selection with its explicit overview limit, or resume a pinned page.
    pub async fn recall_page(
        &self,
        owner: &str,
        access: &PolicyTagVisibility,
        page: RecallPageRequest,
    ) -> Result<SourcePage, MemoryError> {
        let (selector, detail, boundary, window) = match page.request {
            RecallRequest::Resume(token) => return self.resume(owner, access, &token).await,
            RecallRequest::Select {
                selector,
                detail,
                boundary,
                window,
            } => (selector, detail, boundary, window),
        };
        match &selector {
            RecallSelector::Ids(ids) => validate_selection(owner, ids)?,
            RecallSelector::Hints { query, hints } => {
                validate_search(owner, hints, query.as_deref())?
            }
            RecallSelector::Query(q)
            | RecallSelector::AutomaticQuery(q)
            | RecallSelector::ExpandedQuery(q) => validate_search(owner, q, None)?,
        }
        // Only current reads admit pre-ledger sources. A continuation inherits
        // this selection rule but never takes another sample of mutable jobs.
        let current = matches!(
            boundary,
            RecallBoundary::Times {
                valid_at: None,
                known_at: None
            }
        );
        let (view, key) = match boundary {
            RecallBoundary::Snapshot(key) => (
                self.pinned(owner, &key)
                    .await?
                    .ok_or_else(invalid_snapshot)?,
                Some(key),
            ),
            RecallBoundary::Times { valid_at, known_at } => (
                self.store
                    .observation_snapshot(crate::models::TemporalContextQuery {
                        valid_at,
                        known_at,
                        known_revision: None,
                    })
                    .await?
                    .including_unversioned(current),
                None,
            ),
        };
        let view = view
            .using_window(window)
            .with_observation_match(selector.observation_match());
        let selection::Selection {
            read,
            ids,
            query,
            hints,
            subject,
        } = selection::select(&view, access, selector).await?;
        let snapshot = match key {
            Some(key) => key,
            None => {
                self.handles
                    .save(
                        owner,
                        Handle::Snapshot {
                            boundary: read.snapshot.clone(),
                            include_unversioned: current,
                        },
                    )
                    .await?
            }
        };
        let cursor = Cursor {
            query,
            hints,
            window,
            partial_from: read
                .selection
                .iter()
                .position(|s| s.as_ref().is_some_and(|s| s.partial_match)),
            selection_limit: read.limitations.contains(&SourceLimitation::SelectionLimit),
            selection_truncated: read.limitations.contains(&SourceLimitation::Truncated),
            snapshot,
            detail,
            ids,
            digest: membership(&read, subject.as_ref())?,
            index: 0,
            offset: 0,
        };
        self.page(owner, read, cursor, subject, page.page_size)
            .await
    }

    pub async fn addressed(
        &self,
        owner: &str,
        access: &PolicyTagVisibility,
        ids: &[String],
        detail: RecallDetail,
    ) -> Result<SourcePage, MemoryError> {
        self.recall(
            owner,
            access,
            RecallRequest::Select {
                selector: RecallSelector::Ids(ids.to_vec()),
                detail,
                boundary: None.into(),
                window: None,
            },
        )
        .await
    }

    async fn pinned(
        &self,
        owner: &str,
        token: &str,
    ) -> Result<Option<super::episode_store::ObservationSnapshot<'_>>, MemoryError> {
        let Some(Handle::Snapshot {
            boundary,
            include_unversioned,
        }) = self.handles.lookup(owner, token).await?
        else {
            return Ok(None);
        };
        Ok(Some(
            self.store
                .pinned_observations(boundary)
                .including_unversioned(include_unversioned),
        ))
    }

    pub async fn refine(
        &self,
        owner: &str,
        access: &PolicyTagVisibility,
        snapshot: &str,
        ids: &[String],
        detail: RecallDetail,
    ) -> Result<SourcePage, MemoryError> {
        self.recall(
            owner,
            access,
            RecallRequest::Select {
                selector: RecallSelector::Ids(ids.to_vec()),
                detail,
                boundary: Some(snapshot).into(),
                window: None,
            },
        )
        .await
    }

    pub async fn resume(
        &self,
        owner: &str,
        access: &PolicyTagVisibility,
        key: &str,
    ) -> Result<SourcePage, MemoryError> {
        let (cursor, page_size) = match self.handles.lookup(owner, key).await? {
            Some(Handle::Cursor(cursor)) => (cursor, None),
            Some(Handle::SizedOverview(cursor, size)) => (cursor, Some(size)),
            _ => return Err(invalid_cursor()),
        };
        let view = self
            .pinned(owner, &cursor.snapshot)
            .await?
            .ok_or_else(invalid_cursor)?
            .using_window(cursor.window);
        // Rehydrate the pinned order by reference, never by a changing search score.
        let mut read = view.read_sources(access, &cursor.ids).await?;
        let subject = if let Some(query) = cursor.query.as_deref().or(cursor.hints.as_deref()) {
            if let Some(first) = cursor.partial_from {
                for source in read.selection.iter_mut().skip(first).flatten() {
                    source.partial_match = true;
                }
            }
            if cursor.selection_limit {
                read.limitations.push(SourceLimitation::SelectionLimit);
            }
            if cursor.selection_truncated
                && !read.limitations.contains(&SourceLimitation::Truncated)
            {
                read.limitations.push(SourceLimitation::Truncated);
            }
            Some(
                super::retrieval::observation_subject(&view, access.allowed_tags(), query)
                    .await?
                    .subject,
            )
        } else {
            None
        };
        if membership(&read, subject.as_ref())? != cursor.digest {
            return Err(invalid_cursor());
        }
        self.page(owner, read, cursor, subject, page_size).await
    }
}

// Processing can advance between pages without changing the source text.
fn membership(read: &Addressed, subject: Option<&SubjectMatch>) -> Result<[u8; 32], MemoryError> {
    let mut hash = Sha256::new();
    hash.update(serde_json::to_vec(&subject).map_err(|_| invalid_cursor())?);
    for item in &read.selection {
        if let Some(item) = item {
            hash.update([1]);
            hash.update(Sha256::digest(&item.source_id));
            hash.update(Sha256::digest(&item.content));
            hash.update(
                serde_json::to_vec(&(
                    &item.evidence,
                    &item.attribution,
                    item.observed_at,
                    item.recorded_at,
                ))
                .map_err(|_| invalid_cursor())?,
            );
        } else {
            hash.update([0]);
        }
    }
    hash.update(serde_json::to_vec(&read.conflicts).map_err(|_| invalid_cursor())?);
    Ok(hash.finalize().into())
}
