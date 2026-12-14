//! One lease and heartbeat protocol for local and ready-tenant projections.
use super::agent_memory::{AgentMemoryStore, EventProjectionJobRecord};
use super::capabilities::{deps::ExtractDeps, extract::ExtractCapability};
use super::episode_store::EpisodeStoreClient;
use crate::{
    error::MemoryError, knowledge::entity_extraction::EntityExtractor, platform::durable_work,
};
use std::sync::Arc;

pub(crate) async fn project_local(deps: &ExtractDeps) -> Result<usize, MemoryError> {
    project(
        AgentMemoryStore::new(deps.db_client.clone(), &deps.active_namespace),
        deps.episode_store(),
        Some(deps),
        Some(deps.entity_extractor.clone()),
        || async { Ok(()) },
    )
    .await
}

/// HTTP maintenance receives only the bound source queue, never a lifecycle extractor.
#[cfg(feature = "streamable-http")]
pub(crate) async fn project_tenant_source<F: Future<Output = Result<(), MemoryError>>>(
    db: Arc<dyn crate::storage::DbClient>,
    namespace: &str,
    extractor: Option<Arc<dyn EntityExtractor>>,
    authorize: impl Fn() -> F,
) -> Result<usize, MemoryError> {
    project(
        AgentMemoryStore::new(db.clone(), namespace),
        EpisodeStoreClient::new(db, namespace),
        None,
        extractor,
        authorize,
    )
    .await
}

async fn project<F: Future<Output = Result<(), MemoryError>>>(
    store: AgentMemoryStore,
    episodes: EpisodeStoreClient,
    lifecycle: Option<&ExtractDeps>,
    extractor: Option<Arc<dyn EntityExtractor>>,
    authorize: impl Fn() -> F,
) -> Result<usize, MemoryError> {
    let tenant_sources = lifecycle.is_none();
    let mut projected = 0;
    let now = crate::shared::temporal::normalize_dt(chrono::Utc::now());
    let pending_jobs = store
        .projection_jobs(&now, if tenant_sources { 1 } else { 50 }, tenant_sources)
        .await?;
    for job in pending_jobs {
        let lease_start = chrono::Utc::now();
        let lease_expires =
            lease_start + chrono::Duration::seconds(durable_work::DEFAULT_LEASE_SECS as i64);
        let lease_owner = uuid::Uuid::new_v4().simple().to_string();
        if !store
            .claim_job(
                &job.job_id,
                &lease_owner,
                &crate::shared::temporal::normalize_dt(lease_start),
                &crate::shared::temporal::normalize_dt(lease_expires),
                tenant_sources,
            )
            .await?
        {
            continue;
        }
        let work = async {
            if job.processing_version.is_some() {
                authorize().await?;
                let source = episodes.enrichment_input(&job).await?;
                let extractor = match extractor.clone() {
                    Some(extractor) => extractor,
                    None => {
                        Arc::new(crate::knowledge::entity_extraction::AnnoEntityExtractor::new()?)
                    }
                };
                let mentions =
                    super::capabilities::extract::extract_mentions(extractor, &source.content)
                        .await
                        .map_err(|_| {
                            MemoryError::Storage("source mention extraction failed".into())
                        })?;
                authorize().await?;
                episodes
                    .publish_mentions(source, &lease_owner, mentions)
                    .await
            } else {
                let deps = lifecycle
                    .ok_or_else(|| MemoryError::Storage("invalid tenant projection".into()))?;
                project_event(deps, &store, &job).await
            }
        };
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
