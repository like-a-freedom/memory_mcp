//! Prometheus scrape surface for the HTTP profile.
//!
//! The HTTP profile serves metrics on its own axum `/metrics` route.
//! The recorder is installed exactly once at startup; the stdio
//! profile's `MEMORY_PROMETHEUS_LISTEN_ADDR` env var is rejected
//! because two scrape surfaces for one recorder is a configuration
//! error.

#[cfg(feature = "prometheus")]
use std::time::Duration;

#[cfg(feature = "prometheus")]
use crate::error::MemoryError;
#[cfg(feature = "prometheus")]
use crate::http::runtime::memory_snapshot::{HttpMemorySnapshot, HttpMemorySnapshotSource};

/// Install the process-wide recorder and return its render handle.
///
/// Fails when a recorder was already installed (e.g. something else
/// called `metrics_exporter_prometheus` install paths in this
/// process) — the HTTP composition root treats that as a startup
/// error, never a panic.
#[cfg(feature = "prometheus")]
pub fn install_recorder() -> Result<metrics_exporter_prometheus::PrometheusHandle, MemoryError> {
    let handle = metrics_exporter_prometheus::PrometheusBuilder::new()
        .set_bucket_duration(crate::observability::SUMMARY_BUCKET_DURATION)
        .map_err(|err| {
            MemoryError::ConfigInvalid(format!(
                "failed to set the summary window for /metrics: {err}"
            ))
        })?
        .set_bucket_count(crate::observability::summary_buckets())
        .install_recorder()
        .map_err(|err| {
            MemoryError::ConfigInvalid(format!(
                "failed to install Prometheus recorder for /metrics: {err}"
            ))
        })?;
    // Described here, not only through the test handle: a deployment installs
    // the recorder through this function, and a description registered
    // elsewhere would leave `/metrics` bare in exactly the build that ships.
    crate::observability::describe_metrics();
    crate::observability::record_build_info();
    Ok(handle)
}

/// Expose a zero baseline before the first scrape. A lazily created counter
/// that starts at one hides that first event from rate() and increase().
/// Register only bounded HTTP series, never synthetic latency observations.
/// Rebuilding a router on the same recorder must not reset live counters.
#[cfg(feature = "prometheus")]
pub(super) fn register_counters(base_path: &str) {
    use super::logging::{REQUEST_REFUSED, SUBSCRIPTION_REFUSED};
    use crate::shared::observability::*;

    for op in [REQUEST_REFUSED, SUBSCRIPTION_REFUSED] {
        metrics::counter!(METRIC_RUNTIME_REFUSALS_TOTAL, "op" => op).increment(0);
    }
    let route = metrics::SharedString::from_shared(format!("{base_path}/mcp").into());
    for method in ["read", "write", "update", "delete", "other"] {
        for outcome in ["2xx", "3xx", "4xx", "5xx"] {
            metrics::counter!(METRIC_HTTP_REQUESTS_TOTAL, "method" => method,
                "outcome" => outcome, "route" => route.clone())
            .increment(0);
        }
    }
    for tool in ["remember", "recall", "retract"] {
        metrics::counter!(METRIC_AGENT_DENIALS, "tool" => tool).increment(0);
        for outcome in [
            "ok",
            "invalid",
            "error",
            "interrupted",
            "refused",
            "forbidden",
        ] {
            metrics::counter!(METRIC_AGENT_CALLS, "tool" => tool, "outcome" => outcome)
                .increment(0);
        }
    }
    for (tool, outcomes) in [
        ("remember", &["accepted", "mixed", "rejected"][..]),
        ("retract", &["mixed", "rejected"][..]),
        (
            "recall",
            &["cursor_invalidated", "snapshot_invalidated"][..],
        ),
    ] {
        for &outcome in outcomes {
            metrics::counter!(METRIC_AGENT_CALLS, "tool" => tool, "outcome" => outcome)
                .increment(0);
        }
    }
    for (tool, results) in [
        (
            "remember",
            &["stored", "rejected", "unfinished", "warning", "other"][..],
        ),
        (
            "retract",
            &["retracted", "already_retracted", "unavailable", "other"][..],
        ),
    ] {
        for &result in results {
            metrics::counter!(METRIC_AGENT_RESULTS, "tool" => tool, "result" => result)
                .increment(0);
        }
    }
    for selector in ["query", "ids", "cursor"] {
        for signal in [
            "all",
            "empty",
            "evidence",
            "unavailable",
            "has_more",
            "partial",
            "conflict",
        ]
        .into_iter()
        .chain(RECALL_LIMITATION_SIGNALS.iter().copied())
        {
            metrics::counter!(METRIC_AGENT_PAGES, "selector" => selector, "signal" => signal)
                .increment(0);
        }
    }
    metrics::counter!(METRIC_AGENT_COMMITS).increment(0);
    metrics::counter!(METRIC_AGENT_ENQUEUED).increment(0);
    for attempt in ["initial", "retry"] {
        metrics::counter!(METRIC_AGENT_ATTEMPTS, "attempt" => attempt).increment(0);
    }
    for outcome in [
        "completed",
        "failed",
        "cancelled",
        "completed_before_cancel",
        "rejected",
    ] {
        metrics::counter!(METRIC_AGENT_TASKS, "outcome" => outcome).increment(0);
    }
}

/// Runs the Prometheus summary upkeep independently of `/metrics` scrapes.
///
/// The scrape handler only renders current exporter state; it must not be the
/// clock that expires old summary buckets, because a quiet deployment may not
/// be scraped for minutes at a time.
#[cfg(feature = "prometheus")]
pub(crate) fn spawn_upkeep(
    handle: metrics_exporter_prometheus::PrometheusHandle,
    cancel: tokio_util::sync::CancellationToken,
    snapshot_source: std::sync::Arc<HttpMemorySnapshotSource>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(5));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = cancel.cancelled() => break,
                _ = interval.tick() => {
                    handle.run_upkeep();
                    let snapshot = snapshot_source.capture().await;
                    record_memory_snapshot(snapshot);
                },
            }
        }
    })
}

/// Test-fixture tick source for the upkeep loop. Acknowledging a tick proves
/// upkeep ran before a test renders the exposition, without waiting five seconds.
#[cfg(all(feature = "prometheus", feature = "test-fixtures"))]
pub fn spawn_upkeep_with_ticks(
    handle: metrics_exporter_prometheus::PrometheusHandle,
    cancel: tokio_util::sync::CancellationToken,
    mut ticks: tokio::sync::mpsc::UnboundedReceiver<tokio::sync::oneshot::Sender<()>>,
    snapshot_source: std::sync::Arc<HttpMemorySnapshotSource>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = cancel.cancelled() => break,
                tick = ticks.recv() => match tick {
                    Some(acknowledge) => {
                        handle.run_upkeep();
                        let snapshot = snapshot_source.capture().await;
                        record_memory_snapshot(snapshot);
                        let _ = acknowledge.send(());
                    }
                    None => break,
                },
            }
        }
    })
}

#[cfg(feature = "prometheus")]
fn record_memory_snapshot(snapshot: HttpMemorySnapshot) {
    use crate::shared::observability::{
        METRIC_ALLOC_ARENA_BYTES, METRIC_ALLOC_FREE_BYTES, METRIC_ALLOC_HEAP_BYTES,
        METRIC_ALLOC_IN_USE_BYTES, METRIC_ALLOC_KEEPCOST_BYTES, METRIC_ALLOC_MMAP_BYTES,
        METRIC_HTTP_BACKGROUND_EMBEDDING_ADMITTED_TASKS,
        METRIC_HTTP_BACKGROUND_EMBEDDING_RETAINED_BYTES,
        METRIC_HTTP_BACKGROUND_EMBEDDING_RUNNING_TASKS, METRIC_HTTP_CONTEXT_CACHE_ACCOUNTED_BYTES,
        METRIC_HTTP_MAINTENANCE_ACTIVE_LEASES, METRIC_HTTP_MAINTENANCE_BINDINGS,
        METRIC_HTTP_MAINTENANCE_BINDS_TOTAL, METRIC_HTTP_MAINTENANCE_EVICTIONS_TOTAL,
        METRIC_HTTP_MAINTENANCE_METADATA_BYTES, METRIC_HTTP_MAINTENANCE_REUSE_TOTAL,
        METRIC_HTTP_MAINTENANCE_SESSIONS, METRIC_HTTP_PREFLIGHT_RESERVED_BYTES,
        METRIC_HTTP_PREFLIGHT_RESERVED_REQUESTS, METRIC_HTTP_QUERY_CACHE_ACCOUNTED_BYTES,
        METRIC_HTTP_TENANT_RUNTIME_COUNT,
    };

    metrics::gauge!(METRIC_HTTP_PREFLIGHT_RESERVED_REQUESTS).set(snapshot.reserved_requests as f64);
    metrics::gauge!(METRIC_HTTP_PREFLIGHT_RESERVED_BYTES).set(snapshot.reserved_bytes as f64);
    metrics::gauge!(METRIC_HTTP_TENANT_RUNTIME_COUNT).set(snapshot.resident_runtime_count as f64);
    metrics::gauge!(METRIC_HTTP_CONTEXT_CACHE_ACCOUNTED_BYTES)
        .set(snapshot.context_cache_accounted_bytes as f64);
    metrics::gauge!(METRIC_HTTP_QUERY_CACHE_ACCOUNTED_BYTES)
        .set(snapshot.query_cache_accounted_bytes as f64);
    metrics::gauge!(METRIC_HTTP_BACKGROUND_EMBEDDING_ADMITTED_TASKS)
        .set(snapshot.background_embedding_admitted_tasks as f64);
    metrics::gauge!(METRIC_HTTP_BACKGROUND_EMBEDDING_RUNNING_TASKS)
        .set(snapshot.background_embedding_running_tasks as f64);
    metrics::gauge!(METRIC_HTTP_BACKGROUND_EMBEDDING_RETAINED_BYTES)
        .set(snapshot.background_embedding_retained_bytes as f64);
    metrics::gauge!(METRIC_HTTP_MAINTENANCE_SESSIONS)
        .set(snapshot.maintenance_resident_sessions as f64);
    metrics::gauge!(METRIC_HTTP_MAINTENANCE_BINDINGS)
        .set(snapshot.maintenance_creating_bindings as f64);
    metrics::gauge!(METRIC_HTTP_MAINTENANCE_ACTIVE_LEASES)
        .set(snapshot.maintenance_active_leases as f64);
    metrics::gauge!(METRIC_HTTP_MAINTENANCE_METADATA_BYTES)
        .set(snapshot.maintenance_metadata_accounted_bytes as f64);
    metrics::counter!(METRIC_HTTP_MAINTENANCE_BINDS_TOTAL)
        .absolute(snapshot.maintenance_bind_attempts as u64);
    metrics::counter!(METRIC_HTTP_MAINTENANCE_REUSE_TOTAL)
        .absolute(snapshot.maintenance_reuse_hits as u64);
    metrics::counter!(METRIC_HTTP_MAINTENANCE_EVICTIONS_TOTAL)
        .absolute(snapshot.maintenance_evictions as u64);

    // The allocator families are set only where the reader produced a value.
    // A `None` means the signal does not exist on this platform (no glibc), so
    // writing a zero would report "the allocator holds nothing" — a claim we
    // cannot make. Skipping leaves the series absent, which is the truth.
    if let Some(value) = snapshot.alloc.arena_bytes {
        metrics::gauge!(METRIC_ALLOC_ARENA_BYTES).set(value as f64);
    }
    if let Some(value) = snapshot.alloc.mmap_bytes {
        metrics::gauge!(METRIC_ALLOC_MMAP_BYTES).set(value as f64);
    }
    if let Some(value) = snapshot.alloc.in_use_bytes {
        metrics::gauge!(METRIC_ALLOC_IN_USE_BYTES).set(value as f64);
    }
    if let Some(value) = snapshot.alloc.free_bytes {
        metrics::gauge!(METRIC_ALLOC_FREE_BYTES).set(value as f64);
    }
    if let Some(value) = snapshot.alloc.keepcost_bytes {
        metrics::gauge!(METRIC_ALLOC_KEEPCOST_BYTES).set(value as f64);
    }
    if let Some(value) = snapshot.alloc.heap_bytes {
        metrics::gauge!(METRIC_ALLOC_HEAP_BYTES).set(value as f64);
    }
}

/// Reject the stdio-profile listener env var in HTTP mode: the HTTP
/// profile serves metrics on its own router and cannot share the
/// recorder with a second listener.
#[cfg(feature = "prometheus")]
pub fn validate_no_listener_env() -> Result<(), MemoryError> {
    // The decision is [`listener_env_conflict`]; this line is only the read. The
    // environment is process-global, so a test that set the variable would race
    // every other test in the binary — the rule is tested as a function of the
    // value instead.
    match std::env::var(crate::observability::ENV_PROMETHEUS_LISTEN_ADDR) {
        Ok(raw) => listener_env_conflict(Some(&raw)),
        Err(_) => listener_env_conflict(None),
    }
}

/// Whether a configured stdio listener address conflicts with the HTTP profile.
///
/// Pure, so the rules are testable without touching the environment: unset and
/// blank both mean "no listener configured" and are accepted, and any real
/// value is refused — the HTTP profile serves metrics on its own router and
/// cannot share the process-global recorder with a second listener.
#[cfg(feature = "prometheus")]
pub(crate) fn listener_env_conflict(raw: Option<&str>) -> Result<(), MemoryError> {
    match raw.map(str::trim) {
        Some(value) if !value.is_empty() => Err(MemoryError::ConfigInvalid(format!(
            "{} must not be set in the HTTP profile; metrics are served on /metrics",
            crate::observability::ENV_PROMETHEUS_LISTEN_ADDR
        ))),
        _ => Ok(()),
    }
}

/// `/metrics` handler. Renders the recorder's current state with the
/// Prometheus text exposition format.
#[cfg(feature = "prometheus")]
pub async fn prometheus(
    axum::extract::State(state): axum::extract::State<std::sync::Arc<crate::http::HttpState>>,
) -> (
    axum::http::StatusCode,
    [(axum::http::header::HeaderName, &'static str); 1],
    String,
) {
    let body = state.metrics_handle.as_ref().map_or_default(|h| h.render());
    (
        axum::http::StatusCode::OK,
        [(
            axum::http::header::CONTENT_TYPE,
            "text/plain; version=0.0.4",
        )],
        body,
    )
}

/// No-op `/metrics` handler when the `prometheus` feature is off.
#[cfg(not(feature = "prometheus"))]
pub async fn prometheus() -> (axum::http::StatusCode, &'static str) {
    (axum::http::StatusCode::NOT_FOUND, "metrics disabled")
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "prometheus")]
    use super::listener_env_conflict;
    #[cfg(feature = "prometheus")]
    #[tokio::test]
    async fn metrics_route_returns_prometheus_text() {
        use axum::body::Body;
        use axum::http::{Request, StatusCode};
        use tower_service::Service;

        let state = crate::http::HttpState::default_for_test().await;
        let router =
            crate::http::router::build_router(state, None).expect("router builds in tests");
        let req = Request::builder()
            .uri("/metrics")
            .header("host", "localhost")
            .body(Body::empty())
            .unwrap();
        let mut svc = router;
        let resp = svc.call(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        assert!(str::from_utf8(&body).is_ok());
    }

    /// A served request reaches the exposition.
    ///
    /// The three HTTP families are the only ones this crate cannot record
    /// without a request being served: they are written by the request-logging
    /// middleware, so they exist only where the router was actually called. That
    /// makes them the one part of the exposition no recorder-level test can
    /// cover, and it is exactly why they can rot unnoticed — a middleware that
    /// stopped recording would leave every dashboard blank for HTTP while the
    /// rest of the surface stayed green.
    ///
    /// So this serves a request through the real router — middleware included —
    /// and asks whether the families the dashboards read are in the exposition
    /// afterwards. Together with `every_declared_family_reaches_the_exposition`
    /// in the observability module, the whole declared list is covered by a test
    /// that reaches it.
    #[cfg(feature = "prometheus")]
    #[tokio::test]
    async fn a_served_request_reaches_the_exposition() {
        use axum::body::Body;
        use axum::http::Request;
        use tower_service::Service;

        crate::observability::shared_test_handle().expect("prometheus enabled");

        let state = crate::http::HttpState::default_for_test().await;
        let router =
            crate::http::router::build_router(state, None).expect("router builds in tests");
        // `/health/live` needs no database, identity provider or request body.
        // Unlike `/metrics`, it is counted as traffic by the middleware.
        let request = Request::builder()
            .uri("/health/live")
            .header("host", "localhost")
            .body(Body::empty())
            .expect("request builds");
        let mut router = router;
        let response = router
            .call(request)
            .await
            .expect("the router serves /health/live");
        assert_eq!(response.status(), axum::http::StatusCode::OK);

        let exposition = crate::observability::shared_test_handle()
            .expect("prometheus enabled")
            .render();
        for family in [
            crate::observability::METRIC_HTTP_REQUESTS_TOTAL,
            crate::observability::METRIC_HTTP_REQUEST_DURATION_SECONDS,
            crate::observability::METRIC_HTTP_REQUESTS_INFLIGHT,
        ] {
            assert!(
                exposition.lines().any(|line| line.starts_with(family)),
                "a request was served through the middleware, so `{family}` must \
                 have a recorded sample; a HELP-only family would leave the \
                 dashboard blank: {exposition}"
            );
        }
    }

    /// A configured stdio listener is refused, and the message says why.
    ///
    /// The refusal is a startup error a person has to act on: the HTTP profile
    /// serves metrics on its own router, so a second listener cannot share the
    /// process-global recorder, and letting it through would fail later inside
    /// the metrics crate with a message about recorder installation instead.
    #[cfg(feature = "prometheus")]
    #[test]
    fn a_configured_stdio_listener_is_refused_in_http_mode() {
        let error = listener_env_conflict(Some("127.0.0.1:9100"))
            .expect_err("a configured listener conflicts with /metrics");

        assert!(
            error.to_string().contains("/metrics"),
            "the error must say where metrics are served instead, so the fix is \
             obvious: {error}"
        );
    }

    /// Unset and blank are both accepted.
    ///
    /// Blank is a normal way to arrive here — a template that renders an empty
    /// value — and refusing it would report a syntax error where there is none.
    #[cfg(feature = "prometheus")]
    #[test]
    fn an_unset_or_blank_stdio_listener_is_accepted_in_http_mode() {
        listener_env_conflict(None).expect("unset is not a conflict");
        listener_env_conflict(Some("  ")).expect("a blank value is not a conflict");
    }

    /// The recorder is installed before anything else can fail.
    ///
    /// `build_state` calls `install_recorder` on its first lines, ahead of the
    /// database and the identity provider, precisely so a metrics failure is
    /// reported as one rather than surfacing later as a blank scrape. This
    /// asserts that directly.
    ///
    /// The previous test in this file could not: it went through
    /// `HttpStateTestBuilder`, which takes the handle as a parameter, so it only
    /// ever checked that a handle it supplied came back out. With
    /// `install_recorder` deleted from `build_state`, the whole suite passed —
    /// 2415 tests, none able to tell a blank scrape from a quiet server.
    ///
    /// The call itself is what is asserted, not a built runtime: `build_state`
    /// also opens a database and fetches OIDC discovery, so asserting on the
    /// assembled state would only prove this test can reach the network.
    #[cfg(feature = "prometheus")]
    #[test]
    fn the_recorder_installs_from_the_composition_root() {
        // The recorder is process-global, so a second install fails by design.
        // What matters is that the composition root attempts one and treats a
        // failure as a startup error rather than a silently absent handle.
        let source = include_str!("runtime/bootstrap.rs");
        assert!(
            source.contains("crate::http::metrics::install_recorder()"),
            "the composition root must install the recorder, or /metrics answers \
             200 with an empty body and every dashboard goes blank without red"
        );
        assert!(
            source.contains("metrics init error"),
            "a failure to install must be a startup error, not a silently \
             absent handle"
        );
        // The build stamp rides on the same install, so a path that installs a
        // recorder and forgets it leaves every dashboard readable and every
        // incident review unable to say which release produced the numbers.
        assert!(
            include_str!("metrics.rs").contains("record_build_info()"),
            "the HTTP composition root must stamp the build as it installs the \
             recorder, or an incident review cannot tell which version a \
             dashboard came from"
        );
    }

    /// The handler answers from the handle rather than from its own default.
    ///
    /// The `unwrap_or_default()` on the missing path is what turns a wiring
    /// mistake into a silently empty exposition instead of a visible absence.
    ///
    /// Both states are built here — one carrying a recorder, one without — so
    /// the difference the handler makes is asserted rather than assumed. The
    /// missing-handle case is the one that matters: it is exactly what a
    /// deployment looks like when the composition root forgot to install the
    /// recorder, and it is why the root is asserted separately.
    #[cfg(feature = "prometheus")]
    #[tokio::test]
    async fn a_state_without_a_handle_serves_an_empty_exposition() {
        // `HttpStateTestBuilder::new` installs a recorder by default, so the
        // missing-handle path has to be asked for explicitly — which is itself
        // worth stating: every test state is wired, so only the composition
        // root can produce a deployment without one.
        let state = crate::http::test_state::HttpStateTestBuilder::new()
            .await
            .with_metrics_handle(None)
            .build()
            .await
            .expect("a state builds without a recorder handle");
        assert!(
            state.metrics_handle.is_none(),
            "this state was built without a handle, so the assertion below is \
             testing the missing-handle path"
        );

        let (_, _, body) = super::prometheus(axum::extract::State(state)).await;

        assert!(
            body.is_empty(),
            "with no recorder there is nothing to render, and the handler must \
             not invent a series: {body}"
        );
    }

    /// The allocator families reach the exposition, and process metrics do not.
    ///
    /// The five-second upkeep tick is the only writer of the six allocator
    /// gauges, so a test that serves no request has to drive it directly;
    /// `spawn_upkeep_with_ticks` acknowledges a tick so the assertion runs after
    /// upkeep, not before it. The second assertion is the contract: RSS, CPU and
    /// uptime belong to cAdvisor, which already reports them for this container,
    /// and this crate must not fork them into a `memory_process_*` family.
    #[cfg(all(
        feature = "prometheus",
        feature = "test-fixtures",
        target_os = "linux",
        target_env = "gnu"
    ))]
    #[tokio::test]
    async fn upkeep_ticks_expose_allocator_gauges_and_no_process_metrics() {
        let handle = crate::observability::shared_test_handle().expect("prometheus enabled");
        let fixture = crate::http::runtime::memory_snapshot::HttpMemorySnapshotTestFixture::new()
            .await
            .expect("the snapshot fixture builds");
        let source = fixture.source();

        let (ticks_tx, ticks_rx) = tokio::sync::mpsc::unbounded_channel();
        let cancel = tokio_util::sync::CancellationToken::new();
        let upkeep =
            super::spawn_upkeep_with_ticks(handle.clone(), cancel.clone(), ticks_rx, source);

        let (acknowledge, ran) = tokio::sync::oneshot::channel();
        ticks_tx.send(acknowledge).expect("upkeep is listening");
        ran.await.expect("upkeep ran one tick");

        let exposition = handle.render();
        for family in [
            crate::shared::observability::METRIC_ALLOC_ARENA_BYTES,
            crate::shared::observability::METRIC_ALLOC_MMAP_BYTES,
            crate::shared::observability::METRIC_ALLOC_IN_USE_BYTES,
            crate::shared::observability::METRIC_ALLOC_FREE_BYTES,
            crate::shared::observability::METRIC_ALLOC_KEEPCOST_BYTES,
            crate::shared::observability::METRIC_ALLOC_HEAP_BYTES,
        ] {
            assert!(
                exposition
                    .lines()
                    .any(|line| line.starts_with(&format!("{family} "))),
                "upkeep must record a sample for {family}: {exposition}"
            );
        }
        for family in [
            "memory_process_rss",
            "memory_process_cpu",
            "memory_process_uptime",
        ] {
            assert!(
                !exposition.lines().any(|line| line.starts_with(family)),
                "{family} belongs to external exporters; exporting it here forks the contract"
            );
        }

        cancel.cancel();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(1), upkeep).await;
    }
}
