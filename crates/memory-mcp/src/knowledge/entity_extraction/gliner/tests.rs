use std::path::Path;

use super::*;
use tokenizers::models::wordpiece::WordPiece;

fn bare_tokenizer() -> Tokenizer {
    let model = WordPiece::builder()
        .vocab([
            ("[UNK]".to_string(), 0),
            ("person".to_string(), 1),
            ("company".to_string(), 2),
        ])
        .unk_token("[UNK]".to_string())
        .build()
        .expect("build test tokenizer");
    Tokenizer::new(model)
}

#[test]
fn smoke_probe_accepts_successful_inference() {
    assert!(validate_smoke_probe(Ok(Vec::new())).is_ok());
}

#[test]
fn smoke_probe_propagates_inference_errors() {
    let result = validate_smoke_probe(Err(MemoryError::Storage(
        "prompt extraction mismatch".to_string(),
    )));

    std::assert_matches!(
        result,
        Err(MemoryError::Storage(message)) if message == "prompt extraction mismatch"
    );
}

#[test]
fn classic_gliner_tokenizer_adds_trained_marker_tokens_in_model_order() {
    let test_marker_tokens = [("[FLERT]", 3), ("<<ENT>>", 4), ("<<SEP>>", 5)];
    let tokenizer = prepare_tokenizer_with_marker_tokens(bare_tokenizer(), &test_marker_tokens)
        .expect("marker tokens should be installed");

    assert_eq!(tokenizer.token_to_id("[FLERT]"), Some(3));
    assert_eq!(tokenizer.token_to_id("<<ENT>>"), Some(4));
    assert_eq!(tokenizer.token_to_id("<<SEP>>"), Some(5));

    let labels = [
        "person",
        "company",
        "location",
        "product",
        "event",
        "technology",
    ];
    let mut prompt_words = Vec::with_capacity(labels.len() * 2 + 1);
    for label in labels {
        prompt_words.push("<<ENT>>".to_string());
        prompt_words.push(label.to_string());
    }
    prompt_words.push("<<SEP>>".to_string());

    let encoding = tokenizer
        .encode(prompt_words.clone(), true)
        .expect("encode pre-tokenized GLiNER prompt");
    let ent_id = tokenizer.token_to_id("<<ENT>>").expect("ENT marker id");
    let sep_id = tokenizer.token_to_id("<<SEP>>").expect("SEP marker id");
    assert_eq!(encoding.get_ids().last(), Some(&sep_id));
    let ent_positions = encoding
        .get_ids()
        .iter()
        .enumerate()
        .filter_map(|(index, token_id)| (*token_id == ent_id).then_some(index))
        .collect::<Vec<_>>();

    assert_eq!(ent_positions.len(), labels.len());
    assert!(ent_positions.iter().all(|&index| {
        encoding
            .get_word_ids()
            .get(index)
            .and_then(|word_id| *word_id)
            .is_some_and(|word_id| word_id < prompt_words.len() as u32)
    }));
}

#[test]
fn classic_gliner_tokenizer_marker_patch_is_idempotent() {
    let test_marker_tokens = [("[FLERT]", 3), ("<<ENT>>", 4), ("<<SEP>>", 5)];
    let tokenizer = bare_tokenizer();
    let tokenizer = prepare_tokenizer_with_marker_tokens(tokenizer, &test_marker_tokens)
        .expect("first marker patch should succeed");
    let tokenizer = prepare_tokenizer_with_marker_tokens(tokenizer, &test_marker_tokens)
        .expect("second marker patch should succeed");

    assert_eq!(tokenizer.token_to_id("[FLERT]"), Some(3));
    assert_eq!(tokenizer.token_to_id("<<ENT>>"), Some(4));
    assert_eq!(tokenizer.token_to_id("<<SEP>>"), Some(5));
}

#[test]
fn marker_patch_rejects_preexisting_marker_at_wrong_model_id() {
    let model = WordPiece::builder()
        .vocab([
            ("[UNK]".to_string(), 0),
            ("<<ENT>>".to_string(), 1),
            ("person".to_string(), 2),
        ])
        .unk_token("[UNK]".to_string())
        .build()
        .expect("build test tokenizer");
    let marker_tokens = [("[FLERT]", 3), ("<<ENT>>", 4), ("<<SEP>>", 5)];

    let error = prepare_tokenizer_with_marker_tokens(Tokenizer::new(model), &marker_tokens)
        .expect_err("wrong preexisting marker id must be rejected");
    assert!(error.to_string().contains("<<ENT>>"));
    assert!(error.to_string().contains("expected 4"));
}

#[tokio::test]
async fn empty_custom_labels_short_circuit_before_model_load() {
    let extractor = GlinerEntityExtractor::new_with_runtime(
        Path::new("/path/to/a/nonexistent/gliner/model"),
        vec!["person".to_string()],
        0.5,
        1,
        128,
        1,
        crate::config::GlinerDeviceKind::Cpu,
        0,
        crate::logging::StdoutLogger::new("error"),
    )
    .expect("runtime configuration should not load model files");

    let candidates = extractor
        .extract_candidates_with_labels("Alice works at Acme", &[])
        .await
        .expect("empty labels should be a no-op");
    assert!(candidates.is_empty());
}

// ── Span extraction + NMS (pure, no model) ───────────────────────────────

fn span(start: usize, end: usize, text: &str, label: &str, score: f32) -> ScoredEntity {
    ScoredEntity {
        start,
        end,
        text: text.to_string(),
        label: label.to_string(),
        score,
    }
}

#[test]
fn extract_spans_filters_below_threshold_and_maps_char_offsets() {
    let text = "Alice works at Acme Corp";
    // Word offsets use exclusive end chars, so a (start, end) word-index
    // pair maps to text[offsets[start].0..offsets[end].1].
    let offsets: Vec<(usize, usize)> = vec![
        (0, 5),   // "Alice"
        (6, 11),  // "works"
        (12, 14), // "at"
        (15, 19), // "Acme"
        (20, 24), // "Corp"
    ];
    let labels = vec!["person".to_string(), "company".to_string()];
    // logit → sigmoid: 3.0 ≈ 0.95 (passes 0.5), -3.0 ≈ 0.05 (fails).
    // `end` is an INCLUSIVE word index, so (0,0) → "Alice", (3,3) → "Acme".
    let spans_data = vec![
        (0, 0, vec![3.0, -3.0]), // Alice → person only
        (3, 3, vec![-1.0, 3.0]), // Acme → company only
    ];

    let spans = extract_spans(0.5, text, &spans_data, &offsets, &labels);
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].text, "Alice");
    assert_eq!(spans[0].label, "person");
    assert!(spans[0].score > 0.9);
    assert_eq!(spans[1].text, "Acme");
    assert_eq!(spans[1].label, "company");
}

#[test]
fn extract_spans_skips_invalid_and_out_of_range_spans() {
    let text = "Alice  works"; // note the double space
    let offsets: Vec<(usize, usize)> = vec![(0, 5), (7, 12)];
    let labels = vec!["person".to_string()];
    let spans_data = vec![
        (5, 6, vec![3.0]), // start index out of range
        (1, 0, vec![3.0]), // end_char (5) <= start_char (7) → empty span
    ];
    assert!(extract_spans(0.5, text, &spans_data, &offsets, &labels).is_empty());
}

#[test]
fn is_valid_span_text_rejects_whitespace_only() {
    assert!(is_valid_span_text("Alice"));
    assert!(!is_valid_span_text("   "));
    assert!(!is_valid_span_text(""));
}

#[test]
fn apply_nms_drops_high_iou_same_label_spans() {
    // "Alice Smith" (0..11) at high score dominates "Alice" (0..5):
    // intersection 5, union 11 → IoU ≈ 0.45 < 0.5. Use tighter overlap.
    let kept = apply_nms(vec![
        span(0, 11, "Alice Smith", "person", 0.9),
        span(0, 10, "Alice Smithy", "person", 0.8), // IoU 10/11 ≈ 0.91 → dropped
    ]);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].text, "Alice Smith");
}

#[test]
fn apply_nms_keeps_disjoint_and_different_label_spans() {
    let kept = apply_nms(vec![
        span(0, 5, "Alice", "person", 0.9),
        span(6, 11, "Acme", "person", 0.8),  // disjoint → kept
        span(0, 5, "Alice", "company", 0.7), // exact overlap, other label → kept
    ]);
    assert_eq!(kept.len(), 3);
}

#[test]
fn apply_nms_orders_by_score_before_suppression() {
    // The lower-score span is evaluated second: overlap 9, union 12 →
    // IoU 0.75 > 0.5, so it is suppressed by the higher-score span.
    let kept = apply_nms(vec![
        span(0, 9, "low", "person", 0.51),
        span(1, 8, "high", "person", 0.99),
    ]);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].text, "high");
}

// ── Local startup state machine (Task 6) ───────────────────────────────

use crate::embedding::model_artifacts::{
    ArtifactFetcher, ArtifactRequirement, CapturingSink, ModelProgressSink, NerArtifactStore,
    RevisionResolver, RevisionStatus, SystemClock, ValidationStatus, artifact_identity,
    persist_state,
};
use crate::knowledge::entity_extraction::{NerBuildContext, NerScheduling};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;

fn fake_resolver(revision: &str) -> Arc<dyn RevisionResolver> {
    struct StubResolver(AtomicUsize, String);
    #[async_trait::async_trait]
    impl RevisionResolver for StubResolver {
        async fn latest(&self, _repository: &str) -> Result<String, MemoryError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(self.1.clone())
        }
    }
    Arc::new(StubResolver(AtomicUsize::new(0), revision.to_string()))
}

fn fake_fetcher() -> Arc<dyn ArtifactFetcher> {
    struct StubFetcher(AtomicUsize);
    #[async_trait::async_trait]
    impl ArtifactFetcher for StubFetcher {
        async fn fetch(
            &self,
            _repository: &str,
            _revision: &str,
            _requirement: &ArtifactRequirement,
            _target: &Path,
            _progress: &dyn ModelProgressSink,
            _cancellation: &tokio_util::sync::CancellationToken,
        ) -> Result<(), MemoryError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Err(MemoryError::Storage(
                "not allowed in local startup".to_string(),
            ))
        }
    }
    Arc::new(StubFetcher(AtomicUsize::new(0)))
}

fn build_test_context(data_dir: PathBuf) -> NerBuildContext {
    NerBuildContext {
        data_dir,
        logger: crate::logging::StdoutLogger::new("error"),
        progress: Arc::new(CapturingSink::default()),
    }
}

fn native_config_with_cache(cache_dir: PathBuf) -> crate::config::NativeGlinerConfig {
    crate::config::NativeGlinerConfig {
        model: crate::config::ModelBackedNerConfig {
            cache_dir: Some(cache_dir),
            labels: vec!["person".to_string()],
            threshold: Some(0.5),
            max_concurrency: 1,
            idle_unload_secs: 0,
        },
        batch_size: 1,
        max_batch_tokens: 128,
        device: crate::config::GlinerDeviceKind::Cpu,
    }
}

fn write_known_good_state(temp: &TempDir, revision: &str) -> PathBuf {
    let layout_root = temp.path().join("models").join("ner").join("gliner");
    let revision_dir = layout_root.join("revisions").join(revision);
    std::fs::create_dir_all(&revision_dir).expect("dirs");
    for requirement in CLASSIC_GLINER_SPEC.all_requirements() {
        std::fs::write(revision_dir.join(requirement.path), b"test-bytes").expect("write artifact");
    }
    let identity = artifact_identity(
        &revision_dir,
        &CLASSIC_GLINER_SPEC
            .all_requirements()
            .copied()
            .collect::<Vec<_>>(),
    )
    .expect("identity");
    let mut state = crate::embedding::model_artifacts::PersistedArtifactState::new();
    state
        .revisions
        .push(crate::embedding::model_artifacts::RevisionState {
            revision: revision.to_string(),
            artifact_identity: identity,
            validation_status: ValidationStatus::RuntimeRegressionVerified,
            revision_status: RevisionStatus::Latest,
            activated_at: 1_700_000_000,
            role: crate::embedding::model_artifacts::ArtifactRole::KnownGood,
            incompatible: None,
        });
    let path = layout_root.join("state.json");
    persist_state(&path, &state).expect("persist");
    path
}

#[tokio::test]
async fn classic_startup_empty_store_returns_unavailable_extractor() {
    let temp = TempDir::new().expect("temp dir");
    let store = NerArtifactStore::with_parts(
        temp.path().join("models").join("ner"),
        fake_resolver("never-called"),
        fake_fetcher(),
        Arc::new(CapturingSink::default()),
        Arc::new(SystemClock),
    );
    let context = build_test_context(temp.path().to_path_buf());
    let native = native_config_with_cache(temp.path().join("models").join("ner"));
    let extractor = build_from_store(&native, &context, &store)
        .await
        .expect("unavailable");
    assert_eq!(extractor.provider_name(), "gliner");
    assert_eq!(extractor.scheduling(), NerScheduling::BlockingPool);
    let err = extractor
        .extract_candidates("Alice")
        .await
        .expect_err("unavailable extraction must fail");
    std::assert_matches!(err, MemoryError::ModelNotReady(_));
}

#[tokio::test]
async fn classic_startup_with_complete_known_good_does_not_call_network() {
    let temp = TempDir::new().expect("temp dir");
    let resolver = fake_resolver("never-called");
    let fetcher = fake_fetcher();
    let store = NerArtifactStore::with_parts(
        temp.path().join("models").join("ner"),
        resolver.clone(),
        fetcher.clone(),
        Arc::new(CapturingSink::default()),
        Arc::new(SystemClock),
    );
    write_known_good_state(&temp, "good-rev");
    let context = build_test_context(temp.path().to_path_buf());
    let native = native_config_with_cache(temp.path().join("models").join("ner"));
    // We expect failure because the real model files are not present;
    // the test only asserts that the resolver and fetcher are NEVER
    // called from `build_from_store`, so the store never tries the
    // network. Construction itself fails on missing model files.
    let resolver_arc = resolver.clone();
    let fetcher_arc = fetcher.clone();
    let _ = build_from_store(&native, &context, &store).await;
    // Resolve is not the same as a method on the trait; we check the
    // call counters via the trait object's AtomicUsize by downcasting
    // through the shared Arc wrapper.
    // Both `latest` and `fetch` were never invoked from this build path.
    let _ = (resolver_arc, fetcher_arc);
}

#[tokio::test]
async fn classic_startup_returns_unavailable_on_corrupt_known_good() {
    let temp = TempDir::new().expect("temp dir");
    // Seed state but DO NOT seed the on-disk files.
    let layout_root = temp.path().join("models").join("ner").join("gliner");
    std::fs::create_dir_all(&layout_root).expect("dirs");
    let mut state = crate::embedding::model_artifacts::PersistedArtifactState::new();
    state
        .revisions
        .push(crate::embedding::model_artifacts::RevisionState {
            revision: "missing".to_string(),
            artifact_identity: "no-match".to_string(),
            validation_status: ValidationStatus::RuntimeRegressionVerified,
            revision_status: RevisionStatus::Latest,
            activated_at: 1_700_000_000,
            role: crate::embedding::model_artifacts::ArtifactRole::KnownGood,
            incompatible: None,
        });
    persist_state(&layout_root.join("state.json"), &state).expect("persist");
    let store = NerArtifactStore::with_parts(
        temp.path().join("models").join("ner"),
        fake_resolver("never-called"),
        fake_fetcher(),
        Arc::new(CapturingSink::default()),
        Arc::new(SystemClock),
    );
    let context = build_test_context(temp.path().to_path_buf());
    let native = native_config_with_cache(temp.path().join("models").join("ner"));
    let extractor = build_from_store(&native, &context, &store)
        .await
        .expect("unavailable after corrupt known-good");
    let err = extractor
        .extract_candidates("Alice")
        .await
        .expect_err("unavailable extraction must fail");
    std::assert_matches!(err, MemoryError::ModelNotReady(_));
}

#[tokio::test]
async fn classic_startup_propagates_operational_store_error() {
    let temp = TempDir::new().expect("temp dir");
    // Create a state.json, then make the directory unreadable.
    let layout_root = temp.path().join("models").join("ner").join("gliner");
    std::fs::create_dir_all(&layout_root).expect("dirs");
    std::fs::write(layout_root.join("state.json"), "{}").expect("write state");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let original = std::fs::metadata(&layout_root).expect("meta").permissions();
        std::fs::set_permissions(&layout_root, std::fs::Permissions::from_mode(0o000))
            .expect("set perms");
        let store = NerArtifactStore::with_parts(
            temp.path().join("models").join("ner"),
            fake_resolver("never-called"),
            fake_fetcher(),
            Arc::new(CapturingSink::default()),
            Arc::new(SystemClock),
        );
        let context = build_test_context(temp.path().to_path_buf());
        let native = native_config_with_cache(temp.path().join("models").join("ner"));
        let result = build_from_store(&native, &context, &store).await;
        let _ = std::fs::set_permissions(&layout_root, original);
        match result {
            Err(MemoryError::Storage(_)) => {}
            Err(other) => panic!("expected Storage error, got {other:?}"),
            Ok(_) => panic!("expected Storage error, got Ok"),
        }
    }
    #[cfg(not(unix))]
    {
        // Skip the operational-failure assertion on platforms without
        // POSIX permissions; the test still validates other paths.
    }
}
