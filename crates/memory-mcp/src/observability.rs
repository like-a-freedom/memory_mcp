//! Optional Prometheus recorder/listener installation.
//!
//! Zero-config by design: without the `prometheus` feature or without a
//! valid `MEMORY_PROMETHEUS_LISTEN_ADDR`, no socket opens and the
//! `metrics` facade stays no-op. `127.0.0.1:0` is supported for tests.

#[cfg(feature = "prometheus")]
use std::net::SocketAddr;
use std::time::Instant;

use crate::error::MemoryError;

// The vocabulary — what a measurement is *called* — lives in the pure kernel
// at `crate::shared::observability`; this module is the implementation that
// records it. Domain modules import from `shared`, so they never acquire the
// Prometheus recorder and everything it drags. See ADR-0058.
#[cfg(all(test, feature = "prometheus"))]
pub(crate) use crate::shared::observability::{DECLARED_REFUSAL_BRANCHES, DECLARED_STAGES};
pub use crate::shared::observability::{
    METRIC_AUTH_REFUSALS_TOTAL, METRIC_AUTH_SIGNINS_TOTAL, METRIC_BACKGROUND_JOB_DURATION_SECONDS,
    METRIC_BACKGROUND_JOB_LAST_RUN_TIMESTAMP_SECONDS, METRIC_BACKGROUND_JOBS_TOTAL,
    METRIC_BUILD_INFO, METRIC_HTTP_MAINTENANCE_EVENTS_TOTAL, METRIC_HTTP_REQUEST_DURATION_SECONDS,
    METRIC_HTTP_REQUESTS_INFLIGHT, METRIC_HTTP_REQUESTS_TOTAL,
    METRIC_KNOWLEDGE_LAST_WRITE_TIMESTAMP_SECONDS, METRIC_OPERATION_DURATION_SECONDS,
    METRIC_OPERATION_RESULTS_TOTAL, METRIC_OPERATION_STOCK, METRIC_OPERATIONS_TOTAL,
    METRIC_PIPELINE_STAGE_DURATION_SECONDS, METRIC_RUNTIME_REFUSALS_TOTAL, StageTimer,
};

/// Filesystem-watch metric family: revision outcomes.
pub const METRIC_FS_WATCH_REVISIONS_TOTAL: &str = "memory_fs_watch_revisions_total";
/// Filesystem-watch metric family: retry counts by bounded stage and reason.
pub const METRIC_FS_WATCH_RETRIES_TOTAL: &str = "memory_fs_watch_retries_total";
/// Filesystem-watch metric family: startup-scan file outcomes.
pub const METRIC_FS_WATCH_SCAN_FILES_TOTAL: &str = "memory_fs_watch_scan_files_total";
/// Filesystem-watch gauge: claimable queue depth.
pub const METRIC_FS_WATCH_QUEUE_DEPTH: &str = "memory_fs_watch_queue_depth";
/// Filesystem-watch gauge: in-flight revisions.
pub const METRIC_FS_WATCH_INFLIGHT: &str = "memory_fs_watch_inflight";
/// Filesystem-watch gauge: degraded watcher state.
pub const METRIC_FS_WATCH_DEGRADED: &str = "memory_fs_watch_degraded";
/// Filesystem-watch histogram: revision duration by bounded outcome.
pub const METRIC_FS_WATCH_REVISION_DURATION_SECONDS: &str =
    "memory_fs_watch_revision_duration_seconds";

#[cfg(feature = "control-plane")]
pub(crate) fn record_oidc_ready(component: &'static str, ready: bool) {
    metrics::gauge!(crate::shared::observability::METRIC_OIDC_PROVIDER_READY,"component"=>component).set(if ready {1.}else{0.});
}
#[cfg(feature = "control-plane")]
pub(crate) fn record_oidc_request(stage: &'static str, outcome: &'static str) {
    metrics::counter!(crate::shared::observability::METRIC_OIDC_PROVIDER_REQUESTS_TOTAL,"stage"=>stage,"outcome"=>outcome).increment(1);
}

/// Record one background job: its outcome and how long it ran.
///
/// Shared by scheduler jobs that do not already measure their bounded
/// multi-tenant pass at the owner boundary. Owner-measured passes call this
/// once after their page so their duration and degraded outcome are not counted
/// a second time by the process scheduler.
///
/// The label is `pass`, not `job`, and that is not a style choice. `job` is the
/// collector's own label: a scrape of this exposition with `job_name:
/// memory_mcp` puts `job="memory_mcp"` on every series and renames the
/// exposition's `job` to `exported_job`. Every `by (job)` aggregation would
/// then collapse to the one scrape target, and every `{job="lease"}` filter
/// would match nothing — silently, with the dashboards still rendering. The
/// scheduler dimension is called `pass` here because that is what the code
/// calls a run of one.
#[cfg_attr(
    not(feature = "streamable-http"),
    allow(
        dead_code,
        reason = "recorders have no caller without the HTTP profile"
    )
)]
pub(crate) fn record_job_metric(pass: &'static str, outcome: &'static str, seconds: f64) {
    // Through `count_timed`, like every other counter-and-histogram pair. A
    // macro used to live here as well, so a timed thing had two spellings to
    // choose from — one that emitted the pair itself, one that delegated — and a
    // pair emitted by a new caller could pick the wrong one and drift from the
    // single emission path the rest of the file shares.
    count_timed(
        METRIC_BACKGROUND_JOBS_TOTAL,
        METRIC_BACKGROUND_JOB_DURATION_SECONDS,
        seconds,
        &[("pass", pass), ("outcome", outcome)],
    );
    // Stamped here rather than at the schedulers, because every scheduler
    // already reports through this one function and a per-scheduler call is a
    // fourth thing to remember when a new one is added.
    //
    // `degraded` stamps as well as `ok`: a degraded pass walked its tenants and
    // some of them failed, which is a run — and its degradation is what the
    // outcome label and the unhealthy rate are for. Only a pass that failed
    // outright leaves the clock alone.
    #[cfg(feature = "prometheus")]
    if outcome != "error" {
        metrics::gauge!(
            METRIC_BACKGROUND_JOB_LAST_RUN_TIMESTAMP_SECONDS,
            "pass" => pass,
        )
        .set(unix_seconds());
    }
}

#[cfg_attr(
    not(feature = "streamable-http"),
    allow(
        dead_code,
        reason = "HTTP scheduler is absent without the SaaS profile"
    )
)]
pub(crate) fn record_maintenance_scheduled(job: &'static str) {
    record_maintenance_event(job, "scheduled", "none");
}

#[cfg_attr(
    not(feature = "streamable-http"),
    allow(
        dead_code,
        reason = "HTTP scheduler is absent without the SaaS profile"
    )
)]
pub(crate) fn record_maintenance_skipped(job: &'static str, reason: &'static str) {
    record_maintenance_event(job, "skipped", reason);
}

#[cfg_attr(
    not(feature = "streamable-http"),
    allow(
        dead_code,
        reason = "HTTP scheduler is absent without the SaaS profile"
    )
)]
pub(crate) fn record_maintenance_executed(job: &'static str, outcome: &'static str) {
    record_maintenance_event(job, "executed", outcome);
}

fn record_maintenance_event(category: &'static str, event: &'static str, outcome: &'static str) {
    let category = match category {
        "provisioning"
        | "deletion_recovery"
        | "task_dispatch"
        | "runtime_eviction"
        | "app_session_cleanup"
        | "physical_cleanup"
        | "subscription_outbox"
        | "usage_reconcile"
        | "registry_namespace_audit"
        | "registry_rate_bucket_cleanup"
        | "embedding_backfill"
        | "lifecycle_decay"
        | "lifecycle_archival" => category,
        _ => "other",
    };
    let event = match event {
        "scheduled" | "skipped" | "executed" => event,
        _ => "other",
    };
    let outcome = match outcome {
        "none" | "cadence" | "runtime_shutdown" | "ok" | "degraded" | "error" => outcome,
        _ => "other",
    };
    metrics::counter!(
        METRIC_HTTP_MAINTENANCE_EVENTS_TOTAL,
        "category" => category,
        "event" => event,
        "outcome" => outcome,
    )
    .increment(1);
}

/// Record one authentication refusal on the identity callback.
///
/// `branch` is the reason and must be a fixed word — the call sites pass static
/// tags. It is never a username, an issuer or a subject: those are the
/// identifiers that turn a metric into a disclosure, and the audit trail
/// already carries them under a keyed fingerprint.
#[cfg_attr(
    not(feature = "streamable-http"),
    allow(
        dead_code,
        reason = "recorders have no caller without the HTTP profile"
    )
)]
pub(crate) fn record_auth_refusal(surface: &'static str, branch: &'static str) {
    metrics::counter!(
        METRIC_AUTH_REFUSALS_TOTAL,
        "surface" => surface,
        "branch" => branch,
    )
    .increment(1);
}

/// Record one request-scoped refusal from the HTTP runtime.
#[cfg_attr(
    not(feature = "streamable-http"),
    allow(
        dead_code,
        reason = "recorders have no caller without the HTTP profile"
    )
)]
pub(crate) fn record_runtime_refusal(op: &'static str) {
    metrics::counter!(METRIC_RUNTIME_REFUSALS_TOTAL, "op" => op).increment(1);
}

/// Move a gauge by `delta`.
///
/// Additive rather than a read-modify-write of a shared counter: two requests
/// completing at once must not lose each other's update, and a gauge that
/// undercounts is worse than one that is slightly late.
#[cfg_attr(
    not(feature = "streamable-http"),
    allow(
        dead_code,
        reason = "recorders have no caller without the HTTP profile"
    )
)]
pub(crate) fn shift_gauge(metric: &'static str, delta: f64) {
    metrics::gauge!(metric).increment(delta);
}

/// Observe a duration into a histogram under two labels, for a path that
/// measured the stage itself.
///
/// Every label half is `&'static str`: a metrics registry outlives the request
/// that produced the observation, so a value borrowed from a request would
/// dangle the moment it returned. That is why callers pass fixed words rather
/// than formatted ones, and why anything needing per-item attribution belongs
/// in the structured log.
///
/// Two pairs, because a pipeline stage is identified by both the operation that
/// owns it and the step within it — and a stage without its operation cannot be
/// read down a pipeline at all.
pub(crate) fn observe(
    metric: &'static str,
    seconds: f64,
    k0: &'static str,
    v0: &'static str,
    k1: &'static str,
    v1: &'static str,
) {
    metrics::histogram!(metric, k0 => v0, k1 => v1).record(seconds);
}

/// Increment a counter and observe a histogram, for a caller outside this
/// module.
///
/// It is the one export that carries labels, so the `metrics` macros are
/// reached from exactly one place outside [`record_job_metric`] — a caller
/// cannot grow a second, slightly different emission path that drifts from
/// this one.
///
/// Takes a slice of alternating key and value rather than positional
/// parameters: the `metrics` macros take labels as token pairs, so a variable
/// count would otherwise need one macro per arity and a nine-argument
/// function that clippy rightly refuses. Every side is `&'static str`, so no
/// label borrows from a request — a registry outlives the request that
/// produced it.
#[cfg_attr(
    not(feature = "streamable-http"),
    allow(
        dead_code,
        reason = "recorders have no caller without the HTTP profile"
    )
)]
pub(crate) fn count_timed(
    counter: &'static str,
    histogram: &'static str,
    seconds: f64,
    labels: &[(&'static str, &'static str)],
) {
    // The slice is iterated by reference, so the arms bind references to
    // references; the macros want the values.
    match *labels {
        [(k0, v0), (k1, v1)] => {
            metrics::counter!(counter, k0 => v0, k1 => v1).increment(1);
            metrics::histogram!(histogram, k0 => v0, k1 => v1).record(seconds);
        }
        [(k0, v0), (k1, v1), (k2, v2)] => {
            metrics::counter!(counter, k0 => v0, k1 => v1, k2 => v2).increment(1);
            metrics::histogram!(histogram, k0 => v0, k1 => v1, k2 => v2).record(seconds);
        }
        _ => {
            // A label set this function does not know. Failing loudly beats
            // recording a series with the wrong labels: the two families would
            // drift apart and a panel would read one of them as missing.
            debug_assert!(
                false,
                "a counter and histogram pair needs a known label arity, got {}",
                labels.len()
            );
        }
    }
}

/// The bounded operation vocabulary. A name outside it becomes `other`, so a
/// caller cannot introduce an unbounded series by passing a formatted string.
const KNOWN_OPERATIONS: &[&str] = &[
    "ingest",
    "extract",
    "resolve",
    "assemble_context",
    "explain",
    "invalidate",
    "lifecycle_dashboard",
    "lifecycle_stock",
    "lifecycle_archive_candidates",
    "lifecycle_restore_archived",
    "lifecycle_recompute_decay",
    "lifecycle_rebuild_communities",
];

const KNOWN_RESULTS: &[&str] = &[
    "episodes",
    "entities",
    "facts",
    "links",
    "warnings",
    "items",
    "explanations",
    "invalidations",
    "archived",
    "restored",
    "decay_invalidated",
    "communities",
    "active_facts",
    "archival_candidates",
];

fn operation_label(operation: &str) -> &'static str {
    KNOWN_OPERATIONS
        .iter()
        .copied()
        .find(|known| *known == operation)
        .unwrap_or("other")
}

fn result_label(result: &str) -> &'static str {
    KNOWN_RESULTS
        .iter()
        .copied()
        .find(|known| *known == result)
        .unwrap_or("other")
}

/// Records one logical operation when dropped.
///
/// The default outcome is `error`, which makes early returns and unexpected
/// failures observable without requiring every call site to duplicate a match
/// arm. Successful paths explicitly mark the operation as successful.
pub(crate) struct OperationMetrics {
    operation: &'static str,
    started_at: Instant,
    outcome: &'static str,
}

impl OperationMetrics {
    pub(crate) fn new(operation: &'static str) -> Self {
        Self {
            operation: operation_label(operation),
            started_at: Instant::now(),
            outcome: "error",
        }
    }

    pub(crate) fn success(&mut self) {
        self.outcome = "success";
    }

    /// Record work *produced* by this operation: a flow.
    ///
    /// The value is added to a counter, so it answers "how much did this
    /// operation produce" — bytes written, entities extracted, rows
    /// archived. A `rate()` over it is meaningless, and its value grows with
    /// the process lifetime by design.
    ///
    /// For a *stock* — how much exists, which goes up and down — use
    /// [`Self::record_stock`]. A stock added to a counter is a metric that
    /// cannot be read: see that method.
    pub(crate) fn record_result(&self, result: &str, count: usize) {
        metrics::counter!(
            METRIC_OPERATION_RESULTS_TOTAL,
            "operation" => self.operation,
            "result" => result_label(result),
        )
        .increment(count as u64);
    }

    /// Record how much *exists*: a stock.
    ///
    /// Set, not incremented. A stock is a level — ten thousand active facts
    /// is ten thousand whether nobody has looked in a week or a thousand
    /// people have. Adding it to a counter means the metric reports the sum of
    /// every snapshot ever taken: opening the lifecycle dashboard once would
    /// add its whole inventory, and the value would grow with every read
    /// rather than with the data. Its derivative — the only thing anyone would
    /// plot — would report dashboard traffic, not growth.
    ///
    /// The same shape as `claim_relations_active`, which was already a gauge
    /// for exactly this reason.
    pub(crate) fn record_stock(&self, stock: &str, count: usize) {
        metrics::gauge!(
            METRIC_OPERATION_STOCK,
            "operation" => self.operation,
            "result" => result_label(stock),
        )
        .set(count as f64);
    }
}

impl Drop for OperationMetrics {
    fn drop(&mut self) {
        let duration = self.started_at.elapsed();
        metrics::counter!(
            METRIC_OPERATIONS_TOTAL,
            "operation" => self.operation,
            "outcome" => self.outcome,
        )
        .increment(1);
        metrics::histogram!(
            METRIC_OPERATION_DURATION_SECONDS,
            "operation" => self.operation,
            "outcome" => self.outcome,
        )
        .record(duration.as_secs_f64());
    }
}

/// Environment variable that opts into a Prometheus HTTP listener.
pub const ENV_PROMETHEUS_LISTEN_ADDR: &str = "MEMORY_PROMETHEUS_LISTEN_ADDR";

/// Install the Prometheus recorder/listener when the feature is enabled
/// and `MEMORY_PROMETHEUS_LISTEN_ADDR` is set.
///
/// Without the feature, this is a no-op. With the feature but without the
/// env var, the recorder stays unset and no socket opens. With both, a
/// duplicate recorder or invalid address is a startup error.
pub fn install() -> Result<(), MemoryError> {
    #[cfg(feature = "prometheus")]
    {
        let Some(addr) = parse_listen_addr()? else {
            return Ok(());
        };
        install_with_addr(addr)?;
    }
    Ok(())
}

/// Duration of one rolling summary bucket. The exporter multiplies this by
/// [`summary_buckets`] to get the full quantile window.
///
/// Five 60-second buckets provide the five-minute history claimed by the
/// recording rules while letting observations roll out one minute at a time.
/// Buckets are *not* configured, which would switch the exporter from summaries
/// to `_bucket` exposition process-wide and cost every duration metric its
/// quantile series.
#[cfg(feature = "prometheus")]
pub const SUMMARY_BUCKET_DURATION: std::time::Duration = std::time::Duration::from_mins(1);

/// Number of rolling buckets in each summary's quantile window.
///
/// A function rather than a `const` because `NonZeroU32::new` is not const on
/// this toolchain. The value is fixed at compile time either way, and the
/// call inlines to the same thing.
#[cfg(feature = "prometheus")]
pub fn summary_buckets() -> std::num::NonZeroU32 {
    const { std::num::NonZeroU32::new(5).expect("5 is non-zero") }
}

/// A quantile can only be as old as the window the recorder was given, so the
/// window has to cover the shortest window any rule or panel claims.
///
/// The exporter's own default is three buckets of twenty seconds — about a
/// minute. The recording rules name their latency series `p95_5m`, and
/// alerting on a one-minute quantile under a five-minute name is a lie the
/// panel cannot detect: the percentile decays to nothing a minute after the
/// last request, so a sustained regression reads as a series of spikes, and a
/// long one cannot be reconstructed at all because the observations behind it
/// are already gone.
///
/// Asserted here rather than at the call sites, because there are three
/// `PrometheusBuilder`s in two files and a fourth added later would silently
/// keep the default.
#[test]
#[cfg(feature = "prometheus")]
fn summary_bucket_duration_and_count_make_the_claimed_five_minute_window() {
    assert_eq!(
        SUMMARY_BUCKET_DURATION,
        std::time::Duration::from_mins(1),
        "each summary bucket rolls out after one minute"
    );
    assert_eq!(
        summary_buckets().get(),
        5,
        "the recording rules require a five-minute rolling window"
    );
    assert_eq!(
        SUMMARY_BUCKET_DURATION * summary_buckets().get(),
        std::time::Duration::from_mins(5),
        "bucket duration is multiplied by bucket count exactly once"
    );
}

/// Register every family's description with the installed recorder.
///
/// Called once per profile, right after the recorder is installed. Registering
/// is separate from recording because the recorder is global: by the time the
/// first metric is emitted the description is already needed, and a description
/// registered after a series exists only fills in for the next render.
#[cfg(feature = "prometheus")]
pub fn describe_metrics() {
    use crate::shared::observability::{DESCRIPTIONS, MetricKind};

    for described in DESCRIPTIONS {
        // Typed explicitly: `.into()` alone is ambiguous here, because the
        // two macro forms below each accept a different concrete type.
        let help: metrics::SharedString = described.help.into();
        // Two macro forms: the three-argument one takes a `Unit` outright, the
        // two-argument one means "dimensionless". There is no `Option<Unit>`
        // form, so the choice is made here rather than by the dictionary.
        match (described.kind, described.unit) {
            // The unit is dropped on purpose for the first two, because
            // dimensionless is a rule over the dictionary rather than a per-family
            // choice: `only_histograms_carry_a_unit` pins it across every entry,
            // so a counter that later grows a unit fails that test instead of
            // being described here without the unit nobody should have added.
            (MetricKind::Counter, _) => {
                metrics::describe_counter!(described.name, help);
            }
            (MetricKind::Gauge, _) => {
                metrics::describe_gauge!(described.name, help);
            }
            (MetricKind::Histogram, Some(unit)) => {
                metrics::describe_histogram!(described.name, unit, help);
            }
            (MetricKind::Histogram, None) => {
                metrics::describe_histogram!(described.name, help);
            }
        }
    }
}

/// Stamp the exposition with the build it came from.
///
/// Recorded wherever [`describe_metrics`] is, so every profile that describes
/// its metrics also identifies the build: `memory_build_info` is how an
/// operator reading a dashboard or firing alert knows *which version* these
/// numbers came from, and it is what makes a partial rollout visible as two
/// versions rather than as one doubled set of series with no explanation.
///
/// A gauge set once, at install time, because the build cannot change while
/// the process runs — a value that moved would be a lie about the binary.
#[cfg(feature = "prometheus")]
pub(crate) fn record_build_info() {
    metrics::gauge!(
        METRIC_BUILD_INFO,
        "version" => env!("CARGO_PKG_VERSION")
    )
    .set(1.0);
}

/// Seconds since the Unix epoch, the unit a timestamp gauge is read in.
///
/// Clock skew and a pre-epoch host cannot be represented, and neither is worth
/// a lie: the value clamps to `0.0`, which reads as "written at the epoch" —
/// obviously wrong on a dashboard, rather than silently plausible.
#[cfg(feature = "prometheus")]
fn unix_seconds() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since_epoch| since_epoch.as_secs_f64())
        .unwrap_or(0.0)
}

/// Record that new knowledge has landed, at the moment it landed.
///
/// The freshness question — "how old is what this service knows" — has no
/// answer in any other series, so it gets one written by the paths that know:
/// the episode write and the extraction write. Both are shared funnels every
/// capture transport passes through, which is the only reason the gauge reads
/// anything on a deployment that never calls an MCP tool.
///
/// Deliberately not called from [`OperationMetrics`]: a call that arrived and
/// failed is traffic, not knowledge, and a stamp keyed to transport success
/// would keep a broken capture loop looking freshly fed.
pub(crate) fn record_knowledge_write() {
    #[cfg(feature = "prometheus")]
    metrics::gauge!(METRIC_KNOWLEDGE_LAST_WRITE_TIMESTAMP_SECONDS).set(unix_seconds());
}

/// Restore the freshness stamp from durable state at startup.
///
/// A restart wipes the gauge, and the store still knows when knowledge last
/// landed: the restore writes that stored moment back, so the age panels and
/// the staleness alert read the true age instead of silence until the next
/// capture. `None` — an empty store — leaves the gauge absent: a deployment
/// that has never learned anything has no age to report, and zero would claim
/// it learned something at the epoch.
///
/// Deliberately separate from [`record_knowledge_write`]: a write stamps the
/// moment it landed, while this stamps a moment the store remembers. The
/// wiring lint below allows this call only from the startup restore.
#[cfg_attr(
    not(feature = "streamable-http"),
    allow(dead_code, reason = "the startup restore walk is HTTP-only")
)]
pub(crate) fn restore_knowledge_clock(newest_write_unix_seconds: Option<f64>) {
    #[cfg(feature = "prometheus")]
    if let Some(stamped) = newest_write_unix_seconds {
        // A pre-epoch moment cannot be represented; clamp like the write
        // clock rather than storing a lie that reads as plausible.
        metrics::gauge!(METRIC_KNOWLEDGE_LAST_WRITE_TIMESTAMP_SECONDS).set(stamped.max(0.0));
    }
    #[cfg(not(feature = "prometheus"))]
    let _ = newest_write_unix_seconds;
}

/// Record a sign-in that completed.
///
/// Called where the session is issued rather than where the flow ends, so it
/// counts sign-ins that actually produced a usable session and cannot double
/// count a retry of a flow that failed after authentication.
///
/// Gated on `control-plane` because that is the only caller — the OIDC browser
/// flow. The body is gated on `prometheus` separately, so a control-plane
/// build without metrics records nothing and says so at the call site rather
/// than by vanishing.
#[cfg(feature = "control-plane")]
pub(crate) fn record_signin_success() {
    #[cfg(feature = "prometheus")]
    metrics::counter!(METRIC_AUTH_SIGNINS_TOTAL).increment(1);
}

/// Process-wide handle to the installed Prometheus recorder.
/// First call installs the recorder; subsequent calls return the
/// same handle. Returns `None` when the `prometheus` feature is off.
///
/// Use this from test fixtures and from the HTTP composition root
/// to avoid the double-install panic.
#[cfg(feature = "prometheus")]
pub fn shared_test_handle() -> Option<metrics_exporter_prometheus::PrometheusHandle> {
    use std::sync::OnceLock;
    static HANDLE: OnceLock<Option<metrics_exporter_prometheus::PrometheusHandle>> =
        OnceLock::new();
    HANDLE
        .get_or_init(|| {
            let handle = metrics_exporter_prometheus::PrometheusBuilder::new()
                .set_bucket_duration(SUMMARY_BUCKET_DURATION)
                .expect("SUMMARY_BUCKET_DURATION is non-zero")
                .set_bucket_count(summary_buckets())
                .install_recorder()
                .ok();
            if handle.is_some() {
                describe_metrics();
                record_build_info();
            }
            handle
        })
        .clone()
}

/// Read the listener address, keeping the environment out of the rule.
///
/// The rule — unset and blank mean "no listener", a valid `ip:port` is the
/// address, anything else is a configuration error naming the variable — is
/// [`listener_addr_from`], which takes a value and returns a decision. Reading
/// the process environment is a single line here so the rules themselves can be
/// tested with plain inputs: environment variables are process-global, so a
/// test that set one would be racing every other test in the binary.
#[cfg(feature = "prometheus")]
fn parse_listen_addr() -> Result<Option<SocketAddr>, MemoryError> {
    match std::env::var(ENV_PROMETHEUS_LISTEN_ADDR) {
        Ok(raw) => listener_addr_from(Some(&raw)),
        Err(_) => listener_addr_from(None),
    }
}

/// The listener decision, as a pure function of the configured value.
#[cfg(feature = "prometheus")]
pub(crate) fn listener_addr_from(raw: Option<&str>) -> Result<Option<SocketAddr>, MemoryError> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let addr: SocketAddr = trimmed.parse().map_err(|_| {
        MemoryError::ConfigInvalid(format!(
            "{ENV_PROMETHEUS_LISTEN_ADDR}='{trimmed}' is not a valid SocketAddr (use ip:port, e.g. 127.0.0.1:9100)"
        ))
    })?;
    Ok(Some(addr))
}

#[cfg(feature = "prometheus")]
fn install_with_addr(addr: SocketAddr) -> Result<(), MemoryError> {
    metrics_exporter_prometheus::PrometheusBuilder::new()
        .set_bucket_duration(SUMMARY_BUCKET_DURATION)
        .expect("SUMMARY_BUCKET_DURATION is non-zero")
        .set_bucket_count(summary_buckets())
        .with_http_listener(addr)
        .install()
        .map_err(|err| {
            MemoryError::ConfigInvalid(format!(
                "failed to install Prometheus exporter on {addr}: {err}"
            ))
        })?;
    describe_metrics();
    record_build_info();
    Ok(())
}

// Gated on the same feature as the exporter it reads: reading an exposition
// needs the exporter crate, and the `prometheus` profile is the only build in
// which a metric is scrapeable at all. Outside it there is nothing to assert.
#[cfg(all(test, feature = "prometheus"))]
pub(crate) mod tests;

/// The no-recorder contract, in the build that has no recorder.
///
/// Outside the `prometheus` feature there is no exposition to assert against,
/// so this module holds the one property that build still has: every recorder
/// is callable and does nothing. It lives here rather than in the module above
/// because that one does not compile in this configuration — which would leave
/// the contract untested in exactly the build it is about.
#[cfg(all(test, not(feature = "prometheus")))]
mod without_a_recorder {
    use super::*;

    /// Installing without the feature is a no-op that always succeeds.
    ///
    /// This is the whole contract of a build that does not ask for metrics: the
    /// call the composition root makes is still there, and it succeeds without
    /// opening a socket or touching a recorder.
    #[test]
    fn install_is_a_no_op_without_the_feature() {
        install().expect("install succeeds without the prometheus feature");
    }

    /// Every recorder is callable in a build that has no recorder installed.
    ///
    /// These call sites are not empty in this build: `record_auth_refusal`,
    /// `record_runtime_refusal` and `shift_gauge` reach the `metrics` macros
    /// unconditionally, and `count_timed` still checks its label arity. What the
    /// macros do with a missing recorder is the facade's business, but *calling
    /// into* it is this crate's, and that is the contract: a profile that never
    /// installs a recorder still runs every one of these on its request path, so
    /// a call site that grew an `.expect` on a global handle — or an unwrap on a
    /// registry lookup — would pass every test in the metrics build, where a
    /// recorder does exist, and take down the profile that installs none.
    ///
    /// `record_knowledge_write` is deliberately absent: its body is compiled out
    /// without the feature, so calling it would cover nothing. So is
    /// `install_recorder`, which only exists in the profile that has a recorder.
    #[test]
    fn every_recorder_is_safe_without_a_recorder_installed() {
        record_auth_refusal("oidc", "nonce");
        record_runtime_refusal("quota");
        record_job_metric("provisioning", "ok", 0.01);
        shift_gauge("memory_test_gauge", 1.0);
        count_timed(
            "memory_test_counter",
            "memory_test_histogram",
            0.01,
            &[("pass", "lease"), ("outcome", "ok")],
        );
        count_timed(
            "memory_test_counter_three",
            "memory_test_histogram_three",
            0.01,
            &[
                ("route", "/metrics"),
                ("method", "read"),
                ("outcome", "2xx"),
            ],
        );
        let mut metrics = OperationMetrics::new("ingest");
        metrics.record_result("episodes", 1);
        metrics.record_stock("active_facts", 1);
        metrics.success();
        drop(metrics);
        let _stage = crate::shared::observability::StageTimer::new("ingest", "store_write");
        drop(_stage);
    }
}
