//! Pinned selection and continuation. Never cache source bodies.
mod shared;
use super::api::{
    EvidenceWindow, PolicyTagVisibility, RecallBoundary, RecallDetail, RecallRequest,
    RecallSelector, RecalledObservation, SourceLimitation, SourceRead, SubjectMatch,
};
use super::episode_store::EpisodeStoreClient;
use crate::error::MemoryError;
use crate::models::ContextSnapshot;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use uuid::Uuid;

type Addressed = SourceRead<Vec<Option<RecalledObservation>>>;
pub struct SourcePage {
    pub subject: Option<SubjectMatch>,
    pub read: Addressed,
    pub snapshot: String,
    pub cursor: Option<String>,
    pub start_index: usize,
    pub source_offset: usize,
}

const MAX_PAYLOAD: usize = 32 * 1024;

// Conflicts repeat on each page. Keep pairs intact and leave space for
// the selected source, its attribution, citation and a continuation.
fn bound_conflicts(read: &mut Addressed, detail: RecallDetail) {
    let mut remaining = MAX_PAYLOAD / 4;
    let mut clipped = false;
    let mut kept = 0;
    for pair in &mut read.conflicts {
        for side in pair.iter_mut() {
            if let Some(quote) = &mut side.quote {
                let (prefix, _) = super::retrieval::bounded_prefix(
                    quote,
                    detail.scalar_limit(),
                    MAX_PAYLOAD / 10,
                );
                clipped |= prefix.len() < quote.len();
                quote.truncate(prefix.len());
            }
        }
        let bytes = serde_json::json!(pair).to_string().len() + 1;
        let Some(left) = remaining.checked_sub(bytes) else {
            break;
        };
        remaining = left;
        kept += 1;
    }
    if kept < read.conflicts.len() {
        read.conflicts.truncate(kept);
        if !read.limitations.contains(&SourceLimitation::Truncated) {
            read.limitations.push(SourceLimitation::Truncated);
        }
    }
    if clipped
        && !read
            .limitations
            .contains(&SourceLimitation::IncompleteCitation)
    {
        read.limitations.push(SourceLimitation::IncompleteCitation);
    }
}

fn too_large() -> MemoryError {
    MemoryError::Validation("Recall metadata exceeds the page budget. Narrow the selection.".into())
}

#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(untagged)]
enum PublicItem<'a> {
    Observation(&'a RecalledObservation),
    Missing(Missing),
}

#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Missing {
    Unavailable,
}

fn public_item(item: Option<&RecalledObservation>) -> PublicItem<'_> {
    item.map_or(
        PublicItem::Missing(Missing::Unavailable),
        PublicItem::Observation,
    )
}

#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Coverage {
    Complete,
    Partial,
}

#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecallPayload<'a> {
    items: Vec<PublicItem<'a>>,
    coverage: Coverage,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    limitations: &'a [SourceLimitation],
    snapshot: &'a str,
    valid_at: chrono::DateTime<chrono::Utc>,
    known_at: chrono::DateTime<chrono::Utc>,
    start_index: usize,
    source_offset: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    window: Option<EvidenceWindow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    subject: Option<&'a SubjectMatch>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    conflicts: &'a [[super::api::ConflictQuote; 2]],
    #[serde(skip_serializing_if = "Option::is_none")]
    cursor: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    guidance: Option<&'static str>,
}

impl SourcePage {
    fn envelope(&self) -> RecallPayload<'_> {
        let read = &self.read;
        RecallPayload {
            items: vec![],
            coverage: if read.limitations.is_empty() {
                Coverage::Complete
            } else {
                Coverage::Partial
            },
            limitations: &read.limitations,
            snapshot: &self.snapshot,
            valid_at: read.snapshot.valid_at,
            known_at: read.snapshot.known_at,
            start_index: self.start_index,
            source_offset: self.source_offset,
            window: read.effective_window,
            subject: self
                .subject
                .as_ref()
                .filter(|s| !matches!(s, SubjectMatch::Unbound)),
            conflicts: &read.conflicts,
            cursor: self.cursor.as_deref(),
            guidance: self
                .cursor
                .as_ref()
                .map(|_| "Call recall with cursor alone to continue."),
        }
    }

    pub(crate) fn payload(&self) -> Result<serde_json::Value, MemoryError> {
        let mut result = self.envelope();
        result.items = self
            .read
            .selection
            .iter()
            .map(|item| public_item(item.as_ref()))
            .collect();
        let result = serde_json::json!(result);
        if result.to_string().len() > MAX_PAYLOAD {
            return Err(too_large());
        }
        Ok(result)
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Cursor {
    window: Option<EvidenceWindow>,
    query: Option<String>,
    selection_truncated: bool,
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
}
struct Entry {
    owner: String,
    key: String,
    expires: Instant,
    value: Handle,
}

/// Stdio keeps handles in its runtime. CLI invocations and HTTP replicas
/// share encrypted handles through the already-bound database.
pub struct RecallPages {
    store: EpisodeStoreClient,
    entries: Mutex<VecDeque<Entry>>,
    shared: Option<shared::TenantHandles>,
    now: Box<dyn Fn() -> Instant + Send + Sync>,
}
const TTL: Duration = Duration::from_secs(900);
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

impl RecallPages {
    pub fn new(store: EpisodeStoreClient) -> Self {
        Self::with_clock(store, Instant::now)
    }
    pub fn with_clock(
        store: EpisodeStoreClient,
        now: impl Fn() -> Instant + Send + Sync + 'static,
    ) -> Self {
        Self {
            now: Box::new(now),
            store,
            entries: Mutex::new(VecDeque::new()),
            shared: None,
        }
    }

    pub(crate) fn for_tenant(store: EpisodeStoreClient, tenant: &str) -> Self {
        Self {
            shared: Some(shared::TenantHandles::new(store.bound_for_recall(), tenant)),
            ..Self::new(store)
        }
    }

    #[cfg(feature = "streamable-http")]
    pub(crate) async fn retire(&self) -> Result<(), MemoryError> {
        if let Some(shared) = &self.shared {
            shared.retire().await?;
        }
        Ok(())
    }

    async fn save(&self, owner: &str, value: Handle) -> Result<String, MemoryError> {
        if let Some(shared) = &self.shared {
            return shared.save(owner, &value).await;
        }
        let mut entries = self.entries.lock().await;
        let now = (self.now)();
        entries.retain(|e| e.expires > now);
        if entries.iter().filter(|e| e.owner == owner).count() >= PER_OWNER
            && let Some(i) = entries.iter().position(|e| e.owner == owner)
        {
            entries.remove(i);
        }
        if entries.len() >= CAP {
            entries.pop_front();
        }
        let key = Uuid::new_v4().simple().to_string();
        entries.push_back(Entry {
            owner: owner.to_owned(),
            key: key.clone(),
            expires: now + TTL,
            value,
        });
        Ok(key)
    }

    async fn lookup(&self, owner: &str, key: &str) -> Result<Option<Handle>, MemoryError> {
        if let Some(shared) = &self.shared {
            return shared.lookup(owner, key).await;
        }
        Ok(self.lookup_local(owner, key).await)
    }

    async fn lookup_local(&self, owner: &str, key: &str) -> Option<Handle> {
        let mut entries = self.entries.lock().await;
        let now = (self.now)();
        let index = entries
            .iter()
            .position(|e| e.owner == owner && e.key == key && e.expires > now)?;
        // A long walk should not evict its own snapshot. Moving the entry
        // does not extend its original expiry.
        let entry = entries.remove(index)?;
        let value = entry.value.clone();
        entries.push_back(entry);
        Some(value)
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
                selector: RecallSelector::Query(query.into()),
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
        let (selector, detail, boundary, window) = match request {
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
            RecallSelector::Query(query) => {
                validate_selection(owner, &[])?;
                if query.trim().is_empty() || query.len() > 4096 {
                    return Err(MemoryError::Validation("invalid recall query".into()));
                }
            }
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
            RecallBoundary::Snapshot(key) => (self.pinned(owner, &key).await?, Some(key)),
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
        let view = view.using_window(window);
        let (read, ids, search) = match selector {
            RecallSelector::Ids(ids) => (
                view.addressed_sources(access, &ids, current).await?,
                ids,
                None,
            ),
            RecallSelector::Query(query) => {
                let mut found = view.search_sources(access, &query, 64).await?;
                // Substitute a citable assertion only when it preserves the entire
                // selected text. Never choose between competing projections.
                let sources = &mut found.selection.items;
                let ids = sources
                    .iter()
                    .map(|s| s.source_id.as_str())
                    .collect::<Vec<_>>();
                let claims = view
                    .visible_assertions(
                        super::episode_context_store::AssertionLookup::ForSources,
                        &ids,
                        access.allowed_tags(),
                    )
                    .await?;
                if claims.len() <= 64 {
                    for source in sources {
                        let mut matching = claims.iter().filter(|c| {
                            c.source == source.source_id
                                && c.content == source.content
                                && c.cites(&source.content)
                        });
                        if let Some(claim) = matching.next()
                            && matching.next().is_none()
                        {
                            source.render_claim(claim);
                        }
                    }
                }
                let ids = found
                    .selection
                    .items
                    .iter()
                    .map(|item| item.source_id.clone())
                    .collect();
                let read = SourceRead {
                    selection: found.selection.items.into_iter().map(Some).collect(),
                    conflicts: found.conflicts,
                    snapshot: found.snapshot,
                    effective_window: found.effective_window,
                    limitations: found.limitations,
                };
                (read, ids, Some((query, found.selection.subject)))
            }
        };
        let snapshot = match key {
            Some(key) => key,
            None => {
                self.save(
                    owner,
                    Handle::Snapshot {
                        boundary: read.snapshot.clone(),
                        include_unversioned: current,
                    },
                )
                .await?
            }
        };
        let (query, subject) = search.unzip();
        let cursor = Cursor {
            query,
            window,
            selection_truncated: read.limitations.contains(&SourceLimitation::Truncated),
            snapshot,
            detail,
            ids,
            digest: membership(&read, subject.as_ref())?,
            index: 0,
            offset: 0,
        };
        self.page(owner, read, cursor, subject).await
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
    ) -> Result<super::episode_store::ObservationSnapshot<'_>, MemoryError> {
        let Some(Handle::Snapshot {
            boundary,
            include_unversioned,
        }) = self.lookup(owner, token).await?
        else {
            return Err(invalid_snapshot());
        };
        Ok(self
            .store
            .pinned_observations(boundary)
            .including_unversioned(include_unversioned))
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
        let Some(Handle::Cursor(cursor)) = self.lookup(owner, key).await? else {
            return Err(invalid_cursor());
        };
        let view = self
            .pinned(owner, &cursor.snapshot)
            .await
            .map_err(|_| invalid_cursor())?
            .using_window(cursor.window);
        // Rehydrate the pinned order by reference, never by a changing search score.
        let mut read = view.read_sources(access, &cursor.ids).await?;
        let subject = if let Some(query) = cursor.query.as_deref() {
            read.limitations
                .retain(|l| *l != SourceLimitation::UnversionedProcessing);
            if cursor.selection_truncated
                && !read.limitations.contains(&SourceLimitation::Truncated)
            {
                read.limitations.push(SourceLimitation::Truncated);
            }
            Some(
                super::retrieval::observation_subject(&view, access.allowed_tags(), query)
                    .await?
                    .1,
            )
        } else {
            None
        };
        if membership(&read, subject.as_ref())? != cursor.digest {
            return Err(invalid_cursor());
        }
        self.page(owner, read, cursor, subject).await
    }

    async fn page(
        &self,
        owner: &str,
        mut read: Addressed,
        mut cursor: Cursor,
        subject: Option<SubjectMatch>,
    ) -> Result<SourcePage, MemoryError> {
        let snapshot = cursor.snapshot.clone();
        read.selection.drain(..cursor.index);
        if cursor.offset > 0 {
            let item = read
                .selection
                .first_mut()
                .and_then(Option::as_mut)
                .ok_or_else(invalid_cursor)?;
            let byte = item
                .content
                .char_indices()
                .nth(cursor.offset)
                .ok_or_else(invalid_cursor)?
                .0;
            item.content.drain(..byte);
        }
        // Hash full evidence before rendering so a changed citation invalidates
        // continuation even when only its prefix fits the requested detail.
        bound_conflicts(&mut read, cursor.detail);
        for evidence in read
            .selection
            .iter_mut()
            .flatten()
            .flat_map(|item| &mut item.evidence)
        {
            let (prefix, _) =
                super::retrieval::citation_prefix(&evidence.quote, cursor.detail.scalar_limit());
            if prefix.len() < evidence.quote.len() {
                evidence.quote.truncate(prefix.len());
                if !read
                    .limitations
                    .contains(&SourceLimitation::IncompleteCitation)
                {
                    read.limitations.push(SourceLimitation::IncompleteCitation);
                }
            }
        }
        let mut page = SourcePage {
            subject,
            read,
            snapshot,
            start_index: cursor.index,
            source_offset: cursor.offset,
            // Reserve the longest issued handle before selecting any text.
            cursor: Some("0".repeat(64)),
        };
        let added = !page.read.limitations.contains(&SourceLimitation::Truncated);
        if added {
            page.read.limitations.push(SourceLimitation::Truncated);
        }
        let mut remaining = MAX_PAYLOAD
            .checked_sub(serde_json::json!(page.envelope()).to_string().len())
            .ok_or_else(too_large)?;
        let mut next = None;
        for (index, item) in page.read.selection.iter_mut().enumerate() {
            let body = item
                .as_mut()
                .map(|source| std::mem::take(&mut source.content));
            let overhead = serde_json::json!(public_item(item.as_ref()))
                .to_string()
                .len()
                + usize::from(index > 0);
            let room = remaining.saturating_sub(overhead);
            if overhead > remaining {
                if index == 0 {
                    return Err(too_large());
                }
                next = Some((index, 0));
                break;
            }
            if let (Some(source), Some(body)) = (item, body) {
                let (prefix, len) =
                    super::retrieval::bounded_prefix(&body, cursor.detail.scalar_limit(), room);
                if prefix.len() < body.len() {
                    if index > 0 {
                        next = Some((index, 0));
                        break;
                    }
                    if len == 0 {
                        return Err(too_large());
                    }
                    source.content = prefix.to_owned();
                    next = Some((0, cursor.offset + len));
                    break;
                }
                remaining = room - (serde_json::json!(prefix).to_string().len() - 2);
                source.content = body;
            } else {
                remaining = room;
            }
        }
        page.cursor = if let Some((index, offset)) = next {
            page.read
                .selection
                .truncate(index + usize::from(offset > 0));
            cursor.index += index;
            cursor.offset = offset;
            Some(self.save(owner, Handle::Cursor(cursor)).await?)
        } else {
            if added {
                page.read.limitations.pop();
            }
            None
        };
        Ok(page)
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
