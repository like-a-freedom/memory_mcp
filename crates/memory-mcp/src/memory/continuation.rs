//! Pinned selection and continuation. Never cache source bodies.
#[cfg(feature = "streamable-http")]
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

fn too_large() -> MemoryError {
    MemoryError::Validation("Recall metadata exceeds the page budget. Narrow the selection.".into())
}

fn public_item(item: Option<&RecalledObservation>) -> serde_json::Value {
    item.map_or_else(
        || serde_json::json!({"status":"unavailable"}),
        |i| {
            let mut item = serde_json::json!(i);
            if let Some(fields) = item.as_object_mut() {
                fields.remove("source_id");
                fields.insert("id".into(), i.source_id.clone().into());
                fields.retain(|_, v| !v.is_null());
            }
            item
        },
    )
}

impl SourcePage {
    fn envelope(&self) -> serde_json::Value {
        let read = &self.read;
        let mut result = serde_json::json!({
            "items":[], "coverage":if read.limitations.is_empty() {"complete"} else {"partial"},
            "limitations":read.limitations,"snapshot":self.snapshot,
            "valid_at":read.snapshot.valid_at,"known_at":read.snapshot.known_at,
            "start_index":self.start_index,"source_offset":self.source_offset
        });
        if let Some(window) = read.effective_window {
            result["window"] = serde_json::json!(window);
        }
        if let Some(subject) = &self.subject
            && !matches!(subject, SubjectMatch::Unbound)
        {
            result["subject"] = serde_json::json!(subject);
        }
        if !read.conflicts.is_empty() {
            result["conflicts"] = serde_json::json!(read.conflicts);
        }
        if let Some(cursor) = &self.cursor {
            result["cursor"] = serde_json::json!(cursor);
        }
        result
    }

    pub(crate) fn payload(&self) -> Result<serde_json::Value, MemoryError> {
        let mut result = self.envelope();
        result["items"] = serde_json::Value::Array(
            self.read
                .selection
                .iter()
                .map(|item| public_item(item.as_ref()))
                .collect(),
        );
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
    Snapshot(ContextSnapshot),
    Cursor(Cursor),
}
struct Entry {
    owner: String,
    key: String,
    expires: Instant,
    value: Handle,
}

/// One instance per local runtime and binding generation. Dropping the
/// runtime also drops every handle, even if the namespace name is reused.
pub struct RecallPages {
    store: EpisodeStoreClient,
    entries: Mutex<VecDeque<Entry>>,
    #[cfg(feature = "streamable-http")]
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
    if owner.trim().is_empty()
        || owner.len() > 512
        || ids.len() > 64
        || ids.iter().any(|id| id.len() > 128)
    {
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
            #[cfg(feature = "streamable-http")]
            shared: None,
        }
    }

    #[cfg(feature = "streamable-http")]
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
        #[cfg(feature = "streamable-http")]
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
        #[cfg(feature = "streamable-http")]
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
        let (view, key) = match boundary {
            RecallBoundary::Snapshot(key) => (self.pinned(owner, &key).await?, Some(key)),
            RecallBoundary::Times { valid_at, known_at } => (
                self.store
                    .observation_snapshot(crate::models::TemporalContextQuery {
                        valid_at,
                        known_at,
                        known_revision: None,
                    })
                    .await?,
                None,
            ),
        };
        let view = view.using_window(window);
        let (read, ids, search) = match selector {
            RecallSelector::Ids(ids) => (view.read_sources(access, &ids).await?, ids, None),
            RecallSelector::Query(query) => {
                let found = view.search_sources(access, &query, 64).await?;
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
                self.save(owner, Handle::Snapshot(read.snapshot.clone()))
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
        let Some(Handle::Snapshot(boundary)) = self.lookup(owner, token).await? else {
            return Err(invalid_snapshot());
        };
        Ok(self.store.pinned_observations(boundary))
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
            .checked_sub(page.envelope().to_string().len())
            .ok_or_else(too_large)?;
        let mut next = None;
        for (index, item) in page.read.selection.iter_mut().enumerate() {
            let body = item
                .as_mut()
                .map(|source| std::mem::take(&mut source.content));
            let overhead = public_item(item.as_ref()).to_string().len() + usize::from(index > 0);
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
                serde_json::to_vec(&(&item.attribution, item.observed_at, item.recorded_at))
                    .map_err(|_| invalid_cursor())?,
            );
        } else {
            hash.update([0]);
        }
    }
    hash.update(serde_json::to_vec(&read.conflicts).map_err(|_| invalid_cursor())?);
    Ok(hash.finalize().into())
}
