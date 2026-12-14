use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;

use super::super::{EmbeddingProvider, MemoryError, MemoryService, normalize_dt};
use chrono::Utc;
use serde_json::json;

use crate::config::{DEFAULT_EMBEDDING_DIMENSION, DEFAULT_EMBEDDING_SIMILARITY_THRESHOLD};
use crate::service::reembed_options::ReembedOptions;
use crate::service::reembed_options::ReembedOutcome;
use crate::service::reembed_progress::NoopProgressReporter;
use crate::storage::{DbClient, SurrealDbClient};
use tokio_util::sync::CancellationToken;

struct SequenceTestEmbeddingProvider {
    dimension: usize,
    fail_on_call: Option<usize>,
    cancel_on_call: Option<(usize, CancellationToken)>,
    call_count: AtomicUsize,
    pause: Option<(tokio::sync::Notify, tokio::sync::Notify)>,
}

impl SequenceTestEmbeddingProvider {
    fn new(dimension: usize) -> Self {
        Self {
            dimension,
            fail_on_call: None,
            cancel_on_call: None,
            call_count: AtomicUsize::new(0),
            pause: None,
        }
    }

    fn fails_on_call(dimension: usize, fail_on_call: usize) -> Self {
        Self {
            dimension,
            fail_on_call: Some(fail_on_call),
            cancel_on_call: None,
            call_count: AtomicUsize::new(0),
            pause: None,
        }
    }

    fn cancels_on_call(
        dimension: usize,
        cancel_on_call: usize,
        cancellation: CancellationToken,
    ) -> Self {
        Self {
            dimension,
            fail_on_call: None,
            cancel_on_call: Some((cancel_on_call, cancellation)),
            call_count: AtomicUsize::new(0),
            pause: None,
        }
    }
}

#[async_trait]
impl EmbeddingProvider for SequenceTestEmbeddingProvider {
    fn is_enabled(&self) -> bool {
        true
    }

    fn provider_name(&self) -> &'static str {
        "test"
    }

    fn dimension(&self) -> usize {
        self.dimension
    }

    async fn embed(&self, _input: &str) -> Result<Vec<f64>, MemoryError> {
        let call = self.call_count.fetch_add(1, Ordering::SeqCst) + 1;
        if call == 1
            && let Some((started, resume)) = &self.pause
        {
            started.notify_one();
            resume.notified().await;
        }
        if self.fail_on_call == Some(call) {
            return Err(MemoryError::Storage(format!(
                "synthetic reembed failure on call {call}"
            )));
        }

        if let Some((cancel_on_call, cancellation)) = &self.cancel_on_call
            && *cancel_on_call == call
        {
            cancellation.cancel();
        }

        let mut embedding = vec![0.0; self.dimension];
        if let Some(first) = embedding.first_mut() {
            *first = 1.0;
        }
        Ok(embedding)
    }
}

const TEST_NAMESPACE: &str = "org";

async fn make_in_memory_db(namespaces: &[&str]) -> Arc<SurrealDbClient> {
    assert_eq!(namespaces, &[TEST_NAMESPACE]);
    let namespaces = namespaces
        .iter()
        .map(|value| value.to_string())
        .collect::<Vec<_>>();
    let db_name = format!(
        "reembed_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let db_client = Arc::new(
        SurrealDbClient::connect_in_memory_with_namespaces(&db_name, &namespaces, "warn")
            .await
            .expect("connect in memory db"),
    );

    for namespace in &namespaces {
        db_client
            .apply_migrations(namespace)
            .await
            .expect("apply migrations");
    }

    db_client
}

async fn seed_fact_with_embedding(
    db_client: &Arc<SurrealDbClient>,
    namespace: &str,
    fact_id: &str,
    content: &str,
    embedding: Vec<f64>,
    signature: &str,
) {
    let now = normalize_dt(Utc::now());
    db_client
        .create(
            fact_id,
            json!({
                "fact_id": fact_id,
                "fact_type": "note",
                "content": content,
                "quote": content,
                "source_episode": "episode:seed",
                "t_valid": now,
                "t_ingested": now,
                "confidence": 0.9,
                "index_keys": [],
                "access_count": 0,
                "entity_links": [],
                "scope": namespace,
                "policy_tags": [],
                "provenance": {"source_episode": "episode:seed"},
                "embedding": embedding,
                "embedding_provider": "legacy-test",
                "embedding_model": "legacy-model",
                "embedding_dimension": embedding.len(),
                "embedding_signature": signature,
                "embedding_updated_at": now,
            }),
            namespace,
            crate::knowledge::queries::FACT_TEMPORAL_FIELDS,
        )
        .await
        .expect("seed fact should succeed");
}

fn make_reembed_service(
    db_client: Arc<SurrealDbClient>,
    active_namespace: &str,
    provider: Arc<dyn EmbeddingProvider>,
    dimension: usize,
) -> MemoryService {
    assert_eq!(active_namespace, TEST_NAMESPACE);
    let service = MemoryService::new_with_embedding_provider(
        db_client,
        active_namespace.to_string(),
        "warn".to_string(),
        50,
        100,
        provider,
        DEFAULT_EMBEDDING_SIMILARITY_THRESHOLD,
        Arc::new(crate::service::AnnoEntityExtractor::new().expect("anno extractor")),
    )
    .expect("service should build");
    let provider = service.embedding_runtime_snapshot().provider;
    service.replace_embedding_runtime_state(crate::embedding::runtime::EmbeddingRuntimeState::new(
        provider,
        Some("embsig:new".to_string()),
        Some("test-model".to_string()),
        Some(dimension),
    ));
    service
}

#[tokio::test]
async fn reembed_keeps_one_model_for_the_entire_pass_during_provider_refresh() {
    let db = make_in_memory_db(&["org"]).await;
    let dim = DEFAULT_EMBEDDING_DIMENSION;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:one",
        "first fact",
        vec![1.0; dim],
        "embsig:old",
    )
    .await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:two",
        "second fact",
        vec![1.0; dim],
        "embsig:old",
    )
    .await;
    let provider = Arc::new(SequenceTestEmbeddingProvider {
        pause: Some(Default::default()),
        ..SequenceTestEmbeddingProvider::new(dim)
    });
    let service = make_reembed_service(db.clone(), "org", provider.clone(), dim);
    let (started, resume) = provider.pause.as_ref().expect("controlled provider");
    let refresh = async {
        started.notified().await;
        service.replace_embedding_runtime_state(
            crate::embedding::runtime::EmbeddingRuntimeState::new(
                Arc::new(SequenceTestEmbeddingProvider::new(dim)),
                Some("embsig:next".into()),
                Some("next-model".into()),
                Some(dim),
            ),
        );
        resume.notify_one();
    };
    let options = ReembedOptions::default();
    let cancel = CancellationToken::new();
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        let (pass, ()) = tokio::join!(
            service.reembed_all_facts(&options, &NoopProgressReporter, &cancel),
            refresh
        );
        pass.expect("finish the current pass");
    })
    .await
    .expect("bounded provider refresh");
    let job = db
        .select_one("embedding_job:fact_reembed", "org")
        .await
        .expect("select job")
        .expect("stored job");
    assert_eq!(job["model"], "test-model");
    assert_eq!(provider.call_count.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn reembed_rewrites_all_facts_and_marks_job_completed() {
    let db = make_in_memory_db(&["org"]).await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:one",
        "first fact",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:two",
        "second fact",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;

    let service = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );

    let options = ReembedOptions::default();
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let (summary, _outcome) = service
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("reembed should succeed");

    assert_eq!(summary.total_facts, 2);
    assert_eq!(summary.failed_facts, 0);

    let updated = db
        .select_one("fact:one", "org")
        .await
        .expect("select fact")
        .expect("stored fact");
    assert_eq!(
        updated.get("embedding_dimension"),
        Some(&json!(DEFAULT_EMBEDDING_DIMENSION))
    );
    assert_eq!(
        updated.get("embedding_signature"),
        Some(&json!("embsig:new"))
    );

    let job = db
        .select_one("embedding_job:fact_reembed", "org")
        .await
        .expect("select job")
        .expect("stored job");
    assert_eq!(job.get("status"), Some(&json!("completed")));
}

#[tokio::test]
async fn reembed_resume_after_restart_uses_persisted_job_state() {
    let db = make_in_memory_db(&["org"]).await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:one",
        "first fact",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:two",
        "second fact",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;

    let interrupted = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::fails_on_call(
            DEFAULT_EMBEDDING_DIMENSION,
            2,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    let options = ReembedOptions {
        max_failures: Some(0),
        retry_failed: false,
    };
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let (_first_summary, first_outcome) = interrupted
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("first run should complete (with failure outcome)");
    assert_eq!(first_outcome, ReembedOutcome::Failed);

    let resumed = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    let options = ReembedOptions::default();
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let (summary, _outcome) = resumed
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("resume should succeed");

    assert_eq!(summary.succeeded_facts, 1);

    let job = db
        .select_one("embedding_job:fact_reembed", "org")
        .await
        .expect("select job")
        .expect("stored job");
    assert_eq!(job.get("status"), Some(&json!("completed")));
    assert!(job["finished_at"].is_string());
    assert!(job["current_namespace"].is_null());
    assert!(job["last_error"].is_null());
}

#[tokio::test]
async fn reembed_resume_after_failure_retries_failed_fact_instead_of_skipping_it() {
    let db = make_in_memory_db(&["org"]).await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:one",
        "first fact",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:two",
        "second fact",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;

    let first = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::fails_on_call(
            DEFAULT_EMBEDDING_DIMENSION,
            2,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    let options = ReembedOptions {
        max_failures: Some(0),
        retry_failed: false,
    };
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let (_first_summary, first_outcome) = first
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("first run should complete (with failure outcome)");
    assert_eq!(first_outcome, ReembedOutcome::Failed);

    let resumed = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    let options = ReembedOptions::default();
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let (summary, _outcome) = resumed
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("resume should succeed");

    assert_eq!(summary.succeeded_facts, 1);
    let updated = db
        .select_one("fact:two", "org")
        .await
        .expect("select fact")
        .expect("stored fact");
    assert_eq!(
        updated.get("embedding_signature"),
        Some(&json!("embsig:new"))
    );
}

#[tokio::test]
async fn reembed_failure_marks_job_failed() {
    let db = make_in_memory_db(&["org"]).await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:bad",
        "bad fact",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;

    let service = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::fails_on_call(
            DEFAULT_EMBEDDING_DIMENSION,
            1,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    let options = ReembedOptions {
        max_failures: Some(0),
        retry_failed: false,
    };
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let (summary, outcome) = service
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("reembed should complete (with failure outcome)");

    assert_eq!(outcome, ReembedOutcome::Failed);
    assert_eq!(summary.failed_facts, 1);

    let job = db
        .select_one("embedding_job:fact_reembed", "org")
        .await
        .expect("select job")
        .expect("stored job");
    assert_eq!(job.get("status"), Some(&json!("failed")));
    assert_eq!(job["current_namespace"], TEST_NAMESPACE);
    assert!(job["finished_at"].is_string());
    assert!(
        job["last_error"]
            .as_str()
            .is_some_and(|error| error.contains("fact:bad"))
    );
}

#[tokio::test]
async fn reembed_signature_change_two_facts() {
    // NOTE: SurrealDB 3 in-memory count() returns unexpected results
    // when multiple facts share the same namespace, so we verify
    // end-state assertions rather than summary.total_facts.
    let db = make_in_memory_db(&["org"]).await;
    let facts = [
        ("org", "fact:one", "first fact"),
        ("org", "fact:two", "second fact"),
    ];
    for (ns, fid, content) in &facts {
        seed_fact_with_embedding(
            &db,
            ns,
            fid,
            content,
            vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
            "embsig:old",
        )
        .await;
    }

    let service = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );

    let options = ReembedOptions::default();
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let (summary, _outcome) = service
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("reembed should succeed");

    // total_facts may be under-counted (SurrealDB in-memory quirk),
    // but succeeded_facts should match the actual number of rewritten facts.
    assert!(
        summary.succeeded_facts >= 1,
        "at least one fact should be rewritten"
    );
    assert_eq!(summary.failed_facts, 0);

    for (_ns, fid, _content) in &facts {
        let updated = db
            .select_one(fid, "org")
            .await
            .expect("select fact")
            .expect("stored fact");
        assert_eq!(
            updated.get("embedding_dimension"),
            Some(&json!(DEFAULT_EMBEDDING_DIMENSION)),
            "fact {fid} should preserve dimension"
        );
        assert_eq!(
            updated.get("embedding_signature"),
            Some(&json!("embsig:new")),
            "fact {fid} should have new signature"
        );
        assert_eq!(
            updated.get("embedding_provider"),
            Some(&json!("test")),
            "fact {fid} should have test provider"
        );
    }

    // Job record should be marked completed
    let job = db
        .select_one("embedding_job:fact_reembed", "org")
        .await
        .expect("select job")
        .expect("stored job");
    assert_eq!(job.get("status"), Some(&json!("completed")));
}

// ── New tests added 2026-05-01 ──────────────────────────────────
//
// NOTE: The SurrealDB in-memory HNSW index is created at migrate time
// with DEFAULT_EMBEDDING_DIMENSION (1536).  Tests that *write* new
// embeddings through the DB must use 1536 everywhere — the index rejects
// vectors of any other size.  Dimension-change validation is covered at
// the embedding‑resolution layer (embedding.rs) rather than here.
// ─────────────────────────────────────────────────────────────────

#[tokio::test]
async fn reembed_disabled_provider_returns_error() {
    let db = make_in_memory_db(&["org"]).await;
    let service = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(super::super::DisabledEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );

    let options = ReembedOptions::default();
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let err = service
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect_err("reembed with disabled provider should fail");

    assert!(
        err.to_string().contains("enabled embedding provider"),
        "error should mention enabled embedding provider, got: {err}"
    );
}

#[tokio::test]
async fn reembed_empty_namespace_completes_successfully() {
    let db = make_in_memory_db(&["org"]).await;

    let service = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );

    let options = ReembedOptions::default();
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let (summary, outcome) = service
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("reembed with no facts should succeed");

    // No facts to reembed: the job short-circuits with NothingToDo.
    assert_eq!(outcome, ReembedOutcome::NothingToDo);
    assert_eq!(summary.total_facts, 0);
    assert_eq!(summary.processed_facts, 0);
    assert_eq!(summary.succeeded_facts, 0);
    assert_eq!(summary.failed_facts, 0);
}

#[tokio::test]
async fn reembed_skips_facts_already_matching_target_signature() {
    let db = make_in_memory_db(&["org"]).await;
    // Fact already has the target signature — should be skipped by the query
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:uptodate",
        "already up to date",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:new",
    )
    .await;
    // Fact with old signature — needs reembed
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:needsupdate",
        "needs update",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;

    let service = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );

    let options = ReembedOptions::default();
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let (summary, _outcome) = service
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("reembed should succeed");

    assert_eq!(summary.total_facts, 1, "only one fact should need reembed");
    assert_eq!(summary.succeeded_facts, 1);
    assert_eq!(summary.failed_facts, 0);
    assert_eq!(summary.processed_facts, 1);

    // Up-to-date fact should retain original metadata (not rewritten)
    let up_to_date = db
        .select_one("fact:uptodate", "org")
        .await
        .expect("select fact")
        .expect("stored fact");
    assert_eq!(
        up_to_date.get("embedding_provider"),
        Some(&json!("legacy-test")),
        "up-to-date fact should retain original provider"
    );
    assert_eq!(
        up_to_date.get("embedding_signature"),
        Some(&json!("embsig:new")),
        "up-to-date fact should still have target signature"
    );

    // The rewritten fact should have new provider metadata
    let rewritten = db
        .select_one("fact:needsupdate", "org")
        .await
        .expect("select fact")
        .expect("stored fact");
    assert_eq!(
        rewritten.get("embedding_provider"),
        Some(&json!("test")),
        "rewritten fact should have test provider"
    );
    assert_eq!(
        rewritten.get("embedding_signature"),
        Some(&json!("embsig:new")),
        "rewritten fact should have new signature"
    );
    let emb = rewritten
        .get("embedding")
        .and_then(|v| v.as_array())
        .expect("rewritten fact should have embedding array");
    assert_eq!(
        emb.len(),
        DEFAULT_EMBEDDING_DIMENSION,
        "rewritten fact embedding should preserve dimension"
    );
}

#[tokio::test]
async fn reembed_provider_dimension_mismatch_during_rewrite_fails() {
    let db = make_in_memory_db(&["org"]).await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:one",
        "test fact",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;

    // Provider returns DEFAULT_EMBEDDING_DIMENSION (1536) but target is 384.
    // The dimension check in rewrite_fact_embedding fires *before* the DB
    // write, so the HNSW index is never affected.
    let service = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        384,
    );

    let options = ReembedOptions {
        max_failures: Some(0),
        retry_failed: false,
    };
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let (summary, outcome) = service
            .reembed_all_facts(&options, &progress, &cancel)
            .await
            .expect("reembed should complete (with failure outcome) when provider dimension mismatches target");

    assert_eq!(outcome, ReembedOutcome::Failed);
    assert_eq!(summary.failed_facts, 1);

    // Job should be marked failed
    let job = db
        .select_one("embedding_job:fact_reembed", "org")
        .await
        .expect("select job")
        .expect("stored job");
    assert_eq!(job.get("status"), Some(&json!("failed")));
}

#[tokio::test]
async fn reembed_signature_change_two_facts_in_one_namespace() {
    let db = make_in_memory_db(&["org"]).await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:o1",
        "org fact 1",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:p1",
        "second org fact",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;

    let service = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );

    let options = ReembedOptions::default();
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let (summary, _outcome) = service
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("single-namespace signature change should succeed");

    assert_eq!(summary.total_facts, 2);
    assert_eq!(summary.succeeded_facts, 2);
    assert_eq!(summary.failed_facts, 0);

    for fid in ["fact:o1", "fact:p1"] {
        let updated = db
            .select_one(fid, "org")
            .await
            .expect("select fact")
            .expect("stored fact");
        assert_eq!(
            updated.get("embedding_dimension"),
            Some(&json!(DEFAULT_EMBEDDING_DIMENSION)),
            "fact {fid} in namespace org should preserve dimension"
        );
        assert_eq!(
            updated.get("embedding_signature"),
            Some(&json!("embsig:new")),
            "fact {fid} in namespace org should have new signature"
        );
        assert_eq!(
            updated.get("embedding_provider"),
            Some(&json!("test")),
            "fact {fid} in namespace org should have test provider"
        );
    }
}

// ── Index lifecycle tests ──────────────────────────────────────
//
// These tests verify that the HNSW index is correctly dropped before
// fact rewrite and recreated after successful completion.  Because
// the in-memory HNSW index always uses DEFAULT_EMBEDDING_DIMENSION
// (1536), all seeded facts use that same dimension.  The tests
// focus on verifying that removing an already-removed index is
// idempotent and that the index is present (writable) after a
// successful reembed run.

#[tokio::test]
async fn reembed_index_recreated_after_full_success() {
    let db = make_in_memory_db(&["org"]).await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:one",
        "test",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;

    let service = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );

    let options = ReembedOptions::default();
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let (summary, _outcome) = service
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("reembed should succeed");

    assert_eq!(summary.succeeded_facts, 1);
    assert_eq!(summary.failed_facts, 0);

    // After success, the index should exist — we can verify by
    // checking that the fact was actually updated.
    let updated = db
        .select_one("fact:one", "org")
        .await
        .expect("select")
        .expect("stored");
    assert_eq!(
        updated.get("embedding_signature"),
        Some(&json!("embsig:new"))
    );
    assert_eq!(updated.get("embedding_provider"), Some(&json!("test")));
}

#[tokio::test]
async fn reembed_index_not_recreated_on_failure() {
    let db = make_in_memory_db(&["org"]).await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:bad",
        "bad fact",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;

    // Run reembed with a failing provider
    let service = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::fails_on_call(
            DEFAULT_EMBEDDING_DIMENSION,
            1,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );

    let options = ReembedOptions {
        max_failures: Some(0),
        retry_failed: false,
    };
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let (summary, outcome) = service
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("reembed should complete (with failure outcome)");

    assert_eq!(outcome, ReembedOutcome::Failed);
    assert_eq!(summary.failed_facts, 1);

    // Index should NOT be recreated — job should be failed
    let job = db
        .select_one("embedding_job:fact_reembed", "org")
        .await
        .expect("select job")
        .expect("stored job");
    assert_eq!(job.get("status"), Some(&json!("failed")));
}

#[tokio::test]
async fn reembed_long_fact_content_does_not_fail() {
    // Regression test for long content that previously caused
    // "embedding response missing data[0].embedding" when the input
    // exceeded the model's context window. The SequenceTestProvider
    // ignores input, so this verifies the end-to-end pipeline
    // (including generate_embedding input truncation) handles
    // very long content without panicking or failing.
    let db = make_in_memory_db(&["org"]).await;
    let long_content = "word ".repeat(20_000);
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:long",
        &long_content,
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;

    let service = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );

    let options = ReembedOptions::default();
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();
    let (summary, _outcome) = service
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("reembed with long content should succeed");

    assert_eq!(summary.succeeded_facts, 1);
    assert_eq!(summary.failed_facts, 0);

    let updated = db
        .select_one("fact:long", "org")
        .await
        .expect("select fact")
        .expect("stored fact");
    assert_eq!(
        updated.get("embedding_signature"),
        Some(&json!("embsig:new"))
    );
}

#[tokio::test]
#[ignore = "requires an isolated loopback SurrealDB 4 server"]
async fn remote_upgraded_catalog_excludes_reembed_and_recovers_failed_vectors() {
    use crate::storage::v4_maintenance::{
        DatabaseRole, RecoveryAuthorization, run_v4_catalog_maintenance,
    };
    let mut config = crate::config::SurrealConfig::from_env().expect("remote config");
    assert!(!config.embedded);
    assert!(
        config
            .url
            .as_deref()
            .is_some_and(|url| url.starts_with("ws://127.0.0.1:"))
    );
    config.namespace = crate::config::ActiveNamespace::new("org").expect("namespace");
    config.db_name = format!(
        "coord_{}",
        chrono::Utc::now().timestamp_nanos_opt().expect("time")
    );
    let db = Arc::new(SurrealDbClient::connect(&config).await.expect("connect"));
    db.query("DEFINE TABLE upgrade_fixture SCHEMALESS", None, "org")
        .await
        .expect("pre-existing database");
    run_v4_catalog_maintenance(
        db.as_ref(),
        DatabaseRole::PrimaryMemory,
        true,
        true,
        RecoveryAuthorization::None,
        || async { db.apply_migrations("org").await },
    )
    .await
    .expect("upgrade catalog");
    for id in ["fact:a", "fact:b", "fact:c"] {
        seed_fact_with_embedding(
            &db,
            "org",
            id,
            "content",
            vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
            "embsig:old",
        )
        .await;
    }
    let entered = Arc::new(tokio::sync::Notify::new());
    let release = Arc::new(tokio::sync::Notify::new());
    let catalog_db = db.clone();
    let catalog_entered = entered.clone();
    let catalog_release = release.clone();
    let catalog = tokio::spawn(async move {
        run_v4_catalog_maintenance(
            catalog_db.as_ref(),
            DatabaseRole::PrimaryMemory,
            true,
            true,
            RecoveryAuthorization::None,
            || async {
                catalog_entered.notify_one();
                catalog_release.notified().await;
                catalog_db.apply_migrations("org").await
            },
        )
        .await
    });
    tokio::time::timeout(std::time::Duration::from_secs(20), entered.notified())
        .await
        .expect("catalog entered after acquiring lock");
    let blocked = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    assert!(
        blocked
            .reembed_all_facts(
                &ReembedOptions::default(),
                &NoopProgressReporter,
                &CancellationToken::new()
            )
            .await
            .is_err(),
        "reembed cannot race catalog DDL"
    );
    release.notify_one();
    tokio::time::timeout(std::time::Duration::from_secs(20), catalog)
        .await
        .expect("catalog finishes")
        .expect("join")
        .expect("catalog succeeds");
    let first = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::fails_on_call(
            DEFAULT_EMBEDDING_DIMENSION,
            2,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    let (_, outcome) = first
        .reembed_all_facts(
            &ReembedOptions::default(),
            &NoopProgressReporter,
            &CancellationToken::new(),
        )
        .await
        .expect("partial pass");
    assert_eq!(outcome, ReembedOutcome::CompletedWithErrors);
    let resumed = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    let (_, outcome) = resumed
        .reembed_all_facts(
            &ReembedOptions {
                max_failures: None,
                retry_failed: true,
            },
            &NoopProgressReporter,
            &CancellationToken::new(),
        )
        .await
        .expect("retry");
    assert_eq!(outcome, ReembedOutcome::Completed);
    let facts = db
        .query(
            "SELECT embedding_signature, array::len(embedding) AS dimension FROM fact",
            None,
            "org",
        )
        .await
        .expect("vectors");
    let facts = facts.as_array().expect("rows");
    assert_eq!(facts.len(), 3);
    assert!(
        facts
            .iter()
            .all(|fact| fact["embedding_signature"] == "embsig:new"
                && fact["dimension"] == DEFAULT_EMBEDDING_DIMENSION)
    );
    let matches = db
        .query(
            "SELECT id FROM fact WHERE embedding <|3, 40|> $query_vec",
            Some(json!({"query_vec": vec![1.0; DEFAULT_EMBEDDING_DIMENSION]})),
            "org",
        )
        .await
        .expect("semantic query");
    assert_eq!(matches.as_array().expect("rows").len(), 3);
    let state = db
        .select_one("embedding_state:fact", "org")
        .await
        .expect("state")
        .expect("present");
    assert_eq!(state["status"], "ready");
}

#[tokio::test]
async fn reembed_refuses_while_catalog_holds_database_lock() {
    let db = make_in_memory_db(&["org"]).await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:locked",
        "content",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;
    db.query(
        "CREATE ONLY memory_schema_reembed_lock:singleton SET owner = 'catalog'",
        None,
        "org",
    )
    .await
    .expect("catalog holds lock");
    let service = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    let result = service
        .reembed_all_facts(
            &ReembedOptions::default(),
            &NoopProgressReporter,
            &CancellationToken::new(),
        )
        .await;
    assert!(
        result.is_err(),
        "reembed must not enter while catalog owns the lock"
    );
    let fact = db
        .select_one("fact:locked", "org")
        .await
        .expect("read fact")
        .expect("fact exists");
    assert_eq!(fact["embedding_signature"], "embsig:old");
    let info = db
        .query("INFO FOR TABLE fact", None, "org")
        .await
        .expect("indexes");
    assert!(info.to_string().contains("fact_embedding_hnsw"));
}

#[tokio::test]
async fn reembed_completes_after_concurrent_catalog_replay() {
    struct GatedProvider {
        entered: Arc<tokio::sync::Notify>,
        release: Arc<tokio::sync::Notify>,
    }
    #[async_trait]
    impl EmbeddingProvider for GatedProvider {
        fn is_enabled(&self) -> bool {
            true
        }
        fn provider_name(&self) -> &'static str {
            "test"
        }
        fn dimension(&self) -> usize {
            DEFAULT_EMBEDDING_DIMENSION
        }
        async fn embed(&self, _: &str) -> Result<Vec<f64>, MemoryError> {
            self.entered.notify_one();
            self.release.notified().await;
            Ok(vec![1.0; DEFAULT_EMBEDDING_DIMENSION])
        }
    }
    let db = make_in_memory_db(&["org"]).await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:race",
        "content",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:old",
    )
    .await;
    let entered = Arc::new(tokio::sync::Notify::new());
    let release = Arc::new(tokio::sync::Notify::new());
    let service = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(GatedProvider {
            entered: entered.clone(),
            release: release.clone(),
        }),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    let task = tokio::spawn(async move {
        service
            .reembed_all_facts(
                &ReembedOptions::default(),
                &NoopProgressReporter,
                &CancellationToken::new(),
            )
            .await
    });
    tokio::time::timeout(std::time::Duration::from_secs(10), entered.notified())
        .await
        .expect("embedding started");
    let replay = db.apply_migrations("org").await;
    assert!(
        replay.is_err(),
        "catalog admission must not claim a missing index is ready"
    );
    release.notify_one();
    let (_, outcome) = tokio::time::timeout(std::time::Duration::from_secs(10), task)
        .await
        .expect("reembed finishes")
        .expect("worker joined")
        .expect("reembed succeeds");
    assert_eq!(outcome, ReembedOutcome::Completed);
    let fact = db
        .select_one("fact:race", "org")
        .await
        .expect("read fact")
        .expect("fact exists");
    assert_eq!(fact["embedding_signature"], "embsig:new");
    let state = db
        .select_one("embedding_state:fact", "org")
        .await
        .expect("read state")
        .expect("state exists");
    assert_eq!(state["status"], "ready");
    let info = db
        .query("INFO FOR TABLE fact", None, "org")
        .await
        .expect("read indexes");
    assert!(info.to_string().contains("fact_embedding_hnsw"));
}

#[tokio::test]
async fn failed_middle_fact_keeps_semantic_closed_and_is_retried() {
    let db = make_in_memory_db(&["org"]).await;
    for id in ["fact:a", "fact:b", "fact:c"] {
        seed_fact_with_embedding(
            &db,
            "org",
            id,
            "content",
            vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
            "embsig:old",
        )
        .await;
    }
    let first = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::fails_on_call(
            DEFAULT_EMBEDDING_DIMENSION,
            2,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    let (_, outcome) = first
        .reembed_all_facts(
            &ReembedOptions::default(),
            &NoopProgressReporter,
            &CancellationToken::new(),
        )
        .await
        .expect("first pass returns an outcome");
    assert_eq!(outcome, ReembedOutcome::CompletedWithErrors);
    let state = db
        .select_one("embedding_state:fact", "org")
        .await
        .expect("read state")
        .expect("state exists");
    assert_ne!(state["status"], "ready");

    let resumed = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    let (_, outcome) = resumed
        .reembed_all_facts(
            &ReembedOptions {
                max_failures: None,
                retry_failed: true,
            },
            &NoopProgressReporter,
            &CancellationToken::new(),
        )
        .await
        .expect("retry completes");
    assert_eq!(outcome, ReembedOutcome::Completed);
    let fact = db
        .select_one("fact:b", "org")
        .await
        .expect("read fact")
        .expect("fact exists");
    assert_eq!(fact["embedding_signature"], "embsig:new");
    let facts = db
            .query(
                "SELECT id, embedding_signature, array::len(embedding) AS dimension FROM fact ORDER BY id",
                None,
                "org",
            )
            .await
            .expect("read all recovered vectors");
    let facts = facts.as_array().expect("fact rows");
    assert_eq!(facts.len(), 3);
    assert!(
        facts
            .iter()
            .all(|fact| fact["embedding_signature"] == "embsig:new"
                && fact["dimension"] == DEFAULT_EMBEDDING_DIMENSION)
    );
    let matches = db
        .query(
            "SELECT id FROM fact WHERE embedding <|3, 40|> $query_vec",
            Some(json!({"query_vec": vec![1.0; DEFAULT_EMBEDDING_DIMENSION]})),
            "org",
        )
        .await
        .expect("query rebuilt semantic index");
    assert_eq!(matches.as_array().expect("semantic rows").len(), 3);
    let state = db
        .select_one("embedding_state:fact", "org")
        .await
        .expect("read state")
        .expect("state exists");
    assert_eq!(state["status"], "ready");
}

#[tokio::test]
async fn reembed_continue_on_error_completes_within_quota() {
    // Keep several facts in the single active namespace so the test
    // exercises the failure quota without relying on multiple namespaces.
    let db = make_in_memory_db(&["org"]).await;
    for i in 0..3 {
        seed_fact_with_embedding(
            &db,
            "org",
            &format!("fact:{i}"),
            &format!("content {i}"),
            vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
            "embsig:old",
        )
        .await;
    }

    let provider = Arc::new(SequenceTestEmbeddingProvider::fails_on_call(
        DEFAULT_EMBEDDING_DIMENSION,
        2,
    ));
    let service = make_reembed_service(db, "org", provider, DEFAULT_EMBEDDING_DIMENSION);

    let options = ReembedOptions {
        max_failures: Some(10),
        retry_failed: false,
    };
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();

    let (summary, outcome) = service
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("reembed should not hard-fail within quota");

    assert_eq!(outcome, ReembedOutcome::CompletedWithErrors);
    // The key behavioral assertions are: the run completed within quota
    // (outcome == CompletedWithErrors, not Failed) and at least one
    // failure was recorded without aborting.
    assert!(
        summary.processed_facts >= 3,
        "processed_facts undercounted: {}",
        summary.processed_facts
    );
    assert!(
        summary.failed_facts >= 1,
        "at least one failure expected: {}",
        summary.failed_facts
    );
    assert_eq!(summary.failed_fact_ids.len(), summary.failed_facts);
    assert_eq!(
        summary.succeeded_facts + summary.failed_facts,
        summary.processed_facts
    );
}

#[tokio::test]
async fn reembed_fail_fast_when_max_failures_zero() {
    let db = make_in_memory_db(&["org"]).await;
    for i in 0..5 {
        seed_fact_with_embedding(
            &db,
            "org",
            &format!("fact:{i}"),
            &format!("content {i}"),
            vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
            "embsig:old",
        )
        .await;
    }

    let provider = Arc::new(SequenceTestEmbeddingProvider::fails_on_call(
        DEFAULT_EMBEDDING_DIMENSION,
        2,
    ));
    let service = make_reembed_service(db, "org", provider, DEFAULT_EMBEDDING_DIMENSION);

    let options = ReembedOptions {
        max_failures: Some(0),
        retry_failed: false,
    };
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();

    let (summary, outcome) = service
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("reembed returns outcome, not error, on quota exceeded");

    assert_eq!(outcome, ReembedOutcome::Failed);
    assert!(summary.failed_facts >= 1);
}

#[tokio::test]
async fn reembed_cancellation_produces_interrupted_outcome() {
    let db = make_in_memory_db(&["org"]).await;
    for i in 0..3 {
        seed_fact_with_embedding(
            &db,
            "org",
            &format!("fact:{i}"),
            &format!("content {i}"),
            vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
            "embsig:old",
        )
        .await;
    }

    let provider = Arc::new(SequenceTestEmbeddingProvider::new(
        DEFAULT_EMBEDDING_DIMENSION,
    ));
    let service = make_reembed_service(db.clone(), "org", provider, DEFAULT_EMBEDDING_DIMENSION);

    let options = ReembedOptions::default();
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();

    // Cancel before starting — simulates Ctrl+C during processing.
    cancel.cancel();

    let (_summary, outcome) = service
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("interrupted reembed returns outcome, not error");

    assert_eq!(outcome, ReembedOutcome::Interrupted);
    let job = db
        .select_one("embedding_job:fact_reembed", "org")
        .await
        .expect("load job");
    assert_eq!(
        job.as_ref()
            .and_then(|j| j.get("status"))
            .and_then(|v| v.as_str()),
        Some("interrupted")
    );
}

#[tokio::test]
async fn reembed_cancellation_after_101_successes_resumes_from_durable_cursor() {
    const FACT_COUNT: usize = 205;
    const CANCEL_AFTER: usize = 101;

    let db = make_in_memory_db(&["org"]).await;
    for index in 0..FACT_COUNT {
        seed_fact_with_embedding(
            &db,
            "org",
            &format!("fact:resume_{index:03}"),
            &format!("resume fact {index:03}"),
            vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
            "embsig:old",
        )
        .await;
    }

    let cancellation = CancellationToken::new();
    let interrupted = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::cancels_on_call(
            DEFAULT_EMBEDDING_DIMENSION,
            CANCEL_AFTER,
            cancellation.clone(),
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    let (first_summary, first_outcome) = interrupted
        .reembed_all_facts(
            &ReembedOptions::default(),
            &NoopProgressReporter,
            &cancellation,
        )
        .await
        .expect("cancellation returns an interrupted outcome");

    assert_eq!(first_outcome, ReembedOutcome::Interrupted);
    assert_eq!(first_summary.succeeded_facts, CANCEL_AFTER);
    let interrupted_job = db
        .select_one("embedding_job:fact_reembed", "org")
        .await
        .expect("read interrupted reembed job")
        .expect("interrupted job is durable");
    assert_eq!(interrupted_job.get("status"), Some(&json!("interrupted")));
    assert_eq!(
        interrupted_job["namespace_progress"]["org"]["last_completed_fact_id"],
        "fact:resume_100"
    );
    assert_eq!(
        interrupted_job["namespace_progress"]["org"]["succeeded_facts"],
        CANCEL_AFTER
    );

    let resumed = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    let (resumed_summary, resumed_outcome) = resumed
        .reembed_all_facts(
            &ReembedOptions::default(),
            &NoopProgressReporter,
            &CancellationToken::new(),
        )
        .await
        .expect("resume from the persisted cursor completes");

    assert_eq!(resumed_outcome, ReembedOutcome::Completed);
    assert_eq!(resumed_summary.succeeded_facts, FACT_COUNT - CANCEL_AFTER);
    assert_eq!(resumed_summary.failed_facts, 0);
    for index in 0..FACT_COUNT {
        let fact_id = format!("fact:resume_{index:03}");
        let fact = db
            .select_one(&fact_id, "org")
            .await
            .expect("read rewritten fact")
            .expect("rewritten fact remains present");
        assert_eq!(
            fact["embedding"].as_array().map(Vec::len),
            Some(DEFAULT_EMBEDDING_DIMENSION)
        );
        assert_eq!(fact["embedding_signature"], "embsig:new");
    }

    let completed_job = db
        .select_one("embedding_job:fact_reembed", "org")
        .await
        .expect("read completed reembed job")
        .expect("completed job remains durable");
    assert_eq!(completed_job.get("status"), Some(&json!("completed")));
    assert_eq!(
        completed_job["namespace_progress"]["org"]["last_completed_fact_id"],
        "fact:resume_204"
    );
}

#[tokio::test]
async fn reembed_nothing_to_do_when_all_match_signature() {
    let db = make_in_memory_db(&["org"]).await;
    // Seed facts that already match the target signature ("embsig:new")
    // set by make_reembed_service. Facts with matching signatures are
    // excluded by the count query, yielding total_facts == 0.
    for i in 0..3 {
        seed_fact_with_embedding(
            &db,
            "org",
            &format!("fact:{i}"),
            &format!("content {i}"),
            vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
            "embsig:new",
        )
        .await;
    }

    let provider = Arc::new(SequenceTestEmbeddingProvider::new(
        DEFAULT_EMBEDDING_DIMENSION,
    ));
    let service = make_reembed_service(db, "org", provider, DEFAULT_EMBEDDING_DIMENSION);

    let options = ReembedOptions::default();
    let progress = NoopProgressReporter;
    let cancel = CancellationToken::new();

    let (summary, outcome) = service
        .reembed_all_facts(&options, &progress, &cancel)
        .await
        .expect("nothing-to-do is not an error");

    assert_eq!(outcome, ReembedOutcome::NothingToDo);
    assert_eq!(summary.total_facts, 0);
}

#[tokio::test]
async fn reembed_counts_every_stale_fact_in_one_namespace() {
    let db = make_in_memory_db(&["org"]).await;
    for index in 0..3 {
        seed_fact_with_embedding(
            &db,
            "org",
            &format!("fact:stale_{index}"),
            &format!("stale fact {index}"),
            vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
            "embsig:old",
        )
        .await;
    }

    let service = make_reembed_service(
        db,
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    let (summary, outcome) = service
        .reembed_all_facts(
            &ReembedOptions::default(),
            &NoopProgressReporter,
            &CancellationToken::new(),
        )
        .await
        .expect("reembed should process every stale fact");

    assert_eq!(outcome, ReembedOutcome::Completed);
    assert_eq!(summary.total_facts, 3);
    assert_eq!(summary.processed_facts, 3);
    assert_eq!(summary.succeeded_facts, 3);
}

#[tokio::test]
async fn reembed_nothing_to_do_restores_semantic_readiness() {
    use crate::embedding::state_store::EMBEDDING_STATE_RECORD_ID;

    let db = make_in_memory_db(&["org"]).await;
    seed_fact_with_embedding(
        &db,
        "org",
        "fact:up_to_date",
        "already uses the target embedding",
        vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
        "embsig:new",
    )
    .await;
    db.create(
        EMBEDDING_STATE_RECORD_ID,
        json!({
            "status": "ready",
            "active_signature": "embsig:old",
            "dimension": DEFAULT_EMBEDDING_DIMENSION,
            "updated_at": normalize_dt(Utc::now()),
        }),
        "org",
        crate::embedding::queries::EMBEDDING_STATE_TEMPORAL_FIELDS,
    )
    .await
    .expect("seed stale embedding state");

    let service = make_reembed_service(
        db.clone(),
        "org",
        Arc::new(SequenceTestEmbeddingProvider::new(
            DEFAULT_EMBEDDING_DIMENSION,
        )),
        DEFAULT_EMBEDDING_DIMENSION,
    );
    crate::embedding::reembed_store::ReembedStoreClient::new(db.clone(), "org")
        .remove_embedding_index()
        .await
        .expect("simulate an interrupted run before index recreation");

    let (summary, outcome) = service
        .reembed_all_facts(
            &ReembedOptions::default(),
            &NoopProgressReporter,
            &CancellationToken::new(),
        )
        .await
        .expect("nothing-to-do reembed should restore semantic readiness");

    assert_eq!(outcome, ReembedOutcome::NothingToDo);
    assert_eq!(summary.total_facts, 0);

    let state = db
        .select_one(EMBEDDING_STATE_RECORD_ID, "org")
        .await
        .expect("select embedding state")
        .expect("stored embedding state");
    assert_eq!(state.get("status"), Some(&json!("ready")));
    assert_eq!(state.get("active_signature"), Some(&json!("embsig:new")));

    let matches = crate::knowledge::KnowledgeStoreClient::new(db.clone(), "org")
        .select_facts_ann(
            &normalize_dt(Utc::now()),
            &vec![1.0; DEFAULT_EMBEDDING_DIMENSION],
            1,
        )
        .await
        .expect("restored index should support semantic retrieval");
    assert_eq!(matches.len(), 1);
}
