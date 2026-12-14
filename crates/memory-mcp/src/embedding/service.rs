//! Embedding generation service — owns embedding provider access, query/fact
//! embedding caching, and the background embedding retry pipeline.
//!
//! Concentrates embedding concerns in one place.

use std::sync::Arc;

use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use crate::embedding::providers::EmbeddingProvider;
use crate::embedding::providers::task_runner::{BackgroundAdmissionError, BackgroundTaskRunner};
use crate::embedding::query_cache::QueryEmbeddingCacheState;
use crate::error::MemoryError;
use crate::logging::{LogLevel, StdoutLogger};
use crate::memory::context_cache::ContextCache;
use crate::platform::context_cache_key::InvalidateContextCache;
use crate::storage::{BoundDbClient, DbClient};

mod generation;
pub(crate) use generation::ProviderGeneration;
use generation::{
    EmbeddingPurpose, effective_embedding_input, effective_embedding_input_bytes,
    generate_with_provider,
};

const MAX_BACKGROUND_QUERY_INPUT_BYTES: usize = 65_536;
const MAX_RELEVANCE_CACHE_ENTRIES: usize = 1024;

#[derive(Default)]
struct RelevanceCache {
    scores: std::collections::HashMap<[u8; 32], f64>,
    insertion_order: std::collections::VecDeque<[u8; 32]>,
}

impl RelevanceCache {
    fn insert(&mut self, key: [u8; 32], value: f64) {
        if self.scores.contains_key(&key) {
            return;
        }
        if self.scores.len() == MAX_RELEVANCE_CACHE_ENTRIES
            && let Some(oldest) = self.insertion_order.pop_front()
        {
            self.scores.remove(&oldest);
        }
        self.scores.insert(key, value);
        self.insertion_order.push_back(key);
    }
}

fn relevance_key(signature: &str, query: &str, document: &str) -> [u8; 32] {
    let mut hash = Sha256::new();
    for part in [signature, query, document] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part.as_bytes());
    }
    hash.finalize().into()
}

/// Owns all embedding generation, caching, and background retry logic.
///
/// Held as a field on `MemoryService` and accessed by the `assemble_context`
/// pipeline, `FactService::add_fact`, `reembed`, and capability modules.
///
/// Background tasks receive a `self.clone()`: every field is `Clone` (plain
/// values, `Arc`, or `BoundDbClient`), so the clone freezes the same
/// at-spawn-time state the previous `EmbeddingBackgroundSnapshot` captured,
/// without duplicating the embedding policy methods (C4).
#[derive(Clone)]
pub(crate) struct EmbeddingService {
    db: BoundDbClient,
    logger: StdoutLogger,
    embedding_provider: Arc<dyn EmbeddingProvider>,
    embedding_similarity_threshold: f64,
    current_embedding_signature: Option<String>,
    current_embedding_model: Option<String>,
    current_embedding_dimension: Option<usize>,
    context_cache: ContextCache,
    query_embedding_cache: Arc<Mutex<QueryEmbeddingCacheState>>,
    task_runner: Arc<BackgroundTaskRunner>,
    relevance_cache: Arc<Mutex<RelevanceCache>>,
}

impl EmbeddingService {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        db_client: Arc<dyn DbClient>,
        namespace: impl Into<String>,
        logger: StdoutLogger,
        embedding_provider: Arc<dyn EmbeddingProvider>,
        embedding_similarity_threshold: f64,
        current_embedding_signature: Option<String>,
        current_embedding_model: Option<String>,
        current_embedding_dimension: Option<usize>,
        context_cache: ContextCache,
        query_embedding_cache: Arc<Mutex<QueryEmbeddingCacheState>>,
        task_runner: Arc<BackgroundTaskRunner>,
    ) -> Self {
        Self {
            db: BoundDbClient::new(db_client, namespace),
            logger,
            embedding_provider,
            embedding_similarity_threshold,
            current_embedding_signature,
            current_embedding_model,
            current_embedding_dimension,
            context_cache,
            query_embedding_cache,
            task_runner,
            relevance_cache: Arc::new(Mutex::new(RelevanceCache::default())),
        }
    }

    pub(crate) fn embedding_provider(&self) -> &Arc<dyn EmbeddingProvider> {
        &self.embedding_provider
    }

    pub(crate) async fn rerank(
        &self,
        query: &str,
        documents: &[String],
    ) -> Result<Option<Vec<f64>>, MemoryError> {
        let provider = &self.embedding_provider;
        let Some(signature) = provider.reranking_signature().map(str::to_owned) else {
            return provider.rerank(query, documents).await;
        };
        let keys = documents
            .iter()
            .map(|doc| relevance_key(&signature, query, doc))
            .collect::<Vec<_>>();
        let mut result = vec![None; documents.len()];
        let mut missing = Vec::new();
        let mut missing_positions = std::collections::HashMap::new();
        {
            let cache = self.relevance_cache.lock().await;
            for (index, key) in keys.iter().enumerate() {
                if let Some(value) = cache.scores.get(key) {
                    result[index] = Some(*value);
                } else if !missing_positions.contains_key(key) {
                    missing_positions.insert(*key, missing.len());
                    missing.push(documents[index].clone());
                }
            }
        }
        if !missing.is_empty() {
            let values = provider.rerank(query, &missing).await?.ok_or_else(|| {
                MemoryError::Validation("configured reranker returned no evidence".into())
            })?;
            if provider.reranking_signature() != Some(signature.as_str())
                || values.len() != missing.len()
                || values.iter().any(|score| !score.is_finite())
            {
                return Err(MemoryError::Validation(
                    "invalid reranking identity, cardinality or finite scores".into(),
                ));
            }
            let mut cache = self.relevance_cache.lock().await;
            for key in &keys {
                if let Some(position) = missing_positions.get(key) {
                    cache.insert(*key, values[*position]);
                }
            }
            for (index, key) in keys.iter().enumerate() {
                if let Some(position) = missing_positions.get(key) {
                    result[index] = Some(values[*position]);
                }
            }
        }
        let result = result
            .into_iter()
            .map(|value| {
                value.ok_or_else(|| MemoryError::Validation("missing relevance evidence".into()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some(result))
    }

    pub(crate) fn embedding_similarity_threshold(&self) -> f64 {
        self.embedding_similarity_threshold
    }

    pub(crate) fn current_embedding_signature(&self) -> Option<&str> {
        self.current_embedding_signature.as_deref()
    }

    pub(crate) fn current_embedding_model(&self) -> Option<&str> {
        self.current_embedding_model.as_deref()
    }

    pub(crate) fn current_embedding_dimension(&self) -> Option<usize> {
        self.current_embedding_dimension
    }

    pub(crate) fn should_defer_embedding_retry(&self, err: &MemoryError) -> bool {
        crate::embedding::runtime::is_transient_embedding_error(err)
            && crate::embedding::runtime::is_remote_embedding_provider(
                self.embedding_provider.provider_name(),
            )
    }

    pub(crate) async fn generate_embedding(
        &self,
        input: &str,
    ) -> Result<Option<Vec<f64>>, MemoryError> {
        generate_with_provider(
            &self.embedding_provider,
            &self.logger,
            input,
            EmbeddingPurpose::Document,
        )
        .await
    }

    pub(crate) async fn generate_query_embedding_with_background(
        &self,
        input: &str,
    ) -> Result<Option<Vec<f64>>, MemoryError> {
        if let Some(embedding) = self.cached_query_embedding(input).await {
            self.logger.log(
                std::collections::HashMap::from([
                    ("op".to_string(), json!("embedding.query_cache_hit")),
                    (
                        "provider".to_string(),
                        json!(self.embedding_provider.provider_name()),
                    ),
                    ("input_chars".to_string(), json!(input.chars().count())),
                ]),
                LogLevel::Debug,
            );
            return Ok(Some(embedding));
        }

        let task_key = self.background_query_task_key(input);
        if self.background_embedding_task_inflight(&task_key).await {
            self.logger.log(
                std::collections::HashMap::from([
                    ("op".to_string(), json!("embedding.query_deferred_inflight")),
                    (
                        "provider".to_string(),
                        json!(self.embedding_provider.provider_name()),
                    ),
                    ("input_chars".to_string(), json!(input.chars().count())),
                ]),
                LogLevel::Debug,
            );
            return Ok(None);
        }

        match generate_with_provider(
            &self.embedding_provider,
            &self.logger,
            input,
            EmbeddingPurpose::Query,
        )
        .await
        {
            Ok(Some(embedding)) => {
                self.store_query_embedding(input, embedding.clone()).await;
                Ok(Some(embedding))
            }
            Ok(None) => Ok(None),
            Err(err) if self.should_defer_embedding_retry(&err) => {
                self.enqueue_background_query_embedding(input).await;
                Ok(None)
            }
            Err(err) => Err(err),
        }
    }

    pub(crate) async fn cached_query_embedding(&self, input: &str) -> Option<Vec<f64>> {
        let cache_key = self.query_embedding_cache_key(input);
        let mut cache = self.query_embedding_cache.lock().await;
        cache.get(&cache_key, std::time::Instant::now())
    }

    /// Enqueues a background fact-embedding retry after a transient provider
    /// failure during fact creation. Self-terminating: bounded retry loop.
    pub(crate) async fn enqueue_background_fact_embedding(
        &self,
        namespace: String,
        fact_id: String,
        input: String,
    ) {
        let task_key = self.background_fact_task_key(&namespace, &fact_id);
        let provider_input_bytes = effective_embedding_input_bytes(&input);
        let retained_bytes = provider_input_bytes
            .checked_add(namespace.len())
            .and_then(|bytes| bytes.checked_add(fact_id.len()))
            .and_then(|bytes| bytes.checked_add(task_key.len()));
        let Some(retained_bytes) = retained_bytes else {
            self.log_background_refusal("fact", BackgroundAdmissionError::ByteCapacity);
            return;
        };
        let reservation = match self.task_runner.try_admit(&task_key, retained_bytes) {
            Ok(reservation) => reservation,
            Err(BackgroundAdmissionError::Duplicate) => {
                self.logger.log(
                    std::collections::HashMap::from([
                        ("op".to_string(), json!("embedding.background_deduped")),
                        ("kind".to_string(), json!("fact")),
                        ("namespace".to_string(), json!(namespace)),
                        ("fact_id".to_string(), json!(fact_id)),
                    ]),
                    LogLevel::Debug,
                );
                return;
            }
            Err(reason) => {
                self.log_background_refusal("fact", reason);
                return;
            }
        };
        let provider_input = effective_embedding_input(&input);

        self.logger.log(
            std::collections::HashMap::from([
                ("op".to_string(), json!("embedding.background_enqueued")),
                ("kind".to_string(), json!("fact")),
                ("namespace".to_string(), json!(namespace.clone())),
                ("fact_id".to_string(), json!(fact_id.clone())),
                ("input_bytes".to_string(), json!(input.len())),
                ("retained_bytes".to_string(), json!(retained_bytes)),
            ]),
            LogLevel::Debug,
        );

        let service = self.clone();
        if let Err(reason) = self
            .task_runner
            .spawn(reservation, async move {
                service
                    .run_background_fact_embedding_task(namespace, fact_id, provider_input)
                    .await;
            })
            .await
        {
            self.log_background_refusal("fact", reason);
        }
    }

    fn background_fact_task_key(&self, namespace: &str, fact_id: &str) -> String {
        let signature = self
            .current_embedding_signature
            .as_deref()
            .unwrap_or(self.embedding_provider.provider_name());
        format!("fact:{signature}:{namespace}:{fact_id}")
    }

    fn background_query_task_key(&self, input: &str) -> String {
        let signature = self
            .current_embedding_signature
            .as_deref()
            .unwrap_or(self.embedding_provider.provider_name());
        format!(
            "query:{signature}:{}",
            self.query_embedding_cache_key(input)
        )
    }

    fn query_embedding_cache_key(&self, input: &str) -> String {
        let signature = self
            .current_embedding_signature
            .as_deref()
            .unwrap_or(self.embedding_provider.provider_name());
        crate::shared::ids::hash_prefix(&format!(
            "{signature}|{}",
            crate::shared::search::normalize_text(input)
        ))
    }

    async fn store_query_embedding(&self, input: &str, embedding: Vec<f64>) {
        let cache_key = self.query_embedding_cache_key(input);
        self.store_query_embedding_by_key(cache_key, embedding)
            .await;
    }

    async fn store_query_embedding_by_key(&self, cache_key: String, embedding: Vec<f64>) {
        let mut cache = self.query_embedding_cache.lock().await;
        let _outcome = cache.insert(cache_key, embedding, std::time::Instant::now());
    }

    async fn background_embedding_task_inflight(&self, task_key: &str) -> bool {
        self.task_runner.is_inflight(task_key).await
    }

    async fn enqueue_background_query_embedding(&self, input: &str) {
        if input.len() > MAX_BACKGROUND_QUERY_INPUT_BYTES {
            self.log_background_refusal("query", BackgroundAdmissionError::Oversized);
            return;
        }

        let provider_input_bytes = effective_embedding_input_bytes(input);
        let cache_key = self.query_embedding_cache_key(input);
        let task_key = self.background_query_task_key(input);
        let retained_bytes = provider_input_bytes
            .checked_add(cache_key.len())
            .and_then(|bytes| bytes.checked_add(task_key.len()));
        let Some(retained_bytes) = retained_bytes else {
            self.log_background_refusal("query", BackgroundAdmissionError::ByteCapacity);
            return;
        };
        let reservation = match self.task_runner.try_admit(&task_key, retained_bytes) {
            Ok(reservation) => reservation,
            Err(reason) => {
                self.log_background_refusal("query", reason);
                return;
            }
        };
        let provider_input = effective_embedding_input(input);

        self.logger.log(
            std::collections::HashMap::from([
                ("op".to_string(), json!("embedding.background_enqueued")),
                ("kind".to_string(), json!("query")),
                ("input_bytes".to_string(), json!(input.len())),
                ("retained_bytes".to_string(), json!(retained_bytes)),
            ]),
            LogLevel::Debug,
        );

        let service = self.clone();
        if let Err(reason) = self
            .task_runner
            .spawn(reservation, async move {
                service
                    .run_background_query_embedding_task(provider_input, cache_key)
                    .await;
            })
            .await
        {
            self.log_background_refusal("query", reason);
        }
    }

    fn log_background_refusal(&self, kind: &str, reason: BackgroundAdmissionError) {
        self.logger.log(
            std::collections::HashMap::from([
                ("op".to_string(), json!("embedding.background_refused")),
                ("kind".to_string(), json!(kind)),
                ("reason".to_string(), json!(format!("{reason:?}"))),
            ]),
            LogLevel::Debug,
        );
    }

    // ─── Background task execution ──────────────────────────────────────
    //
    // These methods run inside spawned tasks on a cloned service instance.

    async fn run_background_fact_embedding_task(
        self,
        namespace: String,
        fact_id: String,
        input: String,
    ) {
        let outcome = self
            .run_background_fact_embedding_task_inner(&namespace, &fact_id, &input)
            .await;

        if let Err(err) = outcome {
            self.logger.log(
                std::collections::HashMap::from([
                    ("op".to_string(), json!("embedding.background_failed")),
                    ("kind".to_string(), json!("fact")),
                    ("namespace".to_string(), json!(namespace)),
                    ("fact_id".to_string(), json!(fact_id)),
                    ("error_code".to_string(), json!(err.code())),
                    ("error".to_string(), json!(err.to_string())),
                ]),
                err.log_level(),
            );
        }
    }

    async fn run_background_fact_embedding_task_inner(
        &self,
        namespace: &str,
        fact_id: &str,
        input: &str,
    ) -> Result<(), MemoryError> {
        for attempt in 1..=crate::embedding::runtime::DEFAULT_BACKGROUND_EMBEDDING_ATTEMPTS {
            match self.generate_embedding(input).await {
                Ok(Some(embedding)) => {
                    self.store_embedding_on_fact(fact_id, embedding).await?;
                    self.logger.log(
                        std::collections::HashMap::from([
                            ("op".to_string(), json!("embedding.background_succeeded")),
                            ("kind".to_string(), json!("fact")),
                            ("namespace".to_string(), json!(namespace)),
                            ("fact_id".to_string(), json!(fact_id)),
                            ("attempt".to_string(), json!(attempt)),
                        ]),
                        LogLevel::Debug,
                    );
                    return Ok(());
                }
                Ok(None) => return Ok(()),
                Err(err)
                    if self.should_defer_embedding_retry(&err)
                        && attempt
                            < crate::embedding::runtime::DEFAULT_BACKGROUND_EMBEDDING_ATTEMPTS =>
                {
                    let delay =
                        crate::embedding::runtime::background_embedding_retry_delay(attempt);
                    self.logger.log(
                        std::collections::HashMap::from([
                            ("op".to_string(), json!("embedding.background_retry")),
                            ("kind".to_string(), json!("fact")),
                            ("namespace".to_string(), json!(namespace)),
                            ("fact_id".to_string(), json!(fact_id)),
                            ("attempt".to_string(), json!(attempt)),
                            ("delay_ms".to_string(), json!(delay.as_millis() as u64)),
                            ("error_code".to_string(), json!(err.code())),
                            ("error".to_string(), json!(err.to_string())),
                        ]),
                        LogLevel::Warn,
                    );
                    tokio::time::sleep(delay).await;
                }
                Err(err) => return Err(err),
            }
        }

        Ok(())
    }

    async fn run_background_query_embedding_task(self, input: String, cache_key: String) {
        let outcome = self
            .run_background_query_embedding_task_inner(&input, cache_key)
            .await;

        if let Err(err) = outcome {
            self.logger.log(
                std::collections::HashMap::from([
                    ("op".to_string(), json!("embedding.background_failed")),
                    ("kind".to_string(), json!("query")),
                    ("input_bytes".to_string(), json!(input.len())),
                    ("error_code".to_string(), json!(err.code())),
                    ("error".to_string(), json!(err.to_string())),
                ]),
                err.log_level(),
            );
        }
    }

    async fn run_background_query_embedding_task_inner(
        &self,
        input: &str,
        cache_key: String,
    ) -> Result<(), MemoryError> {
        for attempt in 1..=crate::embedding::runtime::DEFAULT_BACKGROUND_EMBEDDING_ATTEMPTS {
            match generate_with_provider(
                &self.embedding_provider,
                &self.logger,
                input,
                EmbeddingPurpose::Query,
            )
            .await
            {
                Ok(Some(embedding)) => {
                    self.store_query_embedding_by_key(cache_key, embedding)
                        .await;
                    self.logger.log(
                        std::collections::HashMap::from([
                            ("op".to_string(), json!("embedding.background_succeeded")),
                            ("kind".to_string(), json!("query")),
                            ("input_chars".to_string(), json!(input.chars().count())),
                            ("attempt".to_string(), json!(attempt)),
                        ]),
                        LogLevel::Debug,
                    );
                    return Ok(());
                }
                Ok(None) => return Ok(()),
                Err(err)
                    if self.should_defer_embedding_retry(&err)
                        && attempt
                            < crate::embedding::runtime::DEFAULT_BACKGROUND_EMBEDDING_ATTEMPTS =>
                {
                    let delay =
                        crate::embedding::runtime::background_embedding_retry_delay(attempt);
                    self.logger.log(
                        std::collections::HashMap::from([
                            ("op".to_string(), json!("embedding.background_retry")),
                            ("kind".to_string(), json!("query")),
                            ("input_chars".to_string(), json!(input.chars().count())),
                            ("attempt".to_string(), json!(attempt)),
                            ("delay_ms".to_string(), json!(delay.as_millis() as u64)),
                            ("error_code".to_string(), json!(err.code())),
                            ("error".to_string(), json!(err.to_string())),
                        ]),
                        LogLevel::Warn,
                    );
                    tokio::time::sleep(delay).await;
                }
                Err(err) => return Err(err),
            }
        }

        Ok(())
    }

    /// Write a vector this service already generated.
    ///
    /// The one place that writes without going through `generate_and_update`,
    /// and the reason is the retry loop: `run_background_fact_embedding_task`
    /// regenerates on every attempt, so the vector is the thing being retried
    /// and cannot be generated once and reused. Collapsing the two would
    /// remove the ability to retry generation at all.
    ///
    /// The generation contract still holds — the vector came from
    /// `generate_embedding`, so the input limit and the enabled check applied
    /// when it was made. What this skips is only the *naming* of the policy in
    /// one place, and the policy is named on line below.
    async fn store_embedding_on_fact(
        &self,
        fact_id: &str,
        embedding: Vec<f64>,
    ) -> Result<(), MemoryError> {
        let Some(identity) = self.current_vector_identity() else {
            return Err(MemoryError::Validation(
                "no resolved embedding target for background embedding".into(),
            ));
        };
        let adapter = crate::embedding::infra::FactVectorAdapter::new(
            self.db.db.clone(),
            self.db.namespace(),
        );
        crate::embedding::api::update_canonical_vector(
            &adapter,
            fact_id,
            embedding,
            &identity,
            chrono::Utc::now(),
            // The retry only ever skipped a fact whose stored
            // signature already matched the runtime, so a stale
            // vector is replaced rather than preserved.
            crate::embedding::api::VectorWritePolicy::ReplaceStale,
        )
        .await?;
        self.context_cache.invalidate_context_cache().await;
        Ok(())
    }

    /// Resolved target identity for a vector produced by the
    /// current provider, or `None` when the runtime has not
    /// resolved one.
    fn current_vector_identity(&self) -> Option<crate::embedding::api::VectorIdentity> {
        Some(crate::embedding::api::VectorIdentity {
            provider: self.embedding_provider.provider_name().to_owned(),
            model: self.current_embedding_model.clone(),
            dimension: self.current_embedding_dimension?,
            signature: self.current_embedding_signature.clone()?,
        })
    }
}

#[cfg(test)]
mod tests;
