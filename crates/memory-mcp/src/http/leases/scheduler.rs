//! Process scheduler.
//!
//! Each cycle discovers due work through the registry. Each
//! job is responsible for acquiring a datastore-time lease,
//! heartbeating while its bounded pass runs, and releasing
//! only its own lease. App Session cleanup, retry, and
//! subscription/outbox jobs are registered alongside the
//! provisioning job through `with_additional_job`.
//!
//! Constructing hooks with an empty job list returns a
//! configuration error: there is no implicit "do nothing"
//! scheduler.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::error::MemoryError;
use crate::http::registry::RegistryHandle;
use crate::logging::LogLevel;
use crate::observability::record_job_metric;

pub type JobFuture = Pin<Box<dyn Future<Output = Result<(), MemoryError>> + Send>>;

/// Fixed maintenance dimensions and their cadence. Parameterized lifecycle
/// windows remain bounded because only the interval differs, never the label.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MaintenanceJob {
    Provisioning,
    DeletionRecovery,
    TaskDispatch,
    RuntimeEviction,
    AppSessionCleanup,
    PhysicalCleanup,
    SubscriptionOutbox,
    UsageReconcile,
    RegistryNamespaceAudit,
    RegistryRateBucketCleanup,
    EmbeddingBackfill,
    LifecycleDecay(u64),
    LifecycleArchival(u64),
}

impl MaintenanceJob {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Provisioning => "provisioning",
            Self::DeletionRecovery => "deletion_recovery",
            Self::TaskDispatch => "task_dispatch",
            Self::RuntimeEviction => "runtime_eviction",
            Self::AppSessionCleanup => "app_session_cleanup",
            Self::PhysicalCleanup => "physical_cleanup",
            Self::SubscriptionOutbox => "subscription_outbox",
            Self::UsageReconcile => "usage_reconcile",
            Self::RegistryNamespaceAudit => "registry_namespace_audit",
            Self::RegistryRateBucketCleanup => "registry_rate_bucket_cleanup",
            Self::EmbeddingBackfill => "embedding_backfill",
            Self::LifecycleDecay(_) => "lifecycle_decay",
            Self::LifecycleArchival(_) => "lifecycle_archival",
        }
    }

    pub const fn cadence(self) -> Duration {
        match self {
            Self::Provisioning
            | Self::DeletionRecovery
            | Self::TaskDispatch
            | Self::RuntimeEviction
            | Self::SubscriptionOutbox => Duration::from_secs(1),
            Self::LifecycleDecay(seconds) | Self::LifecycleArchival(seconds) => {
                Duration::from_secs(seconds)
            }
            Self::AppSessionCleanup
            | Self::PhysicalCleanup
            | Self::UsageReconcile
            | Self::RegistryNamespaceAudit
            | Self::EmbeddingBackfill => Duration::from_mins(1),
            Self::RegistryRateBucketCleanup => Duration::from_mins(5),
        }
    }

    /// These multi-tenant passes report their own duration and degraded
    /// tenant outcome. The scheduler still records dispatch lifecycle events,
    /// but must not add a second background-pass sample for the same work.
    const fn records_background_pass(self) -> bool {
        matches!(
            self,
            Self::TaskDispatch
                | Self::PhysicalCleanup
                | Self::EmbeddingBackfill
                | Self::LifecycleDecay(_)
                | Self::LifecycleArchival(_)
        )
    }
}

/// Instance-owned cadence and fair tenant-page cursors. A process restart
/// resets both: the first pass is due and tenant discovery starts at page one.
#[derive(Default)]
pub struct MaintenanceSchedule {
    last_attempt_started: Mutex<HashMap<MaintenanceJob, std::time::Instant>>,
    tenant_cursors: Mutex<HashMap<MaintenanceJob, Option<String>>>,
}

impl MaintenanceSchedule {
    pub fn due(&self, job: MaintenanceJob, now: std::time::Instant) -> bool {
        let last_attempt_started = self
            .last_attempt_started
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        last_attempt_started.get(&job).is_none_or(|previous| {
            now.checked_duration_since(*previous)
                .is_none_or(|elapsed| elapsed >= job.cadence())
        })
    }

    /// Record when a maintenance attempt starts, not when it finishes. The
    /// scheduler itself is the cadence clock: a 20 ms job on a one-second
    /// tick must be due again at the next tick; in-flight categories are
    /// tracked separately to prevent overlap across ticks.
    pub fn record_attempt_started(&self, job: MaintenanceJob, started_at: std::time::Instant) {
        self.last_attempt_started
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(job, started_at);
    }

    pub async fn next_ready_tenants(
        &self,
        job: MaintenanceJob,
        store: &dyn crate::http::registry::storage::TenantStore,
        page_size: usize,
    ) -> Result<Vec<crate::http::registry::models::Tenant>, MemoryError> {
        let limit = page_size.clamp(1, 100);
        let cursor = self
            .tenant_cursors
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&job)
            .cloned()
            .flatten();
        let mut page = store.list_ready_tenants(cursor.as_deref(), limit).await?;
        if page.is_empty() && cursor.is_some() {
            page = store.list_ready_tenants(None, limit).await?;
        }
        let next_cursor = page.last().map(|tenant| tenant.id.clone());
        self.tenant_cursors
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(job, next_cursor);
        Ok(page)
    }
}

type SchedulerAction =
    Arc<dyn Fn(RegistryHandle, Arc<MaintenanceSchedule>) -> JobFuture + Send + Sync>;

#[derive(Clone)]
pub struct SchedulerJob {
    category: MaintenanceJob,
    action: SchedulerAction,
}

impl SchedulerJob {
    pub fn new<F>(category: MaintenanceJob, action: F) -> Self
    where
        F: Fn(RegistryHandle, Arc<MaintenanceSchedule>) -> JobFuture + Send + Sync + 'static,
    {
        Self {
            category,
            action: Arc::new(action),
        }
    }

    pub async fn invoke(
        &self,
        registry: RegistryHandle,
        schedule: Arc<MaintenanceSchedule>,
    ) -> Result<(), MemoryError> {
        (self.action)(registry, schedule).await
    }
}

/// Stable owner identity shared by all fenced workers in one process. Deployments
/// should set `MEMORY_MCP_HTTP_REPLICA_ID` to a durable replica identity; the PID
/// fallback is unique for the process lifetime and remains safe after restart.
pub fn replica_id() -> String {
    std::env::var("MEMORY_MCP_HTTP_REPLICA_ID")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| format!("memory-mcp-{}", std::process::id()))
}

#[derive(Clone)]
pub struct SchedulerHooks {
    jobs: Arc<Vec<SchedulerJob>>,
    maintenance_parallelism: usize,
    shutdown_grace: Duration,
    schedule: Arc<MaintenanceSchedule>,
}

impl SchedulerHooks {
    pub fn new(
        jobs: Vec<SchedulerJob>,
        maintenance_parallelism: usize,
    ) -> Result<Self, MemoryError> {
        if jobs.is_empty() || maintenance_parallelism == 0 {
            return Err(MemoryError::ConfigInvalid(
                "scheduler requires at least one job and positive parallelism".into(),
            ));
        }
        Ok(Self {
            jobs: Arc::new(jobs),
            maintenance_parallelism,
            shutdown_grace: crate::http::config::DEFAULT_SHUTDOWN_GRACE,
            schedule: Arc::new(MaintenanceSchedule::default()),
        })
    }

    /// The only production provisioning-hook construction path. The
    /// migration adapter and fault injector come from the startup
    /// composition (ADR-0053); the scheduler never selects either
    /// itself.
    pub fn with_provisioning_only(
        migrations: Arc<dyn crate::http::leases::migration::ApplyMigrations>,
        fault_injector: Arc<dyn crate::platform::fault_injection::FaultInjector>,
    ) -> Result<Self, MemoryError> {
        let provisioning_injector = Arc::clone(&fault_injector);
        let provisioning = SchedulerJob::new(MaintenanceJob::Provisioning, move |registry, _| {
            let migrations = Arc::clone(&migrations);
            let injector = Arc::clone(&provisioning_injector);
            Box::pin(crate::http::leases::migration::run_due_provisioning(
                registry, migrations, injector,
            ))
        });
        Self::new(vec![provisioning], 4)
    }

    /// Tasks 7–9 call this before the binary starts serving
    /// to add their cleanup/retry/outbox jobs. The returned
    /// value is immutable thereafter (the inner Vec is in
    /// `Arc`, so `with_additional_job` rebuilds a new
    /// `SchedulerHooks` rather than mutating the old one).
    pub fn with_maintenance_parallelism(
        mut self,
        maintenance_parallelism: usize,
    ) -> Result<Self, MemoryError> {
        if maintenance_parallelism == 0 {
            return Err(MemoryError::ConfigInvalid(
                "scheduler maintenance parallelism must be positive".into(),
            ));
        }
        self.maintenance_parallelism = maintenance_parallelism;
        Ok(self)
    }

    pub fn with_shutdown_grace(mut self, grace: Duration) -> Self {
        self.shutdown_grace = grace;
        self
    }

    pub fn with_additional_job(mut self, job: SchedulerJob) -> Self {
        Arc::make_mut(&mut self.jobs).push(job);
        self
    }
}

pub struct SchedulerHandle {
    join: tokio::task::JoinHandle<()>,
}

pub fn start(
    registry: RegistryHandle,
    hooks: SchedulerHooks,
    shutdown: CancellationToken,
) -> SchedulerHandle {
    let join = tokio::spawn(run_scheduler(registry, hooks, shutdown));
    SchedulerHandle { join }
}

impl SchedulerHandle {
    pub async fn join(self) {
        if let Err(error) = self.join.await {
            // The scheduler task itself failed — not one of its jobs, the loop
            // that runs them. Nothing else will report it: there is no request,
            // and a job that never ran is indistinguishable from one that was
            // never scheduled.
            log_scheduler(
                "http.scheduler.failed",
                "error",
                &error.to_string(),
                LogLevel::Error,
            );
        }
    }
}

async fn run_scheduler(
    registry: RegistryHandle,
    hooks: SchedulerHooks,
    shutdown: CancellationToken,
) {
    let mut ticker = tokio::time::interval(Duration::from_secs(1));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let semaphore = Arc::new(Semaphore::new(hooks.maintenance_parallelism));
    let active = Arc::new(Mutex::new(HashSet::new()));
    let mut jobs = JoinSet::new();
    loop {
        tokio::select! {
            biased;
            _ = shutdown.cancelled() => break,
            result = jobs.join_next(), if !jobs.is_empty() => report_join(result),
            _ = ticker.tick() => dispatch_cycle(registry.clone(), &hooks, shutdown.clone(), &semaphore, &active, &mut jobs),
        }
    }
    // Give started work a bounded grace period to release its own leases.
    if tokio::time::timeout(hooks.shutdown_grace, drain_jobs(&mut jobs))
        .await
        .is_err()
    {
        jobs.abort_all();
        // Tokio can only cancel a task once its callback yields. A synchronous
        // callback must not hold shutdown open indefinitely after cancellation.
        let cleanup = hooks.shutdown_grace.min(Duration::from_secs(5));
        if tokio::time::timeout(cleanup, drain_jobs(&mut jobs))
            .await
            .is_err()
        {
            let error =
                MemoryError::Transient("maintenance jobs did not stop after cancellation".into());
            log_scheduler(
                "http.scheduler.failed",
                "error",
                &error.to_string(),
                error.log_level(),
            );
        }
    }
}

async fn drain_jobs(jobs: &mut JoinSet<()>) {
    while let Some(result) = jobs.join_next().await {
        report_join(Some(result));
    }
}

fn report_join(result: Option<Result<(), tokio::task::JoinError>>) {
    if let Some(Err(error)) = result
        && !error.is_cancelled()
    {
        log_scheduler(
            "http.job.panicked",
            "error",
            &error.to_string(),
            LogLevel::Error,
        );
    }
}

struct ActiveCategory {
    category: MaintenanceJob,
    active: Arc<Mutex<HashSet<MaintenanceJob>>>,
}

impl Drop for ActiveCategory {
    fn drop(&mut self) {
        self.active
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&self.category);
    }
}

#[cfg(test)]
async fn run_cycle(registry: RegistryHandle, hooks: &SchedulerHooks, shutdown: CancellationToken) {
    let semaphore = Arc::new(Semaphore::new(hooks.maintenance_parallelism));
    let active = Arc::new(Mutex::new(HashSet::new()));
    let mut jobs = JoinSet::new();
    dispatch_cycle(registry, hooks, shutdown, &semaphore, &active, &mut jobs);
    drain_jobs(&mut jobs).await;
}

fn dispatch_cycle(
    registry: RegistryHandle,
    hooks: &SchedulerHooks,
    shutdown: CancellationToken,
    semaphore: &Arc<Semaphore>,
    active: &Arc<Mutex<HashSet<MaintenanceJob>>>,
    jobs: &mut JoinSet<()>,
) {
    for job in hooks.jobs.iter().cloned() {
        if !active
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(job.category)
        {
            continue;
        }
        let active = ActiveCategory {
            category: job.category,
            active: Arc::clone(active),
        };
        let semaphore = semaphore.clone();
        let registry = registry.clone();
        let shutdown = shutdown.clone();
        let schedule = Arc::clone(&hooks.schedule);
        jobs.spawn(async move {
            let _active = active;
            let category = job.category;
            crate::observability::record_maintenance_scheduled(category.label());
            let permit = tokio::select! {
                // Shutdown wins, deterministically. Without `biased` this
                // picks a ready branch at random, and after the token is
                // cancelled *both* branches are ready — so a job would
                // sometimes acquire a permit and run during shutdown while
                // the log said it had not. The line has to state a fact the
                // code establishes, not one it merely allows.
                biased;
                _ = shutdown.cancelled() => {
                    // Both ways a job can be scheduled and then not run were
                    // silent. "It ran" and "it did not" are different facts,
                    // and only the second one was missing: a job that was
                    // scheduled, then skipped on shutdown, looked exactly like
                    // a job that was never scheduled.
                    log_scheduler("http.job.not_run", "reason", "runtime_shutdown", LogLevel::Debug);
                    crate::observability::record_maintenance_skipped(category.label(), "runtime_shutdown");
                    return;
                }
                permit = semaphore.acquire_owned() => match permit {
                    Ok(permit) => permit,
                    Err(_) => {
                        // The semaphore is closed, which happens on shutdown.
                        log_scheduler("http.job.not_run", "reason", "runtime_shutdown", LogLevel::Debug);
                        crate::observability::record_maintenance_skipped(category.label(), "runtime_shutdown");
                        return;
                    }
                },
            };
            let _permit = permit;
            // Use the interval's clock for both cadence and elapsed time.
            let started = tokio::time::Instant::now();
            if !schedule.due(category, started.into_std()) {
                crate::observability::record_maintenance_skipped(category.label(), "cadence");
                return;
            }
            // Measured from the moment the job actually starts running, not
            // from when it was scheduled: a job that waited on the semaphore
            // would otherwise report the queue's delay as its own work.
            schedule.record_attempt_started(category, started.into_std());
            let outcome = match (job.action)(registry, Arc::clone(&schedule)).await {
                Ok(()) => "ok",
                // A scheduled job that fails is the one failure class with
                // nobody watching: no request, no status, no response to point
                // at. Logged, it is a line somebody has to be watching for;
                // counted, it is an alert on a rate.
                Err(error) => {
                    log_scheduler(
                        "http.job.failed",
                        "error",
                        &error.to_string(),
                        error.log_level(),
                    );
                    "error"
                }
            };
            crate::observability::record_maintenance_executed(category.label(), outcome);
            if !category.records_background_pass() {
                record_job_metric(category.label(), outcome, started.elapsed().as_secs_f64());
            }
        });
    }
}

/// Record a scheduler event through the deployment's logger.
///
/// `detail` goes in as one value rather than being split into fields: a
/// `MemoryError` is prose, and splitting it on spaces would report a fragment
/// as though it were the whole failure. The field is named `error` for a
/// failure and `reason` for a job that never ran, which is not one — so the
/// caller says which it is reporting.
fn log_scheduler(op: &'static str, field: &'static str, detail: &str, level: LogLevel) {
    let mut event = std::collections::HashMap::new();
    event.insert("op".into(), op.into());
    event.insert(field.into(), detail.to_string().into());
    crate::logging::emit(event, level);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn fast_one_second_attempt_is_due_on_the_next_scheduler_tick() {
        let schedule = MaintenanceSchedule::default();
        let job = MaintenanceJob::TaskDispatch;
        let started_at = std::time::Instant::now();

        schedule.record_attempt_started(job, started_at);
        assert!(
            !schedule.due(job, started_at + Duration::from_millis(20)),
            "the task must not be dispatched twice in one tick"
        );

        assert!(
            schedule.due(job, started_at + Duration::from_secs(1)),
            "a fast task attempt must not turn the existing one-second tick into a two-second cadence"
        );
    }

    async fn test_registry() -> RegistryHandle {
        use surrealdb::Surreal;
        use surrealdb::engine::local::Mem;
        let db = Surreal::new::<Mem>(()).await.unwrap();
        db.use_ns("control").use_db("control").await.unwrap();
        RegistryHandle::in_memory_with_mem_engine(Arc::new(db))
    }

    /// A scheduled job that fails is the one failure nobody is watching: no
    /// request, no status, no response to point at. It went to stderr as free
    /// text, so it carried no level, no timestamp, and could not be joined to
    /// the run it belonged to — and `RUST_LOG` could not raise or lower it.
    ///
    /// The rendered line is asserted, not the event: the level is what an
    /// operator filters on, and the sensitive error value must stay redacted.
    #[tokio::test]
    async fn a_failing_job_is_logged_with_its_level() {
        let registry = test_registry().await;
        let sink = crate::logging::capture::install();
        let hooks = SchedulerHooks::new(
            vec![SchedulerJob::new(
                MaintenanceJob::Provisioning,
                |_registry, _schedule| {
                    Box::pin(async { Err(MemoryError::Storage("disk is gone".into())) })
                },
            )],
            1,
        )
        .expect("non-empty hooks");
        let shutdown = CancellationToken::new();

        run_cycle(registry, &hooks, shutdown).await;

        let recorded = sink.lines();
        assert!(
            recorded.iter().any(|line| {
                line.contains("op=http.job.failed")
                    && line.contains("error=[redacted]")
                    && line.contains("ERROR")
            }),
            "a failed job must be logged at error level: {recorded:?}"
        );
    }

    /// The level of a failed job is the error's, not the call site's: a job
    /// that failed on a client-class error must not be reported as if the
    /// deployment were broken, or a storage outage and a bad input would be
    /// indistinguishable to `RUST_LOG`.
    ///
    /// This is the regression pin for asking the error rather than
    /// hardcoding `error` here: it fails the moment this line is hardcoded
    /// back to one level.
    #[tokio::test]
    async fn a_job_failed_on_a_client_error_is_logged_at_its_level() {
        let registry = test_registry().await;
        let sink = crate::logging::capture::install();
        let hooks = SchedulerHooks::new(
            vec![SchedulerJob::new(
                MaintenanceJob::Provisioning,
                |_registry, _schedule| {
                    Box::pin(async { Err(MemoryError::Validation("bad dimension".into())) })
                },
            )],
            1,
        )
        .expect("non-empty hooks");
        let shutdown = CancellationToken::new();

        let _ = crate::logging::capture::with_level("http=info", || {
            run_cycle(registry, &hooks, shutdown)
        })
        .await;

        let recorded = sink.lines();
        assert!(
            recorded.iter().any(|line| {
                line.contains("op=http.job.failed")
                    && line.contains("error=[redacted]")
                    && line.contains("WARN")
            }),
            "a failed job must be logged at the level its error asks for: {recorded:?}"
        );
    }

    /// A failing background job is invisible to every other signal: it has no
    /// request, no status code, and never appears in the request metrics. The
    /// log line is how somebody finds it by reading; the counter is how they
    /// find it without reading — a rate that can be alerted on, which is the
    /// difference between noticing and not.
    #[tokio::test]
    async fn a_failing_job_is_counted_for_the_exporter() {
        let registry = test_registry().await;
        let hooks = SchedulerHooks::new(
            vec![SchedulerJob::new(
                MaintenanceJob::Provisioning,
                |_registry, _schedule| {
                    Box::pin(async { Err(MemoryError::Storage("disk is gone".into())) })
                },
            )],
            1,
        )
        .expect("non-empty hooks");
        let shutdown = CancellationToken::new();

        let exposition = crate::observability::tests::exposed(|| async {
            run_cycle(registry, &hooks, shutdown).await;
            crate::observability::tests::render()
        })
        .await;

        assert!(
            exposition.contains(crate::observability::METRIC_BACKGROUND_JOBS_TOTAL),
            "a background failure must be countable: {exposition}"
        );
        assert!(
            exposition.contains(r#"outcome="error""#),
            "and labelled as the failure it is: {exposition}"
        );
    }

    #[tokio::test]
    async fn failed_slow_job_respects_its_maintenance_cadence() {
        let registry = test_registry().await;
        let runs = Arc::new(AtomicUsize::new(0));
        let runs_for_job = Arc::clone(&runs);
        let hooks = SchedulerHooks::new(
            vec![SchedulerJob::new(
                MaintenanceJob::RegistryNamespaceAudit,
                move |_registry, _schedule| {
                    let runs = Arc::clone(&runs_for_job);
                    Box::pin(async move {
                        runs.fetch_add(1, Ordering::SeqCst);
                        Err(MemoryError::Storage("temporary audit failure".into()))
                    })
                },
            )],
            1,
        )
        .expect("non-empty hooks");
        let shutdown = CancellationToken::new();

        run_cycle(registry.clone(), &hooks, shutdown.clone()).await;
        run_cycle(registry, &hooks, shutdown).await;

        assert_eq!(
            runs.load(Ordering::SeqCst),
            1,
            "a failed maintenance attempt must wait for the category cadence before retrying"
        );
    }

    #[cfg(feature = "prometheus")]
    #[tokio::test]
    async fn cadence_events_are_wired_and_owner_passes_are_not_double_counted() {
        let registry = test_registry().await;
        let provisioning_runs = Arc::new(AtomicUsize::new(0));
        let runs_for_provisioning = Arc::clone(&provisioning_runs);
        let hooks = SchedulerHooks::new(
            vec![
                SchedulerJob::new(MaintenanceJob::Provisioning, move |_registry, _schedule| {
                    let runs = Arc::clone(&runs_for_provisioning);
                    Box::pin(async move {
                        runs.fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    })
                }),
                SchedulerJob::new(MaintenanceJob::TaskDispatch, |_registry, _schedule| {
                    Box::pin(async {
                        // The task owner records its whole multi-tenant
                        // pass; the scheduler must not add another sample.
                        crate::observability::record_job_metric("task", "ok", 0.01);
                        Ok(())
                    })
                }),
            ],
            2,
        )
        .expect("non-empty hooks");
        let shutdown = CancellationToken::new();

        let (before, after) = crate::observability::tests::exposed(|| async {
            let before = crate::observability::tests::render();
            run_cycle(registry.clone(), &hooks, shutdown.clone()).await;
            // Both jobs completed successfully, so the same cycle is a
            // cadence skip and must not look like a second execution.
            run_cycle(registry, &hooks, shutdown).await;
            (before, crate::observability::tests::render())
        })
        .await;

        let delta = |metric, labels| {
            let before =
                crate::observability::tests::sample_series(before.as_str(), metric, labels)
                    .unwrap_or(0.0);
            let after = crate::observability::tests::sample_series(after.as_str(), metric, labels)
                .unwrap_or(0.0);
            after - before
        };
        let events = crate::shared::observability::METRIC_HTTP_MAINTENANCE_EVENTS_TOTAL;
        assert_eq!(
            delta(
                events,
                "category=\"provisioning\",event=\"scheduled\",outcome=\"none\""
            ),
            2.0
        );
        assert_eq!(
            delta(
                events,
                "category=\"provisioning\",event=\"skipped\",outcome=\"cadence\""
            ),
            1.0
        );
        assert_eq!(
            delta(
                events,
                "category=\"provisioning\",event=\"executed\",outcome=\"ok\""
            ),
            1.0
        );
        assert_eq!(
            delta(
                crate::observability::METRIC_BACKGROUND_JOBS_TOTAL,
                "pass=\"provisioning\",outcome=\"ok\""
            ),
            1.0
        );
        assert_eq!(
            delta(
                crate::observability::METRIC_BACKGROUND_JOBS_TOTAL,
                "pass=\"task\",outcome=\"ok\""
            ),
            1.0,
            "the task pass has one owner-level duration sample"
        );
        assert_eq!(provisioning_runs.load(Ordering::SeqCst), 1);
    }

    /// A job that does not run because the runtime is shutting down is not a
    /// failure, so it stays at `debug` — but it is recorded, because "the job
    /// was scheduled and then nothing" is otherwise indistinguishable from a
    /// job that was never scheduled at all.
    ///
    /// Run repeatedly: the two branches of that `select!` are both ready once
    /// the token is cancelled, and only `biased` makes shutdown win every time.
    /// A single run passes about half the time without it, so the count is
    /// what proves the guarantee rather than one lucky outcome.
    #[tokio::test]
    async fn a_job_that_did_not_run_says_so() {
        const ROUNDS: usize = 32;
        for _ in 0..ROUNDS {
            let registry = test_registry().await;
            let sink = crate::logging::capture::install();
            let ran = Arc::new(AtomicUsize::new(0));
            let ran_for_job = ran.clone();
            let hooks = SchedulerHooks::new(
                vec![SchedulerJob::new(
                    MaintenanceJob::Provisioning,
                    move |_registry, _schedule| {
                        let ran = ran_for_job.clone();
                        Box::pin(async move {
                            ran.fetch_add(1, Ordering::SeqCst);
                            Ok(())
                        })
                    },
                )],
                1,
            )
            .expect("non-empty hooks");
            // Already cancelled: the job is scheduled and then never acquires a
            // permit, which is the path with no output at all.
            let shutdown = CancellationToken::new();
            shutdown.cancel();

            crate::logging::capture::with_level("http=debug", || async {
                run_cycle(registry, &hooks, shutdown).await;
            })
            .await;

            assert_eq!(
                ran.load(Ordering::SeqCst),
                0,
                "a job must not run once the runtime is shutting down"
            );
            assert!(
                sink.lines()
                    .iter()
                    .any(|line| line.contains("op=http.job.not_run")),
                "a job that did not run must say so: {:?}",
                sink.lines()
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn slow_category_does_not_block_independent_ticks() {
        let registry = test_registry().await;
        let (slow_started_tx, mut slow_started_rx) = tokio::sync::mpsc::unbounded_channel();
        let (fast_started_tx, mut fast_started_rx) = tokio::sync::mpsc::unbounded_channel();
        let release = Arc::new(tokio::sync::Semaphore::new(0));
        let release_job = Arc::clone(&release);
        let hooks = SchedulerHooks::new(
            vec![
                SchedulerJob::new(MaintenanceJob::TaskDispatch, move |_, _| {
                    let tx = slow_started_tx.clone();
                    let release = Arc::clone(&release_job);
                    Box::pin(async move {
                        tx.send(()).expect("slow receiver");
                        let permit = release.acquire().await.expect("release");
                        permit.forget();
                        Ok(())
                    })
                }),
                SchedulerJob::new(MaintenanceJob::RuntimeEviction, move |_, _| {
                    let tx = fast_started_tx.clone();
                    Box::pin(async move {
                        tx.send(()).expect("fast receiver");
                        Ok(())
                    })
                }),
            ],
            2,
        )
        .expect("hooks");
        let shutdown = CancellationToken::new();
        let handle = start(registry, hooks, shutdown.clone());
        tokio::time::timeout(Duration::from_secs(2), slow_started_rx.recv())
            .await
            .expect("slow deadline")
            .expect("slow starts");
        tokio::time::timeout(Duration::from_secs(2), fast_started_rx.recv())
            .await
            .expect("fast deadline")
            .expect("fast starts");
        let second = tokio::time::timeout(Duration::from_secs(3), fast_started_rx.recv()).await;
        assert!(
            matches!(second, Ok(Some(()))),
            "independent job must run again while slow job remains blocked"
        );
        assert!(
            matches!(
                slow_started_rx.try_recv(),
                Err(tokio::sync::mpsc::error::TryRecvError::Empty)
            ),
            "slow category must not overlap"
        );
        release.add_permits(1);
        shutdown.cancel();
        tokio::time::timeout(Duration::from_secs(2), handle.join())
            .await
            .expect("shutdown");
    }

    #[tokio::test(start_paused = true)]
    async fn queued_categories_progress_fairly_with_bounded_parallelism() {
        let registry = test_registry().await;
        let (started_tx, mut started_rx) = tokio::sync::mpsc::unbounded_channel();
        let releases = Arc::new(tokio::sync::Semaphore::new(0));
        let active = Arc::new(AtomicUsize::new(0));
        let maximum = Arc::new(AtomicUsize::new(0));
        let categories = [
            MaintenanceJob::TaskDispatch,
            MaintenanceJob::RuntimeEviction,
            MaintenanceJob::Provisioning,
        ];
        let jobs = categories
            .into_iter()
            .map(|category| {
                let tx = started_tx.clone();
                let releases = Arc::clone(&releases);
                let active = Arc::clone(&active);
                let maximum = Arc::clone(&maximum);
                SchedulerJob::new(category, move |_, _| {
                    let tx = tx.clone();
                    let releases = Arc::clone(&releases);
                    let active = Arc::clone(&active);
                    let maximum = Arc::clone(&maximum);
                    Box::pin(async move {
                        let current = active.fetch_add(1, Ordering::SeqCst) + 1;
                        maximum.fetch_max(current, Ordering::SeqCst);
                        tx.send(category).expect("started receiver");
                        releases.acquire().await.expect("release").forget();
                        active.fetch_sub(1, Ordering::SeqCst);
                        Ok(())
                    })
                })
            })
            .collect();
        let hooks = SchedulerHooks::new(jobs, 1).expect("hooks");
        let shutdown = CancellationToken::new();
        let handle = start(registry, hooks, shutdown.clone());
        let first = tokio::time::timeout(Duration::from_secs(2), started_rx.recv())
            .await
            .expect("first deadline")
            .expect("first starts");
        tokio::time::advance(Duration::from_secs(2)).await;
        releases.add_permits(1);
        let second = tokio::time::timeout(Duration::from_secs(2), started_rx.recv())
            .await
            .expect("second runs")
            .expect("channel");
        tokio::time::advance(Duration::from_secs(2)).await;
        releases.add_permits(1);
        let third = tokio::time::timeout(Duration::from_secs(2), started_rx.recv())
            .await
            .expect("third runs")
            .expect("channel");
        let distinct = [first, second, third].into_iter().collect::<HashSet<_>>();
        assert_eq!(
            distinct.len(),
            3,
            "waiting categories must run before a repeated category"
        );
        assert_eq!(
            maximum.load(Ordering::SeqCst),
            1,
            "shared concurrency limit"
        );
        shutdown.cancel();
        releases.add_permits(1);
        tokio::time::timeout(Duration::from_secs(2), handle.join())
            .await
            .expect("shutdown");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn shutdown_stops_waiting_for_a_callback_that_cannot_yield() {
        let registry = test_registry().await;
        let (release, blocker) = std::sync::mpsc::channel::<()>();
        let blocker = Arc::new(Mutex::new(blocker));
        let (started, mut entered) = tokio::sync::mpsc::channel(1);
        let job = SchedulerJob::new(MaintenanceJob::TaskDispatch, move |_, _| {
            let blocker = Arc::clone(&blocker);
            let started = started.clone();
            Box::pin(async move {
                started.try_send(()).expect("start signal");
                // Simulate synchronous work inside a callback. Aborting a Tokio
                // task takes effect only after that callback yields.
                let _ = blocker
                    .lock()
                    .expect("lock")
                    .recv_timeout(Duration::from_secs(5));
                Ok(())
            })
        });
        let hooks = SchedulerHooks::new(vec![job], 1)
            .expect("hooks")
            .with_shutdown_grace(Duration::from_millis(100));
        let shutdown = CancellationToken::new();
        let handle = start(registry, hooks, shutdown.clone());
        tokio::time::timeout(Duration::from_secs(2), entered.recv())
            .await
            .expect("start deadline")
            .expect("started");
        shutdown.cancel();
        let joined = tokio::time::timeout(Duration::from_secs(2), handle.join()).await;
        release.send(()).expect("release blocking callback");
        joined.expect("scheduler shutdown must have a deadline even after abort");
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_aborts_work_after_grace_period() {
        struct Released(Arc<AtomicUsize>);
        impl Drop for Released {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        let registry = test_registry().await;
        let (started_tx, mut started_rx) = tokio::sync::mpsc::unbounded_channel();
        let released = Arc::new(AtomicUsize::new(0));
        let released_job = Arc::clone(&released);
        let hooks = SchedulerHooks::new(
            vec![SchedulerJob::new(
                MaintenanceJob::TaskDispatch,
                move |_, _| {
                    let tx = started_tx.clone();
                    let guard = Released(Arc::clone(&released_job));
                    Box::pin(async move {
                        let _guard = guard;
                        tx.send(()).expect("started receiver");
                        std::future::pending::<()>().await;
                        Ok(())
                    })
                },
            )],
            1,
        )
        .expect("hooks");
        let shutdown = CancellationToken::new();
        let handle = start(registry, hooks, shutdown.clone());
        tokio::time::timeout(Duration::from_secs(2), started_rx.recv())
            .await
            .expect("start deadline")
            .expect("job starts");
        shutdown.cancel();
        tokio::time::timeout(Duration::from_secs(31), handle.join())
            .await
            .expect("bounded shutdown");
        assert_eq!(
            released.load(Ordering::SeqCst),
            1,
            "aborted job releases resources"
        );
    }

    #[tokio::test]
    async fn scheduler_advances_due_work_and_skips_idle() {
        let registry = test_registry().await;
        let runs = Arc::new(AtomicUsize::new(0));
        let runs_for_job = runs.clone();
        let hooks = SchedulerHooks::new(
            vec![SchedulerJob::new(
                MaintenanceJob::Provisioning,
                move |_registry, _schedule| {
                    let runs = runs_for_job.clone();
                    Box::pin(async move {
                        runs.fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    })
                },
            )],
            1,
        )
        .expect("non-empty hooks");
        let shutdown = CancellationToken::new();
        let handle = start(registry, hooks, shutdown.clone());
        // The scheduler ticks at 1Hz; sleep past one tick
        // to observe at least one cycle.
        tokio::time::sleep(Duration::from_millis(1100)).await;
        shutdown.cancel();
        handle.join().await;
        assert!(runs.load(Ordering::SeqCst) >= 1);
    }

    #[tokio::test]
    async fn empty_scheduler_hooks_are_rejected() {
        assert!(SchedulerHooks::new(Vec::new(), 1).is_err());
    }

    #[cfg(feature = "control-plane")]
    #[test]
    fn bootstrap_scheduler_hooks_include_deletion_worker() {
        let hooks = crate::bootstrap::provisioning_scheduler_hooks(
            Arc::new(crate::http::leases::migration::NoopMigrations),
            Arc::new(crate::platform::fault_injection::NoFaults),
        )
        .expect("provisioning hooks");
        assert_eq!(hooks.jobs.len(), 2);

        let platform_hooks = SchedulerHooks::with_provisioning_only(
            Arc::new(crate::http::leases::migration::NoopMigrations),
            Arc::new(crate::platform::fault_injection::NoFaults),
        )
        .expect("platform provisioning hooks");
        assert_eq!(platform_hooks.jobs.len(), 1);
    }

    #[tokio::test]
    async fn zero_parallelism_hooks_are_rejected() {
        assert!(SchedulerHooks::new(Vec::new(), 0).is_err());
        let noop = SchedulerJob::new(MaintenanceJob::TaskDispatch, |_registry, _schedule| {
            Box::pin(async { Ok(()) })
        });
        assert!(SchedulerHooks::new(vec![noop], 0).is_err());
    }
}
