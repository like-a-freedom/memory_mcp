use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use serde_json::json;
use tokio::sync::{Mutex, RwLock};

use super::generation::MAX_EMBEDDING_INPUT_CHARS;
use super::*;
use crate::embedding::providers::task_runner::BackgroundTaskRunner;
use crate::embedding::query_cache::QueryEmbeddingCacheState;
use crate::error::MemoryError;
use crate::logging::StdoutLogger;
use crate::service::mock_db::MockDbClient;

struct RelevanceProbe {
    calls: AtomicUsize,
    fail_after_first: bool,
    reject_duplicates: bool,
}
#[async_trait]
impl EmbeddingProvider for RelevanceProbe {
    fn is_enabled(&self) -> bool {
        true
    }
    fn provider_name(&self) -> &'static str {
        "relevance-probe"
    }
    fn dimension(&self) -> usize {
        4
    }
    async fn embed(&self, _: &str) -> Result<Vec<f64>, MemoryError> {
        Ok(vec![0.0; 4])
    }
    fn reranking_signature(&self) -> Option<&str> {
        Some("reranksig:probe-v1")
    }
    async fn rerank(&self, _: &str, documents: &[String]) -> Result<Option<Vec<f64>>, MemoryError> {
        if self.calls.fetch_add(1, Ordering::SeqCst) > 0 && self.fail_after_first {
            return Err(MemoryError::Transient("inference unavailable".into()));
        }
        if self.reject_duplicates
            && documents
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
                != documents.len()
        {
            return Err(MemoryError::Validation("duplicate inference work".into()));
        }
        Ok(Some(
            documents
                .iter()
                .map(|doc| if doc == "beta" { 2.0 } else { 1.0 })
                .collect(),
        ))
    }
}

#[tokio::test]
async fn exact_relevance_input_reuses_verified_evidence_after_backend_outage() {
    let provider = Arc::new(RelevanceProbe {
        calls: AtomicUsize::new(0),
        fail_after_first: true,
        reject_duplicates: false,
    });
    let service = make_service(provider, None, Arc::new(BackgroundTaskRunner::new()));
    assert_eq!(
        service
            .rerank("query", &["alpha".into()])
            .await
            .expect("warm native evidence"),
        Some(vec![1.0])
    );
    assert_eq!(
        service
            .rerank("query", &["alpha".into()])
            .await
            .expect("reuse exact immutable evidence"),
        Some(vec![1.0])
    );
}

#[tokio::test]
async fn repeated_relevance_documents_are_scored_once_and_keep_caller_order() {
    let provider = Arc::new(RelevanceProbe {
        calls: AtomicUsize::new(0),
        fail_after_first: false,
        reject_duplicates: true,
    });
    let service = make_service(provider, None, Arc::new(BackgroundTaskRunner::new()));
    assert_eq!(
        service
            .rerank("query", &["alpha".into(), "beta".into(), "alpha".into()])
            .await
            .expect("unique inference"),
        Some(vec![1.0, 2.0, 1.0])
    );
}

struct MalformedRelevance(Vec<f64>);
#[async_trait]
impl EmbeddingProvider for MalformedRelevance {
    fn is_enabled(&self) -> bool {
        true
    }
    fn provider_name(&self) -> &'static str {
        "malformed-relevance"
    }
    fn dimension(&self) -> usize {
        4
    }
    async fn embed(&self, _: &str) -> Result<Vec<f64>, MemoryError> {
        Ok(vec![0.0; 4])
    }
    fn reranking_signature(&self) -> Option<&str> {
        Some("reranksig:malformed-v1")
    }
    async fn rerank(&self, _: &str, _: &[String]) -> Result<Option<Vec<f64>>, MemoryError> {
        Ok(Some(self.0.clone()))
    }
}

#[tokio::test]
async fn nonfinite_relevance_is_refused_before_it_can_be_cached() {
    let service = make_service(
        Arc::new(MalformedRelevance(vec![f64::NAN])),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );
    std::assert_matches!(
        service.rerank("query", &["alpha".into()]).await,
        Err(MemoryError::Validation(_))
    );
}

#[tokio::test]
async fn mismatched_relevance_cardinality_is_refused_before_cache_insertion() {
    let service = make_service(
        Arc::new(MalformedRelevance(vec![1.0, 2.0])),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );
    std::assert_matches!(
        service.rerank("query", &["alpha".into()]).await,
        Err(MemoryError::Validation(_))
    );
}

#[tokio::test]
async fn changed_query_bytes_do_not_reuse_cached_relevance() {
    let service = make_service(
        Arc::new(RelevanceProbe {
            calls: AtomicUsize::new(0),
            fail_after_first: true,
            reject_duplicates: false,
        }),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );
    service
        .rerank("query", &["alpha".into()])
        .await
        .expect("warm evidence");
    std::assert_matches!(
        service.rerank("query ", &["alpha".into()]).await,
        Err(MemoryError::Transient(_))
    );
}

#[tokio::test]
async fn changed_document_bytes_do_not_reuse_cached_relevance() {
    let service = make_service(
        Arc::new(RelevanceProbe {
            calls: AtomicUsize::new(0),
            fail_after_first: true,
            reject_duplicates: false,
        }),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );
    service
        .rerank("query", &["alpha".into()])
        .await
        .expect("warm evidence");
    std::assert_matches!(
        service.rerank("query", &["alpha ".into()]).await,
        Err(MemoryError::Transient(_))
    );
}

#[tokio::test]
async fn bounded_relevance_cache_evicts_the_oldest_exact_input() {
    let service = make_service(
        Arc::new(RelevanceProbe {
            calls: AtomicUsize::new(0),
            fail_after_first: true,
            reject_duplicates: false,
        }),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );
    let docs = Vec::from_fn(1025, |i| format!("document-{i}"));
    service
        .rerank("query", &docs)
        .await
        .expect("warm bounded evidence");
    std::assert_matches!(
        service.rerank("query", &["document-0".into()]).await,
        Err(MemoryError::Transient(_))
    );
}

#[tokio::test]
async fn bounded_relevance_cache_preserves_the_newest_exact_input() {
    let service = make_service(
        Arc::new(RelevanceProbe {
            calls: AtomicUsize::new(0),
            fail_after_first: true,
            reject_duplicates: false,
        }),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );
    let docs = Vec::from_fn(1025, |i| format!("document-{i}"));
    service
        .rerank("query", &docs)
        .await
        .expect("warm bounded evidence");
    assert_eq!(
        service
            .rerank("query", &["document-1024".into()])
            .await
            .expect("retained newest evidence"),
        Some(vec![1.0])
    );
}

/// Deterministic provider: returns a fixed-dimension vector whose first
/// component encodes the input, so tests can distinguish calls.
struct ScriptedProvider {
    dimension: usize,
    enabled: bool,
    failures: AtomicUsize,
    calls: AtomicUsize,
    fail_with: MemoryError,
}

impl ScriptedProvider {
    fn new(dimension: usize) -> Self {
        Self {
            dimension,
            enabled: true,
            failures: AtomicUsize::new(0),
            calls: AtomicUsize::new(0),
            fail_with: MemoryError::Transient("synthetic outage".to_string()),
        }
    }

    fn disabled(dimension: usize) -> Self {
        Self {
            enabled: false,
            ..Self::new(dimension)
        }
    }

    fn fail_permanently(mut self) -> Self {
        self.failures.store(u32::MAX as usize, Ordering::SeqCst);
        self.fail_with = MemoryError::Storage("permanent failure".to_string());
        self
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl EmbeddingProvider for ScriptedProvider {
    fn is_enabled(&self) -> bool {
        self.enabled
    }

    fn provider_name(&self) -> &'static str {
        "scripted"
    }

    fn dimension(&self) -> usize {
        self.dimension
    }

    async fn embed(&self, input: &str) -> Result<Vec<f64>, MemoryError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let remaining = self.failures.load(Ordering::SeqCst);
        if remaining > 0 {
            self.failures.fetch_sub(1, Ordering::SeqCst);
            return Err(self.fail_with.clone());
        }
        let mut vector = vec![0.0; self.dimension];
        vector[0] = input.chars().count() as f64;
        Ok(vector)
    }
}

/// Remote-named variant of [`ScriptedProvider`] for retry-policy tests.
struct ScriptedRemoteProvider(AtomicUsize);

#[async_trait]
impl EmbeddingProvider for ScriptedRemoteProvider {
    fn is_enabled(&self) -> bool {
        true
    }

    fn provider_name(&self) -> &'static str {
        "openai-compatible"
    }

    fn dimension(&self) -> usize {
        4
    }

    async fn embed(&self, input: &str) -> Result<Vec<f64>, MemoryError> {
        let remaining = self.0.load(Ordering::SeqCst);
        if remaining > 0 {
            self.0.fetch_sub(1, Ordering::SeqCst);
            return Err(MemoryError::Transient("synthetic outage".to_string()));
        }
        let mut vector = vec![0.0; 4];
        vector[0] = input.chars().count() as f64;
        Ok(vector)
    }
}

fn make_query_cache() -> Arc<Mutex<QueryEmbeddingCacheState>> {
    Arc::new(Mutex::new(QueryEmbeddingCacheState::new(
        const { std::num::NonZeroUsize::new(8).unwrap() },
        const { std::num::NonZeroUsize::new(2 * 1024 * 1024).unwrap() },
        crate::embedding::runtime::query_embedding_cache_ttl(),
    )))
}

fn make_service(
    provider: Arc<dyn EmbeddingProvider>,
    signature: Option<&str>,
    runner: Arc<BackgroundTaskRunner>,
) -> EmbeddingService {
    make_service_in_namespace("org", provider, signature, runner)
}

fn make_service_in_namespace(
    namespace: &str,
    provider: Arc<dyn EmbeddingProvider>,
    signature: Option<&str>,
    runner: Arc<BackgroundTaskRunner>,
) -> EmbeddingService {
    let context_cache = Arc::new(RwLock::new(
        crate::platform::context_cache::ContextCacheState::new(
            const { std::num::NonZeroUsize::new(8).unwrap() },
            const { std::num::NonZeroUsize::new(16 * 1024 * 1024).unwrap() },
        ),
    ));
    let query_embedding_cache = make_query_cache();
    EmbeddingService::new(
        Arc::new(MockDbClient::new()),
        namespace,
        StdoutLogger::new("warn"),
        provider,
        0.8,
        signature.map(str::to_string),
        Some("test-model".to_string()),
        Some(4),
        context_cache,
        query_embedding_cache,
        runner,
    )
}

#[test]
fn task_keys_are_scoped_by_signature_and_kind() {
    let runner = Arc::new(BackgroundTaskRunner::new());
    let with_sig = make_service(
        Arc::new(ScriptedProvider::new(4)),
        Some("sig-a"),
        runner.clone(),
    );
    let without_sig = make_service(Arc::new(ScriptedProvider::new(4)), None, runner.clone());

    // Signature present: explicit in the key. Absent: provider name is
    // the fallback, so the same input maps to different keys.
    assert_eq!(
        with_sig.background_fact_task_key("org", "fact:1"),
        "fact:sig-a:org:fact:1"
    );
    assert_eq!(
        without_sig.background_fact_task_key("org", "fact:1"),
        "fact:scripted:org:fact:1"
    );

    let query_key = with_sig.background_query_task_key("some input");
    assert!(
        query_key.starts_with("query:sig-a:"),
        "query key should carry the signature prefix, got {query_key}"
    );
    // The query task key embeds the cache key, so it is deterministic.
    assert_eq!(query_key, with_sig.background_query_task_key("some input"));
    // Fact and query keys for the same logical work never collide.
    assert_ne!(
        with_sig.background_fact_task_key("org", "some input"),
        with_sig.background_query_task_key("some input")
    );
}

#[tokio::test]
async fn same_fact_id_in_distinct_namespaces_is_not_deduplicated() {
    struct BlockingProvider {
        started: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
        release: Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
    }

    #[async_trait]
    impl EmbeddingProvider for BlockingProvider {
        fn is_enabled(&self) -> bool {
            true
        }

        fn provider_name(&self) -> &'static str {
            "openai-compatible"
        }

        fn dimension(&self) -> usize {
            4
        }

        async fn embed(&self, _input: &str) -> Result<Vec<f64>, MemoryError> {
            if let Some(started) = self.started.lock().expect("started lock").take() {
                let _ = started.send(());
            }
            if let Some(release) = self.release.lock().await.take() {
                let _ = release.await;
            }
            Ok(vec![0.0; 4])
        }
    }

    let runner = Arc::new(BackgroundTaskRunner::new());
    let (started_tx, started_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    let provider = Arc::new(BlockingProvider {
        started: std::sync::Mutex::new(Some(started_tx)),
        release: Mutex::new(Some(release_rx)),
    });
    let tenant_a = make_service_in_namespace(
        "tenant-a",
        provider.clone(),
        Some("signature-a"),
        runner.clone(),
    );
    let tenant_b =
        make_service_in_namespace("tenant-b", provider, Some("signature-a"), runner.clone());

    tenant_a
        .enqueue_background_fact_embedding(
            "tenant-a".to_string(),
            "fact:shared".to_string(),
            "tenant A fact".to_string(),
        )
        .await;
    tokio::time::timeout(std::time::Duration::from_secs(5), started_rx)
        .await
        .expect("tenant A provider call starts")
        .expect("provider sends start signal");
    tenant_b
        .enqueue_background_fact_embedding(
            "tenant-b".to_string(),
            "fact:shared".to_string(),
            "tenant B fact".to_string(),
        )
        .await;

    assert_eq!(
        runner.resource_snapshot().admitted_tasks,
        2,
        "the same fact record key in two namespaces must occupy distinct admissions"
    );
    let _ = release_tx.send(());
    runner
        .join_until(tokio::time::Instant::now() + std::time::Duration::from_secs(5))
        .await
        .expect("both namespace-specific retries join");
    assert_eq!(
        runner.resource_snapshot(),
        crate::embedding::providers::task_runner::BackgroundTaskSnapshot::default()
    );
}

#[test]
fn query_cache_key_normalizes_input_and_scopes_by_signature() {
    let sig_a = make_service(
        Arc::new(ScriptedProvider::new(4)),
        Some("sig-a"),
        Arc::new(BackgroundTaskRunner::new()),
    );
    let sig_b = make_service(
        Arc::new(ScriptedProvider::new(4)),
        Some("sig-b"),
        Arc::new(BackgroundTaskRunner::new()),
    );
    let unnamed = make_service(
        Arc::new(ScriptedProvider::new(4)),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );

    // Whitespace and case variants normalize to the same key.
    assert_eq!(
        sig_a.query_embedding_cache_key("  The  Quick \n Brown  "),
        sig_a.query_embedding_cache_key("the quick brown")
    );
    // Distinct texts get distinct keys.
    assert_ne!(
        sig_a.query_embedding_cache_key("the quick brown"),
        sig_a.query_embedding_cache_key("jumps over the fox")
    );
    // A different embedding signature isolates the caches.
    assert_ne!(
        sig_a.query_embedding_cache_key("the quick brown"),
        sig_b.query_embedding_cache_key("the quick brown")
    );
    // No signature: provider name scopes the key instead.
    assert_ne!(
        sig_a.query_embedding_cache_key("the quick brown"),
        unnamed.query_embedding_cache_key("the quick brown")
    );
}

#[test]
fn should_defer_retry_only_for_transient_remote_failures() {
    let local_transient = make_service(
        Arc::new(ScriptedProvider::new(4)),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );
    let remote = make_service(
        Arc::new(ScriptedRemoteProvider(AtomicUsize::new(1))),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );

    let transient = MemoryError::Transient("outage".to_string());
    let permanent = MemoryError::Storage("boom".to_string());

    assert!(!local_transient.should_defer_embedding_retry(&transient));
    assert!(remote.should_defer_embedding_retry(&transient));
    assert!(!remote.should_defer_embedding_retry(&permanent));
}

#[tokio::test]
async fn generate_embedding_returns_none_when_provider_disabled() {
    let service = make_service(
        Arc::new(ScriptedProvider::disabled(4)),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );
    let result = service.generate_embedding("hello").await.unwrap();
    assert!(result.is_none());
}

/// The duration is a top-level token, not nested under `args`, so a
/// collector reads one placement for every operation (ADR-0079 §4.1).
#[tokio::test]
async fn a_generation_duration_is_a_top_level_token() {
    let guard = crate::logging::capture::install();
    let provider: Arc<dyn EmbeddingProvider> = Arc::new(ScriptedProvider::disabled(4));
    let logger = StdoutLogger::new("debug");

    generate_with_provider(&provider, &logger, "hello", EmbeddingPurpose::Document)
        .await
        .expect("a disabled provider is not an error");

    let lines = guard.lines();
    let line = lines
        .iter()
        .find(|line| line.contains("op=embedding.generate.skipped"))
        .unwrap_or_else(|| panic!("the skip must be logged: {lines:?}"));
    assert!(line.contains("duration_ms="), "top-level duration: {line}");
    assert!(!line.contains("args.duration_ms"), "never nested: {line}");
}

/// A completed embed is a diagnostic, not a business event: a
/// deployment that logged every one of them at the default level would
/// bury the lines an operator is actually reading.
///
/// The rendered line is asserted, because that is what `RUST_LOG`
/// filters on — the event map is the same at every level, so asserting
/// it would not catch the line drifting back.
#[tokio::test]
async fn a_completed_generation_is_logged_at_debug() {
    let guard = crate::logging::capture::install();
    let provider: Arc<dyn EmbeddingProvider> = Arc::new(ScriptedProvider::new(4));
    let logger = StdoutLogger::new("debug");

    generate_with_provider(&provider, &logger, "hello", EmbeddingPurpose::Document)
        .await
        .expect("a scripted provider succeeds")
        .expect("a scripted provider returns a vector");

    let lines = guard.lines();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("op=embedding.generate.done") && line.contains("DEBUG")),
        "a completed generation must render at debug: {lines:?}"
    );
}

/// A failed generation is classified by the error it carries, not by
/// where it happened. This line used to be a hardcoded warning, which
/// reported a storage outage exactly like a rejected input — and a
/// storage outage reported as a warning disappears at `RUST_LOG=error`
/// precisely when somebody is looking for it.
#[tokio::test]
async fn a_failed_generation_takes_its_level_from_the_error() {
    let guard = crate::logging::capture::install();
    let logger = StdoutLogger::new("debug");

    let mut storage_outage = ScriptedProvider::new(4).fail_permanently();
    storage_outage.fail_with = MemoryError::Storage("permanent failure".to_string());
    let storage_outage: Arc<dyn EmbeddingProvider> = Arc::new(storage_outage);
    let _ = generate_with_provider(
        &storage_outage,
        &logger,
        "hello",
        EmbeddingPurpose::Document,
    )
    .await;

    let mut rejected_input = ScriptedProvider::new(4).fail_permanently();
    rejected_input.fail_with = MemoryError::Validation("bad dimension".to_string());
    let rejected_input: Arc<dyn EmbeddingProvider> = Arc::new(rejected_input);
    let _ = generate_with_provider(
        &rejected_input,
        &logger,
        "world",
        EmbeddingPurpose::Document,
    )
    .await;

    let lines = guard.lines();
    assert!(
        lines.iter().any(|line| {
            line.contains("op=embedding.generate.error")
                && line.contains("ERROR")
                && line.contains("result.error_code=storage")
                && line.contains("result.error=[redacted]")
        }),
        "a storage failure must stay an error: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| {
            line.contains("op=embedding.generate.error")
                && line.contains("WARN")
                && line.contains("result.error_code=validation")
                && line.contains("result.error=[redacted]")
        }),
        "a rejected input must not read as a storage outage: {lines:?}"
    );
}

/// The two adapters of `EmbeddingGeneration` both carry the input limit,
/// because both call one function. This test is the proof, and it is the
/// evidence that the seam closed the hole `service/embedding_recovery.rs`
/// was carrying when it called `provider.embed()` directly: a direct call
/// sends the caller's text, and this asserts the provider does not
/// receive it.
#[tokio::test]
async fn the_generation_port_truncates_before_the_provider_sees_the_text() {
    struct RecordingProvider {
        seen: std::sync::Mutex<Vec<String>>,
    }

    #[async_trait]
    impl EmbeddingProvider for RecordingProvider {
        fn is_enabled(&self) -> bool {
            true
        }
        fn provider_name(&self) -> &'static str {
            "recording"
        }
        fn dimension(&self) -> usize {
            4
        }
        async fn embed(&self, input: &str) -> Result<Vec<f64>, MemoryError> {
            self.seen.lock().expect("seen lock").push(input.to_owned());
            Ok(vec![0.0; 4])
        }
    }

    let provider = Arc::new(RecordingProvider {
        seen: std::sync::Mutex::new(Vec::new()),
    });
    let long = "\u{e9}".repeat(MAX_EMBEDDING_INPUT_CHARS + 500);

    // Adapter one: the provider-only port recovery uses.
    let port = ProviderGeneration::new(provider.clone(), StdoutLogger::new("warn"));
    std::assert_matches!(
        crate::embedding::api::EmbeddingGeneration::generate(&port, &long)
            .await
            .expect("generation completes"),
        crate::embedding::api::GenerationOutcome::Generated(_),
        "an enabled provider produces a vector, whatever the input length"
    );

    // Adapter two: the service, which the other three callers use.
    let service = make_service(
        provider.clone(),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );
    let _ = crate::embedding::api::EmbeddingGeneration::generate(&service, &long)
        .await
        .expect("generation completes");

    let seen = provider.seen.lock().expect("seen lock").clone();
    assert_eq!(seen.len(), 2, "both adapters reached the provider");
    for (index, received) in seen.iter().enumerate() {
        assert_eq!(
            received.chars().count(),
            MAX_EMBEDDING_INPUT_CHARS,
            "adapter {index} sent the caller's text instead of the truncated one"
        );
    }
}

/// The other half of the port's contract: a disabled provider is a
/// configuration, not a failure, and it is reported as a reason a metric
/// can label rather than as an absent value.
#[tokio::test]
async fn the_generation_port_reports_a_disabled_provider_as_a_skip() {
    let service = make_service(
        Arc::new(ScriptedProvider::disabled(4)),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );
    assert_eq!(
        crate::embedding::api::EmbeddingGeneration::generate(&service, "hello")
            .await
            .expect("a disabled provider is not an error"),
        crate::embedding::api::GenerationOutcome::Skipped(
            crate::embedding::api::SkipReason::ProviderDisabled
        )
    );
}

#[tokio::test]
async fn generate_embedding_propagates_provider_errors() {
    let provider = Arc::new(ScriptedProvider::new(4).fail_permanently());
    let service = make_service(
        provider.clone(),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );
    let result = service.generate_embedding("hello").await;
    std::assert_matches!(result, Err(MemoryError::Storage(_)));
    assert_eq!(provider.calls(), 1);
}

#[tokio::test]
async fn query_generation_uses_query_purpose_instead_of_document_generation() {
    struct AsymmetricProvider;
    #[async_trait]
    impl EmbeddingProvider for AsymmetricProvider {
        fn is_enabled(&self) -> bool {
            true
        }
        fn provider_name(&self) -> &'static str {
            "asymmetric-component"
        }
        fn dimension(&self) -> usize {
            4
        }
        async fn embed(&self, _: &str) -> Result<Vec<f64>, MemoryError> {
            Ok(vec![0.0, 1.0, 0.0, 0.0])
        }
        async fn embed_query(&self, _: &str) -> Result<Vec<f64>, MemoryError> {
            Ok(vec![1.0, 0.0, 0.0, 0.0])
        }
    }
    let service = make_service(
        Arc::new(AsymmetricProvider),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );
    let result = service
        .generate_query_embedding_with_background("correlation identifier")
        .await
        .expect("query generation")
        .expect("query vector");
    assert_eq!(result, vec![1.0, 0.0, 0.0, 0.0]);
}

#[tokio::test]
async fn same_query_signature_uses_cached_embedding_once() {
    let provider = Arc::new(ScriptedProvider::new(4));
    let service = make_service(
        provider.clone(),
        Some("signature-a"),
        Arc::new(BackgroundTaskRunner::new()),
    );

    let first = service
        .generate_query_embedding_with_background("repeat this query")
        .await
        .expect("first provider call should succeed");
    let second = service
        .generate_query_embedding_with_background("repeat this query")
        .await
        .expect("cached lookup should succeed");

    assert_eq!(second, first);
    assert_eq!(provider.calls(), 1);
}

#[tokio::test]
async fn different_provider_signature_never_reuses_embedding() {
    let shared_cache = make_query_cache();
    let provider_a = Arc::new(ScriptedProvider::new(4));
    let provider_b = Arc::new(ScriptedProvider::new(4));
    let mut service_a = make_service(
        provider_a.clone(),
        Some("signature-a"),
        Arc::new(BackgroundTaskRunner::new()),
    );
    let mut service_b = make_service(
        provider_b.clone(),
        Some("signature-b"),
        Arc::new(BackgroundTaskRunner::new()),
    );
    service_a.query_embedding_cache = shared_cache.clone();
    service_b.query_embedding_cache = shared_cache;

    service_a
        .generate_query_embedding_with_background("same normalized query")
        .await
        .expect("first signature should produce an embedding");
    service_b
        .generate_query_embedding_with_background("same normalized query")
        .await
        .expect("second signature should produce its own embedding");

    assert_eq!(provider_a.calls(), 1);
    assert_eq!(provider_b.calls(), 1);
}

#[tokio::test]
async fn query_embedding_uses_cache_and_defers_inflight_tasks() {
    let provider = Arc::new(ScriptedProvider::new(4));
    let runner = Arc::new(BackgroundTaskRunner::new());
    let service = make_service(provider.clone(), None, runner.clone());

    // First call: miss, provider invoked, embedding cached.
    let first = service
        .generate_query_embedding_with_background("repeat me")
        .await
        .unwrap();
    assert_eq!(first.as_ref().unwrap().len(), 4);
    assert_eq!(provider.calls(), 1);

    // Second call: cache hit, provider not re-invoked.
    let second = service
        .generate_query_embedding_with_background("repeat me")
        .await
        .unwrap();
    assert_eq!(second, first);
    assert_eq!(provider.calls(), 1);

    // A new input that is already reserved as an inflight background task
    // is deferred (Ok(None)) instead of racing the provider.
    let task_key = service.background_query_task_key("deferred input");
    let _reservation = runner
        .try_admit(&task_key, 0)
        .expect("query retry is reserved");
    let deferred = service
        .generate_query_embedding_with_background("deferred input")
        .await
        .unwrap();
    assert!(deferred.is_none());
    assert_eq!(provider.calls(), 1);
}

#[tokio::test]
async fn fact_retry_retains_only_bounded_input_and_owns_running_work() {
    struct BlockingProvider {
        started: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<String>>>,
        release: Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
    }

    #[async_trait]
    impl EmbeddingProvider for BlockingProvider {
        fn is_enabled(&self) -> bool {
            true
        }

        fn provider_name(&self) -> &'static str {
            "openai-compatible"
        }

        fn dimension(&self) -> usize {
            4
        }

        async fn embed(&self, input: &str) -> Result<Vec<f64>, MemoryError> {
            if let Some(started) = self.started.lock().expect("started lock").take() {
                let _ = started.send(input.to_owned());
            }
            if let Some(release) = self.release.lock().await.take() {
                let _ = release.await;
            }
            Ok(vec![0.0; 4])
        }
    }

    let namespace = "org";
    let fact_id = "fact:123";
    let (started_tx, started_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    let runner = Arc::new(BackgroundTaskRunner::new());
    let service = make_service(
        Arc::new(BlockingProvider {
            started: std::sync::Mutex::new(Some(started_tx)),
            release: Mutex::new(Some(release_rx)),
        }),
        Some("signature-a"),
        runner.clone(),
    );
    let input = "é".repeat(9_000);
    let task_key = service.background_fact_task_key(namespace, fact_id);
    let expected_retained_bytes =
        "é".repeat(8_000).len() + namespace.len() + fact_id.len() + task_key.len();

    service
        .enqueue_background_fact_embedding(namespace.to_string(), fact_id.to_string(), input)
        .await;
    let provider_input = tokio::time::timeout(std::time::Duration::from_secs(5), started_rx)
        .await
        .expect("background fact provider call starts")
        .expect("provider sends its input");

    assert_eq!(provider_input, "é".repeat(8_000));
    assert_eq!(
        runner.resource_snapshot(),
        crate::embedding::providers::task_runner::BackgroundTaskSnapshot {
            admitted_tasks: 1,
            running_tasks: 1,
            retained_bytes: expected_retained_bytes,
        }
    );

    let _ = release_tx.send(());
    runner
        .join_until(tokio::time::Instant::now() + std::time::Duration::from_secs(5))
        .await
        .expect("background fact task joins");
    assert_eq!(
        runner.resource_snapshot(),
        crate::embedding::providers::task_runner::BackgroundTaskSnapshot::default()
    );
}

#[tokio::test]
async fn multibyte_input_is_accounted_by_utf8_bytes() {
    struct BlockingProvider {
        started: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<String>>>,
        release: Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
    }

    #[async_trait]
    impl EmbeddingProvider for BlockingProvider {
        fn is_enabled(&self) -> bool {
            true
        }

        fn provider_name(&self) -> &'static str {
            "openai-compatible"
        }

        fn dimension(&self) -> usize {
            4
        }

        async fn embed(&self, input: &str) -> Result<Vec<f64>, MemoryError> {
            if let Some(started) = self.started.lock().expect("started lock").take() {
                let _ = started.send(input.to_owned());
            }
            if let Some(release) = self.release.lock().await.take() {
                let _ = release.await;
            }
            Ok(vec![0.0; 4])
        }
    }

    let (started_tx, started_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    let runner = Arc::new(BackgroundTaskRunner::new());
    let service = make_service(
        Arc::new(BlockingProvider {
            started: std::sync::Mutex::new(Some(started_tx)),
            release: Mutex::new(Some(release_rx)),
        }),
        Some("signature-a"),
        runner.clone(),
    );
    let input = "é".repeat(12);
    let cache_key = service.query_embedding_cache_key(&input);
    let task_key = service.background_query_task_key(&input);
    let expected_retained_bytes = input.len() + cache_key.len() + task_key.len();

    service.enqueue_background_query_embedding(&input).await;
    let provider_input = tokio::time::timeout(std::time::Duration::from_secs(5), started_rx)
        .await
        .expect("background provider call starts")
        .expect("provider sends its input");

    assert_eq!(provider_input, input);
    assert_eq!(
        runner.resource_snapshot().retained_bytes,
        expected_retained_bytes
    );

    let _ = release_tx.send(());
    runner
        .join_until(tokio::time::Instant::now() + std::time::Duration::from_secs(5))
        .await
        .expect("background provider task joins");
}

#[tokio::test]
async fn long_query_uses_original_normalized_identity_not_provider_prefix() {
    struct RecordingRemoteProvider {
        calls: AtomicUsize,
        background_input: std::sync::Mutex<Option<String>>,
    }

    #[async_trait]
    impl EmbeddingProvider for RecordingRemoteProvider {
        fn is_enabled(&self) -> bool {
            true
        }

        fn provider_name(&self) -> &'static str {
            "openai-compatible"
        }

        fn dimension(&self) -> usize {
            4
        }

        async fn embed(&self, input: &str) -> Result<Vec<f64>, MemoryError> {
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                return Err(MemoryError::Transient("synthetic outage".to_string()));
            }
            *self.background_input.lock().expect("background input lock") = Some(input.to_owned());
            Ok(vec![0.25; 4])
        }
    }

    let provider = Arc::new(RecordingRemoteProvider {
        calls: AtomicUsize::new(0),
        background_input: std::sync::Mutex::new(None),
    });
    let runner = Arc::new(BackgroundTaskRunner::new());
    let service = make_service(provider.clone(), Some("signature-a"), runner.clone());
    let original = "x".repeat(8_001);

    assert!(
        service
            .generate_query_embedding_with_background(&original)
            .await
            .expect("transient query failure is deferred")
            .is_none()
    );
    runner
        .join_until(tokio::time::Instant::now() + std::time::Duration::from_secs(5))
        .await
        .expect("background query retry joins");

    assert_eq!(
        provider
            .background_input
            .lock()
            .expect("background input lock")
            .as_deref(),
        Some("x".repeat(8_000).as_str())
    );
    assert!(service.cached_query_embedding(&original).await.is_some());
    assert!(
        service
            .cached_query_embedding(&"x".repeat(8_000))
            .await
            .is_none()
    );
}

#[tokio::test]
async fn provider_outage_does_not_grow_admitted_resources() {
    let runner = Arc::new(BackgroundTaskRunner::new());
    let service = make_service(
        Arc::new(ScriptedRemoteProvider(AtomicUsize::new(100))),
        None,
        runner.clone(),
    );

    assert!(
        service
            .generate_query_embedding_with_background("same outage query")
            .await
            .expect("first transient provider error is deferred")
            .is_none()
    );
    assert!(
        service
            .generate_query_embedding_with_background("same outage query")
            .await
            .expect("in-flight retry avoids another provider call")
            .is_none()
    );
    assert!(
        service
            .generate_query_embedding_with_background("same outage query")
            .await
            .expect("repeated outage does not enqueue another retry")
            .is_none()
    );
    let snapshot = runner.resource_snapshot();

    assert_eq!(snapshot.admitted_tasks, 1);
    assert!(snapshot.running_tasks <= 1);
    assert!(snapshot.retained_bytes <= 262_144);
    runner.shutdown();
    runner
        .join_until(tokio::time::Instant::now() + std::time::Duration::from_secs(5))
        .await
        .expect("shutdown cancels the outage retry");
    assert_eq!(runner.resource_snapshot(), Default::default());
}

#[tokio::test]
async fn refused_request_spawns_no_waiter() {
    let provider = Arc::new(ScriptedRemoteProvider(AtomicUsize::new(100)));
    let runner = Arc::new(BackgroundTaskRunner::with_limits(
        crate::embedding::providers::task_runner::BackgroundEmbeddingLimits {
            max_admitted_tasks: 0,
            ..Default::default()
        },
    ));
    let service = make_service(provider.clone(), None, runner.clone());

    assert!(
        service
            .generate_query_embedding_with_background("retry refused")
            .await
            .expect("transient foreground failure remains deferred")
            .is_none()
    );
    assert_eq!(provider.0.load(Ordering::SeqCst), 99);
    assert_eq!(
        runner.resource_snapshot(),
        crate::embedding::providers::task_runner::BackgroundTaskSnapshot::default()
    );

    runner.shutdown();
    runner
        .join_until(tokio::time::Instant::now() + std::time::Duration::from_secs(5))
        .await
        .expect("refused work creates no tracked waiter");
}

#[tokio::test]
async fn query_at_background_byte_limit_is_admitted() {
    struct PendingProvider;

    #[async_trait]
    impl EmbeddingProvider for PendingProvider {
        fn is_enabled(&self) -> bool {
            true
        }

        fn provider_name(&self) -> &'static str {
            "openai-compatible"
        }

        fn dimension(&self) -> usize {
            4
        }

        async fn embed(&self, _input: &str) -> Result<Vec<f64>, MemoryError> {
            std::future::pending().await
        }
    }

    let runner = Arc::new(BackgroundTaskRunner::new());
    let service = make_service(Arc::new(PendingProvider), None, runner.clone());
    let input = "é".repeat(32_768);
    assert_eq!(input.len(), 65_536);

    service.enqueue_background_query_embedding(&input).await;

    assert_eq!(runner.resource_snapshot().admitted_tasks, 1);
    assert!(runner.resource_snapshot().retained_bytes <= 262_144);
    runner.shutdown();
    runner
        .join_until(tokio::time::Instant::now() + std::time::Duration::from_secs(5))
        .await
        .expect("shutdown cancels the bounded query retry");
    assert_eq!(runner.resource_snapshot(), Default::default());
}

#[tokio::test]
async fn oversized_query_does_not_admit_background_retry() {
    let provider = Arc::new(ScriptedRemoteProvider(AtomicUsize::new(100)));
    let runner = Arc::new(BackgroundTaskRunner::new());
    let service = make_service(provider.clone(), None, runner.clone());
    let input = "é".repeat(32_769);

    assert!(
        service
            .generate_query_embedding_with_background(&input)
            .await
            .expect("foreground transient failure remains deferred")
            .is_none()
    );
    assert_eq!(input.len(), 65_538);
    assert_eq!(provider.0.load(Ordering::SeqCst), 99);
    assert_eq!(
        runner.resource_snapshot(),
        crate::embedding::providers::task_runner::BackgroundTaskSnapshot::default()
    );

    runner.shutdown();
    runner
        .join_until(tokio::time::Instant::now() + std::time::Duration::from_secs(5))
        .await
        .expect("no background query work remains");
}

#[tokio::test]
async fn query_embedding_defers_transient_remote_errors() {
    let provider = Arc::new(ScriptedRemoteProvider(AtomicUsize::new(1)));
    let service = make_service(
        provider.clone(),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );

    // Transient remote failure: deferred to a background retry, the call
    // itself succeeds with no embedding.
    let deferred = service
        .generate_query_embedding_with_background("flaky")
        .await
        .unwrap();
    assert!(deferred.is_none());

    // Same input right after: the background task is inflight, so the
    // foreground path defers again instead of hammering the provider.
    let second = service
        .generate_query_embedding_with_background("flaky")
        .await
        .unwrap();
    assert!(second.is_none());
}

#[tokio::test]
async fn cached_query_embedding_evicts_expired_entries() {
    let service = make_service(
        Arc::new(ScriptedProvider::new(4)),
        None,
        Arc::new(BackgroundTaskRunner::new()),
    );
    let cache_key = service.query_embedding_cache_key("ttl probe");
    {
        let mut cache = service.query_embedding_cache.lock().await;
        let insertion_time = std::time::Instant::now()
            - crate::embedding::runtime::query_embedding_cache_ttl()
            - std::time::Duration::from_secs(1);
        assert_eq!(
            cache.insert(cache_key.clone(), vec![1.0; 4], insertion_time),
            crate::embedding::query_cache::QueryCacheInsertOutcome::Stored
        );
    }
    assert!(service.cached_query_embedding("ttl probe").await.is_none());
    let cache = service.query_embedding_cache.lock().await;
    assert!(cache.is_empty(), "expired entry must be purged");
}

#[tokio::test]
async fn store_embedding_on_fact_rejects_dimension_mismatch() {
    let provider = Arc::new(MismatchedProvider {
        dimension: 4,
        returned: 2,
    });
    let db = Arc::new(MockDbClient::new().expect_select_one(
        "fact:1",
        // A stale signature so the write path is not short-circuited
        // before dimension validation.
        Some(json!({"fact_id": "fact:1", "embedding_signature": "sig-previous"})),
    ));
    let service = EmbeddingService::new(
        db,
        "org",
        StdoutLogger::new("warn"),
        provider,
        0.8,
        Some("sig-a".to_string()),
        Some("test-model".to_string()),
        Some(4),
        Arc::new(RwLock::new(
            crate::platform::context_cache::ContextCacheState::new(
                const { std::num::NonZeroUsize::new(8).unwrap() },
                const { std::num::NonZeroUsize::new(16 * 1024 * 1024).unwrap() },
            ),
        )),
        make_query_cache(),
        Arc::new(BackgroundTaskRunner::new()),
    );

    // `store_embedding_on_fact` reads the record, validates the vector
    // against the provider dimension, and rejects mismatches before write.
    let err = service
        .store_embedding_on_fact("fact:1", vec![1.0, 2.0])
        .await
        .unwrap_err();
    std::assert_matches!(
        err, MemoryError::Validation(ref msg) if msg.contains("dimension mismatch"),
        "expected dimension mismatch, got {err:?}"
    );
}

struct MismatchedProvider {
    dimension: usize,
    returned: usize,
}

#[async_trait]
impl EmbeddingProvider for MismatchedProvider {
    fn is_enabled(&self) -> bool {
        true
    }

    fn provider_name(&self) -> &'static str {
        "mismatched"
    }

    fn dimension(&self) -> usize {
        self.dimension
    }

    async fn embed(&self, _input: &str) -> Result<Vec<f64>, MemoryError> {
        Ok(vec![0.5; self.returned])
    }
}
