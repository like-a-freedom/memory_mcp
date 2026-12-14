//! Shared vector generation for normal requests and recovery.
use super::{EmbeddingProvider, EmbeddingService, LogLevel, MemoryError, StdoutLogger};
use serde_json::json;
use std::sync::Arc;
use std::time::Instant;

/// Maximum input length accepted by embedding providers. Inputs longer than
/// this are truncated before being sent to the provider.
pub(super) const MAX_EMBEDDING_INPUT_CHARS: usize = 8_000;

pub(super) fn effective_embedding_input_bytes(input: &str) -> usize {
    input
        .char_indices()
        .nth(MAX_EMBEDDING_INPUT_CHARS)
        .map_or(input.len(), |(byte_index, _)| byte_index)
}

pub(super) fn effective_embedding_input(input: &str) -> String {
    input.chars().take(MAX_EMBEDDING_INPUT_CHARS).collect()
}
#[derive(Clone, Copy)]
pub(super) enum EmbeddingPurpose {
    Document,
    Query,
}

/// Apply the same input limit, provider checks and telemetry for live and recovery calls.
pub(super) async fn generate_with_provider(
    embedding_provider: &Arc<dyn EmbeddingProvider>,
    logger: &StdoutLogger,
    input: &str,
    purpose: EmbeddingPurpose,
) -> Result<Option<Vec<f64>>, MemoryError> {
    let effective_input: String = if input.len() > MAX_EMBEDDING_INPUT_CHARS {
        let truncated = effective_embedding_input(input);
        logger.log(
            crate::platform::log_event::log_event(
                "embedding.input_truncated",
                json!({
                    "original_chars": input.chars().count(),
                    "truncated_chars": truncated.chars().count(),
                    "limit": MAX_EMBEDDING_INPUT_CHARS,
                }),
                json!({}),
                None,
                None,
                None,
            ),
            LogLevel::Warn,
        );
        truncated
    } else {
        input.to_string()
    };

    let timer = Instant::now();
    let provider = embedding_provider.provider_name();
    let args = json!({
        "provider": provider,
        "input_chars": effective_input.chars().count(),
    });

    if !embedding_provider.is_enabled() {
        let mut result = crate::platform::log_event::build_embedding_log_result(0, None);
        if let Some(map) = result.as_object_mut() {
            map.insert("status".to_string(), json!("disabled"));
        }
        logger.log(
            crate::platform::log_event::log_event(
                "embedding.generate.skipped",
                args,
                result,
                None,
                None,
                Some(crate::platform::log_event::duration_ms(timer.elapsed())),
            ),
            LogLevel::Debug,
        );
        return Ok(None);
    }

    // The provider call is the one stage here that can be slow for reasons
    // outside this process — a model server, a network hop, a queue behind
    // someone else's inference. Everything above it is bookkeeping, so
    // this is the duration that separates "our code got slower" from
    // "the thing we call got slower".
    // Scoped to the call. Bound at function scope the guard would stay
    // alive through the logging below, so `embedding_provider` would
    // measure the call plus the bookkeeping that follows it — the exact
    // split between "the thing we call" and "our own code" that the stage
    // exists to provide.
    let embedded = {
        let _provider_stage =
            crate::shared::observability::StageTimer::new("extract", "embedding_provider");
        match purpose {
            EmbeddingPurpose::Document => embedding_provider.embed(&effective_input).await,
            EmbeddingPurpose::Query => embedding_provider.embed_query(&effective_input).await,
        }
    };
    match embedded {
        Ok(embedding) => {
            logger.log(
                crate::platform::log_event::log_event(
                    "embedding.generate.done",
                    args,
                    crate::platform::log_event::build_embedding_log_result(
                        1,
                        Some(embedding.len()),
                    ),
                    None,
                    None,
                    Some(crate::platform::log_event::duration_ms(timer.elapsed())),
                ),
                LogLevel::Debug,
            );
            Ok(Some(embedding))
        }
        Err(err) => {
            let mut result = crate::platform::log_event::build_embedding_log_result(0, None);
            if let Some(map) = result.as_object_mut() {
                map.insert("error_code".to_string(), json!(err.code()));
                map.insert("error".to_string(), json!(err.to_string()));
            }
            logger.log(
                crate::platform::log_event::log_event(
                    "embedding.generate.error",
                    args,
                    result,
                    None,
                    None,
                    Some(crate::platform::log_event::duration_ms(timer.elapsed())),
                ),
                err.log_level(),
            );
            Err(err)
        }
    }
}

/// Generation over one provider, for a caller that holds a provider rather
/// than a whole service.
///
/// Recovery is that caller: it is handed a provider that may differ from the
/// one the service was built with — a re-probed remote target, or a local
/// model that swapped in while the service was running. This wrapper exists so
/// that holding a provider is not the same as being allowed to skip the
/// generation contract.
///
/// It is a separate type from the [`EmbeddingService`] adapter because the two
/// carry different state, not because the contract differs. This one has a
/// provider and a logger; the service adapter has those plus a resolved
/// identity and two caches, none of which generation reads.
pub(crate) struct ProviderGeneration {
    provider: Arc<dyn EmbeddingProvider>,
    logger: StdoutLogger,
}

impl ProviderGeneration {
    pub(crate) fn new(provider: Arc<dyn EmbeddingProvider>, logger: StdoutLogger) -> Self {
        Self { provider, logger }
    }
}

/// The production adapter of [`crate::embedding::api::EmbeddingGeneration`],
/// and the reason the trait exists: a caller that generates through a port
/// cannot skip the input limit or the disabled check, because both live in
/// `generate_with_provider` and there is no other way in.
#[async_trait::async_trait]
impl crate::embedding::api::EmbeddingGeneration for EmbeddingService {
    async fn generate(
        &self,
        input: &str,
    ) -> Result<crate::embedding::api::GenerationOutcome, MemoryError> {
        Ok(to_generation_outcome(self.generate_embedding(input).await?))
    }
}

#[async_trait::async_trait]
impl crate::embedding::api::EmbeddingGeneration for ProviderGeneration {
    async fn generate(
        &self,
        input: &str,
    ) -> Result<crate::embedding::api::GenerationOutcome, MemoryError> {
        Ok(to_generation_outcome(
            generate_with_provider(
                &self.provider,
                &self.logger,
                input,
                EmbeddingPurpose::Document,
            )
            .await?,
        ))
    }
}

/// Say that "no vector" is a reason rather than an absence.
///
/// `generate_with_provider` returns `None` in exactly one case — the provider
/// is configured but disabled — and has no other way to decline. That is what
/// makes this mapping total rather than a guess: there is no second `None` for
/// a future change to fall through.
fn to_generation_outcome(generated: Option<Vec<f64>>) -> crate::embedding::api::GenerationOutcome {
    use crate::embedding::api::{GenerationOutcome, SkipReason};
    match generated {
        Some(vector) => GenerationOutcome::Generated(vector),
        None => GenerationOutcome::Skipped(SkipReason::ProviderDisabled),
    }
}
