//! Fact re-embedding: rewrites every fact's embedding when the provider
//! signature or dimension changes, with batched processing, resume support,
//! and per-namespace progress tracking.
//!
//! Each pass scans stale signatures again so an earlier failure cannot be
//! skipped by a later successful rewrite. Checkpoints retain job progress.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::reembed_options::{ReembedOptions, ReembedOutcome};
use super::state_store::EmbeddingStateStatus;
use crate::MemoryError;
use crate::logging::LogLevel;
use crate::storage::value_helpers::{json_i64, json_string};

mod batch;
mod checkpoint;
use super::api::ReembedProgressReporter;
use checkpoint::{
    existing_failed_fact_ids, existing_namespace_counters, update_pass_namespace_progress,
};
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

/// A pass is bound to the same generator and model metadata throughout,
/// even if background recovery replaces the process runtime.
pub(crate) struct ReembedJob<'a> {
    pub(crate) store: super::reembed_store::ReembedStoreClient,
    pub(crate) states: super::state_store::EmbeddingStateStoreClient,
    pub(crate) generator: &'a dyn super::api::EmbeddingGeneration,
    pub(crate) vectors: &'a dyn super::api::CanonicalVectorPort,
    pub(crate) target: super::runtime::EmbeddingRuntimeState,
    pub(crate) logger: &'a crate::logging::StdoutLogger,
}

impl ReembedJob<'_> {
    pub(crate) async fn run(
        &self,
        options: &ReembedOptions,
        progress: &dyn ReembedProgressReporter,
        cancel_token: &CancellationToken,
    ) -> Result<(ReembedSummary, ReembedOutcome), MemoryError> {
        let owner = self.store.acquire().await?;
        // Preparation is read-only; failures here cannot leave DDL in flight.
        let pass = match self.prepare_reembed_pass(options).await {
            Ok(pass) => pass,
            Err(error) => {
                self.store.release(&owner).await?;
                return Err(error);
            }
        };
        let result = self
            .reembed_all_facts_locked(options, progress, cancel_token, pass)
            .await;
        if result.is_ok() {
            self.store.release(&owner).await?;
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
        self.write_embedding_state(EmbeddingStateStatus::Rebuilding, None)
            .await?;

        // Nothing to do: all embeddings match and no failed facts to retry.
        if pass.summary.total_facts == 0 {
            if self
                .store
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
        let embedding_state = &self.target;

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
        self.remove_embedding_index(self.store.namespace()).await?;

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
        let embedding_state = &self.target;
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
        let existing_job = self.store.load_record(REEMBED_JOB_ID).await?;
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
        let active_namespace = self.store.namespace();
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
                total_facts: self
                    .store
                    .count_facts_needing_reembed(&target_signature)
                    .await?,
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
        let namespace = self.store.namespace();
        let mut ns_state = NamespaceBatchState::default();
        (ns_state.processed, ns_state.succeeded, ns_state.failed) =
            existing_namespace_counters(&pass.namespace_progress, namespace);
        // Re-scan stale signatures on every pass: a successful fact after a
        // failure may have advanced the durable cursor beyond the failure.
        let mut scan_cursor: Option<String> = None;

        self.write_embedding_state(EmbeddingStateStatus::Rebuilding, None)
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
                .store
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
                .process_reembed_batch(batch, options, progress, cancel_token, pass, &mut ns_state)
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
        let namespace = self.store.namespace();
        if pass.summary.failed_facts != 0
            || self
                .store
                .count_facts_needing_reembed(&pass.target_signature)
                .await?
                != 0
        {
            self.write_embedding_state(EmbeddingStateStatus::Failed, None)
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
        self.write_embedding_state(EmbeddingStateStatus::Ready, Some(&pass.target_signature))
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
                    json!(self.target.provider.provider_name()),
                ),
                ("model".to_string(), json!(self.target.model.clone())),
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
