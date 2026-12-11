//! Embedding configuration.

use std::env;
use std::path::PathBuf;

use serde_json::json;

use super::constants::*;
use super::helpers::{parse_bool_env, parse_env};
use crate::error::MemoryError;

/// Supported embedding provider kinds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmbeddingProviderKind {
    /// Semantic retrieval is disabled.
    Disabled,
    /// Local Candle-based embedding provider.
    LocalCandle,
    /// OpenAI-compatible `/embeddings` endpoint.
    OpenAiCompatible,
    /// Ollama `/api/embeddings` endpoint.
    Ollama,
}

/// Configuration for optional embedding provider integration.
#[derive(Debug, Clone)]
pub struct EmbeddingConfig {
    /// Which provider to use.
    pub provider: EmbeddingProviderKind,
    /// Provider base URL.
    pub base_url: Option<String>,
    /// Embedding model name.
    pub model: Option<String>,
    /// Optional API key for OpenAI-compatible providers.
    pub api_key: Option<String>,
    /// Request timeout in seconds.
    pub timeout_secs: u64,
    /// Explicit operator-provided embedding dimension override.
    pub dimension_override: Option<usize>,
    /// Maximum input tokens for chunking.
    pub max_tokens: usize,
    /// Minimum cosine similarity required for semantic retrieval.
    pub similarity_threshold: f64,
    /// Optional override for model directory path (used by local providers).
    pub model_dir: Option<String>,
    /// Optional local multilingual cross-encoder model directory.
    pub reranker_model_dir: Option<String>,
    /// Relevance logit floor selected from independent development evidence.
    pub reranker_admission_floor: f64,
    /// Initial delay before the in-process remote recovery worker probes.
    pub recovery_interval_secs: u64,
    /// Whether remote embedding recovery is enabled after a failed startup probe.
    pub auto_recovery: bool,
}

impl Default for EmbeddingConfig {
    fn default() -> Self {
        Self {
            provider: EmbeddingProviderKind::Disabled,
            base_url: None,
            model: None,
            api_key: None,
            timeout_secs: DEFAULT_EMBEDDING_TIMEOUT_SECS,
            dimension_override: None,
            max_tokens: DEFAULT_EMBEDDING_MAX_TOKENS,
            similarity_threshold: DEFAULT_EMBEDDING_SIMILARITY_THRESHOLD,
            model_dir: None,
            reranker_model_dir: None,
            reranker_admission_floor: 0.0,
            recovery_interval_secs: DEFAULT_EMBEDDING_RECOVERY_INTERVAL_SECS,
            auto_recovery: true,
        }
    }
}

#[must_use]
pub fn build_embedding_signature(
    provider_label: &str,
    model: Option<&str>,
    base_url: Option<&str>,
    dimension: usize,
) -> String {
    build_embedding_signature_for_contract(
        provider_label,
        model,
        base_url,
        dimension,
        provider_label == "openai-compatible" && model.is_some_and(requires_input_type),
    )
}

pub(crate) fn requires_input_type(model: &str) -> bool {
    matches!(
        model,
        "nvidia/nemotron-3.5-embed-1b"
            | "nvidia/nemotron-3-embed-1b"
            | "nvidia/llama-nemotron-embed-1b-v2"
            | "nvidia/Nemotron-3.5-Embed-1B-BF16"
            | "nvidia/Nemotron-3.5-Embed-1B-NVFP4"
    )
}

pub(crate) fn build_embedding_signature_for_contract(
    provider_label: &str,
    model: Option<&str>,
    base_url: Option<&str>,
    dimension: usize,
    passage_query: bool,
) -> String {
    use sha2::{Digest, Sha256};

    let mut material = json!({
        "provider": provider_label,
        "model": model,
        "base_url": base_url.map(|url| url.trim_end_matches('/')),
        "dimension": dimension,
    });
    if passage_query {
        material["input_contract"] = json!("input-type-query-passage-v1");
    }
    if provider_label == "local-candle" {
        material["input_contract"] = json!("e5-query-passage-v2");
    }

    let mut hasher = Sha256::new();
    hasher.update(material.to_string().as_bytes());
    format!("embsig:{}", hex::encode(hasher.finalize()))
}

/// Known endpoint path suffixes users may append to `EMBEDDINGS_BASE_URL`.
const ENDPOINT_SUFFIXES: [&str; 2] = ["/api/embeddings", "/embeddings"];

/// Normalizes a user-provided `EMBEDDINGS_BASE_URL` to a bare base (no endpoint
/// path): trims whitespace and trailing slashes and strips any known endpoint
/// suffix, so both `.../v1` and `.../v1/embeddings` forms resolve identically.
fn normalize_base_url(raw: String) -> String {
    let mut url = raw.trim().to_string();
    loop {
        let trimmed = url.trim_end_matches('/').to_string();
        let lower = trimmed.to_ascii_lowercase();
        let stripped = ENDPOINT_SUFFIXES.iter().find_map(|suffix| {
            if lower.len() > suffix.len() && lower.ends_with(suffix) {
                Some(trimmed[..trimmed.len() - suffix.len()].to_string())
            } else {
                None
            }
        });
        match stripped {
            Some(next) => url = next,
            None => return trimmed,
        }
    }
}

impl EmbeddingConfig {
    /// Loads optional embedding provider configuration from environment variables.
    ///
    /// When disabled, the rest of the server keeps working without semantic retrieval.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryError::ConfigInvalid`] for invalid provider names or dimensions,
    /// and [`MemoryError::ConfigMissing`] when a required variable is absent while
    /// embeddings are enabled.
    pub fn from_env() -> Result<Self, MemoryError> {
        let reranker_admission_floor =
            parse_env::<f64>("RETRIEVAL_RERANKER_ADMISSION_FLOOR")?.unwrap_or(0.0);
        if !reranker_admission_floor.is_finite() {
            return Err(MemoryError::ConfigInvalid(
                "RETRIEVAL_RERANKER_ADMISSION_FLOOR must be finite".into(),
            ));
        }
        let enabled = parse_bool_env("EMBEDDINGS_ENABLED")
            .or_else(|| env::var("EMBEDDINGS_PROVIDER").ok().map(|_| true))
            .unwrap_or(false);
        let timeout_secs =
            parse_env::<u64>("EMBEDDINGS_TIMEOUT_SECS")?.unwrap_or(DEFAULT_EMBEDDING_TIMEOUT_SECS);
        let configured_dimension = parse_env::<usize>("SURREALDB_EMBEDDING_DIMENSION")?;
        if configured_dimension == Some(0) {
            return Err(MemoryError::ConfigInvalid(
                "SURREALDB_EMBEDDING_DIMENSION must be greater than zero".to_string(),
            ));
        }
        let max_tokens =
            parse_env::<usize>("EMBEDDINGS_MAX_TOKENS")?.unwrap_or(DEFAULT_EMBEDDING_MAX_TOKENS);
        let similarity_threshold = parse_env::<f64>("EMBEDDINGS_SIMILARITY_THRESHOLD")?
            .unwrap_or(DEFAULT_EMBEDDING_SIMILARITY_THRESHOLD);
        if !similarity_threshold.is_finite() || !(-1.0..=1.0).contains(&similarity_threshold) {
            return Err(MemoryError::ConfigInvalid(
                "EMBEDDINGS_SIMILARITY_THRESHOLD must be finite and within [-1, 1]".to_string(),
            ));
        }
        let model_dir = env::var("EMBEDDINGS_MODEL_DIR").ok();
        let reranker_model_dir = env::var("RETRIEVAL_RERANKER_MODEL_DIR").ok();
        let recovery_interval_secs = parse_env::<u64>("EMBEDDINGS_RECOVERY_INTERVAL_SECS")?
            .unwrap_or(DEFAULT_EMBEDDING_RECOVERY_INTERVAL_SECS);
        if recovery_interval_secs == 0 {
            return Err(MemoryError::ConfigInvalid(
                "EMBEDDINGS_RECOVERY_INTERVAL_SECS must be greater than zero".to_string(),
            ));
        }
        let auto_recovery = parse_bool_env("EMBEDDINGS_AUTO_RECOVERY").unwrap_or(true);

        if !enabled {
            return Ok(Self {
                timeout_secs,
                dimension_override: configured_dimension,
                max_tokens,
                similarity_threshold,
                model_dir,
                reranker_model_dir,
                reranker_admission_floor,
                recovery_interval_secs,
                auto_recovery,
                ..Self::default()
            });
        }

        let provider = match env::var("EMBEDDINGS_PROVIDER")
            .unwrap_or_else(|_| "local-candle".to_string())
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "local-candle" | "local_candle" | "localcandle" => EmbeddingProviderKind::LocalCandle,
            "openai" | "openai-compatible" | "openai_compatible" => {
                EmbeddingProviderKind::OpenAiCompatible
            }
            "ollama" => EmbeddingProviderKind::Ollama,
            other => {
                return Err(MemoryError::ConfigInvalid(format!(
                    "unsupported EMBEDDINGS_PROVIDER `{other}`"
                )));
            }
        };

        let model = match provider {
            EmbeddingProviderKind::LocalCandle => Some(
                env::var("EMBEDDINGS_MODEL")
                    .unwrap_or_else(|_| "intfloat/multilingual-e5-small".to_string()),
            ),
            _ => Some(
                env::var("EMBEDDINGS_MODEL")
                    .map_err(|_| MemoryError::ConfigMissing("EMBEDDINGS_MODEL".to_string()))?,
            ),
        };

        let base_url = match provider {
            EmbeddingProviderKind::LocalCandle => None,
            EmbeddingProviderKind::OpenAiCompatible => Some(normalize_base_url(
                env::var("EMBEDDINGS_BASE_URL")
                    .unwrap_or_else(|_| "https://api.openai.com/v1".to_string()),
            )),
            EmbeddingProviderKind::Ollama => Some(normalize_base_url(
                env::var("EMBEDDINGS_BASE_URL")
                    .unwrap_or_else(|_| "http://127.0.0.1:11434".to_string()),
            )),
            EmbeddingProviderKind::Disabled => None,
        };

        Ok(Self {
            provider,
            base_url,
            model,
            api_key: env::var("EMBEDDINGS_API_KEY").ok(),
            timeout_secs,
            dimension_override: configured_dimension,
            max_tokens,
            similarity_threshold,
            model_dir,
            reranker_model_dir,
            reranker_admission_floor,
            recovery_interval_secs,
            auto_recovery,
        })
    }

    /// Returns true when semantic embeddings should be used.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        !matches!(self.provider, EmbeddingProviderKind::Disabled)
    }

    /// Returns the canonical provider label used in logs and signatures.
    #[must_use]
    pub fn provider_label(&self) -> &'static str {
        match self.provider {
            EmbeddingProviderKind::Disabled => "disabled",
            EmbeddingProviderKind::LocalCandle => "local-candle",
            EmbeddingProviderKind::OpenAiCompatible => "openai-compatible",
            EmbeddingProviderKind::Ollama => "ollama",
        }
    }

    /// Returns the non-authoritative fallback dimension used outside resolved preflight paths.
    #[must_use]
    pub fn fallback_dimension(&self) -> usize {
        self.dimension_override.unwrap_or(match self.provider {
            EmbeddingProviderKind::LocalCandle => DEFAULT_LOCAL_CANDLE_EMBEDDING_DIMENSION,
            _ => DEFAULT_EMBEDDING_DIMENSION,
        })
    }

    /// Resolves the model directory path for local embedding providers.
    ///
    /// Resolution order:
    /// 1. `EMBEDDINGS_MODEL_DIR` env var
    /// 2. `<data_dir>/models/<model_name>/`
    #[must_use]
    pub fn model_dir_or_default(&self, data_dir: &str) -> String {
        self.model_dir.clone().unwrap_or_else(|| {
            let model_name = self
                .model
                .as_deref()
                .unwrap_or("intfloat/multilingual-e5-small");
            PathBuf::from(data_dir)
                .join("models")
                .join(model_name)
                .to_string_lossy()
                .to_string()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{self, AssertUnwindSafe};

    #[test]
    fn normalize_base_url_strips_openai_embeddings_suffix() {
        assert_eq!(
            normalize_base_url("https://integrate.api.nvidia.com/v1/embeddings".to_string()),
            "https://integrate.api.nvidia.com/v1"
        );
        assert_eq!(
            normalize_base_url("https://integrate.api.nvidia.com/v1/".to_string()),
            "https://integrate.api.nvidia.com/v1"
        );
        assert_eq!(
            normalize_base_url("https://integrate.api.nvidia.com/v1".to_string()),
            "https://integrate.api.nvidia.com/v1"
        );
    }

    #[test]
    fn normalize_base_url_strips_ollama_suffix() {
        assert_eq!(
            normalize_base_url("http://127.0.0.1:11434/api/embeddings".to_string()),
            "http://127.0.0.1:11434"
        );
        assert_eq!(
            normalize_base_url("http://127.0.0.1:11434".to_string()),
            "http://127.0.0.1:11434"
        );
    }

    #[test]
    fn normalize_base_url_is_idempotent() {
        let once = normalize_base_url("https://api.example.com/v1/embeddings".to_string());
        assert_eq!(normalize_base_url(once.clone()), once);
    }

    #[test]
    fn normalize_base_url_trims_whitespace_and_case_insensitive_suffix() {
        assert_eq!(
            normalize_base_url("  https://api.example.com/v1/Embeddings/  ".to_string()),
            "https://api.example.com/v1"
        );
    }

    #[test]
    fn normalize_base_url_strips_doubled_suffix() {
        assert_eq!(
            normalize_base_url("https://api.example.com/v1/embeddings/embeddings".to_string()),
            "https://api.example.com/v1"
        );
    }

    #[test]
    fn normalize_base_url_handles_non_ascii_input_without_panicking() {
        assert_eq!(
            normalize_base_url("https://h/İ/v1/embeddings".to_string()),
            "https://h/İ/v1"
        );
    }

    #[test]
    fn normalize_base_url_keeps_unrelated_paths() {
        assert_eq!(
            normalize_base_url("https://gateway.example.com/custom/route".to_string()),
            "https://gateway.example.com/custom/route"
        );
    }

    use super::super::env_lock;

    fn with_env_vars(vars: &[(&str, Option<&str>)], test: impl FnOnce()) {
        let _guard = env_lock().lock().expect("env lock");
        let saved = vars
            .iter()
            .map(|(key, _)| ((*key).to_string(), std::env::var(key).ok()))
            .collect::<Vec<_>>();

        unsafe {
            for (key, value) in vars {
                match value {
                    Some(value) => std::env::set_var(key, value),
                    None => std::env::remove_var(key),
                }
            }
        }

        let result = panic::catch_unwind(AssertUnwindSafe(test));

        unsafe {
            for (key, value) in saved {
                match value {
                    Some(value) => std::env::set_var(key, value),
                    None => std::env::remove_var(key),
                }
            }
        }

        result.expect("test body should not panic");
    }

    #[test]
    fn local_e5_signature_rejects_vectors_from_the_old_query_only_contract() {
        let signature = build_embedding_signature(
            "local-candle",
            Some("intfloat/multilingual-e5-small"),
            None,
            384,
        );
        assert_ne!(
            signature, "embsig:a5a0756a3400378d43936b98457b96b3038ba8f0269ea49c8465cea5a80adac0",
            "changing document generation must invalidate old stored vectors"
        );
    }

    #[test]
    fn embedding_signature_changes_when_model_changes() {
        let first = build_embedding_signature(
            "openai-compatible",
            Some("text-embedding-3-small"),
            Some("https://api.openai.com/v1"),
            1536,
        );
        let second = build_embedding_signature(
            "openai-compatible",
            Some("text-embedding-3-large"),
            Some("https://api.openai.com/v1"),
            1536,
        );

        assert_ne!(first, second);
    }

    #[test]
    fn embedding_signature_is_stable_for_equivalent_config() {
        let left = build_embedding_signature(
            "local-candle",
            Some("intfloat/multilingual-e5-small"),
            None,
            384,
        );
        let right = build_embedding_signature(
            "local-candle",
            Some("intfloat/multilingual-e5-small"),
            None,
            384,
        );

        assert_eq!(left, right);
    }

    #[test]
    fn embedding_config_from_env_preserves_dimension_override_when_set() {
        with_env_vars(
            &[
                ("EMBEDDINGS_ENABLED", Some("true")),
                ("EMBEDDINGS_PROVIDER", Some("local-candle")),
                ("EMBEDDINGS_MODEL", Some("intfloat/multilingual-e5-small")),
                ("SURREALDB_EMBEDDING_DIMENSION", Some("777")),
            ],
            || {
                let config = EmbeddingConfig::from_env().expect("config from env");
                assert_eq!(config.dimension_override, Some(777));
            },
        );
    }

    #[test]
    fn embedding_config_from_env_leaves_dimension_override_unset_when_absent() {
        with_env_vars(
            &[
                ("EMBEDDINGS_ENABLED", Some("true")),
                ("EMBEDDINGS_PROVIDER", Some("local-candle")),
                ("EMBEDDINGS_MODEL", Some("intfloat/multilingual-e5-small")),
                ("SURREALDB_EMBEDDING_DIMENSION", None),
            ],
            || {
                let config = EmbeddingConfig::from_env().expect("config from env");
                assert_eq!(config.dimension_override, None);
            },
        );
    }

    #[test]
    fn embedding_config_defaults_to_enabled_recovery() {
        with_env_vars(
            &[
                ("EMBEDDINGS_ENABLED", Some("true")),
                ("EMBEDDINGS_PROVIDER", Some("openai-compatible")),
                ("EMBEDDINGS_MODEL", Some("test-model")),
                ("EMBEDDINGS_RECOVERY_INTERVAL_SECS", None),
                ("EMBEDDINGS_AUTO_RECOVERY", None),
            ],
            || {
                let config = EmbeddingConfig::from_env().expect("config from env");
                assert_eq!(config.recovery_interval_secs, 60);
                assert!(config.auto_recovery);
            },
        );
    }

    #[test]
    fn embedding_config_parses_recovery_interval_and_opt_out() {
        with_env_vars(
            &[
                ("EMBEDDINGS_ENABLED", Some("true")),
                ("EMBEDDINGS_PROVIDER", Some("openai-compatible")),
                ("EMBEDDINGS_MODEL", Some("test-model")),
                ("EMBEDDINGS_RECOVERY_INTERVAL_SECS", Some("17")),
                ("EMBEDDINGS_AUTO_RECOVERY", Some("false")),
            ],
            || {
                let config = EmbeddingConfig::from_env().expect("config from env");
                assert_eq!(config.recovery_interval_secs, 17);
                assert!(!config.auto_recovery);
            },
        );
    }

    #[test]
    fn embedding_config_rejects_zero_recovery_interval() {
        with_env_vars(
            &[
                ("EMBEDDINGS_ENABLED", Some("true")),
                ("EMBEDDINGS_PROVIDER", Some("openai-compatible")),
                ("EMBEDDINGS_MODEL", Some("test-model")),
                ("EMBEDDINGS_RECOVERY_INTERVAL_SECS", Some("0")),
            ],
            || {
                let result = EmbeddingConfig::from_env();
                std::assert_matches!(
                    result,
                    Err(MemoryError::ConfigInvalid(message))
                        if message.contains("EMBEDDINGS_RECOVERY_INTERVAL_SECS")
                );
            },
        );
    }

    #[test]
    fn embedding_config_rejects_zero_dimension_when_embeddings_are_disabled() {
        with_env_vars(
            &[
                ("EMBEDDINGS_ENABLED", Some("false")),
                ("EMBEDDINGS_PROVIDER", None),
                ("SURREALDB_EMBEDDING_DIMENSION", Some("0")),
            ],
            || {
                let result = EmbeddingConfig::from_env();
                std::assert_matches!(
                    result,
                    Err(MemoryError::ConfigInvalid(message))
                        if message.contains("SURREALDB_EMBEDDING_DIMENSION")
                );
            },
        );
    }

    #[test]
    fn embedding_config_rejects_zero_dimension_when_embeddings_are_enabled() {
        with_env_vars(
            &[
                ("EMBEDDINGS_ENABLED", Some("true")),
                ("EMBEDDINGS_PROVIDER", Some("openai-compatible")),
                ("EMBEDDINGS_MODEL", Some("test-model")),
                ("SURREALDB_EMBEDDING_DIMENSION", Some("0")),
            ],
            || {
                let result = EmbeddingConfig::from_env();
                std::assert_matches!(
                    result,
                    Err(MemoryError::ConfigInvalid(message))
                        if message.contains("SURREALDB_EMBEDDING_DIMENSION")
                );
            },
        );
    }

    #[test]
    fn embedding_config_refuses_nonfinite_reranking_boundary() {
        with_env_vars(
            &[
                ("EMBEDDINGS_ENABLED", Some("false")),
                ("RETRIEVAL_RERANKER_ADMISSION_FLOOR", Some("NaN")),
            ],
            || {
                std::assert_matches!(
                    EmbeddingConfig::from_env(),
                    Err(MemoryError::ConfigInvalid(message))
                        if message.contains("RETRIEVAL_RERANKER_ADMISSION_FLOOR")
                );
            },
        );
    }

    #[test]
    fn embedding_config_rejects_non_finite_or_out_of_range_similarity_thresholds() {
        for threshold in ["NaN", "inf", "-inf", "1.01", "-1.01"] {
            with_env_vars(
                &[
                    ("EMBEDDINGS_ENABLED", Some("false")),
                    ("EMBEDDINGS_PROVIDER", None),
                    ("EMBEDDINGS_SIMILARITY_THRESHOLD", Some(threshold)),
                ],
                || {
                    std::assert_matches!(
                        EmbeddingConfig::from_env(),
                        Err(MemoryError::ConfigInvalid(message))
                            if message.contains("EMBEDDINGS_SIMILARITY_THRESHOLD")
                    );
                },
            );
        }
    }

    #[test]
    fn embedding_config_accepts_cosine_similarity_boundaries() {
        for threshold in ["-1", "1"] {
            with_env_vars(
                &[
                    ("EMBEDDINGS_ENABLED", Some("false")),
                    ("EMBEDDINGS_PROVIDER", None),
                    ("EMBEDDINGS_SIMILARITY_THRESHOLD", Some(threshold)),
                ],
                || {
                    let config = EmbeddingConfig::from_env().expect("valid cosine boundary");
                    assert_eq!(
                        config.similarity_threshold,
                        threshold.parse::<f64>().unwrap()
                    );
                },
            );
        }
    }
}

#[cfg(test)]
mod input_contract_regression {
    use super::*;

    #[test]
    fn nemotron_contract_changes_signature_but_ordinary_models_keep_theirs() {
        let legacy = build_embedding_signature_for_contract(
            "openai-compatible",
            Some("nvidia/nemotron-3.5-embed-1b"),
            Some("https://example.test/v1"),
            2048,
            false,
        );
        let current = build_embedding_signature_for_contract(
            "openai-compatible",
            Some("nvidia/nemotron-3.5-embed-1b"),
            Some("https://example.test/v1"),
            2048,
            true,
        );
        assert_ne!(legacy, current);
        assert_eq!(
            build_embedding_signature(
                "openai-compatible",
                Some("text-embedding-3-small"),
                None,
                1536
            ),
            build_embedding_signature_for_contract(
                "openai-compatible",
                Some("text-embedding-3-small"),
                None,
                1536,
                false
            )
        );
    }
}
