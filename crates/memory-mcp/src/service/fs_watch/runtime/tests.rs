//! Runtime shutdown and lease renewal, including embedded database integration.
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;

use crate::service::MemoryService;
use crate::storage::DbClient;

#[test]
fn startup_generations_are_unique_within_a_process() {
    assert_ne!(super::startup_generation(), super::startup_generation());
}

#[tokio::test]
async fn shutdown_reports_a_panicked_worker() {
    check_failed_processor(async {}).await;
}

#[tokio::test(start_paused = true)]
async fn discovery_timeout_does_not_hide_a_panicked_worker() {
    check_failed_processor(std::future::pending()).await;
}

async fn check_failed_processor(scanner: impl Future<Output = ()> + Send + 'static) {
    let logs = crate::logging::capture::install();
    let db = Arc::new(crate::service::mock_db::MockDbClient::new());
    let runtime = super::FsWatchRuntime {
        stop_discovery: Default::default(),
        watcher_handle: tokio::spawn(async {}),
        scanner_handle: tokio::spawn(scanner),
        processor: super::ProcessorRuntime {
            stop_dequeue: Default::default(),
            current_lease: Arc::new(tokio::sync::Mutex::new(None)),
            handle: tokio::spawn(async { panic!("controlled worker panic") }),
        },
        db_client: db,
        namespace: "org".into(),
    };
    let outcome = runtime.shutdown().await;
    assert!(!outcome.lease_released);
    assert!(
        logs.lines()
            .iter()
            .any(|line| line.contains("fs_watch.recover_failed") && line.contains("task_panicked")),
        "worker panic must be identifiable"
    );
}

#[tokio::test(start_paused = true)]
async fn shutdown_stops_worker_before_releasing_its_claim() {
    use std::sync::atomic::{AtomicBool, Ordering};
    struct ExitSignal(Arc<AtomicBool>);
    impl Drop for ExitSignal {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    let db = Arc::new(
        crate::storage::SurrealDbClient::connect_in_memory("shutdown_test", "org", "warn")
            .await
            .expect("connect"),
    );
    db.apply_migrations("org").await.expect("migrations");
    let store = crate::memory::InboxRevisionStoreClient::new(db.clone(), "org".into());
    let record = crate::memory::inbox_revision_store::new_revision_record(
        "fs:shutdown".into(),
        "shutdown.md".into(),
        "abc123".into(),
        "document".into(),
        Utc::now(),
        "content".into(),
        "episode:shutdown".into(),
        Utc::now(),
    );
    store.discover_prepared(&record).await.expect("discover");
    let claim = store
        .claim_next("worker", chrono::Duration::minutes(5))
        .await
        .expect("claim")
        .expect("leased");
    let stopped = Arc::new(AtomicBool::new(false));
    let signal = ExitSignal(stopped.clone());
    let entered = Arc::new(tokio::sync::Notify::new());
    let task_entered = entered.clone();
    let handle = tokio::spawn(async move {
        let _signal = signal;
        task_entered.notify_one();
        std::future::pending::<()>().await;
    });
    tokio::time::timeout(Duration::from_secs(5), entered.notified())
        .await
        .expect("task reached barrier");
    let runtime = super::FsWatchRuntime {
        stop_discovery: Default::default(),
        watcher_handle: tokio::spawn(async {}),
        scanner_handle: tokio::spawn(async {}),
        processor: super::ProcessorRuntime {
            stop_dequeue: Default::default(),
            current_lease: Arc::new(tokio::sync::Mutex::new(Some(claim.lease))),
            handle,
        },
        db_client: db,
        namespace: "org".into(),
    };
    let shutdown = tokio::spawn(runtime.shutdown());
    tokio::task::yield_now().await;
    tokio::time::advance(Duration::from_secs(31)).await;
    let outcome = tokio::time::timeout(Duration::from_secs(10), shutdown)
        .await
        .expect("bounded shutdown")
        .expect("shutdown joined");
    assert!(
        stopped.load(Ordering::SeqCst),
        "worker must stop before lease release"
    );
    assert!(
        outcome.lease_released,
        "claim should be released after worker stops"
    );
    assert!(
        store
            .claim_next("next", chrono::Duration::seconds(60))
            .await
            .expect("claim")
            .is_some()
    );
}

async fn shutdown_with_stalled_storage(
    lease: Option<crate::models::inbox_revision::InboxRevisionLease>,
) -> super::FsWatchShutdownOutcome {
    use crate::error::MemoryError;
    use serde_json::Value;
    struct StalledDb(Arc<tokio::sync::Notify>);
    #[async_trait::async_trait]
    impl DbClient for StalledDb {
        async fn select_one(&self, _: &str, _: &str) -> Result<Option<Value>, MemoryError> {
            unreachable!()
        }
        async fn select_table(
            &self,
            _: crate::storage::table_scope::OwnedTable,
            _: &str,
        ) -> Result<Vec<Value>, MemoryError> {
            unreachable!()
        }
        async fn create(
            &self,
            _: &str,
            _: Value,
            _: &str,
            _: &[&str],
        ) -> Result<Value, MemoryError> {
            unreachable!()
        }
        async fn update(
            &self,
            _: &str,
            _: Value,
            _: &str,
            _: &[&str],
        ) -> Result<Value, MemoryError> {
            unreachable!()
        }
        async fn query(&self, _: &str, _: Option<Value>, _: &str) -> Result<Value, MemoryError> {
            self.0.notify_one();
            std::future::pending().await
        }
        async fn apply_migrations(&self, _: &str) -> Result<(), MemoryError> {
            unreachable!()
        }
    }
    let entered = Arc::new(tokio::sync::Notify::new());
    let runtime = super::FsWatchRuntime {
        stop_discovery: Default::default(),
        watcher_handle: tokio::spawn(async {}),
        scanner_handle: tokio::spawn(async {}),
        processor: super::ProcessorRuntime {
            stop_dequeue: Default::default(),
            current_lease: Arc::new(tokio::sync::Mutex::new(lease)),
            handle: tokio::spawn(async {}),
        },
        db_client: Arc::new(StalledDb(entered.clone())),
        namespace: "org".into(),
    };
    let task = tokio::spawn(runtime.shutdown());
    tokio::time::timeout(Duration::from_secs(5), entered.notified())
        .await
        .expect("task reached barrier");
    tokio::time::advance(Duration::from_secs(6)).await;
    tokio::time::timeout(Duration::from_secs(1), task)
        .await
        .expect("bounded shutdown")
        .expect("join")
}

#[tokio::test(start_paused = true)]
async fn stalled_final_depth_sample_does_not_report_a_lease_failure() {
    let outcome = shutdown_with_stalled_storage(None).await;
    assert!(outcome.lease_released);
}

#[tokio::test(start_paused = true)]
async fn shutdown_reports_a_stalled_lease_release_within_a_bound() {
    use crate::models::inbox_revision::{InboxRevisionId, InboxRevisionLease};

    let logs = crate::logging::capture::install();
    let outcome = shutdown_with_stalled_storage(Some(InboxRevisionLease {
        revision_id: InboxRevisionId::from_hash("abc"),
        owner: "worker".into(),
    }))
    .await;
    assert!(!outcome.lease_released);
    assert!(
        logs.lines()
            .iter()
            .any(|line| line.contains("fs_watch.recover_failed")
                && line.contains("lease_release_timed_out")),
        "timeout must be reported"
    );
}

struct BlockedRevision {
    _inbox: tempfile::TempDir,
    db: Arc<crate::storage::SurrealDbClient>,
    runtime: super::FsWatchRuntime,
    record: crate::models::inbox_revision::InboxRevisionRecord,
    release: Arc<tokio::sync::Notify>,
}

async fn block_revision_in_extraction() -> BlockedRevision {
    use crate::config::fs_watch::FsWatchConfig;
    use crate::embedding::providers::DisabledEmbeddingProvider;
    use crate::knowledge::entity_extraction::NerScheduling;
    use crate::service::EntityExtractor;

    struct BlockingExtractor(Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>);
    #[async_trait::async_trait]
    impl EntityExtractor for BlockingExtractor {
        fn provider_name(&self) -> &'static str {
            "blocking"
        }
        fn scheduling(&self) -> NerScheduling {
            NerScheduling::Inline
        }
        async fn extract_candidates(
            &self,
            _: &str,
        ) -> Result<Vec<crate::models::EntityCandidate>, crate::error::MemoryError> {
            self.0.notify_one();
            self.1.notified().await;
            Ok(Vec::new())
        }
    }
    let inbox = tempfile::tempdir().expect("inbox");
    let db = Arc::new(
        crate::storage::SurrealDbClient::connect_in_memory("renew_test", "org", "warn")
            .await
            .expect("connect"),
    );
    db.apply_migrations("org").await.expect("migrations");
    let store = crate::memory::InboxRevisionStoreClient::new(db.clone(), "org".into());
    let entered = Arc::new(tokio::sync::Notify::new());
    let release = Arc::new(tokio::sync::Notify::new());
    let service = MemoryService::new_with_embedding_provider(
        db.clone(),
        "org".into(),
        "warn".into(),
        50,
        100,
        Arc::new(DisabledEmbeddingProvider::new(
            crate::config::DEFAULT_EMBEDDING_DIMENSION,
        )),
        crate::config::DEFAULT_EMBEDDING_SIMILARITY_THRESHOLD,
        Arc::new(BlockingExtractor(entered.clone(), release.clone())),
    )
    .expect("service");
    use sha2::Digest;
    let content = "Alice Smith reports revenue.";
    let hash = hex::encode(sha2::Sha256::digest(content.as_bytes()));
    let t_ref = Utc::now();
    let episode =
        crate::service::deterministic_episode_id_v2("document", &format!("fs:live:{hash}"), t_ref);
    let record = crate::memory::inbox_revision_store::new_revision_record(
        "fs:live".into(),
        "live.md".into(),
        hash,
        "document".into(),
        t_ref,
        content.into(),
        episode,
        Utc::now(),
    );
    store.discover_prepared(&record).await.expect("discover");
    let runtime = super::FsWatchRuntime::start(
        service,
        FsWatchConfig {
            inbox: inbox.path().into(),
        },
    )
    .await
    .expect("start");
    tokio::time::timeout(Duration::from_secs(10), entered.notified())
        .await
        .expect("extract entered");
    BlockedRevision {
        _inbox: inbox,
        db,
        runtime,
        record,
        release,
    }
}

#[cfg(feature = "prometheus")]
#[tokio::test]
async fn forced_shutdown_returns_inflight_work_to_the_queue() {
    use crate::observability::tests::{exposed, render};
    exposed(|| async {
        let blocked = block_revision_in_extraction().await;
        assert!(render().contains("memory_fs_watch_inflight 1\n"));
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(6)).await;
        tokio::time::resume();
        tokio::time::timeout(Duration::from_secs(3), async {
            while !render().contains("memory_fs_watch_queue_depth 0\n") {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("reconciliation must exclude the active revision");
        tokio::time::pause();
        let shutdown = tokio::spawn(blocked.runtime.shutdown());
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(31)).await;
        tokio::time::resume();
        let outcome = tokio::time::timeout(Duration::from_secs(8), shutdown)
            .await
            .expect("bounded shutdown")
            .expect("join shutdown");
        assert!(outcome.lease_released);
        assert!(render().contains("memory_fs_watch_inflight 0\n"));
        assert!(render().contains("memory_fs_watch_queue_depth 1\n"));
    })
    .await;
}

#[tokio::test]
async fn runtime_renews_a_live_processing_lease() {
    let BlockedRevision {
        _inbox,
        db,
        runtime,
        record,
        release,
    } = block_revision_in_extraction().await;
    db.query(
        &format!(
            "UPDATE {} SET lease_expires_at = time::now() + 10s",
            record.revision_id.as_str()
        ),
        None,
        "org",
    )
    .await
    .expect("shorten lease");
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(6)).await;
    tokio::time::resume();
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let row = db
                .select_one(record.revision_id.as_str(), "org")
                .await
                .expect("select")
                .expect("row");
            let expiry = row
                .get("lease_expires_at")
                .and_then(|v| v.as_str())
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .expect("expiry");
            if expiry.with_timezone(&Utc) > Utc::now() + chrono::Duration::seconds(60) {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("live claim must be renewed while extraction is blocked");
    release.notify_one();
    runtime.shutdown().await;
}

#[cfg(feature = "prometheus")]
#[tokio::test]
async fn startup_scan_counts_only_new_revisions() {
    crate::observability::tests::exposed(|| async {
        let dir = tempfile::tempdir().expect("inbox");
        std::fs::write(dir.path().join("note.md"), "first revision").expect("write");
        let db = Arc::new(
            crate::storage::SurrealDbClient::connect_in_memory("scan_metric", "org", "warn")
                .await
                .expect("connect"),
        );
        db.apply_migrations("org").await.expect("migrations");
        let store = crate::memory::InboxRevisionStoreClient::new(db, "org".into());
        let stop = tokio_util::sync::CancellationToken::new();
        let adapter = super::InboxScanAdapter {
            inbox: dir.path(),
            store: &store,
            stop: &stop,
        };
        let telemetry = super::FsWatchTelemetry::new();
        super::run_startup_scan(&adapter, &telemetry).await;
        super::run_startup_scan(&adapter, &telemetry).await;
        let exposition = crate::observability::tests::render();
        assert_eq!(
            crate::observability::tests::sample_series(
                &exposition,
                crate::observability::METRIC_FS_WATCH_SCAN_FILES_TOTAL,
                "outcome=\"enqueued\""
            ),
            Some(1.0)
        );
        assert_eq!(
            crate::observability::tests::sample_series(
                &exposition,
                crate::observability::METRIC_FS_WATCH_SCAN_FILES_TOTAL,
                "outcome=\"duplicate\""
            ),
            Some(1.0)
        );
    })
    .await;
}

#[cfg(feature = "prometheus")]
#[tokio::test]
async fn startup_scan_reports_storage_failure_without_enqueueing() {
    crate::observability::tests::exposed(|| async {
        let dir = tempfile::tempdir().expect("inbox");
        std::fs::write(dir.path().join("note.md"), "first revision").expect("write");
        let db = Arc::new(
            crate::service::mock_db::MockDbClient::new().expect_create_with(|| {
                Err(crate::error::MemoryError::Storage(
                    "controlled failure".into(),
                ))
            }),
        );
        let store = crate::memory::InboxRevisionStoreClient::new(db, "org".into());
        let stop = tokio_util::sync::CancellationToken::new();
        let adapter = super::InboxScanAdapter {
            inbox: dir.path(),
            store: &store,
            stop: &stop,
        };
        super::run_startup_scan(&adapter, &super::FsWatchTelemetry::new()).await;
        let exposition = crate::observability::tests::render();
        let metric = crate::observability::METRIC_FS_WATCH_SCAN_FILES_TOTAL;
        assert_eq!(
            crate::observability::tests::sample_series(&exposition, metric, "outcome=\"enqueued\""),
            None
        );
        assert_eq!(
            crate::observability::tests::sample_series(
                &exposition,
                metric,
                "outcome=\"failed_store\""
            ),
            Some(1.0)
        );
    })
    .await;
}
