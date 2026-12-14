//! Persist the resumable pass and its namespace progress without changing the durable record shape.
use super::{
    EmbeddingStateStatus, MemoryError, NamespaceBatchState, ReembedJob, ReembedPass, Value,
    eta_seconds, facts_per_second, json, json_i64,
};

use crate::embedding::reembed_store::REEMBED_JOB_ID;

pub(super) enum Checkpoint<'a> {
    Started,
    Running,
    Failed(&'a str),
    Interrupted,
    CompletedWithErrors,
    Completed,
}

impl ReembedJob<'_> {
    pub(super) async fn write_embedding_state(
        &self,
        status: EmbeddingStateStatus,
        active_signature: Option<&str>,
    ) -> Result<(), MemoryError> {
        self.states
            .upsert_job_state(
                status,
                self.target.provider.provider_name(),
                self.target.model.as_deref(),
                self.target.dimension,
                active_signature,
                Some(REEMBED_JOB_ID),
            )
            .await
    }

    /// Persist the job record with the pass-derived fields read from `pass`
    /// (summary, signature, dimension, progress map, start timestamps).
    pub(super) async fn persist_pass_job(
        &self,
        pass: &ReembedPass,
        checkpoint: Checkpoint<'_>,
    ) -> Result<(), MemoryError> {
        use Checkpoint::*;
        let namespace = self.store.namespace();
        let now = chrono::Utc::now().to_rfc3339();
        let (status, current_namespace, last_error, finished_at) = match checkpoint {
            Started => ("running", None, None, None),
            Running => ("running", Some(namespace), None, None),
            Failed(error) => ("failed", Some(namespace), Some(error), Some(&now)),
            Interrupted => ("interrupted", None, None, Some(&now)),
            CompletedWithErrors => ("completed_with_errors", None, None, Some(&now)),
            Completed => ("completed", None, None, Some(&now)),
        };
        let summary = &pass.summary;
        let elapsed = pass.started_at.elapsed();
        let started_at = &pass.started_at_rfc3339;
        let embedding_state = &self.target;
        let payload = json!({
            "job_id": REEMBED_JOB_ID,
            "status": status,
            "target_signature": pass.target_signature,
            "provider": embedding_state.provider.provider_name(),
            "model": embedding_state.model.clone(),
            "dimension": pass.target_dimension,
            "namespaces": [namespace],
            "requested_at": started_at,
            "total_facts": summary.total_facts,
            "processed_facts": summary.processed_facts,
            "succeeded_facts": summary.succeeded_facts,
            "failed_facts": summary.failed_facts,
            "facts_per_second": facts_per_second(elapsed, summary.processed_facts),
            "eta_seconds": eta_seconds(elapsed, summary.total_facts, summary.processed_facts),
            "current_namespace": current_namespace,
            "namespace_progress": pass.namespace_progress,
            "last_error": last_error,
            "started_at": started_at,
            "updated_at": now,
            "finished_at": finished_at,
        });

        self.store.upsert_job(payload).await
    }
}

pub(super) fn existing_namespace_counters(
    namespace_progress: &serde_json::Map<String, Value>,
    namespace: &str,
) -> (usize, usize, usize) {
    let Some(entry) = namespace_progress.get(namespace).and_then(Value::as_object) else {
        return (0, 0, 0);
    };

    (
        entry.get("processed_facts").and_then(json_i64).unwrap_or(0) as usize,
        entry.get("succeeded_facts").and_then(json_i64).unwrap_or(0) as usize,
        entry.get("failed_facts").and_then(json_i64).unwrap_or(0) as usize,
    )
}

/// Extracts persisted `failed_fact_ids` for a namespace from a prior job record.
///
/// Used by `--retry-failed` to know which facts to re-process.
pub(super) fn existing_failed_fact_ids(
    namespace_progress: &serde_json::Map<String, Value>,
    namespace: &str,
) -> Vec<String> {
    namespace_progress
        .get(namespace)
        .and_then(Value::as_object)
        .and_then(|entry| entry.get("failed_fact_ids"))
        .and_then(Value::as_array)
        .map_or_default(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(ToString::to_string))
                .collect()
        })
}

/// Reflect the per-namespace counters in `ns_state` into the pass's
/// persisted progress map.
pub(super) fn update_pass_namespace_progress(
    pass: &mut ReembedPass,
    namespace: &str,
    status: &str,
    ns_state: &NamespaceBatchState,
) {
    pass.namespace_progress.insert(
        namespace.to_string(),
        json!({
            "status":status,
            "processed_facts":ns_state.processed,
            "succeeded_facts":ns_state.succeeded,
            "failed_facts":ns_state.failed,
            "last_completed_fact_id":ns_state.last_completed_fact_id,
            "failed_fact_ids":ns_state.failed_fact_ids,
            "updated_at":chrono::Utc::now().to_rfc3339(),
        }),
    );
}
