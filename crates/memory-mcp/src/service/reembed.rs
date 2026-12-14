//! Fact re-embedding: rewrites every fact's embedding when the provider
//! signature or dimension changes, with batched processing, resume support,
//! and per-namespace progress tracking.
//!
//! [`reembed_all_facts`](MemoryService::reembed_all_facts) coordinates three
//! phases: prepare (validate inputs + enumerate work), process (rewrite each
//! batch with a resumable cursor), and finalize (recreate the HNSW index and
//! persist completion). Progress is persisted after every fact so an
//! interrupted pass resumes from the last completed cursor.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::reembed_options::{ReembedOptions, ReembedOutcome};
use super::reembed_progress::ReembedProgressReporter;
use super::{MemoryError, MemoryService};
use crate::logging::LogLevel;
use crate::storage::value_helpers::{json_i64, json_string};

mod batch;
mod index;

const REEMBED_JOB_ID: &str = "embedding_job:fact_reembed";
const REEMBED_BATCH_SIZE: i32 = 100;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReembedSummary {
    pub total_facts: usize,
    pub processed_facts: usize,
    pub succeeded_facts: usize,
    pub failed_facts: usize,
    /// IDs of facts that failed during this run (for `--retry-failed`).
    pub failed_fact_ids: Vec<String>,
}

/// Mutable state threaded through a single reembed pass, shared by the
/// prepare / process / finalize phases.
struct ReembedPass {
    summary: ReembedSummary,
    namespace_progress: serde_json::Map<String, Value>,
    target_signature: String,
    target_dimension: usize,
    started_at: Instant,
    started_at_rfc3339: String,
    resumed: bool,
    resumed_count: usize,
    retry_failed_ids: std::collections::HashSet<String>,
}

/// Mutable per-namespace counters threaded through the batch loop.
#[derive(Default)]
struct NamespaceBatchState {
    last_completed_fact_id: Option<String>,
    processed: usize,
    succeeded: usize,
    failed: usize,
    failed_fact_ids: Vec<String>,
}

impl NamespaceBatchState {
    /// Record one successfully rewritten fact and advance the resume cursor.
    fn record_success(&mut self, fact_id: &str) {
        self.processed += 1;
        self.succeeded += 1;
        self.last_completed_fact_id = Some(fact_id.to_string());
    }

    /// Record one failed fact. The resume cursor stays on the last
    /// *succeeded* fact so a resume retries this one.
    fn record_failure(&mut self, fact_id: &str) {
        self.processed += 1;
        self.failed += 1;
        self.failed_fact_ids.push(fact_id.to_string());
    }
}

/// Result of processing one batch: keep going or short-circuit the pass.
enum BatchOutcome {
    /// Batch processed; continue with the next batch.
    Continue,
    /// Cancellation observed mid-batch; job already persisted as `interrupted`.
    Interrupted,
    /// Failure quota exceeded; job already persisted as `failed`.
    Failed,
}

impl MemoryService {
    /// Read-side store for the batch reembed worker.
    ///
    /// Constructed per call because it binds the Active Namespace at
    /// construction; it holds no state and is cheap. This lived on the
    /// container until Task 5.2, but only the reembed worker uses it.
    fn reembed_store_ctor(&self) -> crate::embedding::reembed_store::ReembedStoreClient {
        crate::embedding::reembed_store::ReembedStoreClient::new(
            self.db_client.clone(),
            self.active_namespace.clone(),
        )
    }

    pub async fn reembed_all_facts(
        &self,
        options: &ReembedOptions,
        progress: &dyn ReembedProgressReporter,
        cancel_token: &CancellationToken,
    ) -> Result<(ReembedSummary, ReembedOutcome), MemoryError> {
        let owner =
            crate::storage::coordination::acquire(self.db_client.as_ref(), &self.active_namespace)
                .await?;
        // Preparation is read-only; failures here cannot leave DDL in flight.
        let pass = match self.prepare_reembed_pass(options).await {
            Ok(pass) => pass,
            Err(error) => {
                crate::storage::coordination::release(
                    self.db_client.as_ref(),
                    &self.active_namespace,
                    &owner,
                )
                .await?;
                return Err(error);
            }
        };
        let result = self
            .reembed_all_facts_locked(options, progress, cancel_token, pass)
            .await;
        if result.is_ok() {
            crate::storage::coordination::release(
                self.db_client.as_ref(),
                &self.active_namespace,
                &owner,
            )
            .await?;
        }
        result
    }

    async fn reembed_all_facts_locked(
        &self,
        options: &ReembedOptions,
        progress: &dyn ReembedProgressReporter,
        cancel_token: &CancellationToken,
        pass: ReembedPass,
    ) -> Result<(ReembedSummary, ReembedOutcome), MemoryError> {
        self.write_embedding_state(
            &self.active_namespace,
            "rebuilding",
            None,
            Some(REEMBED_JOB_ID),
        )
        .await?;

        // Nothing to do: all embeddings match and no failed facts to retry.
        if pass.summary.total_facts == 0 {
            if self
                .count_facts_needing_reembed(&pass.target_signature)
                .await?
                != 0
            {
                return Err(MemoryError::Validation(
                    "stale embeddings remain outside the retry set".to_string(),
                ));
            }
            self.restore_semantic_readiness(&pass.target_signature, pass.target_dimension)
                .await?;
            progress.on_job_completed(&ReembedOutcome::NothingToDo, &pass.summary, Duration::ZERO);
            return Ok((pass.summary, ReembedOutcome::NothingToDo));
        }

        let mut pass = pass;
        let embedding_state = self.embedding_runtime_snapshot();

        self.logger.log(
            std::collections::HashMap::from([
                ("op".to_string(), json!("reembed.job_started")),
                (
                    "target_signature".to_string(),
                    json!(pass.target_signature.clone()),
                ),
                ("target_dimension".to_string(), json!(pass.target_dimension)),
                (
                    "provider".to_string(),
                    json!(embedding_state.provider.provider_name()),
                ),
                ("model".to_string(), json!(embedding_state.model.clone())),
                ("resumed".to_string(), json!(pass.resumed)),
                ("total_facts".to_string(), json!(pass.summary.total_facts)),
            ]),
            LogLevel::Info,
        );

        progress.on_job_started(pass.summary.total_facts, pass.resumed, pass.resumed_count);

        self.persist_pass_job(&pass, "running", None, None, None)
            .await?;

        // Drop the HNSW index before rewriting facts.
        // SurrealDB enforces vector dimension at the index level, so the
        // index must be removed when the provider dimension changes.
        self.remove_embedding_index(&self.active_namespace).await?;

        if let Some(outcome) = self
            .process_reembed_pass(options, progress, cancel_token, &mut pass)
            .await?
        {
            // Interrupted or failed — the processing phase already persisted
            // the terminal job state; report and return.
            return Ok((pass.summary, outcome));
        }

        let outcome = self.finalize_reembed_pass(progress, &pass).await?;
        progress.on_job_completed(&outcome, &pass.summary, pass.started_at.elapsed());
        Ok((pass.summary, outcome))
    }

    /// Phase 1 — validate inputs, load any resumable job, enumerate the work,
    /// and snapshot the shared pass state.
    ///
    /// The HNSW index is intentionally left untouched here: the orchestrator
    /// drops it only when there is actual work to do.
    async fn prepare_reembed_pass(
        &self,
        options: &ReembedOptions,
    ) -> Result<ReembedPass, MemoryError> {
        let embedding_state = self.embedding_runtime_snapshot();
        if !embedding_state.provider.is_enabled() {
            return Err(MemoryError::Validation(
                "reembed requires an enabled embedding provider".to_string(),
            ));
        }

        let target_signature = embedding_state.signature.clone().ok_or_else(|| {
            MemoryError::Validation("reembed requires an enabled embedding signature".to_string())
        })?;
        let target_dimension = embedding_state.dimension.ok_or_else(|| {
            MemoryError::Validation("reembed requires a resolved target dimension".to_string())
        })?;

        let started_at = Instant::now();
        let started_at_rfc3339 = chrono::Utc::now().to_rfc3339();
        let existing_job = self.load_reembed_job().await?;
        let resumable_job = existing_job.filter(|job| {
            job.get("target_signature").and_then(json_string) == Some(target_signature.as_str())
        });
        let resumed = resumable_job.is_some();
        let namespace_progress = resumable_job
            .as_ref()
            .and_then(|job| job.get("namespace_progress"))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();

        // A legacy job may contain progress for several namespaces. The
        // current process imports only the Active Namespace entry; all other
        // entries remain untouched for a later process selecting that namespace.
        let active_namespace = &self.active_namespace;
        let retry_failed_ids: std::collections::HashSet<String> = if options.retry_failed {
            existing_failed_fact_ids(&namespace_progress, active_namespace)
                .into_iter()
                .collect()
        } else {
            std::collections::HashSet::new()
        };

        let summary = if options.retry_failed {
            ReembedSummary {
                total_facts: retry_failed_ids.len(),
                ..ReembedSummary::default()
            }
        } else {
            ReembedSummary {
                total_facts: self.count_facts_needing_reembed(&target_signature).await?,
                ..ReembedSummary::default()
            }
        };

        let resumed_count = namespace_progress
            .get(active_namespace)
            .and_then(|value| value.get("processed_facts"))
            .and_then(json_i64)
            .unwrap_or(0) as usize;

        Ok(ReembedPass {
            summary,
            namespace_progress,
            target_signature,
            target_dimension,
            started_at,
            started_at_rfc3339,
            resumed,
            resumed_count,
            retry_failed_ids,
        })
    }

    /// Phase 2 — rewrite facts namespace by namespace, batch by batch.
    ///
    /// Returns `None` when every namespace completed; `Some(outcome)` when the
    /// pass was cut short (interrupted or failed) — in which case the terminal
    /// job state has already been persisted.
    async fn process_reembed_pass(
        &self,
        options: &ReembedOptions,
        progress: &dyn ReembedProgressReporter,
        cancel_token: &CancellationToken,
        pass: &mut ReembedPass,
    ) -> Result<Option<ReembedOutcome>, MemoryError> {
        let namespace = &self.active_namespace;
        let mut ns_state = NamespaceBatchState::default();
        (ns_state.processed, ns_state.succeeded, ns_state.failed) =
            existing_namespace_counters(&pass.namespace_progress, namespace);
        // Re-scan stale signatures on every pass: a successful fact after a
        // failure may have advanced the durable cursor beyond the failure.
        let mut scan_cursor: Option<String> = None;

        self.write_embedding_state(namespace, "rebuilding", None, Some(REEMBED_JOB_ID))
            .await?;

        self.logger.log(
            std::collections::HashMap::from([
                ("op".to_string(), json!("reembed.namespace_started")),
                ("namespace".to_string(), json!(namespace)),
                (
                    "resume_cursor".to_string(),
                    json!(ns_state.last_completed_fact_id.clone()),
                ),
            ]),
            LogLevel::Info,
        );
        progress.on_namespace_started(namespace, 0);

        loop {
            // Check for cancellation between batches (Ctrl+C responsiveness).
            if cancel_token.is_cancelled() {
                self.persist_interrupted(progress, pass).await?;
                return Ok(Some(ReembedOutcome::Interrupted));
            }

            let batch = self
                .reembed_store_ctor()
                .select_facts_needing_reembed(
                    &pass.target_signature,
                    scan_cursor.as_deref(),
                    REEMBED_BATCH_SIZE,
                )
                .await?;

            self.logger.log(
                std::collections::HashMap::from([
                    ("op".to_string(), json!("reembed.batch_fetched")),
                    ("namespace".to_string(), json!(namespace)),
                    ("count".to_string(), json!(batch.len())),
                    (
                        "after_cursor".to_string(),
                        json!(ns_state.last_completed_fact_id.clone()),
                    ),
                ]),
                LogLevel::Debug,
            );

            if batch.is_empty() {
                break;
            }

            scan_cursor = batch
                .last()
                .and_then(|fact| fact.get("fact_id"))
                .and_then(json_string)
                .map(ToString::to_string);

            match self
                .process_reembed_batch(
                    namespace,
                    batch,
                    options,
                    progress,
                    cancel_token,
                    pass,
                    &mut ns_state,
                )
                .await?
            {
                BatchOutcome::Continue => {}
                BatchOutcome::Interrupted => return Ok(Some(ReembedOutcome::Interrupted)),
                BatchOutcome::Failed => return Ok(Some(ReembedOutcome::Failed)),
            }
        }

        update_pass_namespace_progress(pass, namespace, "completed", &ns_state);
        self.logger.log(
            std::collections::HashMap::from([
                ("op".to_string(), json!("reembed.namespace_completed")),
                ("namespace".to_string(), json!(namespace)),
                (
                    "last_completed_fact_id".to_string(),
                    json!(ns_state.last_completed_fact_id.clone()),
                ),
            ]),
            LogLevel::Info,
        );
        progress.on_namespace_completed(
            namespace,
            ns_state.succeeded,
            ns_state.failed,
            pass.started_at.elapsed(),
        );

        Ok(None)
    }

    /// Cancel-path: report the interruption and persist the job as `interrupted`.
    /// Shared by the between-batch and per-fact cancellation checks.
    async fn persist_interrupted(
        &self,
        progress: &dyn ReembedProgressReporter,
        pass: &ReembedPass,
    ) -> Result<(), MemoryError> {
        progress.on_interrupted(&pass.summary, pass.started_at.elapsed());
        self.persist_pass_job(
            pass,
            "interrupted",
            None,
            Some(&chrono::Utc::now().to_rfc3339()),
            None,
        )
        .await?;
        Ok(())
    }

    /// Phase 3 — recreate the HNSW index at the target dimension, persist the
    /// completed job record, and log the final summary. Returns the outcome.
    async fn finalize_reembed_pass(
        &self,
        progress: &dyn ReembedProgressReporter,
        pass: &ReembedPass,
    ) -> Result<ReembedOutcome, MemoryError> {
        let namespace = &self.active_namespace;
        if pass.summary.failed_facts != 0
            || self
                .count_facts_needing_reembed(&pass.target_signature)
                .await?
                != 0
        {
            self.write_embedding_state(namespace, "failed", None, Some(REEMBED_JOB_ID))
                .await?;
            self.persist_pass_job(
                pass,
                "completed_with_errors",
                None,
                Some(&chrono::Utc::now().to_rfc3339()),
                None,
            )
            .await?;
            return Ok(ReembedOutcome::CompletedWithErrors);
        }
        // All facts rewritten successfully — recreate the HNSW index with
        // the new dimension.
        progress.on_index_recreating(namespace);
        self.define_embedding_index(namespace, pass.target_dimension)
            .await
            .map_err(|err| {
                MemoryError::Storage(format!(
                    "failed to recreate embedding index in namespace {namespace}: {err}"
                ))
            })?;
        self.logger.log(
            std::collections::HashMap::from([
                ("op".to_string(), json!("reembed.index_recreated")),
                ("namespace".to_string(), json!(namespace)),
                ("dimension".to_string(), json!(pass.target_dimension)),
            ]),
            LogLevel::Info,
        );
        progress.on_index_recreated(namespace);

        let outcome = if pass.summary.failed_facts == 0 {
            ReembedOutcome::Completed
        } else {
            ReembedOutcome::CompletedWithErrors
        };
        let final_status = if pass.summary.failed_facts == 0 {
            "completed"
        } else {
            "completed_with_errors"
        };

        let finished_at = chrono::Utc::now().to_rfc3339();
        self.persist_pass_job(pass, final_status, None, Some(&finished_at), None)
            .await?;
        self.write_embedding_state(
            namespace,
            "ready",
            Some(&pass.target_signature),
            Some(REEMBED_JOB_ID),
        )
        .await?;
        self.logger.log(
            std::collections::HashMap::from([
                ("op".to_string(), json!("reembed.job_completed")),
                (
                    "processed_facts".to_string(),
                    json!(pass.summary.processed_facts),
                ),
                (
                    "succeeded_facts".to_string(),
                    json!(pass.summary.succeeded_facts),
                ),
                ("failed_facts".to_string(), json!(pass.summary.failed_facts)),
                ("total_facts".to_string(), json!(pass.summary.total_facts)),
                (
                    "facts_per_second".to_string(),
                    json!(facts_per_second(
                        pass.started_at.elapsed(),
                        pass.summary.processed_facts
                    )),
                ),
                (
                    "duration_ms".to_string(),
                    json!(pass.started_at.elapsed().as_millis() as u64),
                ),
                (
                    "provider".to_string(),
                    json!(self.embedding_runtime_snapshot().provider.provider_name()),
                ),
                (
                    "model".to_string(),
                    json!(self.embedding_runtime_snapshot().model.clone()),
                ),
                ("target_dimension".to_string(), json!(pass.target_dimension)),
                (
                    "target_signature".to_string(),
                    json!(pass.target_signature.clone()),
                ),
                ("resumed".to_string(), json!(pass.resumed)),
            ]),
            LogLevel::Info,
        );

        Ok(outcome)
    }

    async fn load_reembed_job(&self) -> Result<Option<Value>, MemoryError> {
        self.reembed_store_ctor().load_record(REEMBED_JOB_ID).await
    }

    async fn count_facts_needing_reembed(
        &self,
        target_signature: &str,
    ) -> Result<usize, MemoryError> {
        self.reembed_store_ctor()
            .count_facts_needing_reembed(target_signature)
            .await
    }

    async fn write_embedding_state(
        &self,
        _namespace: &str,
        status: &str,
        active_signature: Option<&str>,
        last_job_id: Option<&str>,
    ) -> Result<(), MemoryError> {
        use crate::embedding::state_store::EmbeddingStateStatus;

        let status = match status {
            "ready" => EmbeddingStateStatus::Ready,
            "rebuilding" => EmbeddingStateStatus::Rebuilding,
            "failed" => EmbeddingStateStatus::Failed,
            "backfill_pending" => EmbeddingStateStatus::BackfillPending,
            other => {
                return Err(MemoryError::Validation(format!(
                    "unknown embedding state status `{other}`"
                )));
            }
        };
        let embedding_state = self.embedding_runtime_snapshot();
        crate::embedding::state_store::EmbeddingStateStoreClient::new(
            self.db_client.clone(),
            self.active_namespace.clone(),
        )
        .upsert_job_state(
            status,
            embedding_state.provider.provider_name(),
            embedding_state.model.as_deref(),
            embedding_state.dimension,
            active_signature,
            last_job_id,
        )
        .await
    }

    /// Persist the job record with the pass-derived fields read from `pass`
    /// (summary, signature, dimension, progress map, start timestamps).
    async fn persist_pass_job(
        &self,
        pass: &ReembedPass,
        status: &str,
        current_namespace: Option<&str>,
        finished_at: Option<&str>,
        last_error: Option<&str>,
    ) -> Result<(), MemoryError> {
        self.persist_reembed_job(
            &pass.summary,
            &pass.target_signature,
            pass.target_dimension,
            &pass.namespace_progress,
            Some(&pass.started_at_rfc3339),
            finished_at,
            status,
            current_namespace,
            last_error,
            pass.started_at.elapsed(),
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn persist_reembed_job(
        &self,
        summary: &ReembedSummary,
        target_signature: &str,
        target_dimension: usize,
        namespace_progress: &serde_json::Map<String, Value>,
        started_at: Option<&str>,
        finished_at: Option<&str>,
        status: &str,
        current_namespace: Option<&str>,
        last_error: Option<&str>,
        elapsed: std::time::Duration,
    ) -> Result<(), MemoryError> {
        let embedding_state = self.embedding_runtime_snapshot();
        let payload = json!({
            "job_id": REEMBED_JOB_ID,
            "status": status,
            "target_signature": target_signature,
            "provider": embedding_state.provider.provider_name(),
            "model": embedding_state.model.clone(),
            "dimension": target_dimension,
            "namespaces": vec![self.active_namespace.clone()],
            "requested_at": started_at,
            "total_facts": summary.total_facts,
            "processed_facts": summary.processed_facts,
            "succeeded_facts": summary.succeeded_facts,
            "failed_facts": summary.failed_facts,
            "facts_per_second": facts_per_second(elapsed, summary.processed_facts),
            "eta_seconds": eta_seconds(elapsed, summary.total_facts, summary.processed_facts),
            "current_namespace": current_namespace,
            "namespace_progress": namespace_progress,
            "last_error": last_error,
            "started_at": started_at,
            "updated_at": chrono::Utc::now().to_rfc3339(),
            "finished_at": finished_at,
        });

        self.reembed_store_ctor()
            .upsert_job(REEMBED_JOB_ID, payload)
            .await
    }

    fn log_reembed_progress(
        &self,
        namespace: &str,
        summary: &ReembedSummary,
        elapsed: std::time::Duration,
    ) {
        self.logger.log(
            std::collections::HashMap::from([
                ("op".to_string(), json!("reembed.progress")),
                ("namespace".to_string(), json!(namespace)),
                (
                    "processed_facts".to_string(),
                    json!(summary.processed_facts),
                ),
                (
                    "succeeded_facts".to_string(),
                    json!(summary.succeeded_facts),
                ),
                ("failed_facts".to_string(), json!(summary.failed_facts)),
                ("total_facts".to_string(), json!(summary.total_facts)),
                (
                    "facts_per_second".to_string(),
                    json!(facts_per_second(elapsed, summary.processed_facts)),
                ),
                (
                    "eta_seconds".to_string(),
                    json!(eta_seconds(
                        elapsed,
                        summary.total_facts,
                        summary.processed_facts
                    )),
                ),
            ]),
            LogLevel::Info,
        );
    }
}

fn existing_namespace_counters(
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
fn existing_failed_fact_ids(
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

// Clippy: 9 args is acceptable here — all params are cohesive parts of a single
// namespace-progress update record. Splitting into a struct would add noise without clarity.
#[allow(clippy::too_many_arguments)]
fn update_namespace_progress(
    namespace_progress: &mut serde_json::Map<String, Value>,
    namespace: &str,
    status: &str,
    processed_facts: usize,
    succeeded_facts: usize,
    failed_facts: usize,
    last_completed_fact_id: Option<&str>,
    failed_fact_ids: &[String],
) {
    namespace_progress.insert(
        namespace.to_string(),
        json!({
            "status": status,
            "processed_facts": processed_facts,
            "succeeded_facts": succeeded_facts,
            "failed_facts": failed_facts,
            "last_completed_fact_id": last_completed_fact_id,
            "failed_fact_ids": failed_fact_ids,
            "updated_at": chrono::Utc::now().to_rfc3339(),
        }),
    );
}

/// Reflect the per-namespace counters in `ns_state` into the pass's
/// persisted progress map.
fn update_pass_namespace_progress(
    pass: &mut ReembedPass,
    namespace: &str,
    status: &str,
    ns_state: &NamespaceBatchState,
) {
    update_namespace_progress(
        &mut pass.namespace_progress,
        namespace,
        status,
        ns_state.processed,
        ns_state.succeeded,
        ns_state.failed,
        ns_state.last_completed_fact_id.as_deref(),
        &ns_state.failed_fact_ids,
    );
}

fn facts_per_second(elapsed: std::time::Duration, processed_facts: usize) -> f64 {
    if elapsed.as_secs_f64() > 0.0 {
        processed_facts as f64 / elapsed.as_secs_f64()
    } else {
        0.0
    }
}

fn eta_seconds(
    elapsed: std::time::Duration,
    total_facts: usize,
    processed_facts: usize,
) -> Option<u64> {
    if processed_facts == 0 || processed_facts >= total_facts {
        return None;
    }

    let fps = facts_per_second(elapsed, processed_facts);
    if fps <= f64::EPSILON {
        return None;
    }

    Some(((total_facts.saturating_sub(processed_facts)) as f64 / fps).ceil() as u64)
}

#[cfg(test)]
mod tests;
