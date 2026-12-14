use super::{BACKBONE_PREFIX, DEFAULT_MAX_SEQ_LEN, DEFAULT_MAX_SPAN_WIDTH, MemoryError};
use candle_transformers::models::debertav2::Config;
use std::{collections::HashMap, path::Path};

const FALLBACK_BACKBONE_MAX_POSITION_EMBEDDINGS: usize = 512;

#[derive(Debug, Clone)]
pub(super) struct GlinerRuntimeConfig {
    pub(super) backbone: Config,
    pub(super) head_hidden_size: usize,
    pub(super) max_span_width: usize,
    pub(super) max_seq_len: usize,
}

#[derive(serde::Deserialize)]
struct GlinerConfig {
    #[serde(default = "default_hidden_size")]
    hidden_size: usize,
    #[serde(default = "default_max_position", rename = "max_len")]
    max_position_embeddings: usize,
    #[serde(default = "default_dropout", rename = "dropout")]
    hidden_dropout_prob: f64,
    #[serde(default)]
    model_name: Option<String>,
    #[serde(default = "default_max_span_width", rename = "max_width")]
    max_span_width: usize,
}

fn default_hidden_size() -> usize {
    512
}

fn default_max_position() -> usize {
    384
}

fn default_dropout() -> f64 {
    0.1
}

fn default_max_span_width() -> usize {
    DEFAULT_MAX_SPAN_WIDTH
}

#[derive(Debug, serde::Deserialize)]
struct SafetensorsTensorMetadata {
    shape: Vec<usize>,
}

pub(super) fn parse_gliner_runtime_config(
    json_str: &str,
    safetensors_path: Option<&Path>,
) -> Result<GlinerRuntimeConfig, MemoryError> {
    let config: GlinerConfig = serde_json::from_str(json_str)
        .map_err(|err| MemoryError::Storage(format!("failed to parse GLiNER config: {err}")))?;
    let backbone = match safetensors_path {
        Some(path) => {
            let metadata = read_safetensors_metadata(path)?;
            infer_backbone_config_from_metadata(
                &metadata,
                config.max_position_embeddings,
                config.hidden_dropout_prob,
            )?
        }
        None => infer_backbone_config_from_model_name(
            config.model_name.as_deref(),
            config.max_position_embeddings,
            config.hidden_dropout_prob,
        )?,
    };

    Ok(GlinerRuntimeConfig {
        backbone,
        head_hidden_size: config.hidden_size,
        max_span_width: config.max_span_width,
        max_seq_len: config.max_position_embeddings.max(DEFAULT_MAX_SEQ_LEN),
    })
}

fn read_safetensors_metadata(
    path: &Path,
) -> Result<HashMap<String, SafetensorsTensorMetadata>, MemoryError> {
    let bytes = std::fs::read(path)
        .map_err(|err| MemoryError::Storage(format!("failed to read safetensors header: {err}")))?;
    if bytes.len() < 8 {
        return Err(MemoryError::Storage(
            "safetensors file is too short to contain a header".to_string(),
        ));
    }

    let header_len_bytes: [u8; 8] = bytes[..8].try_into().map_err(|_| {
        MemoryError::Storage("failed to decode safetensors header length".to_string())
    })?;
    let header_len = u64::from_le_bytes(header_len_bytes) as usize;
    let header_start = 8;
    let header_end = header_start + header_len;
    if header_end > bytes.len() {
        return Err(MemoryError::Storage(
            "safetensors header length exceeds file length".to_string(),
        ));
    }

    serde_json::from_slice(&bytes[header_start..header_end]).map_err(|err| {
        MemoryError::Storage(format!(
            "failed to parse safetensors header metadata: {err}"
        ))
    })
}

fn infer_backbone_config_from_metadata(
    metadata: &HashMap<String, SafetensorsTensorMetadata>,
    max_seq_len: usize,
    hidden_dropout_prob: f64,
) -> Result<Config, MemoryError> {
    let word_embeddings = metadata
        .get(&format!("{BACKBONE_PREFIX}.embeddings.word_embeddings.weight"))
        .ok_or_else(|| {
            MemoryError::Storage(
                "GLiNER weights are missing token_rep_layer.bert_layer.model.embeddings.word_embeddings.weight"
                    .to_string(),
            )
        })?;
    let [vocab_size, hidden_size] = word_embeddings.shape.as_slice() else {
        return Err(MemoryError::Storage(
            "GLiNER word embeddings must be rank-2".to_string(),
        ));
    };

    let intermediate_weight_key =
        format!("{BACKBONE_PREFIX}.encoder.layer.0.intermediate.dense.weight");
    let intermediate_weight = metadata.get(&intermediate_weight_key).ok_or_else(|| {
        MemoryError::Storage(format!(
            "GLiNER weights are missing {intermediate_weight_key}"
        ))
    })?;
    let [intermediate_size, _] = intermediate_weight.shape.as_slice() else {
        return Err(MemoryError::Storage(
            "GLiNER intermediate dense weight must be rank-2".to_string(),
        ));
    };

    let num_hidden_layers = metadata
        .keys()
        .filter_map(|key| {
            key.strip_prefix(&format!("{BACKBONE_PREFIX}.encoder.layer."))
                .and_then(|suffix| suffix.split('.').next())
                .and_then(|index| index.parse::<usize>().ok())
        })
        .max()
        .map(|max_index| max_index + 1)
        .ok_or_else(|| {
            MemoryError::Storage(
                "GLiNER weights do not contain any DeBERTa encoder layers".to_string(),
            )
        })?;

    let num_attention_heads = if hidden_size % 64 == 0 {
        hidden_size / 64
    } else {
        return Err(MemoryError::Storage(format!(
            "cannot infer DeBERTa attention head count from hidden size {hidden_size}"
        )));
    };

    let position_embeddings_key =
        format!("{BACKBONE_PREFIX}.embeddings.position_embeddings.weight");
    let token_type_embeddings_key =
        format!("{BACKBONE_PREFIX}.embeddings.token_type_embeddings.weight");
    let rel_embeddings_key = format!("{BACKBONE_PREFIX}.encoder.rel_embeddings.weight");
    let encoder_layer_norm_key = format!("{BACKBONE_PREFIX}.encoder.LayerNorm.weight");

    let position_biased_input = metadata.contains_key(&position_embeddings_key);
    let type_vocab_size = metadata
        .get(&token_type_embeddings_key)
        .and_then(|entry| entry.shape.first().copied())
        .unwrap_or(0);
    let position_buckets = metadata
        .get(&rel_embeddings_key)
        .and_then(|entry| entry.shape.first().copied())
        .map(|size| (size / 2) as isize);

    Ok(Config {
        vocab_size: *vocab_size,
        hidden_size: *hidden_size,
        num_hidden_layers,
        num_attention_heads,
        intermediate_size: *intermediate_size,
        hidden_act: candle_transformers::models::debertav2::HiddenAct::Gelu,
        hidden_dropout_prob,
        attention_probs_dropout_prob: hidden_dropout_prob,
        max_position_embeddings: if position_biased_input {
            metadata
                .get(&position_embeddings_key)
                .and_then(|entry| entry.shape.first().copied())
                .unwrap_or(FALLBACK_BACKBONE_MAX_POSITION_EMBEDDINGS)
        } else {
            max_seq_len.max(FALLBACK_BACKBONE_MAX_POSITION_EMBEDDINGS)
        },
        type_vocab_size,
        initializer_range: 0.02,
        layer_norm_eps: 1e-7,
        relative_attention: metadata.contains_key(&rel_embeddings_key),
        max_relative_positions: -1,
        pad_token_id: Some(0),
        position_biased_input,
        pos_att_type: vec!["p2c".to_string(), "c2p".to_string()],
        position_buckets,
        share_att_key: Some(true),
        attention_head_size: None,
        embedding_size: None,
        norm_rel_ebd: metadata
            .contains_key(&encoder_layer_norm_key)
            .then(|| "layer_norm".to_string()),
        conv_kernel_size: None,
        conv_groups: None,
        conv_act: None,
        id2label: None,
        label2id: None,
        pooler_dropout: None,
        pooler_hidden_act: None,
        pooler_hidden_size: None,
        cls_dropout: None,
    })
}

fn infer_backbone_config_from_model_name(
    model_name: Option<&str>,
    max_seq_len: usize,
    hidden_dropout_prob: f64,
) -> Result<Config, MemoryError> {
    let normalized = model_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("microsoft/mdeberta-v3-base")
        .to_ascii_lowercase();

    match normalized.as_str() {
        "microsoft/mdeberta-v3-base" | "mdeberta-v3-base" | "deberta-v3-base" => Ok(Config {
            vocab_size: 250_105,
            hidden_size: 768,
            num_hidden_layers: 12,
            num_attention_heads: 12,
            intermediate_size: 3072,
            hidden_act: candle_transformers::models::debertav2::HiddenAct::Gelu,
            hidden_dropout_prob,
            attention_probs_dropout_prob: hidden_dropout_prob,
            max_position_embeddings: max_seq_len.max(FALLBACK_BACKBONE_MAX_POSITION_EMBEDDINGS),
            type_vocab_size: 0,
            initializer_range: 0.02,
            layer_norm_eps: 1e-7,
            relative_attention: true,
            max_relative_positions: -1,
            pad_token_id: Some(0),
            position_biased_input: false,
            pos_att_type: vec!["p2c".to_string(), "c2p".to_string()],
            position_buckets: Some(256),
            share_att_key: Some(true),
            attention_head_size: None,
            embedding_size: None,
            norm_rel_ebd: Some("layer_norm".to_string()),
            conv_kernel_size: None,
            conv_groups: None,
            conv_act: None,
            id2label: None,
            label2id: None,
            pooler_dropout: None,
            pooler_hidden_act: None,
            pooler_hidden_size: None,
            cls_dropout: None,
        }),
        other => Err(MemoryError::Storage(format!(
            "unsupported GLiNER backbone model_name `{other}` without safetensors metadata"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // ── Config inference (pure, no model files) ──────────────────────────────

    fn backbone_metadata(layer_count: usize) -> HashMap<String, SafetensorsTensorMetadata> {
        let mut metadata = HashMap::new();
        metadata.insert(
            format!("{BACKBONE_PREFIX}.embeddings.word_embeddings.weight"),
            SafetensorsTensorMetadata {
                shape: vec![1000, 768],
            },
        );
        metadata.insert(
            format!("{BACKBONE_PREFIX}.encoder.layer.0.intermediate.dense.weight"),
            SafetensorsTensorMetadata {
                shape: vec![3072, 768],
            },
        );
        for layer in 0..layer_count {
            metadata.insert(
                format!("{BACKBONE_PREFIX}.encoder.layer.{layer}.attention.self.query.weight"),
                SafetensorsTensorMetadata {
                    shape: vec![768, 768],
                },
            );
        }
        metadata
    }

    #[test]
    fn infer_backbone_config_from_metadata_recovers_shape_and_depth() {
        let metadata = backbone_metadata(3);
        let config =
            infer_backbone_config_from_metadata(&metadata, 384, 0.1).expect("config inference");

        assert_eq!(config.vocab_size, 1000);
        assert_eq!(config.hidden_size, 768);
        assert_eq!(config.num_hidden_layers, 3);
        assert_eq!(config.num_attention_heads, 12);
        assert_eq!(config.intermediate_size, 3072);
        // No position embeddings in the metadata: fall back to the
        // max-sequence bound instead. The 384 floor is below the 512 fallback,
        // so the fallback wins.
        assert!(!config.position_biased_input);
        assert!(!config.relative_attention);
        assert_eq!(config.max_position_embeddings, 512);
    }

    #[test]
    fn infer_backbone_config_from_metadata_recognizes_position_and_rel_embeddings() {
        let mut metadata = backbone_metadata(2);
        metadata.insert(
            format!("{BACKBONE_PREFIX}.embeddings.position_embeddings.weight"),
            SafetensorsTensorMetadata {
                shape: vec![512, 768],
            },
        );
        metadata.insert(
            format!("{BACKBONE_PREFIX}.encoder.rel_embeddings.weight"),
            SafetensorsTensorMetadata {
                shape: vec![256, 64],
            },
        );

        let config =
            infer_backbone_config_from_metadata(&metadata, 128, 0.1).expect("config inference");
        assert!(config.position_biased_input);
        assert!(config.relative_attention);
        assert_eq!(config.max_position_embeddings, 512);
        // rel_embeddings [buckets*2, head_dim] → buckets = 128.
        assert_eq!(config.position_buckets, Some(128));
    }

    #[test]
    fn infer_backbone_config_from_metadata_rejects_missing_word_embeddings() {
        let mut metadata = backbone_metadata(1);
        metadata.remove(&format!(
            "{BACKBONE_PREFIX}.embeddings.word_embeddings.weight"
        ));
        let error = infer_backbone_config_from_metadata(&metadata, 384, 0.1)
            .expect_err("word embeddings are required");
        assert!(error.to_string().contains("word_embeddings"));
    }

    #[test]
    fn infer_backbone_config_from_metadata_rejects_non_divisible_hidden_size() {
        let mut metadata = backbone_metadata(1);
        metadata.insert(
            format!("{BACKBONE_PREFIX}.embeddings.word_embeddings.weight"),
            SafetensorsTensorMetadata {
                shape: vec![1000, 767], // 767 % 64 != 0
            },
        );
        let error = infer_backbone_config_from_metadata(&metadata, 384, 0.1)
            .expect_err("hidden size 767 cannot divide attention heads");
        assert!(error.to_string().contains("767"));
    }

    #[test]
    fn infer_backbone_config_from_model_name_maps_known_deberta_base() {
        let config =
            infer_backbone_config_from_model_name(Some("microsoft/mdeberta-v3-base"), 384, 0.1)
                .expect("known backbone");
        assert_eq!(config.hidden_size, 768);
        assert_eq!(config.num_hidden_layers, 12);
        assert_eq!(config.vocab_size, 250_105);
        assert!(config.relative_attention);
        assert!(!config.position_biased_input);
        assert_eq!(config.max_position_embeddings, 512);
    }

    #[test]
    fn infer_backbone_config_from_model_name_rejects_unknown_backbones() {
        let error = infer_backbone_config_from_model_name(Some("acme/unknown-backbone"), 384, 0.1)
            .expect_err("unknown backbone must be rejected");
        assert!(error.to_string().contains("acme/unknown-backbone"));
    }

    #[test]
    fn parse_gliner_runtime_config_uses_defaults_and_bounds_seq_len() {
        let config = parse_gliner_runtime_config(
            r#"{"max_len": 128, "dropout": 0.05, "model_name": "deberta-v3-base", "max_width": 8}"#,
            None,
        )
        .expect("runtime config");
        assert_eq!(config.max_span_width, 8);
        assert_eq!(config.backbone.hidden_dropout_prob, 0.05);
        // max_seq_len is bounded below by DEFAULT_MAX_SEQ_LEN (384); the
        // configured 128 is below the floor, so the floor wins.
        assert_eq!(config.max_seq_len, 384);
        assert_eq!(config.head_hidden_size, 512); // default hidden_size
    }

    #[test]
    fn parse_gliner_runtime_config_propagates_invalid_json() {
        assert!(parse_gliner_runtime_config("not json", None).is_err());
    }
}
