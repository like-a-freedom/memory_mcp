use std::path::PathBuf;

use memory_mcp::service::entity_extraction_gliner::CLASSIC_GLINER_SPEC;
use memory_mcp::service::model_artifacts::{
    ArtifactRole, PersistedArtifactState, RevisionState, RevisionStatus, ValidationStatus,
    artifact_identity, persist_state,
};
use tempfile::TempDir;

pub(super) const REVISION: &str = "443d26d654e0324125a96bebd8e796c14ff2efe6";

pub(super) fn gliner_fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/models/ner/urchade--gliner_multi-v2.1")
}

/// Stage the local weights, configuration and companion tokenizer as one verified revision.
pub(super) fn seed_gliner_store(temp_dir: &TempDir, role: ArtifactRole) -> PathBuf {
    let validation_status = match role {
        ArtifactRole::Candidate => ValidationStatus::ReleaseParityVerified,
        ArtifactRole::KnownGood => ValidationStatus::RuntimeRegressionVerified,
        ArtifactRole::Incompatible => panic!("a failed revision needs an incompatibility record"),
    };
    let source = gliner_fixture_dir();
    let store = temp_dir.path().join("ner-store");
    let layout = store.join(CLASSIC_GLINER_SPEC.extractor_id);
    let revision = layout.join("revisions").join(REVISION);
    std::fs::create_dir_all(&revision).expect("create GLiNER revision directory");
    let files: Vec<_> = CLASSIC_GLINER_SPEC.all_requirements().copied().collect();
    for file in &files {
        std::fs::copy(source.join(file.path), revision.join(file.path))
            .unwrap_or_else(|error| panic!("stage GLiNER fixture {}: {error}", file.path));
    }

    let mut state = PersistedArtifactState::new();
    state.revisions.push(RevisionState {
        revision: REVISION.to_string(),
        artifact_identity: artifact_identity(&revision, &files)
            .expect("identify staged GLiNER files"),
        validation_status,
        revision_status: RevisionStatus::Latest,
        activated_at: 1_700_000_000,
        role,
        incompatible: None,
    });
    persist_state(&layout.join("state.json"), &state).expect("persist GLiNER fixture state");
    store
}
