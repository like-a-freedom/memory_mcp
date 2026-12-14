use super::{
    BatchOutcome, CancellationToken, LogLevel, MemoryError, MemoryService, NamespaceBatchState,
    REEMBED_JOB_ID, ReembedOptions, ReembedOutcome, ReembedPass, ReembedProgressReporter,
    facts_per_second, json_string, update_pass_namespace_progress,
};
use serde_json::{Value, json};

impl MemoryService {
    /// Processes a single fetched batch: applies the `--retry-failed` filter,
    /// rewrites each fact's embedding, advances the resume cursor, and persists
    /// progress after every fact.
    ///
    /// Returns [`BatchOutcome::Continue`] to keep processing, or a short-circuit
    /// outcome when the pass must stop (cancellation or failure quota).
    // Clippy: 7 args are cohesive parts of one batch-processing step (work,
    // options, reporters, and the shared pass/namespace state). Splitting into
    // a struct would add noise without clarity.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn process_reembed_batch(
        &self,
        namespace: &str,
        batch: Vec<Value>,
        options: &ReembedOptions,
        progress: &dyn ReembedProgressReporter,
        cancel_token: &CancellationToken,
        pass: &mut ReembedPass,
        ns_state: &mut NamespaceBatchState,
    ) -> Result<BatchOutcome, MemoryError> {
        let embedding_state = self.embedding_runtime_snapshot();
        // In --retry-failed mode, filter batch to only failed fact IDs.
        let batch = filter_retry_batch(batch, options, pass);

        if batch.is_empty() {
            // No retryable facts in this batch — continue to next batch.
            return Ok(BatchOutcome::Continue);
        }

        for fact in batch {
            // Check for cancellation (Ctrl+C) before processing each fact.
            if cancel_token.is_cancelled() {
                self.persist_interrupted(progress, pass).await?;
                return Ok(BatchOutcome::Interrupted);
            }

            let fact_id = fact
                .get("fact_id")
                .and_then(json_string)
                .ok_or_else(|| MemoryError::Validation("missing fact_id".to_string()))?
                .to_string();

            self.logger.log(
                std::collections::HashMap::from([
                    ("op".to_string(), json!("reembed.fact_rewrite_started")),
                    ("namespace".to_string(), json!(namespace)),
                    ("fact_id".to_string(), json!(fact_id.clone())),
                ]),
                LogLevel::Debug,
            );

            match self
                .rewrite_fact_embedding(fact, &pass.target_signature, pass.target_dimension)
                .await
            {
                Ok(updated_fact_id) => {
                    self.handle_rewrite_success(namespace, &updated_fact_id, pass, ns_state)
                        .await?;
                }
                Err(err) => {
                    // Continue-on-error: record the failure and proceed.
                    self.handle_rewrite_failure(namespace, &fact_id, &err, pass, ns_state)
                        .await?;

                    // Check quota: if failures exceed the limit, abort.
                    let max_failures = options.effective_max_failures(pass.summary.total_facts);
                    if max_failures == 0 || pass.summary.failed_facts > max_failures {
                        self.write_embedding_state(namespace, "failed", None, Some(REEMBED_JOB_ID))
                            .await?;
                        let error_message = format!(
                            "reembed exceeded max_failures ({max_failures}) after fact {fact_id}: {err}"
                        );
                        self.persist_pass_job(
                            pass,
                            "failed",
                            Some(namespace),
                            Some(&chrono::Utc::now().to_rfc3339()),
                            Some(&error_message),
                        )
                        .await?;
                        self.logger.log(
                            std::collections::HashMap::from([
                                ("op".to_string(), json!("reembed.job_failed")),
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
                                    json!(embedding_state.provider.provider_name()),
                                ),
                                ("model".to_string(), json!(embedding_state.model.clone())),
                                ("target_dimension".to_string(), json!(pass.target_dimension)),
                                (
                                    "target_signature".to_string(),
                                    json!(pass.target_signature.clone()),
                                ),
                                ("resumed".to_string(), json!(pass.resumed)),
                            ]),
                            LogLevel::Error,
                        );
                        progress.on_job_completed(
                            &ReembedOutcome::Failed,
                            &pass.summary,
                            pass.started_at.elapsed(),
                        );
                        return Ok(BatchOutcome::Failed);
                    }
                }
            }

            progress.on_fact_processed(namespace, &pass.summary, pass.started_at.elapsed());
        }

        self.log_reembed_progress(namespace, &pass.summary, pass.started_at.elapsed());
        Ok(BatchOutcome::Continue)
    }

    /// Success arm of one fact rewrite: bump counters, advance the resume
    /// cursor, persist progress, and log `reembed.cursor_advanced`.
    async fn handle_rewrite_success(
        &self,
        namespace: &str,
        updated_fact_id: &str,
        pass: &mut ReembedPass,
        ns_state: &mut NamespaceBatchState,
    ) -> Result<(), MemoryError> {
        pass.summary.processed_facts += 1;
        pass.summary.succeeded_facts += 1;
        ns_state.record_success(updated_fact_id);
        update_pass_namespace_progress(pass, namespace, "running", ns_state);
        self.persist_pass_job(pass, "running", Some(namespace), None, None)
            .await?;
        self.logger.log(
            std::collections::HashMap::from([
                ("op".to_string(), json!("reembed.cursor_advanced")),
                ("namespace".to_string(), json!(namespace)),
                (
                    "last_completed_fact_id".to_string(),
                    json!(ns_state.last_completed_fact_id.clone()),
                ),
            ]),
            LogLevel::Debug,
        );
        Ok(())
    }

    /// Failure arm of one fact rewrite: record the failure and persist
    /// progress as `running` (the quota abort is the caller's concern).
    ///
    /// Do NOT advance `last_completed_fact_id` past the failed fact — the
    /// cursor must point at the last *succeeded* fact so a resume retries
    /// the failed one. Advancing here would skip it on the next run (the
    /// query uses `fact_id > cursor`).
    async fn handle_rewrite_failure(
        &self,
        namespace: &str,
        fact_id: &str,
        err: &MemoryError,
        pass: &mut ReembedPass,
        ns_state: &mut NamespaceBatchState,
    ) -> Result<(), MemoryError> {
        pass.summary.processed_facts += 1;
        pass.summary.failed_facts += 1;
        ns_state.record_failure(fact_id);
        pass.summary.failed_fact_ids.push(fact_id.to_string());
        update_pass_namespace_progress(pass, namespace, "running", ns_state);
        self.persist_pass_job(pass, "running", Some(namespace), None, None)
            .await?;
        self.logger.log(
            std::collections::HashMap::from([
                ("op".to_string(), json!("reembed.fact_failed")),
                ("namespace".to_string(), json!(namespace)),
                ("fact_id".to_string(), json!(fact_id)),
                ("error".to_string(), json!(err.to_string())),
            ]),
            err.log_level(),
        );
        Ok(())
    }

    async fn rewrite_fact_embedding(
        &self,
        fact: Value,
        target_signature: &str,
        target_dimension: usize,
    ) -> Result<String, MemoryError> {
        let embedding_state = self.embedding_runtime_snapshot();
        let fact_id = fact
            .get("fact_id")
            .and_then(json_string)
            .ok_or_else(|| MemoryError::Validation("missing fact_id".to_string()))?
            .to_string();
        let fact_type = fact
            .get("fact_type")
            .and_then(json_string)
            .ok_or_else(|| MemoryError::Validation("missing fact_type".to_string()))?;
        let content = fact
            .get("content")
            .and_then(json_string)
            .ok_or_else(|| MemoryError::Validation("missing content".to_string()))?;
        let quote = fact
            .get("quote")
            .and_then(json_string)
            .ok_or_else(|| MemoryError::Validation("missing quote".to_string()))?;

        let embedding_input =
            crate::knowledge::fact_service::FactService::build_fact_embedding_input(
                fact_type, content, quote,
            );
        let port = crate::embedding::infra::FactVectorAdapter::new(
            self.db_client.clone(),
            self.active_namespace.clone(),
        );
        // Generate and write as one call. Before this, the two were separate
        // and the caller had to hold the vector in between — which is what let
        // a future edit generate a vector and then write it under a different
        // policy, or skip the write. A disabled provider is still refused here,
        // because re-embedding with nothing to re-embed from is a caller
        // error rather than a state to tolerate: the operator asked for a
        // re-embed and there is no provider to do it with.
        let applied = crate::embedding::api::generate_and_update(
            &self.embedding_service(),
            &port,
            &fact_id,
            &embedding_input,
            &crate::embedding::api::VectorIdentity {
                provider: embedding_state.provider.provider_name().to_owned(),
                model: embedding_state.model.clone(),
                dimension: target_dimension,
                signature: target_signature.to_owned(),
            },
            crate::shared::temporal::now,
            // Re-embedding exists to replace a stale signature,
            // so a mismatched vector is overwritten; a fact that
            // is already current is left alone.
            crate::embedding::api::VectorWritePolicy::ReplaceStale,
        )
        .await?;
        match applied {
            crate::embedding::api::VectorApplication::Skipped(reason) => {
                Err(MemoryError::Validation(format!(
                    "reembed requires an enabled embedding provider, got: {reason:?}"
                )))
            }
            _ => Ok(fact_id),
        }
    }
}

/// In `--retry-failed` mode, keep only facts whose IDs are in the retry set.
fn filter_retry_batch(
    batch: Vec<Value>,
    options: &ReembedOptions,
    pass: &ReembedPass,
) -> Vec<Value> {
    if options.retry_failed {
        batch
            .into_iter()
            .filter(|fact| {
                fact.get("fact_id")
                    .and_then(json_string)
                    .is_some_and(|id| pass.retry_failed_ids.contains(id))
            })
            .collect()
    } else {
        batch
    }
}
