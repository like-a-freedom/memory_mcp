//! GLiNER-based NER extractor using Candle inference.
//!
//! This module provides zero-shot NER extraction with local GLiNER weights.

use std::{collections::HashMap, path::Path, sync::Arc, sync::LazyLock, time::Duration};

use async_trait::async_trait;
use candle_core::{Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::debertav2::{Config, DTYPE, DebertaV2Model};
use tokenizers::{AddedToken, Encoding, Tokenizer};

use crate::models::EntityCandidate;

use super::lfm2_gliner::decode::{ScoredEntity, apply_nms};
use super::{EntityExtractor, ExtractorFingerprint, MemoryError};

mod batching;
mod scoring;

mod configuration;
mod layers;
use configuration::{GlinerRuntimeConfig, parse_gliner_runtime_config};
use layers::{BiLstmLayer, FeedForwardProjection, SpanRepresentationLayer, TokenProjectionLayer};

const ENT_TOKEN_CANDIDATES: &[&str] = &["<<ENT>>", "[ENT]", "<<SEP>>", "@"];
// These ids are part of the classic `urchade/gliner_multi-v2.1` checkpoint
// contract. The companion tokenizer omits the added tokens, so they must be
// restored in this exact order before model inference starts.
const CLASSIC_GLINER_MARKER_TOKENS: &[(&str, u32)] = &[
    ("[FLERT]", 250_102),
    ("<<ENT>>", 250_103),
    ("<<SEP>>", 250_104),
];
const SEP_TOKEN: &str = "<<SEP>>";
const DEFAULT_MAX_SPAN_WIDTH: usize = 12;
const DEFAULT_MAX_SEQ_LEN: usize = 384;
const BACKBONE_PREFIX: &str = "token_rep_layer.bert_layer.model";

static WHITESPACE_WORD_SPLITTER: LazyLock<Result<regex::Regex, regex::Error>> =
    LazyLock::new(|| regex::Regex::new(r"\w+(?:[-_]\w+)*|\S"));

/// Splits `text` into whitespace/punctuation-delimited words with byte offsets.
/// Pure utility over `WHITESPACE_WORD_SPLITTER`; lives at module scope (not on
/// `LoadedGliner`) because it has no model state. Called from
/// `LoadedGliner::extract_inner_with_labels` and from `batching::tests` via
/// the absolute path (descendant re-entry allows the private item).
fn split_text_words(text: &str) -> Vec<(String, (usize, usize))> {
    let Ok(splitter) = WHITESPACE_WORD_SPLITTER.as_ref() else {
        return Vec::new();
    };
    splitter
        .find_iter(text)
        .map(|mat| (mat.as_str().to_string(), (mat.start(), mat.end())))
        .collect()
}

fn validate_smoke_probe(
    result: Result<Vec<EntityCandidate>, MemoryError>,
) -> Result<(), MemoryError> {
    result.map(|_| ())
}

fn prepare_classic_gliner_tokenizer(tokenizer: Tokenizer) -> Result<Tokenizer, MemoryError> {
    prepare_tokenizer_with_marker_tokens(tokenizer, CLASSIC_GLINER_MARKER_TOKENS)
}

fn prepare_tokenizer_with_marker_tokens(
    mut tokenizer: Tokenizer,
    marker_tokens: &[(&str, u32)],
) -> Result<Tokenizer, MemoryError> {
    let missing_tokens = marker_tokens
        .iter()
        .filter(|(token, _)| tokenizer.token_to_id(token).is_none())
        .map(|(token, _)| AddedToken::from(*token, false).normalized(true))
        .collect::<Vec<_>>();

    if !missing_tokens.is_empty() {
        tokenizer.add_tokens(missing_tokens).map_err(|err| {
            MemoryError::Storage(format!("failed to add GLiNER marker tokens: {err}"))
        })?;
    }

    for &(token, expected_id) in marker_tokens {
        let token_id = tokenizer.token_to_id(token).ok_or_else(|| {
            MemoryError::Storage(format!(
                "GLiNER tokenizer missing required marker token `{token}`"
            ))
        })?;
        if token_id != expected_id {
            return Err(MemoryError::Storage(format!(
                "GLiNER marker token `{token}` has id {token_id}, expected {expected_id}"
            )));
        }

        let encoding = tokenizer
            .encode(vec![token.to_string()], false)
            .map_err(|err| {
                MemoryError::Storage(format!(
                    "GLiNER marker token `{token}` cannot be encoded: {err}"
                ))
            })?;
        if encoding.get_ids() != [token_id] {
            return Err(MemoryError::Storage(format!(
                "GLiNER marker token `{token}` does not round-trip to id {token_id}: {:?}",
                encoding.get_ids()
            )));
        }
    }

    Ok(tokenizer)
}

/// A fully loaded GLiNER model with all inference state.
pub struct LoadedGliner {
    model: DebertaV2Model,
    tokenizer: Tokenizer,
    device: Device,
    labels: Vec<String>,
    threshold: f64,
    max_span_width: usize,
    max_seq_len: usize,
    ent_token_id: u32,
    token_projection: TokenProjectionLayer,
    rnn: BiLstmLayer,
    span_rep_layer: SpanRepresentationLayer,
    prompt_rep_layer: FeedForwardProjection,
    logger: crate::logging::StdoutLogger,
    batch_size: usize,
    max_batch_tokens: usize,
}

/// A stateless recipe that can rebuild a `LoadedGliner` from disk.
struct GlinerLoader {
    model_dir: std::path::PathBuf,
    labels: Vec<String>,
    threshold: f64,
    batch_size: usize,
    max_batch_tokens: usize,
    // Kept for the recipe record; consumed by `new_with_runtime` before `load`
    // is callable (validation + gate sizing happen there).
    #[allow(dead_code)]
    max_concurrency: usize,
    device_kind: crate::config::GlinerDeviceKind,
    logger: crate::logging::StdoutLogger,
}

/// Thin outer type implementing `EntityExtractor`. Owns the loader recipe and
/// the lazily-constructed model. `inference_gate` stays on the outer type so
/// concurrent extracts share one permit pool across reloads. The provenance
/// fields capture the prepared-checkpoint identity for the fingerprint.
pub struct GlinerEntityExtractor {
    loader: Arc<GlinerLoader>,
    model: crate::platform::model_runtime::LoadedModel<LoadedGliner>,
    inference_gate: crate::platform::model_runtime::InferenceGate,
    repository: Option<String>,
    revision: Option<String>,
    artifact_identity: Option<String>,
    revision_status: Option<crate::embedding::model_artifacts::RevisionStatus>,
    validation_status: Option<crate::embedding::model_artifacts::ValidationStatus>,
    effective_device: Option<String>,
}

fn gliner_ffn_hidden_size(hidden_size: usize) -> usize {
    hidden_size.saturating_mul(4)
}

fn log_selected_device(logger: &crate::logging::StdoutLogger, requested: &str, selected: &str) {
    logger.log(
        crate::platform::log_event::log_event(
            "ner.device.selected",
            serde_json::json!({"requested": requested}),
            serde_json::json!({"selected": selected}),
            None,
            None,
            None,
        ),
        crate::logging::LogLevel::Info,
    );
}

fn device_string(device: &Device) -> String {
    if device.is_metal() {
        "metal".to_string()
    } else {
        "cpu".to_string()
    }
}

fn select_device(
    kind: crate::config::GlinerDeviceKind,
    logger: &crate::logging::StdoutLogger,
) -> Result<Device, MemoryError> {
    match kind {
        crate::config::GlinerDeviceKind::Cpu => {
            log_selected_device(logger, "cpu", "cpu");
            Ok(Device::Cpu)
        }
        crate::config::GlinerDeviceKind::Metal => {
            #[cfg(feature = "metal")]
            {
                Device::new_metal(0)
                    .inspect(|_| log_selected_device(logger, "metal", "metal"))
                    .map_err(|err| {
                        MemoryError::ConfigInvalid(format!(
                            "failed to initialize Metal NER device: {err}"
                        ))
                    })
            }
            #[cfg(not(feature = "metal"))]
            {
                Err(MemoryError::ConfigInvalid(
                    "GLINER_DEVICE=metal requires building with --features metal".to_string(),
                ))
            }
        }
        crate::config::GlinerDeviceKind::Auto => {
            #[cfg(feature = "metal")]
            {
                match Device::new_metal(0) {
                    Ok(device) => {
                        log_selected_device(logger, "auto", "metal");
                        Ok(device)
                    }
                    Err(error) => {
                        logger.log(
                            crate::platform::log_event::log_event(
                                "ner.device.fallback",
                                serde_json::json!({"requested": "metal", "error": error.to_string()}),
                                serde_json::json!({"selected": "cpu"}),
                                None,
                                None,
                                None,
                            ),
                            crate::logging::LogLevel::Warn,
                        );
                        log_selected_device(logger, "auto", "cpu");
                        Ok(Device::Cpu)
                    }
                }
            }
            #[cfg(not(feature = "metal"))]
            {
                log_selected_device(logger, "auto", "cpu");
                Ok(Device::Cpu)
            }
        }
    }
}

impl GlinerEntityExtractor {
    /// Constructs a classic GLiNER extractor from a prepared checkpoint.
    pub(crate) fn new_with_checkpoint(
        checkpoint: &crate::embedding::model_artifacts::PreparedCheckpoint,
        native: &crate::config::NativeGlinerConfig,
        logger: crate::logging::StdoutLogger,
    ) -> Result<Self, MemoryError> {
        // Resolve the device once at construction so the fingerprint reports
        // the actually selected backend (same policy as the VAGO backend).
        let device = select_device(native.device, &logger)?;
        let effective_device = device_string(&device);
        let mut extractor = Self::new_with_runtime(
            &checkpoint.root,
            native.model.labels.clone(),
            native
                .model
                .threshold
                .unwrap_or(crate::config::DEFAULT_NER_THRESHOLD),
            native.batch_size,
            native.max_batch_tokens,
            native.model.max_concurrency,
            native.device,
            native.model.idle_unload_secs,
            logger,
        )?;
        extractor.repository = Some(checkpoint.repository.clone());
        extractor.revision = Some(checkpoint.revision.clone());
        extractor.artifact_identity = Some(checkpoint.artifact_identity.clone());
        extractor.revision_status = Some(checkpoint.revision_status);
        extractor.validation_status = Some(checkpoint.validation_status);
        extractor.effective_device = Some(effective_device);
        Ok(extractor)
    }

    /// Constructs the model, runs a fixed smoke inference, and installs the
    /// validated instance so the first real extraction reuses it.
    async fn probe_and_install(&self) -> Result<(), MemoryError> {
        let loader = Arc::clone(&self.loader);
        let loaded = self
            .model
            .get_or_load(move || Ok(Arc::new(loader.load()?)))
            .await?;
        // Fixed smoke probe over a short English/Russian mixed sentence; any
        // entity output is sufficient — the goal is architecture validation.
        // Inference errors must prevent activation so the artifact store can
        // record the revision as incompatible and select a known-good fallback.
        validate_smoke_probe(loaded.extract_inner("Alice Smith from Acme Corp"))?;
        self.model.install_loaded(loaded).await;
        Ok(())
    }

    pub fn new(model_dir: &Path, labels: Vec<String>, threshold: f64) -> Result<Self, MemoryError> {
        Self::new_with_logger(
            model_dir,
            labels,
            threshold,
            crate::logging::StdoutLogger::new("warn"),
        )
    }

    pub(crate) fn new_with_logger(
        model_dir: &Path,
        labels: Vec<String>,
        threshold: f64,
        logger: crate::logging::StdoutLogger,
    ) -> Result<Self, MemoryError> {
        Self::new_with_runtime(
            model_dir,
            labels,
            threshold,
            crate::config::DEFAULT_GLINER_BATCH_SIZE,
            crate::config::DEFAULT_GLINER_MAX_BATCH_TOKENS,
            crate::config::DEFAULT_NER_MAX_CONCURRENCY,
            crate::config::GlinerDeviceKind::Cpu,
            crate::config::DEFAULT_NER_IDLE_UNLOAD_SECS,
            logger,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new_with_runtime(
        model_dir: &Path,
        labels: Vec<String>,
        threshold: f64,
        batch_size: usize,
        max_batch_tokens: usize,
        max_concurrency: usize,
        device_kind: crate::config::GlinerDeviceKind,
        idle_unload_secs: u64,
        logger: crate::logging::StdoutLogger,
    ) -> Result<Self, MemoryError> {
        if batch_size == 0 || max_batch_tokens == 0 {
            return Err(MemoryError::ConfigInvalid(
                "NER batch limits must be greater than zero".to_string(),
            ));
        }
        if max_concurrency == 0 {
            return Err(MemoryError::ConfigInvalid(
                "NER_MAX_CONCURRENCY must be greater than zero".to_string(),
            ));
        }
        let idle_unload = (idle_unload_secs > 0).then(|| Duration::from_secs(idle_unload_secs));
        let loader = Arc::new(GlinerLoader {
            model_dir: model_dir.to_path_buf(),
            labels,
            threshold,
            batch_size,
            max_batch_tokens,
            max_concurrency,
            device_kind,
            logger: logger.clone(),
        });
        Ok(Self {
            loader,
            model: crate::platform::model_runtime::LoadedModel::new(idle_unload),
            inference_gate: crate::platform::model_runtime::InferenceGate::new(max_concurrency),
            repository: None,
            revision: None,
            artifact_identity: None,
            revision_status: None,
            validation_status: None,
            effective_device: None,
        })
    }

    async fn ensure_loaded(&self) -> Result<Arc<LoadedGliner>, MemoryError> {
        let loader = Arc::clone(&self.loader);
        self.model
            .get_or_load(move || Ok(Arc::new(loader.load()?)))
            .await
    }

    async fn acquire_inference_permit(
        &self,
    ) -> Result<tokio::sync::OwnedSemaphorePermit, MemoryError> {
        let (permit, queue_wait) = self
            .inference_gate
            .acquire()
            .await
            .map_err(|_| MemoryError::Storage("GLiNER inference gate closed".to_string()))?;
        self.loader.logger.log(
            crate::platform::log_event::log_event(
                "ner.gliner.queue.done",
                serde_json::json!({}),
                serde_json::json!({
                    "available_permits": self.inference_gate.available_permits()
                }),
                None,
                None,
                Some(crate::platform::log_event::duration_ms(queue_wait)),
            ),
            crate::logging::LogLevel::Debug,
        );
        Ok(permit)
    }
}

impl GlinerLoader {
    fn load(&self) -> Result<LoadedGliner, MemoryError> {
        let model_dir = &self.model_dir;
        let labels = self.labels.clone();
        let threshold = self.threshold;
        let batch_size = self.batch_size;
        let max_batch_tokens = self.max_batch_tokens;
        let device_kind = self.device_kind;
        let logger = self.logger.clone();
        let tokenizer_path = model_dir.join("tokenizer.json");
        let config_path = if model_dir.join("gliner_config.json").exists() {
            model_dir.join("gliner_config.json")
        } else {
            model_dir.join("config.json")
        };

        let tokenizer = Tokenizer::from_file(&tokenizer_path)
            .map_err(|err| MemoryError::Storage(format!("failed to load tokenizer: {err}")))?;
        let tokenizer = prepare_classic_gliner_tokenizer(tokenizer)?;

        let config_str = std::fs::read_to_string(&config_path)
            .map_err(|err| MemoryError::Storage(format!("failed to read config: {err}")))?;

        let safetensors_path = model_dir.join("model.safetensors");
        let pytorch_path = model_dir.join("pytorch_model.bin");

        let runtime_config = if config_path
            .file_name()
            .is_some_and(|name| name == "gliner_config.json")
        {
            parse_gliner_runtime_config(
                &config_str,
                safetensors_path
                    .is_file()
                    .then_some(safetensors_path.as_path()),
            )
            .map_err(|err| MemoryError::Storage(format!("failed to parse config: {err}")))?
        } else {
            let backbone: Config = serde_json::from_str(&config_str)
                .map_err(|err| MemoryError::Storage(format!("failed to parse config: {err}")))?;
            GlinerRuntimeConfig {
                head_hidden_size: backbone.hidden_size,
                max_span_width: DEFAULT_MAX_SPAN_WIDTH,
                max_seq_len: backbone.max_position_embeddings.max(DEFAULT_MAX_SEQ_LEN),
                backbone,
            }
        };

        let device = select_device(device_kind, &logger)?;

        let vb = if safetensors_path.is_file() {
            let buffer = std::fs::read(&safetensors_path).map_err(|err| {
                MemoryError::Storage(format!("failed to read safetensors: {err}"))
            })?;
            VarBuilder::from_buffered_safetensors(buffer, DTYPE, &device)
                .map_err(|err| MemoryError::Storage(format!("failed to load safetensors: {err}")))?
        } else if pytorch_path.is_file() {
            VarBuilder::from_pth(pytorch_path.to_str().unwrap_or(""), DTYPE, &device).map_err(
                |err| MemoryError::Storage(format!("failed to load pytorch weights: {err}")),
            )?
        } else {
            return Err(MemoryError::Storage(
                "no model weights found (expected model.safetensors or pytorch_model.bin)"
                    .to_string(),
            ));
        };

        LoadedGliner::build_from_var_builder(
            tokenizer,
            vb,
            &device,
            runtime_config,
            labels,
            threshold,
            logger,
            batch_size,
            max_batch_tokens,
        )
    }
}

impl LoadedGliner {
    #[allow(clippy::too_many_arguments)]
    fn build_from_var_builder(
        tokenizer: Tokenizer,
        vb: VarBuilder,
        device: &Device,
        runtime_config: GlinerRuntimeConfig,
        labels: Vec<String>,
        threshold: f64,
        logger: crate::logging::StdoutLogger,
        batch_size: usize,
        max_batch_tokens: usize,
    ) -> Result<Self, MemoryError> {
        let ent_token_id = Self::resolve_ent_token(&tokenizer)?;

        let model = DebertaV2Model::load(vb.pp(BACKBONE_PREFIX), &runtime_config.backbone)
            .map_err(|err| MemoryError::Storage(format!("failed to build model: {err}")))?;
        let token_projection = TokenProjectionLayer::load(
            vb.pp("token_rep_layer"),
            runtime_config.backbone.hidden_size,
            runtime_config.head_hidden_size,
        )
        .map_err(|err| MemoryError::Storage(format!("failed to load token projection: {err}")))?;
        let rnn = BiLstmLayer::load(
            vb.pp("rnn"),
            runtime_config.head_hidden_size,
            runtime_config.head_hidden_size / 2,
        )
        .map_err(|err| MemoryError::Storage(format!("failed to load rnn: {err}")))?;
        let span_rep_layer = SpanRepresentationLayer::load(
            vb.pp("span_rep_layer").pp("span_rep_layer"),
            runtime_config.head_hidden_size,
        )
        .map_err(|err| MemoryError::Storage(format!("failed to load span_rep_layer: {err}")))?;
        let prompt_hidden = gliner_ffn_hidden_size(runtime_config.head_hidden_size);
        let prompt_rep_layer = FeedForwardProjection::load(
            vb.pp("prompt_rep_layer"),
            runtime_config.head_hidden_size,
            prompt_hidden,
            runtime_config.head_hidden_size,
        )
        .map_err(|err| MemoryError::Storage(format!("failed to load prompt_rep_layer: {err}")))?;

        Ok(Self {
            model,
            tokenizer,
            device: device.clone(),
            labels,
            threshold,
            max_span_width: runtime_config.max_span_width,
            max_seq_len: runtime_config.max_seq_len,
            ent_token_id,
            token_projection,
            rnn,
            span_rep_layer,
            prompt_rep_layer,
            logger,
            batch_size,
            max_batch_tokens,
        })
    }

    fn resolve_ent_token(tokenizer: &Tokenizer) -> Result<u32, MemoryError> {
        for token in ENT_TOKEN_CANDIDATES {
            if let Some(id) = tokenizer.token_to_id(token) {
                return Ok(id);
            }
        }

        Err(MemoryError::Storage(format!(
            "GLiNER tokenizer missing entity separator token. Expected one of: {:?}",
            ENT_TOKEN_CANDIDATES
        )))
    }

    fn encode_window(
        &self,
        prompt_words: &[String],
        text_words: &[(String, (usize, usize))],
        window_start: usize,
    ) -> Result<(Encoding, usize), MemoryError> {
        let mut last_fit = None;

        for window_end in window_start + 1..=text_words.len() {
            let mut input_words =
                Vec::with_capacity(prompt_words.len() + window_end - window_start);
            input_words.extend(prompt_words.iter().cloned());
            input_words.extend(
                text_words[window_start..window_end]
                    .iter()
                    .map(|(word, _)| word.clone()),
            );

            let encoding = self
                .tokenizer
                .encode(input_words, true)
                .map_err(|err| MemoryError::Storage(format!("tokenization failed: {err}")))?;

            if encoding.len() > self.max_seq_len {
                break;
            }

            last_fit = Some((encoding, window_end));
        }

        last_fit.ok_or_else(|| {
            MemoryError::Storage(format!(
                "GLiNER input window does not fit into max sequence length {}",
                self.max_seq_len
            ))
        })
    }

    fn collect_prompt_entity_positions(
        &self,
        input_ids: &[u32],
        word_ids: &[Option<u32>],
        prompt_word_count: usize,
    ) -> Vec<usize> {
        input_ids
            .iter()
            .enumerate()
            .filter_map(|(index, token_id)| {
                (token_id == &self.ent_token_id
                    && word_ids
                        .get(index)
                        .and_then(|word_id| *word_id)
                        .is_some_and(|word_id| word_id < prompt_word_count as u32))
                .then_some(index)
            })
            .collect()
    }

    fn extract_word_representations(
        &self,
        hidden: &Tensor,
        word_ids: &[Option<u32>],
        prompt_word_count: usize,
        text_offsets: &[(usize, usize)],
    ) -> Result<(Tensor, Vec<(usize, usize)>), MemoryError> {
        let mut prev_word_id = None;
        let mut word_states = Vec::new();
        let mut word_offsets = Vec::new();

        for (token_index, word_id) in word_ids.iter().enumerate() {
            let Some(word_id) = *word_id else {
                prev_word_id = None;
                continue;
            };

            if Some(word_id) == prev_word_id {
                continue;
            }
            prev_word_id = Some(word_id);

            if word_id < prompt_word_count as u32 {
                continue;
            }

            let text_word_index = (word_id as usize).saturating_sub(prompt_word_count);
            if text_word_index >= text_offsets.len() {
                continue;
            }

            let word_hidden = hidden
                .narrow(0, token_index, 1)
                .map_err(|err| MemoryError::Storage(format!("word narrow failed: {err}")))?
                .squeeze(0)
                .map_err(|err| MemoryError::Storage(format!("word squeeze failed: {err}")))?;
            word_states.push(word_hidden);
            word_offsets.push(text_offsets[text_word_index]);
        }

        if word_states.is_empty() {
            return Err(MemoryError::Storage(
                "GLiNER tokenization produced no word-level text embeddings".to_string(),
            ));
        }

        let word_state_refs = word_states.iter().collect::<Vec<_>>();
        let word_tensor = Tensor::stack(&word_state_refs, 0)
            .map_err(|err| MemoryError::Storage(format!("word stack failed: {err}")))?;

        Ok((word_tensor, word_offsets))
    }

    /// Single-window forward pass used by `batching::tests` to assert
    /// batched/unbatched equivalence; deliberately not wired into
    /// production (which uses `run_forward_batch`).
    #[allow(dead_code)]
    fn run_forward(&self, input_ids: &[u32]) -> Result<Tensor, MemoryError> {
        let attention_mask = vec![1u32; input_ids.len()];

        let input_ids = Tensor::new(input_ids, &self.device)
            .map_err(|err| MemoryError::Storage(format!("tensor error: {err}")))?
            .unsqueeze(0)
            .map_err(|err| MemoryError::Storage(format!("unsqueeze error: {err}")))?;
        let attention_mask = Tensor::new(attention_mask, &self.device)
            .map_err(|err| MemoryError::Storage(format!("mask tensor error: {err}")))?
            .unsqueeze(0)
            .map_err(|err| MemoryError::Storage(format!("mask unsqueeze error: {err}")))?;
        let type_ids = Tensor::zeros_like(&input_ids)
            .map_err(|err| MemoryError::Storage(format!("type_ids error: {err}")))?;

        let hidden = self
            .model
            .forward(&input_ids, Some(type_ids), Some(attention_mask))
            .map_err(|err| MemoryError::Storage(format!("forward pass failed: {err}")))?
            .squeeze(0)
            .map_err(|err| MemoryError::Storage(format!("squeeze failed: {err}")))?;

        self.token_projection
            .forward(&hidden)
            .map_err(|err| MemoryError::Storage(format!("token projection failed: {err}")))
    }

    fn run_forward_batch(
        &self,
        windows: &[batching::EncodedWindow],
    ) -> Result<Vec<Tensor>, MemoryError> {
        let batch_size = windows.len();
        let max_len = windows
            .iter()
            .map(|window| window.input_ids.len())
            .max()
            .unwrap_or(0);
        let pad_id = self
            .tokenizer
            .get_padding()
            .map_or(0, |padding| padding.pad_id);
        let mut ids = vec![vec![pad_id; max_len]; batch_size];
        let mut masks = vec![vec![0u32; max_len]; batch_size];
        for (row, window) in windows.iter().enumerate() {
            ids[row][..window.input_ids.len()].copy_from_slice(&window.input_ids);
            masks[row][..window.input_ids.len()].fill(1);
        }
        let input_ids = Tensor::new(ids, &self.device)
            .map_err(|err| MemoryError::Storage(format!("batched input tensor failed: {err}")))?;
        let attention_mask = Tensor::new(masks, &self.device)
            .map_err(|err| MemoryError::Storage(format!("batched mask tensor failed: {err}")))?;
        let type_ids = Tensor::zeros_like(&input_ids)
            .map_err(|err| MemoryError::Storage(format!("batched type ids failed: {err}")))?;
        let hidden = self
            .model
            .forward(&input_ids, Some(type_ids), Some(attention_mask))
            .map_err(|err| MemoryError::Storage(format!("batched forward pass failed: {err}")))?;
        let projected = self.token_projection.forward(&hidden).map_err(|err| {
            MemoryError::Storage(format!("batched token projection failed: {err}"))
        })?;
        windows
            .iter()
            .enumerate()
            .map(|(row, window)| {
                projected
                    .narrow(0, row, 1)
                    .and_then(|tensor| tensor.squeeze(0))
                    .and_then(|tensor| tensor.narrow(0, 0, window.input_ids.len()))
                    .map_err(|err| {
                        MemoryError::Storage(format!("batched hidden split failed: {err}"))
                    })
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn decode_window(
        &self,
        text: &str,
        text_words: &[(String, (usize, usize))],
        labels: &[String],
        prompt_word_count: usize,
        window: &batching::EncodedWindow,
        hidden: &Tensor,
        all_spans: &mut Vec<ScoredEntity>,
    ) -> Result<(), MemoryError> {
        let entity_token_positions = self.collect_prompt_entity_positions(
            &window.input_ids,
            &window.word_ids,
            prompt_word_count,
        );
        if entity_token_positions.len() != labels.len() {
            return Err(MemoryError::Storage(format!(
                "GLiNER prompt extraction mismatch: expected {} entity tokens, found {}",
                labels.len(),
                entity_token_positions.len()
            )));
        }
        let label_representations =
            self.build_label_representations(hidden, &entity_token_positions)?;
        let window_offsets = text_words[window.window_start..window.window_end]
            .iter()
            .map(|(_, offsets)| *offsets)
            .collect::<Vec<_>>();
        let (word_hidden, word_offsets) = self.extract_word_representations(
            hidden,
            &window.word_ids,
            prompt_word_count,
            &window_offsets,
        )?;
        let text_hidden = self
            .rnn
            .forward(&word_hidden)
            .map_err(|err| MemoryError::Storage(format!("rnn forward failed: {err}")))?;
        let spans_data = self.compute_span_scores(&text_hidden, &label_representations)?;
        all_spans.extend(extract_spans(
            self.threshold,
            text,
            &spans_data,
            &word_offsets,
            labels,
        ));
        Ok(())
    }

    fn build_label_representations(
        &self,
        hidden: &Tensor,
        entity_token_positions: &[usize],
    ) -> Result<Tensor, MemoryError> {
        let mut prompt_labels = Vec::with_capacity(entity_token_positions.len());

        for &entity_pos in entity_token_positions {
            let label_hidden = hidden
                .narrow(0, entity_pos, 1)
                .map_err(|err| MemoryError::Storage(format!("label narrow failed: {err}")))?
                .squeeze(0)
                .map_err(|err| MemoryError::Storage(format!("label squeeze failed: {err}")))?;
            prompt_labels.push(label_hidden);
        }

        let prompt_label_refs = prompt_labels.iter().collect::<Vec<_>>();
        let prompt_label_embeddings = Tensor::stack(&prompt_label_refs, 0)
            .map_err(|err| MemoryError::Storage(format!("label stack failed: {err}")))?;

        self.prompt_rep_layer
            .forward(&prompt_label_embeddings)
            .map_err(|err| MemoryError::Storage(format!("prompt projection failed: {err}")))
    }

    fn compute_span_scores(
        &self,
        text_hidden: &Tensor,
        label_representations: &Tensor,
    ) -> Result<Vec<(usize, usize, Vec<f32>)>, MemoryError> {
        let timer = std::time::Instant::now();
        let text_len = text_hidden
            .dim(0)
            .map_err(|err| MemoryError::Storage(format!("dim error: {err}")))?;
        let span_indices = scoring::enumerate_span_indices(text_len, self.max_span_width);
        if span_indices.is_empty() {
            return Ok(Vec::new());
        }

        let starts = span_indices
            .iter()
            .map(|span| span.start as u32)
            .collect::<Vec<_>>();
        let ends = span_indices
            .iter()
            .map(|span| span.end as u32)
            .collect::<Vec<_>>();
        let start_indices = Tensor::new(starts.as_slice(), &self.device)
            .map_err(|err| MemoryError::Storage(format!("start index tensor failed: {err}")))?;
        let end_indices = Tensor::new(ends.as_slice(), &self.device)
            .map_err(|err| MemoryError::Storage(format!("end index tensor failed: {err}")))?;
        let start_hidden = text_hidden
            .index_select(&start_indices, 0)
            .map_err(|err| MemoryError::Storage(format!("start gather failed: {err}")))?;
        let end_hidden = text_hidden
            .index_select(&end_indices, 0)
            .map_err(|err| MemoryError::Storage(format!("end gather failed: {err}")))?;
        let span_representations = self
            .span_rep_layer
            .forward(&start_hidden, &end_hidden)
            .map_err(|err| MemoryError::Storage(format!("span projection failed: {err}")))?;
        let label_transposed = label_representations
            .t()
            .map_err(|err| MemoryError::Storage(format!("label transpose failed: {err}")))?;
        let score_rows = span_representations
            .matmul(&label_transposed)
            .map_err(|err| MemoryError::Storage(format!("span score matmul failed: {err}")))?
            .to_vec2::<f32>()
            .map_err(|err| MemoryError::Storage(format!("span score transfer failed: {err}")))?;

        let spans = span_indices
            .into_iter()
            .zip(score_rows)
            .map(|(span, scores)| (span.start, span.end, scores))
            .collect::<Vec<_>>();
        self.logger.log(
            build_span_scoring_log_event(text_len, spans.len(), timer.elapsed()),
            crate::logging::LogLevel::Debug,
        );
        Ok(spans)
    }
}

/// Span post-processing: map raw span scores to candidate spans, then prune
/// overlaps.
///
/// These are free functions — they take the extractor threshold and read the
/// shared `decode::apply_nms`, which owns the IOU constant — so they can be
/// unit-tested without a loaded model.
fn is_valid_span_text(span_text: &str) -> bool {
    !span_text.trim().is_empty()
}

fn extract_spans(
    threshold: f64,
    text: &str,
    spans_data: &[(usize, usize, Vec<f32>)],
    offsets: &[(usize, usize)],
    labels: &[String],
) -> Vec<ScoredEntity> {
    let mut spans = Vec::new();

    for &(start, end, ref scores) in spans_data {
        if start >= offsets.len() || end >= offsets.len() {
            continue;
        }

        let start_char = offsets[start].0;
        let end_char = offsets[end].1;
        if end_char <= start_char || end_char > text.len() {
            continue;
        }

        let span_text = text[start_char..end_char].trim();
        if !is_valid_span_text(span_text) {
            continue;
        }

        for (label_idx, &score) in scores.iter().enumerate() {
            if label_idx >= labels.len() {
                break;
            }
            let probability = 1.0_f32 / (1.0_f32 + (-score).exp());
            if probability >= threshold as f32 {
                spans.push(ScoredEntity {
                    start: start_char,
                    end: end_char,
                    text: span_text.to_string(),
                    label: labels[label_idx].clone(),
                    score: probability,
                });
            }
        }
    }

    spans
}

impl LoadedGliner {
    fn extract_inner(&self, text: &str) -> Result<Vec<EntityCandidate>, MemoryError> {
        self.extract_inner_with_labels(text, &self.labels)
    }

    fn extract_inner_with_labels(
        &self,
        text: &str,
        labels: &[String],
    ) -> Result<Vec<EntityCandidate>, MemoryError> {
        if labels.is_empty() {
            return Ok(Vec::new());
        }

        let text_words = split_text_words(text);
        if text_words.is_empty() {
            return Ok(Vec::new());
        }

        let prompt_words = self.build_prompt_words_for_labels(labels);
        let prompt_word_count = prompt_words.len();

        let mut all_spans = Vec::new();

        let mut windows = Vec::new();
        let mut window_start = 0;
        while window_start < text_words.len() {
            let (encoding, window_end) =
                self.encode_window(&prompt_words, &text_words, window_start)?;
            windows.push(batching::EncodedWindow {
                input_ids: encoding.get_ids().to_vec(),
                word_ids: encoding.get_word_ids().to_vec(),
                window_start,
                window_end,
            });
            if window_end >= text_words.len() {
                break;
            }
            window_start = window_end.saturating_sub(1).max(window_start + 1);
        }

        let batches =
            batching::pack_window_batches(&windows, self.batch_size, self.max_batch_tokens);
        let largest_batch = batches.iter().map(|range| range.len()).max().unwrap_or(0);
        let max_padded_tokens = batches
            .iter()
            .map(|range| {
                let longest = windows[range.clone()]
                    .iter()
                    .map(|window| window.input_ids.len())
                    .max()
                    .unwrap_or(0);
                longest * range.len()
            })
            .max()
            .unwrap_or(0);
        self.logger.log(
            build_batching_log_event(
                windows.len(),
                batches.len(),
                largest_batch,
                max_padded_tokens,
                self.max_batch_tokens,
            ),
            crate::logging::LogLevel::Debug,
        );

        for range in batches {
            let batch = &windows[range];
            let hidden_rows = self.run_forward_batch(batch)?;
            for (window, hidden) in batch.iter().zip(hidden_rows) {
                self.decode_window(
                    text,
                    &text_words,
                    labels,
                    prompt_word_count,
                    window,
                    &hidden,
                    &mut all_spans,
                )?;
            }
        }

        let final_spans = apply_nms(all_spans);
        let mut candidates = final_spans
            .into_iter()
            .map(|span| EntityCandidate {
                entity_type: span.label,
                canonical_name: span.text,
                aliases: Vec::new(),
            })
            .collect::<Vec<_>>();

        candidates.sort_by(|left, right| left.canonical_name.cmp(&right.canonical_name));
        candidates.dedup_by(|left, right| {
            left.canonical_name == right.canonical_name && left.entity_type == right.entity_type
        });

        Ok(candidates)
    }

    fn build_prompt_words_for_labels(&self, labels: &[String]) -> Vec<String> {
        let ent_token = self
            .tokenizer
            .id_to_token(self.ent_token_id)
            .unwrap_or_else(|| "<<ENT>>".to_string());
        let mut prompt = Vec::with_capacity(labels.len() * 2 + 1);
        for label in labels {
            prompt.push(ent_token.clone());
            prompt.push(label.clone());
        }
        prompt.push(SEP_TOKEN.to_string());
        prompt
    }
}

impl std::fmt::Debug for GlinerEntityExtractor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GlinerEntityExtractor")
            .field("labels", &self.loader.labels)
            .field("threshold", &self.loader.threshold)
            .finish()
    }
}

#[async_trait]
impl EntityExtractor for GlinerEntityExtractor {
    fn provider_name(&self) -> &'static str {
        "gliner"
    }

    fn scheduling(&self) -> super::NerScheduling {
        scheduling()
    }

    fn fingerprint(&self) -> ExtractorFingerprint {
        // The token names what was actually loaded, so two extractors that
        // differ in revision or labels do not share one. `revision_token`
        // supplies the `<repo>@<rev>:<status>` segment when there is one.
        let mut token = format!(
            "gliner:{}@{}:{}",
            crate::config::SELECTOR_CLASSIC_GLINER,
            self.revision.as_deref().unwrap_or("unresolved"),
            super::anno_onnx::normalize_labels(&self.loader.labels).join(",")
        );
        if let (Some(status), Some(identity)) =
            (self.revision_status, self.artifact_identity.as_deref())
        {
            token = format!(
                "{token}:{}:{identity}",
                serde_json::to_value(status)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default()
            );
        }
        ExtractorFingerprint::new(token)
    }

    async fn extract_candidates(&self, content: &str) -> Result<Vec<EntityCandidate>, MemoryError> {
        let _permit = self.acquire_inference_permit().await?;
        let loaded = self.ensure_loaded().await?;
        let result = loaded.extract_inner(content);
        // Arm the idle-unload timer at USE COMPLETION (also fires when
        // extract_inner returned Err — the model was still "used").
        self.model.arm_unload().await;
        result
    }

    async fn extract_candidates_with_labels(
        &self,
        content: &str,
        zero_shot_labels: &[String],
    ) -> Result<Vec<EntityCandidate>, MemoryError> {
        if zero_shot_labels.is_empty() {
            return Ok(Vec::new());
        }

        let _permit = self.acquire_inference_permit().await?;
        let loaded = self.ensure_loaded().await?;
        let result = loaded.extract_inner_with_labels(content, zero_shot_labels);
        self.model.arm_unload().await;
        result
    }
}

/// Classic GLiNER artifact requirements: DeBERTa weights and architecture
/// config from `urchade/gliner_multi-v2.1` (which ships no tokenizer), plus
/// the mDeBERTa-v3 fast tokenizer named by the checkpoint's `model_name`
/// (`microsoft/mdeberta-v3-base` ships only SentencePiece `spm.model`) as a
/// companion source. `MoritzLaurer/mDeBERTa-v3-base-mnli-xnli` is the same
/// base tokenizer published as a ready `tokenizer.json`.
pub const CLASSIC_GLINER_SPEC: crate::embedding::model_artifacts::NerArtifactSpec =
    crate::embedding::model_artifacts::NerArtifactSpec {
        extractor_id: "gliner",
        repository: crate::config::SELECTOR_CLASSIC_GLINER,
        runtime_version: "gliner-multi-v2.1",
        files: &[
            crate::embedding::model_artifacts::ArtifactRequirement {
                path: "model.safetensors",
                sha256: None,
            },
            crate::embedding::model_artifacts::ArtifactRequirement {
                path: "gliner_config.json",
                sha256: None,
            },
        ],
        companion_repository: Some("MoritzLaurer/mDeBERTa-v3-base-mnli-xnli"),
        companion_files: &[crate::embedding::model_artifacts::ArtifactRequirement {
            path: "tokenizer.json",
            sha256: None,
        }],
    };

/// Builds the classic GLiNER backend. The local-only startup state machine
/// inspects already-staged local checkpoints; it never calls the resolver,
/// fetcher, or `prepare()`, so MCP readiness does not depend on remote
/// lookup or download.
pub(crate) fn scheduling() -> super::NerScheduling {
    super::NerScheduling::BlockingPool
}

pub(crate) fn build(
    config: crate::config::NerExtractorConfig,
    context: super::NerBuildContext,
) -> super::BackendBoxFuture {
    Box::pin(async move {
        let crate::config::NerExtractorConfig::ClassicGliner(native) = config else {
            return Err(MemoryError::ConfigInvalid(
                "gliner::build requires NER_EXTRACTOR=urchade/gliner_multi-v2.1".to_string(),
            ));
        };

        let store_root = native
            .model
            .cache_dir
            .clone()
            .unwrap_or_else(|| context.data_dir.join("models").join("ner"));
        let progress = context.progress.clone();
        let store = crate::embedding::model_artifacts::NerArtifactStore::new(store_root, progress)?;
        build_from_store(&native, &context, &store).await
    })
}

/// Local-only construction state machine. The candidate path probes the
/// candidate checkpoint before promoting it; the known-good path constructs
/// directly from the verified local checkpoint; the unavailable path
/// returns the stand-in extractor. The store is used only for
/// `inspect_local`, `promote_candidate`, and `reject_candidate`; the
/// resolver, fetcher, lease, and download path are never touched here.
pub async fn build_from_store(
    native: &crate::config::NativeGlinerConfig,
    context: &super::NerBuildContext,
    store: &crate::embedding::model_artifacts::NerArtifactStore,
) -> Result<std::sync::Arc<dyn EntityExtractor>, MemoryError> {
    use crate::knowledge::entity_extraction::UnavailableEntityExtractor;
    let inspected = store.inspect_local(&CLASSIC_GLINER_SPEC)?;
    if let Some(issue) = &inspected.issue {
        log_unavailable_issue(&context.logger, issue);
    }

    // Prefer the candidate when present; we own its runtime validation.
    if let Some(candidate) = inspected.candidate {
        match try_promote_candidate(native, context, store, &candidate).await {
            Ok(extractor) => return Ok(extractor),
            Err(err) => {
                // Persist rejection and try a known-good fallback.
                if let Err(reject_error) = store.reject_candidate(
                    &CLASSIC_GLINER_SPEC,
                    &candidate.revision,
                    &err.to_string(),
                ) {
                    crate::logging::emit_best_effort_failure(
                        "knowledge.reject_candidate_failed",
                        &reject_error,
                    );
                }
                if let Some(known_good) = inspected.known_good {
                    return build_known_good(native, context, &known_good).await;
                }
                return Ok(
                    std::sync::Arc::new(UnavailableEntityExtractor::classic_gliner(native))
                        as std::sync::Arc<dyn EntityExtractor>,
                );
            }
        }
    }

    if let Some(known_good) = inspected.known_good {
        return build_known_good(native, context, &known_good).await;
    }

    Ok(
        std::sync::Arc::new(UnavailableEntityExtractor::classic_gliner(native))
            as std::sync::Arc<dyn EntityExtractor>,
    )
}

async fn build_known_good(
    native: &crate::config::NativeGlinerConfig,
    context: &super::NerBuildContext,
    checkpoint: &crate::embedding::model_artifacts::PreparedCheckpoint,
) -> Result<std::sync::Arc<dyn EntityExtractor>, MemoryError> {
    let extractor =
        GlinerEntityExtractor::new_with_checkpoint(checkpoint, native, context.logger.clone())?;
    Ok(std::sync::Arc::new(extractor) as std::sync::Arc<dyn EntityExtractor>)
}

async fn try_promote_candidate(
    native: &crate::config::NativeGlinerConfig,
    context: &super::NerBuildContext,
    store: &crate::embedding::model_artifacts::NerArtifactStore,
    candidate: &crate::embedding::model_artifacts::PreparedCheckpoint,
) -> Result<std::sync::Arc<dyn EntityExtractor>, MemoryError> {
    // The first construction is what gets probe-loaded and installed;
    // after promotion we must keep the same instance so the first real
    // extraction reuses the validated model rather than reloading it.
    let extractor =
        GlinerEntityExtractor::new_with_checkpoint(candidate, native, context.logger.clone())?;
    extractor.probe_and_install().await?;
    let _promoted = store.promote_candidate(&CLASSIC_GLINER_SPEC, &candidate.revision)?;
    Ok(std::sync::Arc::new(extractor) as std::sync::Arc<dyn EntityExtractor>)
}

fn log_unavailable_issue(
    logger: &crate::logging::StdoutLogger,
    issue: &crate::embedding::model_artifacts::LocalCheckpointIssue,
) {
    use crate::embedding::model_artifacts::LocalCheckpointIssue;
    let summary = match issue {
        LocalCheckpointIssue::Incomplete { revision } => {
            format!("incomplete: {revision}")
        }
        LocalCheckpointIssue::IdentityMismatch { revision } => {
            format!("identity mismatch: {revision}")
        }
        LocalCheckpointIssue::MalformedState { summary } => {
            format!("malformed state: {summary}")
        }
        LocalCheckpointIssue::UnsupportedStateVersion { found } => {
            format!("unsupported state schema: {found}")
        }
    };
    let event = crate::platform::log_event::log_event(
        "ner.local_checkpoint.unavailable",
        serde_json::json!({"summary": summary}),
        serde_json::json!({}),
        None,
        None,
        None,
    );
    logger.log(event, crate::logging::LogLevel::Warn);
}

pub(crate) fn build_span_scoring_log_event(
    text_words: usize,
    span_count: usize,
    duration: std::time::Duration,
) -> HashMap<String, serde_json::Value> {
    crate::platform::log_event::log_event(
        "ner.gliner.span_scores.done",
        serde_json::json!({"text_words": text_words}),
        serde_json::json!({"span_count": span_count}),
        None,
        None,
        Some(crate::platform::log_event::duration_ms(duration)),
    )
}

pub(crate) fn build_batching_log_event(
    window_count: usize,
    batch_count: usize,
    largest_batch: usize,
    max_padded_tokens: usize,
    configured_max_padded_tokens: usize,
) -> HashMap<String, serde_json::Value> {
    crate::platform::log_event::log_event(
        "ner.gliner.batching.done",
        serde_json::json!({
            "window_count": window_count,
            "configured_max_padded_tokens": configured_max_padded_tokens,
        }),
        serde_json::json!({
            "batch_count": batch_count,
            "largest_batch": largest_batch,
            "max_padded_tokens": max_padded_tokens,
        }),
        None,
        None,
        None,
    )
}

#[cfg(test)]
mod tests;
