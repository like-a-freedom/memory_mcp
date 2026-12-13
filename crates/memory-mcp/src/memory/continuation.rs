//! Local handles live only as long as their bound store. Never cache source bodies.
use super::api::{
    PolicyTagVisibility, RecallDetail, RecalledObservation, SourceLimitation, SourceRead,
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
    pub read: Addressed,
    pub snapshot: String,
    pub cursor: Option<String>,
}

#[derive(Clone)]
struct Cursor {
    snapshot: String,
    ids: Vec<String>,
    detail: RecallDetail,
    digest: [u8; 32],
    index: usize,
    offset: usize,
}

#[derive(Clone)]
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
pub struct LocalRecall {
    store: EpisodeStoreClient,
    entries: Mutex<VecDeque<Entry>>,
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

impl LocalRecall {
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
        }
    }

    async fn save(&self, owner: &str, value: Handle) -> String {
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
        key
    }

    async fn lookup(&self, owner: &str, key: &str) -> Option<Handle> {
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

    pub async fn addressed(
        &self,
        owner: &str,
        access: &PolicyTagVisibility,
        ids: &[String],
        detail: RecallDetail,
    ) -> Result<SourcePage, MemoryError> {
        validate_selection(owner, ids)?;
        let view = self.store.observation_snapshot(Default::default()).await?;
        let read = view.read_sources(access, ids).await?;
        let snapshot = self
            .save(owner, Handle::Snapshot(read.snapshot.clone()))
            .await;
        self.first(owner, read, snapshot, ids, detail).await
    }

    async fn pinned(
        &self,
        owner: &str,
        token: &str,
    ) -> Result<super::episode_store::ObservationSnapshot<'_>, MemoryError> {
        let Some(Handle::Snapshot(boundary)) = self.lookup(owner, token).await else {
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
        validate_selection(owner, ids)?;
        let read = self
            .pinned(owner, snapshot)
            .await?
            .read_sources(access, ids)
            .await?;
        self.first(owner, read, snapshot.into(), ids, detail).await
    }

    async fn first(
        &self,
        owner: &str,
        read: Addressed,
        snapshot: String,
        ids: &[String],
        detail: RecallDetail,
    ) -> Result<SourcePage, MemoryError> {
        let cursor = Cursor {
            snapshot,
            detail,
            ids: ids.to_vec(),
            digest: membership(&read)?,
            index: 0,
            offset: 0,
        };
        self.page(owner, read, cursor).await
    }

    pub async fn resume(
        &self,
        owner: &str,
        access: &PolicyTagVisibility,
        key: &str,
    ) -> Result<SourcePage, MemoryError> {
        let Some(Handle::Cursor(cursor)) = self.lookup(owner, key).await else {
            return Err(invalid_cursor());
        };
        let view = self
            .pinned(owner, &cursor.snapshot)
            .await
            .map_err(|_| invalid_cursor())?;
        let read = view.read_sources(access, &cursor.ids).await?;
        if membership(&read)? != cursor.digest {
            return Err(invalid_cursor());
        }
        self.page(owner, read, cursor).await
    }

    async fn page(
        &self,
        owner: &str,
        mut read: Addressed,
        mut cursor: Cursor,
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
        let mut next = None;
        for (index, item) in read.selection.iter_mut().enumerate() {
            let Some(source) = item else { continue };
            let (prefix, len) =
                super::retrieval::citation_prefix(&source.content, cursor.detail.scalar_limit());
            if prefix.len() < source.content.len() {
                source.content.truncate(prefix.len());
                cursor.index += index;
                cursor.offset = if index == 0 { cursor.offset + len } else { len };
                next = Some(index + 1);
                break;
            }
        }
        let cursor = if let Some(end) = next {
            read.selection.truncate(end);
            if !read.limitations.contains(&SourceLimitation::Truncated) {
                read.limitations.push(SourceLimitation::Truncated);
            }
            Some(self.save(owner, Handle::Cursor(cursor)).await)
        } else {
            None
        };
        Ok(SourcePage {
            read,
            snapshot,
            cursor,
        })
    }
}

// Processing can advance between pages without changing the source text.
fn membership(read: &Addressed) -> Result<[u8; 32], MemoryError> {
    let mut hash = Sha256::new();
    for item in &read.selection {
        if let Some(item) = item {
            hash.update([1]);
            hash.update(Sha256::digest(&item.source_id));
            hash.update(Sha256::digest(&item.content));
        } else {
            hash.update([0]);
        }
    }
    hash.update(serde_json::to_vec(&read.conflicts).map_err(|_| invalid_cursor())?);
    Ok(hash.finalize().into())
}
