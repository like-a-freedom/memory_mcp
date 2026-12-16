//! Durable mutual exclusion for catalog DDL and fact reembedding.
//!
//! No time-based takeover is safe: an apparently timed-out DDL request may
//! still be running at the server. Recovery requires the operator to stop
//! prior submitters and confirm no server-side work can continue.

use serde_json::json;

use crate::error::MemoryError;
use crate::storage::{DbClient, is_record_already_exists_error};

pub(crate) const LOCK_TABLE: &str = "memory_schema_reembed_lock";

pub(crate) async fn acquire(db: &dyn DbClient, namespace: &str) -> Result<String, MemoryError> {
    try_acquire(db, namespace).await?.ok_or_else(busy)
}

fn busy() -> MemoryError {
    MemoryError::Unavailable("catalog or reembedding is active in another process or holds the database lock; wait for it to finish. If it stopped, confirm no prior submitter or server-side DDL can resume before explicit maintenance recovery".into())
}

pub(super) async fn acquire_catalog(
    db: &dyn DbClient,
    namespace: &str,
) -> Result<String, MemoryError> {
    for delay in startup_backoff() {
        if let Some(owner) = try_acquire(db, namespace).await? {
            return Ok(owner);
        }
        tokio::time::sleep(delay).await;
    }
    acquire(db, namespace).await
}

// Bound contention waits without expiring or taking over another owner's lock.
pub(super) fn startup_backoff() -> impl Iterator<Item = std::time::Duration> {
    [25, 50, 100, 200]
        .into_iter()
        .chain(std::iter::repeat_n(250, 20))
        .map(std::time::Duration::from_millis)
}

async fn try_acquire(db: &dyn DbClient, namespace: &str) -> Result<Option<String>, MemoryError> {
    let owner = super::v4_maintenance::new_attempt_id();
    let result = db
        .query(
            "CREATE ONLY memory_schema_reembed_lock:singleton SET owner = $owner",
            Some(json!({"owner": owner})),
            namespace,
        )
        .await;
    match result {
        Ok(_) => Ok(Some(owner)),
        Err(error) if is_record_already_exists_error(&error.to_string()) => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) async fn release(
    db: &dyn DbClient,
    namespace: &str,
    owner: &str,
) -> Result<(), MemoryError> {
    let rows = db
        .query(
            "DELETE memory_schema_reembed_lock:singleton WHERE owner = $owner RETURN BEFORE",
            Some(json!({"owner": owner})),
            namespace,
        )
        .await?;
    rows.as_array()
        .is_some_and(|rows| rows.len() == 1)
        .ok_or_else(|| {
            MemoryError::Unavailable(
                "database coordination lock ownership changed; manual recovery is required".into(),
            )
        })
}

pub(crate) async fn recover(db: &dyn DbClient, namespace: &str) -> Result<(), MemoryError> {
    db.query(
        "DELETE memory_schema_reembed_lock:singleton",
        None,
        namespace,
    )
    .await?;
    Ok(())
}
