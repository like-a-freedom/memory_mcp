//! Lease and heartbeat protocol for lifecycle events.
use super::agent_memory::{AgentMemoryStore, EventProjectionJobRecord};
use super::capabilities::{deps::ExtractDeps, extract::ExtractCapability};
use crate::{error::MemoryError, platform::durable_work};

pub(crate) async fn project_local(deps: &ExtractDeps) -> Result<usize, MemoryError> {
    let store = AgentMemoryStore::new(deps.db_client.clone(), &deps.active_namespace);
    let mut projected = 0;
    let now = crate::shared::temporal::normalize_dt(chrono::Utc::now());
    let pending_jobs = store.load_pending_jobs(&now, 50).await?;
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
        let work = project_event(deps, &store, &job);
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

async fn project_event(
    deps: &ExtractDeps,
    store: &AgentMemoryStore,
    job: &EventProjectionJobRecord,
) -> Result<(), MemoryError> {
    let event_id = job
        .event_id
        .as_ref()
        .ok_or_else(|| MemoryError::Storage("missing lifecycle event identity".into()))?;
    let event = store
        .load_event(event_id)
        .await?
        .ok_or_else(|| MemoryError::NotFound(format!("event {event_id}")))?;
    if event.disposition == "accepted"
        && let Some(id) = event.episode_id
    {
        ExtractCapability::extract_with(deps, &id, None, None).await?;
    }
    Ok(())
}
