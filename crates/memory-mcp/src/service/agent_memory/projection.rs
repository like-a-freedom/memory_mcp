//! Lease and renew projection work. Lifecycle events use fact extraction.
//! Locally admitted observations publish exact source mentions with the
//! terminal job state. HTTP jobs remain held for tenant authorization.

use std::sync::Arc;

use crate::error::MemoryError;
use crate::memory::capabilities::deps::ExtractDeps;
use crate::platform::durable_work;
use crate::service::MemoryService;
use crate::storage::EventProjectionJobRecord;

/// The handles the projection pass needs.
///
/// Leasing a job and re-extracting its episode are two different
/// concerns: the first reads the projection queue directly, and the
/// second goes through the extract capability's port. Naming the two
/// apart keeps the pass from holding a container it only borrows for
/// the second.
pub(crate) struct ProjectionHandles<'a> {
    pub(crate) db_client: Arc<dyn crate::storage::DbClient>,
    pub(crate) active_namespace: &'a str,
    pub(crate) deps: &'a ExtractDeps,
}

impl<'a> ProjectionHandles<'a> {
    /// Builds the handles from a service.
    ///
    /// The extract deps are a separate port derived from the same
    /// service; taking them together here means the caller converts
    /// the container once rather than at each use site.
    pub(crate) fn new(service: &'a MemoryService, deps: &'a ExtractDeps) -> Self {
        Self {
            db_client: service.db_client.clone(),
            active_namespace: &service.active_namespace,
            deps,
        }
    }
}

/// Maximum number of jobs leased per projection pass.
pub(crate) const PROJECTION_BATCH_LIMIT: i32 = 50;

/// Runs a single projection pass: lease pending jobs, project, complete.
///
/// Returns the number of jobs successfully projected in this pass.
/// Runs one projection pass over a service.
///
/// The pass itself takes [`ProjectionHandles`]; this wrapper keeps the
/// service-shaped entry point the worker and the integration tests use,
/// and is the one place the container is converted.
pub async fn run_projection_pass(service: &MemoryService) -> Result<usize, MemoryError> {
    let deps = ExtractDeps::from(service);
    run_projection_pass_with(&ProjectionHandles::new(service, &deps)).await
}

async fn run_projection_pass_with(service: &ProjectionHandles<'_>) -> Result<usize, MemoryError> {
    let mut projected = 0;
    let now = crate::shared::temporal::normalize_dt(chrono::Utc::now());
    let store = crate::storage::AgentMemoryStore::new(
        service.db_client.clone(),
        service.active_namespace.to_string(),
    );
    let pending_jobs = store
        .load_pending_jobs(&now, PROJECTION_BATCH_LIMIT)
        .await?;

    for job in pending_jobs {
        let lease_start = chrono::Utc::now();
        let lease_expires =
            lease_start + chrono::Duration::seconds(durable_work::DEFAULT_LEASE_SECS as i64);
        let lease_owner = uuid::Uuid::new_v4().simple().to_string();
        if !store
            .claim_projection_job(
                &job.job_id,
                &lease_owner,
                &crate::shared::temporal::normalize_dt(lease_start),
                &crate::shared::temporal::normalize_dt(lease_expires),
            )
            .await?
        {
            continue;
        }
        let work = process_one_job(service, &store, &job, &lease_owner);
        tokio::pin!(work);
        let period = std::time::Duration::from_secs(durable_work::DEFAULT_LEASE_SECS / 3);
        let mut heartbeat = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
        let result = loop {
            tokio::select! {
                result = &mut work => break Some(result),
                _ = heartbeat.tick() => {
                    let now = chrono::Utc::now();
                    let expires = now + chrono::Duration::seconds(durable_work::DEFAULT_LEASE_SECS as i64);
                    if !store.renew_projection_job(
                        &job.job_id,
                        &lease_owner,
                        &crate::shared::temporal::normalize_dt(now),
                        &crate::shared::temporal::normalize_dt(expires),
                    ).await? {
                        break None;
                    }
                }
            }
        };
        let Some(result) = result else {
            continue;
        };
        let finished_at = crate::shared::temporal::normalize_dt(chrono::Utc::now());
        match result {
            Ok(()) if job.processing_version.is_some() => projected += 1,
            Ok(()) => {
                if store
                    .complete_projection_job(&job.job_id, &lease_owner, &finished_at)
                    .await?
                {
                    projected += 1;
                }
            }
            Err(error) => {
                store
                    .fail_projection_job(
                        &job.job_id,
                        &lease_owner,
                        &finished_at,
                        &error.to_string(),
                    )
                    .await?;
            }
        }
    }
    Ok(projected)
}

/// Source publication includes completion. Lifecycle events finish in the caller.
async fn process_one_job(
    service: &ProjectionHandles<'_>,
    store: &crate::storage::AgentMemoryStore,
    job: &EventProjectionJobRecord,
    owner: &str,
) -> Result<(), MemoryError> {
    if job.processing_version.is_some() {
        return crate::memory::lifecycle_workers::enrich_observation(
            &service.deps.episode_store(),
            service.deps.entity_extractor.clone(),
            job,
            owner,
        )
        .await;
    }
    let event_id = job
        .event_id
        .as_ref()
        .ok_or_else(|| MemoryError::Storage("missing lifecycle event identity".into()))?;
    let event = load_event(store, event_id).await?;
    if event.disposition != "accepted" {
        return Ok(());
    }
    let Some(episode_id) = &event.episode_id else {
        return Ok(());
    };
    run_extraction(service, episode_id).await
}

/// Loads a memory event record by event_id.
async fn load_event(
    store: &crate::storage::AgentMemoryStore,
    event_id: &str,
) -> Result<crate::storage::MemoryEventRecord, MemoryError> {
    let existing = store.load_event(event_id).await?;
    existing.ok_or_else(|| MemoryError::NotFound(format!("event {event_id}")))
}

/// Runs the existing extraction path on an episode.
///
/// This reuses the `ExtractCapability` with an `episode_id`, propagating
/// origin through provenance. No new LLM or second extraction implementation.
async fn run_extraction(
    service: &ProjectionHandles<'_>,
    episode_id: &str,
) -> Result<(), MemoryError> {
    crate::service::memory_container_shims::memory_capabilities_extract::ExtractCapability::extract_with(
        service.deps,
        episode_id,
        None,
        None,
    )
    .await
    .map(|_| ())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_max_attempts_is_bounded() {
        let attempts = durable_work::DEFAULT_MAX_ATTEMPTS;
        assert!((1..=10).contains(&attempts));
    }

    #[test]
    fn projection_batch_limit_is_bounded() {
        // PROJECTION_BATCH_LIMIT is a compile-time constant; verify its range
        // at a value level. This guards against accidental misconfiguration.
        let limit = PROJECTION_BATCH_LIMIT;
        assert!((1..=100).contains(&limit));
    }
}
