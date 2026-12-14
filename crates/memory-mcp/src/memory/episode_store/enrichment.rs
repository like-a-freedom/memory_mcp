use super::{AGENT_ENRICHMENT_VERSION, EpisodeStoreClient, valid_source_id};
use crate::error::MemoryError;
use crate::knowledge::queries::BASIS_VISIBLE;
use serde_json::{Value, json};
use std::sync::LazyLock;

// The source worker has no access to tagged, inactive or archived sources.
// Use the same predicate before NER and inside the conditional publication.
static ENRICHABLE_SOURCE: LazyLock<String> = LazyLock::new(|| {
    let basis = BASIS_VISIBLE.as_str();
    format!(
        "FROM type::record('episode', $key) WHERE episode_id = $episode \
    AND array::len((SELECT VALUE revision FROM agent_claim_withdrawal WHERE source_episode_id = $episode LIMIT 1)) = 0 AND source_type = 'observation' AND policy_tags = [] AND archived_at IS NONE \
    AND (status IS NONE OR status = 'active') \
    AND array::len((SELECT VALUE public_id FROM agent_source_identity \
        WHERE withdrawal_revision IS NONE AND episode_id = $episode AND public_id = $public AND {basis} LIMIT 1)) = 1"
    )
});

pub(crate) struct EnrichmentInput {
    pub(crate) content: String,
    bindings: Value,
}

impl EpisodeStoreClient {
    pub(crate) async fn enrichment_input(
        &self,
        job: &crate::storage::EventProjectionJobRecord,
    ) -> Result<EnrichmentInput, MemoryError> {
        let unavailable = || MemoryError::Storage("source unavailable for enrichment".into());
        if job.processing_version != Some(AGENT_ENRICHMENT_VERSION) || job.event_id.is_some() {
            return Err(unavailable());
        }
        let public = job
            .job_id
            .strip_prefix(&format!("remember:v{AGENT_ENRICHMENT_VERSION}:"))
            .filter(|id| valid_source_id(id))
            .ok_or_else(unavailable)?;
        let episode = job.episode_id.as_deref().ok_or_else(unavailable)?;
        let key = episode.strip_prefix("episode:").ok_or_else(unavailable)?;
        let bindings = json!({"allowed_tags":[], "key": key, "public":public, "episode":episode, "job":job.job_id, "version": AGENT_ENRICHMENT_VERSION});
        let rows = self
            .db
            .query(
                &format!("SELECT VALUE content {}", ENRICHABLE_SOURCE.as_str()),
                Some(bindings.clone()),
            )
            .await?;
        let content = rows[0].as_str().ok_or_else(unavailable)?.to_owned();
        Ok(EnrichmentInput { content, bindings })
    }

    pub(crate) async fn publish_mentions(
        &self,
        source: EnrichmentInput,
        owner: &str,
        mentions: Vec<(usize, usize)>,
    ) -> Result<(), MemoryError> {
        let mut vars = source.bindings;
        vars["content"] = Value::String(source.content);
        vars["owner"] = json!(owner);
        vars["spans"] = json!(mentions);
        // Direct withdrawal updates this job. An upstream withdrawal only
        // changes its own job and the namespace revision clock. Register the
        // clock as a commit dependency for derived observations only.
        let rows = self.db.query(&format!(
            "UPDATE type::record('event_projection_job', $job) SET mentions = $spans, status = 'completed', completed_at = <string>time::now()
             WHERE status = 'leased' AND lease_owner = $owner AND type::datetime(lease_expires_at) > time::now()
             AND job_id = $job AND episode_id = $episode AND processing_version = $version AND event_id IS NONE
             AND array::len((SELECT VALUE episode_id {} AND content = $content FOR UPDATE)) = 1
             AND (array::len((SELECT VALUE target_source_id FROM agent_source_dependency WHERE source_id = $public LIMIT 1)) = 0
                  OR array::len((SELECT VALUE latest_revision FROM knowledge_revision_clock:active FOR UPDATE)) = 1)
             RETURN job_id", ENRICHABLE_SOURCE.as_str()
        ), Some(vars)).await?;
        if rows.as_array().is_some_and(|r| r.len() == 1) {
            Ok(())
        } else {
            Err(MemoryError::Storage(
                "source or lease unavailable at publication".into(),
            ))
        }
    }
}
