//! Real-fixture Classic GLiNER activation test.
//!
//! This test is `#[ignore]`d by default because it requires the local
//! 1.15 GB `urchade/gliner_multi-v2.1` fixture under
//! `tests/models/ner/urchade--gliner_multi-v2.1`. It seeds a candidate
//! revision, runs the production `build_from_store` path, and verifies that
//! the candidate is promoted to a `RuntimeRegressionVerified` known-good
//! only after a successful construction + smoke inference.

use tempfile::TempDir;

use memory_mcp::config::{ModelBackedNerConfig, NativeGlinerConfig};
use memory_mcp::logging::StdoutLogger;
#[allow(unused_imports)]
use memory_mcp::service::EntityExtractor;
use memory_mcp::service::NerBuildContext;
use memory_mcp::service::entity_extraction_gliner as gliner;
use memory_mcp::service::model_artifacts::{
    ArtifactRole, CapturingSink, HfArtifactFetcher, HfRevisionResolver, ModelProgressSink,
    NerArtifactStore, SystemClock, ValidationStatus, read_state,
};

#[path = "common/gliner_fixture.rs"]
mod gliner_fixture;
use gliner_fixture::{REVISION, seed_gliner_store};

#[tokio::test]
#[ignore = "requires the local Classic GLiNER checkpoint fixture under tests/models/ner/urchade--gliner_multi-v2.1"]
async fn candidate_is_promoted_only_after_real_construction_and_smoke_probe() {
    let temp = TempDir::new().expect("temp dir");
    let store_root = seed_gliner_store(&temp, ArtifactRole::Candidate);
    let state_path = store_root
        .join(gliner::CLASSIC_GLINER_SPEC.extractor_id)
        .join("state.json");
    let staged = read_state(&state_path).expect("read staged state");
    let candidate = staged.candidate().expect("staged candidate");
    assert_eq!(candidate.revision, REVISION);
    assert_eq!(
        candidate.validation_status,
        ValidationStatus::ReleaseParityVerified
    );

    // Use the production store + clock + an inert progress sink.
    let progress: std::sync::Arc<dyn ModelProgressSink> =
        std::sync::Arc::new(CapturingSink::default());
    let store_root_clone = store_root.clone();
    let store = NerArtifactStore::with_parts(
        store_root,
        std::sync::Arc::new(HfRevisionResolver::new().expect("resolver")),
        std::sync::Arc::new(HfArtifactFetcher::new().expect("fetcher")),
        progress,
        std::sync::Arc::new(SystemClock),
    );

    let native = NativeGlinerConfig {
        model: ModelBackedNerConfig {
            cache_dir: Some(store_root_clone),
            labels: vec!["person".to_string()],
            threshold: Some(0.5),
            max_concurrency: 1,
            idle_unload_secs: 0,
        },
        batch_size: 1,
        max_batch_tokens: 128,
        device: memory_mcp::config::GlinerDeviceKind::Cpu,
    };
    let context = NerBuildContext {
        data_dir: temp.path().to_path_buf(),
        logger: StdoutLogger::new("error"),
        progress: std::sync::Arc::new(CapturingSink::default()),
    };
    let extractor = gliner::build_from_store(&native, &context, &store)
        .await
        .expect("build");
    // ADR-0068: the fingerprint is an opaque token. That it names the
    // promoted revision is what this test can still say; *that* the revision
    // was validated is a question for the model-artifact module, and the
    // test below reads it from the persisted state instead.
    let fp = extractor.fingerprint();
    assert!(
        fp.as_str().contains(REVISION),
        "the token must name the promoted revision, got {}",
        fp.as_str()
    );
    // A trivial extract must work after promotion.
    let _ = extractor
        .extract_candidates("Alice Smith from Acme")
        .await
        .expect("extract");

    // State now records the role as KnownGood with RuntimeRegressionVerified.
    let reloaded = read_state(&state_path).expect("read state");
    let promoted = reloaded
        .known_goods()
        .find(|r| r.revision == REVISION)
        .expect("promoted known-good");
    assert_eq!(promoted.role, ArtifactRole::KnownGood);
    assert_eq!(
        promoted.validation_status,
        ValidationStatus::RuntimeRegressionVerified
    );
    assert_eq!(promoted.artifact_identity, candidate.artifact_identity);
}
