//! Tracked filesystem-ingestion runtime owned by the stdio MCP server.
//!
//! Startup validates and attaches the OS watcher before launching a
//! non-blocking background scan; both funnel into the durable inbox revision
//! store. A sequential processor drains the store. The watcher is recreated
//! with bounded backoff and then enters a logged degraded state. Shutdown
//! grants the in-flight revision 30 seconds, then bounds task cancellation
//! and lease cleanup separately to five seconds each.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::config::fs_watch::FsWatchConfig;
use crate::error::MemoryError;
use crate::logging::StdoutLogger;
use crate::memory::InboxRevisionStoreClient;
use crate::memory::inbox_revision_store::new_revision_record;
use crate::models::inbox_revision::{InboxRevisionLease, InboxRevisionRecord};
use crate::service::fs_watch::candidate::{
    CandidateOutcome, CandidateSkipReason, PreparedInboxRevision, prepare_candidate,
};
use crate::service::fs_watch::processor::InboxRevisionProcessor;
use crate::service::fs_watch::telemetry::FsWatchTelemetry;
use crate::service::{MemoryService, deterministic_episode_id_v2};

const RECONCILIATION_INTERVAL: Duration = Duration::from_secs(5);

/// Startup generation marker for requeueing failed revisions once per start.
fn startup_generation() -> String {
    format!("startup-{}", uuid::Uuid::new_v4())
}

/// Result of bounded shutdown.
#[derive(Debug)]
pub struct FsWatchShutdownOutcome {
    /// Total seconds spent stopping tasks and attempting lease cleanup.
    pub waited_secs: u64,
    /// Whether the in-flight lease was released via `release_interrupted`.
    pub lease_released: bool,
}

/// Tracks the processor's current lease and its stop-dequeue token.
pub struct ProcessorRuntime {
    stop_dequeue: CancellationToken,
    current_lease: Arc<tokio::sync::Mutex<Option<InboxRevisionLease>>>,
    handle: tokio::task::JoinHandle<()>,
}

/// Owns the watcher, scanner, and processor tasks.
pub struct FsWatchRuntime {
    stop_discovery: CancellationToken,
    watcher_handle: tokio::task::JoinHandle<()>,
    scanner_handle: tokio::task::JoinHandle<()>,
    processor: ProcessorRuntime,
    db_client: Arc<dyn crate::storage::DbClient>,
    namespace: String,
}

/// Event bridge: sends `notify::Result<Event>` into a Tokio channel, recreates
/// the watcher with bounded backoff on failure, then degrades.
fn spawn_event_bridge(
    inbox: std::path::PathBuf,
    store: InboxRevisionStoreClient,
    logger: StdoutLogger,
    telemetry: FsWatchTelemetry,
    stop_discovery: CancellationToken,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut backoff_attempts = 0u32;
        loop {
            if stop_discovery.is_cancelled() {
                return;
            }
            match run_watcher_cycle(&inbox, &store, &stop_discovery).await {
                Ok(()) => return,
                Err(_) => {
                    backoff_attempts += 1;
                    const MAX_BACKOFF_ATTEMPTS: u32 = 5;
                    if backoff_attempts >= MAX_BACKOFF_ATTEMPTS {
                        telemetry.set_degraded(true);
                        logger.log(
                            crate::platform::log_event::log_event(
                                "fs_watch.degraded",
                                serde_json::json!({}),
                                serde_json::json!({"status": "watcher_backend_exhausted"}),
                                None,
                                None,
                                None,
                            ),
                            crate::logging::LogLevel::Warn,
                        );
                        return;
                    }
                    let delay_ms = 500u64 << backoff_attempts.min(4);
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                }
            }
        }
    })
}

/// One watcher backend lifetime: attach, forward events, exit on channel close.
async fn run_watcher_cycle(
    inbox: &Path,
    store: &InboxRevisionStoreClient,
    stop_discovery: &CancellationToken,
) -> Result<(), MemoryError> {
    let (tx, mut rx) = mpsc::channel::<notify::Result<Event>>(256);
    let mut watcher = RecommendedWatcher::new(
        move |result| {
            let _ = tx.try_send(result);
        },
        Config::default().with_follow_symlinks(false),
    )
    .map_err(|err| {
        MemoryError::Storage(format!("failed to initialize filesystem watcher: {err}"))
    })?;
    watcher
        .watch(inbox, RecursiveMode::Recursive)
        .map_err(|err| {
            MemoryError::Storage(format!(
                "failed to watch inbox directory `{}`: {err}",
                inbox.display()
            ))
        })?;

    loop {
        tokio::select! {
            _ = stop_discovery.cancelled() => return Ok(()),
            result = rx.recv() => {
                match result {
                    Some(Ok(event)) => handle_watch_event(store, inbox, &event).await,
                    Some(Err(_)) => {
                        return Err(MemoryError::Transient("watcher backend event error".to_string()));
                    }
                    None => return Ok(()),
                }
            }
        }
    }
}

/// Dispatches one watcher event through the shared discover→prepare→persist
/// path.
async fn handle_watch_event(store: &InboxRevisionStoreClient, inbox: &Path, event: &Event) {
    let is_create_or_modify = event.kind.is_create() || event.kind.is_modify();
    let is_remove = event.kind.is_remove();
    if !(is_create_or_modify || is_remove) {
        return;
    }
    for path in &event.paths {
        if !path.starts_with(inbox) {
            continue;
        }
        let metadata = std::fs::symlink_metadata(path);
        match metadata {
            Ok(metadata)
                if metadata.file_type().is_file() && !metadata.file_type().is_symlink() =>
            {
                let _ = discover_path(store, inbox, path).await;
            }
            Ok(metadata) if metadata.file_type().is_dir() && !metadata.file_type().is_symlink() => {
                rescan_subtree(store, inbox, path).await;
            }
            Ok(_) => {}
            Err(_) if is_remove || is_create_or_modify => {
                if let Some(parent) = path.parent() {
                    rescan_subtree(store, inbox, parent).await;
                }
            }
            Err(_) => {}
        }
    }
}

/// Shared discovery pipeline for one candidate path.
async fn discover_path(store: &InboxRevisionStoreClient, inbox: &Path, path: &Path) -> bool {
    let config = FsWatchConfig {
        inbox: inbox.to_path_buf(),
    };
    let cancel = CancellationToken::new();
    let Ok(outcome) = prepare_candidate(&config, path, None, &cancel).await else {
        return false;
    };
    let prepared = match outcome {
        CandidateOutcome::Ready(prepared) => prepared,
        CandidateOutcome::Skipped(CandidateSkipReason::UnsupportedFormat) => return true,
        CandidateOutcome::Skipped(_) => return false,
    };
    let record = build_record(&prepared);
    match store.discover_prepared(&record).await {
        Ok(_) => true,
        Err(error) => {
            crate::logging::emit_best_effort_failure("fs_watch.discover_failed", &error);
            false
        }
    }
}

/// Rescans one affected directory because watcher backends may report a rename
/// against its parent instead of reporting the destination file path.
async fn rescan_subtree(store: &InboxRevisionStoreClient, inbox: &Path, root: &Path) {
    if !root.starts_with(inbox) {
        return;
    }
    let Ok(metadata) = std::fs::symlink_metadata(root) else {
        return;
    };
    if !metadata.file_type().is_dir() || metadata.file_type().is_symlink() {
        return;
    }

    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                pending.push(path);
            } else if file_type.is_file() {
                let _ = discover_path(store, inbox, &path).await;
            }
        }
    }
}

fn reconciliation_ticks() -> tokio::time::Interval {
    let mut ticks = tokio::time::interval_at(
        tokio::time::Instant::now() + RECONCILIATION_INTERVAL,
        RECONCILIATION_INTERVAL,
    );
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    ticks
}

async fn maintain_inbox(store: &InboxRevisionStoreClient, telemetry: &FsWatchTelemetry) {
    let mut ticks = reconciliation_ticks();
    loop {
        ticks.tick().await;
        if let Err(error) = store.requeue_expired_leases().await {
            crate::logging::emit_best_effort_failure("fs_watch.recover_failed", &error);
        }
        refresh_queue_depth(store, telemetry).await;
    }
}

async fn scan_inbox_files(adapter: &InboxScanAdapter<'_>, telemetry: &FsWatchTelemetry) {
    run_startup_scan(adapter, telemetry).await;
    let mut observed = HashMap::new();
    let mut ticks = reconciliation_ticks();
    loop {
        ticks.tick().await;
        crate::memory::api::reconcile_inbox(adapter, &mut observed).await;
    }
}

async fn run_startup_scan(adapter: &InboxScanAdapter<'_>, telemetry: &FsWatchTelemetry) {
    let inbox = adapter.inbox;
    let store = adapter.store;
    let mut pending = vec![inbox.to_path_buf()];
    while let Some(dir) = pending.pop() {
        if adapter.stop.is_cancelled() {
            return;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                if !file_type.is_symlink() {
                    pending.push(path);
                }
                continue;
            }
            if file_type.is_symlink() {
                telemetry.record_scan_file("skipped_symlink");
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            let config = FsWatchConfig {
                inbox: inbox.to_path_buf(),
            };
            match prepare_candidate(&config, &path, None, adapter.stop).await {
                Ok(CandidateOutcome::Ready(prepared)) => {
                    telemetry.record_scan_file("enqueued");
                    let record = build_record(&prepared);
                    match store.discover_prepared(&record).await {
                        Ok(_) => true,
                        Err(error) => {
                            crate::logging::emit_best_effort_failure(
                                "fs_watch.discover_failed",
                                &error,
                            );
                            false
                        }
                    }
                }
                Ok(CandidateOutcome::Skipped(CandidateSkipReason::Symlink)) => {
                    telemetry.record_scan_file("skipped_symlink");
                    false
                }
                Ok(CandidateOutcome::Skipped(CandidateSkipReason::UnsupportedFormat)) => {
                    telemetry.record_scan_file("skipped_unsupported");
                    true
                }
                Ok(CandidateOutcome::Skipped(CandidateSkipReason::NotRegularFile)) => {
                    telemetry.record_scan_file("skipped_not_regular");
                    false
                }
                Ok(CandidateOutcome::Skipped(CandidateSkipReason::Interrupted)) => {
                    telemetry.record_scan_file("interrupted");
                    false
                }
                Ok(CandidateOutcome::Skipped(CandidateSkipReason::OutsideRoot)) => {
                    telemetry.record_scan_file("skipped_outside_root");
                    false
                }
                Err(_) => {
                    telemetry.record_scan_file("failed_read");
                    false
                }
            };
        }
    }
}

/// Filesystem enumeration is an adapter; reconciliation policy belongs to memory.
struct InboxScanAdapter<'a> {
    inbox: &'a Path,
    store: &'a InboxRevisionStoreClient,
    stop: &'a CancellationToken,
}

#[async_trait::async_trait]
impl crate::memory::api::InboxReconciliationPort for InboxScanAdapter<'_> {
    async fn snapshot(&self) -> Vec<(PathBuf, String)> {
        let mut files = Vec::new();
        let mut pending = vec![self.inbox.to_path_buf()];
        while let Some(dir) = pending.pop() {
            if self.stop.is_cancelled() {
                break;
            }
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                if self.stop.is_cancelled() {
                    return files;
                }
                let path = entry.path();
                let Ok(metadata) = std::fs::symlink_metadata(&path) else {
                    continue;
                };
                if metadata.file_type().is_symlink() {
                    continue;
                }
                if metadata.is_dir() {
                    pending.push(path);
                } else if metadata.is_file() {
                    files.push((
                        path,
                        format!("{}:{:?}", metadata.len(), metadata.modified().ok()),
                    ));
                }
            }
        }
        files
    }

    async fn discover(&self, path: &Path) -> bool {
        discover_path(self.store, self.inbox, path).await
    }

    fn cancelled(&self) -> bool {
        self.stop.is_cancelled()
    }
}

/// Builds a durable record from a prepared revision.
fn build_record(prepared: &PreparedInboxRevision) -> InboxRevisionRecord {
    new_revision_record(
        prepared.lineage.clone(),
        prepared.relative_path.clone(),
        prepared.content_sha256.clone(),
        prepared.source_type.clone(),
        prepared.t_ref,
        prepared.prepared_content.clone(),
        deterministic_episode_id_v2(&prepared.source_type, &prepared.source_id, prepared.t_ref),
        chrono::Utc::now(),
    )
}

impl FsWatchRuntime {
    /// Validates backend attachment synchronously, then spawns the event
    /// bridge, startup scan, and sequential processor.
    pub async fn start(service: MemoryService, config: FsWatchConfig) -> Result<Self, MemoryError> {
        let telemetry = FsWatchTelemetry::new();
        // The degraded gauge is a one-way latch with no else branch: it was
        // only ever set when the retry loop gave up, so a healthy deployment
        // exported no series at all and the dashboard read "No data" instead
        // of a green 0. Export the healthy state from startup. A deployment
        // that never starts a watcher still exports nothing, which is how
        // "off" stays distinguishable from "running and not degraded".
        telemetry.set_degraded(false);
        let store = InboxRevisionStoreClient::new(
            service.db_client.clone(),
            service.active_namespace.clone(),
        );

        // Synchronously validate that the watcher can attach before the MCP
        // transport is ready.
        let mut probe =
            RecommendedWatcher::new(|_| {}, Config::default().with_follow_symlinks(false))
                .map_err(|err| {
                    MemoryError::ConfigInvalid(format!(
                        "failed to initialize filesystem watcher for `{}`: {err}",
                        config.inbox.display()
                    ))
                })?;
        probe
            .watch(&config.inbox, RecursiveMode::Recursive)
            .map_err(|err| {
                MemoryError::ConfigInvalid(format!(
                    "failed to watch inbox `{}`: {err}",
                    config.inbox.display()
                ))
            })?;
        drop(probe);

        // Recovery: requeue failed revisions once per startup generation and
        // requeue expired leases from a previous crash.
        let generation = startup_generation();
        if let Err(error) = store.requeue_failed_for_startup(&generation).await {
            crate::logging::emit_best_effort_failure("fs_watch.recover_failed", &error);
        }
        if let Err(error) = store.requeue_expired_leases().await {
            crate::logging::emit_best_effort_failure("fs_watch.recover_failed", &error);
        }

        // Queue-depth gauge reflects the durable backlog after recovery.
        refresh_queue_depth(&store, &telemetry).await;

        service.logger.log(
            crate::platform::log_event::log_event(
                "fs_watch.ready",
                serde_json::json!({"inbox": config.inbox.display().to_string()}),
                serde_json::json!({"status": "listening"}),
                None,
                None,
                None,
            ),
            crate::logging::LogLevel::Info,
        );

        let stop_discovery = CancellationToken::new();
        let stop_dequeue = CancellationToken::new();
        let current_lease = Arc::new(tokio::sync::Mutex::new(None));

        // Watcher-first: the event bridge attaches before the scan starts.
        let watcher_handle = spawn_event_bridge(
            config.inbox.clone(),
            store.clone(),
            service.logger.clone(),
            telemetry.clone(),
            stop_discovery.clone(),
        );

        let scan_store = store.clone();
        let scan_telemetry = telemetry.clone();
        let scan_stop = stop_discovery.clone();
        let scan_inbox = config.inbox.clone();
        let scanner_handle = tokio::spawn(async move {
            let adapter = InboxScanAdapter {
                inbox: &scan_inbox,
                store: &scan_store,
                stop: &scan_stop,
            };
            // A large directory can take minutes to stabilize. Keep lease recovery
            // and backlog sampling independent of both scans, in the same task.
            tokio::select! {
                _ = scan_stop.cancelled() => {},
                _ = scan_inbox_files(&adapter, &scan_telemetry) => {},
                _ = maintain_inbox(&scan_store, &scan_telemetry) => {},
            }
        });

        // Sequential processor with a separate stop-dequeue token.
        let processor_handle = tokio::spawn({
            let processor_store = store.clone();
            let processor_service = service.clone();
            let processor_telemetry = telemetry.clone();
            let processor_stop = stop_dequeue.clone();
            let processor_lease = current_lease.clone();
            async move {
                let processor = InboxRevisionProcessor::new(
                    processor_store,
                    crate::memory::capabilities::deps::ExtractDeps::from(&processor_service),
                    processor_service.ingestion_service.clone(),
                    processor_service.logger.clone(),
                    processor_telemetry,
                    processor_stop,
                    processor_lease,
                );
                processor.run().await;
            }
        });

        Ok(Self {
            stop_discovery,
            watcher_handle,
            scanner_handle,
            processor: ProcessorRuntime {
                stop_dequeue,
                current_lease,
                handle: processor_handle,
            },
            db_client: service.db_client.clone(),
            namespace: service.active_namespace.clone(),
        })
    }

    /// Stop all tasks before releasing an interrupted claim, with bounded cleanup.
    pub async fn shutdown(self) -> FsWatchShutdownOutcome {
        self.stop_discovery.cancel();
        self.processor.stop_dequeue.cancel();
        let started = tokio::time::Instant::now();
        let (watcher, scanner, processor) = tokio::join!(
            stop_task(self.watcher_handle, "watcher"),
            stop_task(self.scanner_handle, "scanner"),
            stop_task(self.processor.handle, "processor")
        );
        let stopped = watcher && scanner && processor;
        let cleanup_deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        let store = InboxRevisionStoreClient::new(self.db_client, self.namespace);
        let lease_released = if stopped {
            match tokio::time::timeout_at(cleanup_deadline, async {
                let lease = self.processor.current_lease.lock().await.clone();
                if let Some(lease) = lease {
                    match store
                        .release_interrupted(&lease.revision_id, &lease.owner)
                        .await
                    {
                        Ok(()) => true,
                        Err(error) => {
                            crate::logging::emit_best_effort_failure(
                                "fs_watch.recover_failed",
                                &error,
                            );
                            false
                        }
                    }
                } else {
                    true
                }
            })
            .await
            {
                Ok(released) => released,
                Err(_) => {
                    let error = MemoryError::DatabaseTimeout;
                    crate::logging::emit(
                        HashMap::from([
                            ("op".into(), serde_json::json!("fs_watch.recover_failed")),
                            (
                                "status".into(),
                                serde_json::json!("lease_release_timed_out"),
                            ),
                            ("error".into(), serde_json::json!(error.to_string())),
                        ]),
                        error.log_level(),
                    );
                    false
                }
            }
        } else {
            false
        };
        // The reconciler has stopped. Sample the final backlog within the
        // remaining cleanup budget, independently of the lease outcome.
        if lease_released
            && tokio::time::timeout_at(
                cleanup_deadline,
                refresh_queue_depth(&store, &FsWatchTelemetry::new()),
            )
            .await
            .is_err()
        {
            crate::logging::emit_best_effort_failure(
                "fs_watch.recover_failed",
                &MemoryError::DatabaseTimeout,
            );
        }
        FsWatchShutdownOutcome {
            waited_secs: started.elapsed().as_secs(),
            lease_released,
        }
    }
}

async fn refresh_queue_depth(store: &InboxRevisionStoreClient, telemetry: &FsWatchTelemetry) {
    match store.queue_depth().await {
        Ok(depth) => telemetry.set_queue_depth(depth),
        Err(error) => crate::logging::emit_best_effort_failure("fs_watch.recover_failed", &error),
    }
}

// Each join retains its own result, even if a sibling exceeds the grace period.
async fn stop_task(mut task: tokio::task::JoinHandle<()>, task_name: &str) -> bool {
    let result = match tokio::time::timeout(Duration::from_secs(30), &mut task).await {
        Ok(result) => result,
        Err(_) => {
            task.abort();
            match tokio::time::timeout(Duration::from_secs(5), task).await {
                Ok(Err(error)) if error.is_cancelled() => return true,
                Ok(result) => result,
                Err(_) => {
                    crate::logging::emit_best_effort_failure(
                        "fs_watch.recover_failed",
                        &MemoryError::Transient(format!(
                            "filesystem ingestion {task_name} shutdown timed out"
                        )),
                    );
                    return false;
                }
            }
        }
    };
    match result {
        Ok(()) => true,
        Err(error) => {
            let status = if error.is_panic() {
                "task_panicked"
            } else {
                "task_cancelled"
            };
            let failure = MemoryError::Transient(format!(
                "filesystem ingestion task failed to join: {error}"
            ));
            crate::logging::emit(
                HashMap::from([
                    ("op".into(), serde_json::json!("fs_watch.recover_failed")),
                    ("task".into(), serde_json::json!(task_name)),
                    ("status".into(), serde_json::json!(status)),
                    ("error".into(), serde_json::json!(failure.to_string())),
                ]),
                failure.log_level(),
            );
            false
        }
    }
}

#[cfg(test)]
mod tests;
