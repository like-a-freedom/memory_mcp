//! Continuation lifetime and owner-local eviction. Shared handles use the bound database.
use super::{CAP, Handle, PER_OWNER, TTL, shared::TenantHandles};
use crate::MemoryError;
use std::collections::VecDeque;
use std::time::Instant;
use tokio::sync::Mutex;
use uuid::Uuid;

struct Entry {
    owner: String,
    key: String,
    expires: Instant,
    value: Handle,
}

pub(super) enum Handles {
    Local(LocalHandles),
    Shared(TenantHandles),
    #[cfg(test)]
    Controlled {
        local: LocalHandles,
        fault: Mutex<Option<(String, MemoryError)>>,
    },
}

impl Handles {
    pub(super) fn local(now: impl Fn() -> Instant + Send + Sync + 'static) -> Self {
        Self::Local(LocalHandles {
            entries: Mutex::new(VecDeque::new()),
            now: Box::new(now),
        })
    }
    #[cfg(feature = "streamable-http")]
    pub(super) async fn retire(&self) -> Result<(), MemoryError> {
        match self {
            Self::Shared(shared) => shared.retire().await,
            Self::Local(_) => Ok(()),
            #[cfg(test)]
            Self::Controlled { .. } => Ok(()),
        }
    }
    pub(super) async fn save(&self, owner: &str, value: Handle) -> Result<String, MemoryError> {
        match self {
            Self::Shared(shared) => shared.save(owner, &value).await,
            Self::Local(local) => Ok(local.save(owner, value).await),
            #[cfg(test)]
            Self::Controlled { local, .. } => Ok(local.save(owner, value).await),
        }
    }
    pub(super) async fn lookup(
        &self,
        owner: &str,
        key: &str,
    ) -> Result<Option<Handle>, MemoryError> {
        match self {
            Self::Shared(shared) => shared.lookup(owner, key).await,
            Self::Local(local) => Ok(local.lookup(owner, key).await),
            #[cfg(test)]
            Self::Controlled { local, fault } => {
                let mut fault = fault.lock().await;
                if fault.as_ref().is_some_and(|(target, _)| target == key) {
                    return Err(fault.take().expect("armed fault").1);
                }
                drop(fault);
                Ok(local.lookup(owner, key).await)
            }
        }
    }
}

pub(super) struct LocalHandles {
    entries: Mutex<VecDeque<Entry>>,
    now: Box<dyn Fn() -> Instant + Send + Sync>,
}

impl LocalHandles {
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
}
