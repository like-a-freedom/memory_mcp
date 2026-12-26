//! Structured logging utilities.
//!
//! A bespoke `StdoutLogger` records structured events, filtering them by
//! `RUST_LOG` before emission, and hands each to a process-wide `tracing`
//! subscriber, which formats and writes it. Events go to **stderr** (or to the
//! file sink installed at startup), never to stdout: under the stdio transport
//! stdout is reserved for MCP protocol framing.
//!
//! The subscriber is installed once (see [`install`]); `MEMORY_LOG_FORMAT`
//! selects human-readable text (default) or NDJSON, and colour is enabled only
//! for a colour-capable terminal unless `MEMORY_LOG_COLOR` says otherwise. See
//! [ADR-0078](../../../docs/adr/0078-human-readable-logging-on-tracing.md).

use std::collections::HashMap;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, IsTerminal, Write};
use std::sync::{Mutex, OnceLock};

use chrono::{SecondsFormat, Utc};
use serde_json::Value;
use tracing::{
    Event, Subscriber,
    field::{Field, Visit},
};
use tracing_subscriber::filter::Targets;
use tracing_subscriber::fmt::format::{FormatEvent, FormatFields, Writer};
use tracing_subscriber::fmt::{FmtContext, MakeWriter};
use tracing_subscriber::layer::{Context, Filter, Layer, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;

pub mod correlation;
pub(crate) mod recall;
pub mod upgrade;

mod redaction;
mod render;
use redaction::sanitize_log_event;
use render::{render_foreign, value_to_string};
pub(crate) use render::{render_human, render_json};

/// Log level for filtering log output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl LogLevel {
    /// Parses a log level from a string.
    ///
    /// Case-insensitive. Defaults to `Info` for unknown values.
    #[must_use]
    pub fn parse(level: &str) -> Self {
        match level.trim().to_lowercase().as_str() {
            "trace" => Self::Trace,
            "debug" => Self::Debug,
            "warn" | "warning" => Self::Warn,
            "error" => Self::Error,
            _ => Self::Info,
        }
    }

    /// Returns the string representation of the log level.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

impl std::fmt::Display for LogLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// How the logger decides whether to emit ANSI colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColorMode {
    /// Colour only when the destination is a colour-capable terminal.
    Auto,
    /// Colour even without a TTY (an explicit operator override).
    Always,
    /// Never colour.
    Never,
}

impl ColorMode {
    /// Parses `MEMORY_LOG_COLOR`. Unknown values fall back to `Auto`, so a
    /// typo cannot silently disable colour for an interactive operator.
    #[must_use]
    pub(crate) fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "always" => Self::Always,
            "never" => Self::Never,
            _ => Self::Auto,
        }
    }
}

/// Whether output should carry ANSI colour, from the destination and the
/// environment.
///
/// Pure on purpose: the truth table is exercisable without a terminal and
/// without installing a process-global subscriber. `sink` is true when
/// `MEMORY_LOG_FILE` is installed — a file is never a terminal, so escape
/// codes there are corruption, not colour. `no_color` is `NO_COLOR` set and
/// non-empty; `term` is `TERM` (`"dumb"` is not colour-capable); `mode` is
/// `MEMORY_LOG_COLOR`.
#[must_use]
pub(crate) fn use_ansi(
    sink: bool,
    is_tty: bool,
    no_color: bool,
    term: &str,
    mode: ColorMode,
) -> bool {
    match mode {
        ColorMode::Never => false,
        ColorMode::Always => !sink && !no_color,
        ColorMode::Auto => !sink && !no_color && is_tty && term != "dumb",
    }
}

/// The output encoding, chosen by `MEMORY_LOG_FORMAT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogFormat {
    /// The human-readable single line an operator reads.
    Text,
    /// One JSON object per line, for a log collector.
    Json,
}

impl LogFormat {
    /// Parses `MEMORY_LOG_FORMAT`. Unknown values fall back to `Text`.
    #[must_use]
    pub(crate) fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "json" => Self::Json,
            _ => Self::Text,
        }
    }
}

/// The `tracing` target every recorded event carries.
///
/// It is the one thing the `Targets` filter keys on to tell our events — already
/// filtered by `RUST_LOG` before emission — from third-party noise.
pub(crate) const LOG_TARGET: &str = "memory_mcp";

/// The level `RUST_LOG` is not allowed to reach: third-party events below it
/// are dropped rather than flooding the stream the operator reads.
const FOREIGN_DEFAULT_LEVEL: tracing::Level = tracing::Level::WARN;

fn from_tracing_level(level: &tracing::Level) -> LogLevel {
    match *level {
        tracing::Level::ERROR => LogLevel::Error,
        tracing::Level::WARN => LogLevel::Warn,
        tracing::Level::INFO => LogLevel::Info,
        tracing::Level::DEBUG => LogLevel::Debug,
        tracing::Level::TRACE => LogLevel::Trace,
    }
}

/// Reads a `tracing` event's fields.
///
/// This service's events carry a serialised map in a single `payload` field;
/// a native producer may instead carry its fields directly with an `op` naming
/// the operation. A foreign event (a dependency's) carries neither and is
/// rendered from its own fields. Values keep their JSON type, so a number is a
/// number in the machine format.
#[derive(Default)]
struct EventVisitor {
    payload: Option<String>,
    op: Option<String>,
    fields: Vec<(String, Value)>,
}

impl EventVisitor {
    fn push(&mut self, field: &Field, value: Value) {
        match field.name() {
            // The payload is not a rendered field: it is the whole event, and
            // it is parsed back, so it must not go through the value renderer
            // (which truncates long strings).
            "payload" => {
                self.payload = Some(match value {
                    Value::String(json) => json,
                    other => value_to_string(&other),
                });
            }
            "op" => {
                self.op = Some(value_to_string(&value));
                self.fields.push(("op".to_string(), value));
            }
            name => self.fields.push((name.to_string(), value)),
        }
    }

    fn push_str(&mut self, field: &Field, value: String) {
        self.push(field, Value::String(value));
    }
}

impl Visit for EventVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.push_str(field, value.to_string());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.push_str(field, format!("{value:?}"));
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.push(field, Value::Number(value.into()));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.push(field, Value::Number(value.into()));
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        let value = serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number);
        self.push(field, value);
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.push(field, Value::Bool(value));
    }
}

/// Renders every event — ours (map or native) and foreign — into the
/// configured format.
///
/// A `tracing` field set is static per callsite, but our payload is an arbitrary
/// map, so it travels in one field that this formatter flattens. A native event
/// (no `payload`, but an `op`) is rendered from its own fields, and a foreign
/// event (neither) is rendered so a third-party warning is readable instead of
/// dropped.
pub(crate) struct MemoryFormat {
    format: LogFormat,
}

impl MemoryFormat {
    fn render(
        &self,
        event: &HashMap<String, Value>,
        level: LogLevel,
        ts: &str,
        ansi: bool,
    ) -> String {
        match self.format {
            LogFormat::Text => render_human(event, level, ts, ansi),
            LogFormat::Json => render_json(event, level, ts),
        }
    }
}

impl<S, N> FormatEvent<S, N> for MemoryFormat
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
    N: for<'writer> FormatFields<'writer> + 'static,
{
    fn format_event(
        &self,
        _ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let ts = Utc::now().to_rfc3339_opts(SecondsFormat::Micros, true);
        let level = from_tracing_level(event.metadata().level());
        let ansi = writer.has_ansi_escapes();
        let request_id = correlation::current();

        let mut visitor = EventVisitor::default();
        event.record(&mut visitor);

        let line = if let Some(payload) = visitor.payload.as_deref() {
            let mut event: HashMap<String, Value> =
                serde_json::from_str(payload).unwrap_or_default();
            inject_request_id(&mut event, request_id.as_deref());
            self.render(&event, level, &ts, ansi)
        } else if visitor.op.is_some() {
            let mut event: HashMap<String, Value> = visitor.fields.iter().cloned().collect();
            inject_request_id(&mut event, request_id.as_deref());
            self.render(&event, level, &ts, ansi)
        } else {
            render_foreign(
                event.metadata().target(),
                &visitor.fields,
                request_id.as_deref(),
                level,
                &ts,
                ansi,
                self.format,
            )
        };

        #[cfg(test)]
        capture::record(&line);

        writeln!(writer, "{line}")
    }
}

/// Stamp the ambient correlation id on an event that names none.
///
/// Injection is additive: an event that already carries a `request_id` — the
/// HTTP access log, preflight — keeps it. The formatter is the one place that
/// knows the ambient id, so producers never thread it through their signatures
/// ([ADR-0080](../../../docs/adr/0080-one-request-identity.md)).
fn inject_request_id(event: &mut HashMap<String, Value>, request_id: Option<&str>) {
    let Some(request_id) = request_id else {
        return;
    };
    if !event.contains_key("request_id") {
        event.insert(
            "request_id".to_string(),
            Value::String(request_id.to_string()),
        );
    }
}

/// The `MakeWriter` behind the `fmt` layer: the `MEMORY_LOG_FILE` sink when
/// installed, otherwise stderr.
///
/// Resolved per write, not at install, so a sink installed after the subscriber
/// still takes effect — the same guarantee the old direct-write logger gave.
pub(crate) struct LogMakeWriter;

/// Where one formatted event is written. Errors are swallowed: logging must
/// never panic or take a caller down, and the line is flushed on drop so a file
/// sink is durable per line exactly as before.
pub(crate) enum SinkWriter {
    File(std::sync::MutexGuard<'static, File>),
    Stderr(io::Stderr),
}

impl<'a> MakeWriter<'a> for LogMakeWriter {
    type Writer = SinkWriter;

    fn make_writer(&'a self) -> Self::Writer {
        match LOG_FILE_SINK.get() {
            Some(sink) => {
                SinkWriter::File(sink.lock().unwrap_or_else(|poison| poison.into_inner()))
            }
            None => SinkWriter::Stderr(io::stderr()),
        }
    }
}

impl Write for SinkWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::File(file) => file.write(buf),
            Self::Stderr(stderr) => stderr.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::File(file) => file.flush(),
            Self::Stderr(stderr) => stderr.flush(),
        }
    }
}

impl Drop for SinkWriter {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

/// Whether colour is enabled, from the destination and the environment.
fn ansi_enabled_from_env() -> bool {
    let sink = LOG_FILE_SINK.get().is_some();
    let is_tty = io::stderr().is_terminal();
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
    let term = std::env::var("TERM").unwrap_or_default();
    let mode = ColorMode::parse(&std::env::var("MEMORY_LOG_COLOR").unwrap_or_default());
    use_ansi(sink, is_tty, no_color, &term, mode)
}

/// Install the process-wide `tracing` subscriber, once.
///
/// Idempotent: the first caller wins and later calls are no-ops, so both
/// binaries can call it explicitly and a library or test that logs without
/// doing so still gets a working pipeline. Errors from
/// `set_global_default` (a subscriber already set by something else) are
/// ignored — logging must never fail a caller.
pub fn install() {
    static INSTALLED: OnceLock<()> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        let format = LogFormat::parse(&std::env::var("MEMORY_LOG_FORMAT").unwrap_or_default());
        let targets = foreign_filter(&std::env::var("MEMORY_LOG_TARGETS").unwrap_or_default());
        let subscriber = tracing_subscriber::registry()
            .with(
                tracing_subscriber::fmt::layer()
                    .event_format(MemoryFormat { format })
                    .with_writer(LogMakeWriter)
                    .with_ansi(ansi_enabled_from_env())
                    .with_filter(OpFilter),
            )
            .with(targets);
        let _ = tracing::subscriber::set_global_default(subscriber);
    });
}

/// The third-party `Targets` policy: quiet by default, raisable per target
/// through `MEMORY_LOG_TARGETS` (a comma-separated `target=level` list), and
/// never able to drop this service's own events.
///
/// Kept separate from `RUST_LOG`: that variable selects this service's `op`
/// prefixes and must not silently start selecting dependency module paths. A
/// malformed target list is discarded rather than reinterpreting or dropping
/// the service's own events.
fn foreign_filter(configured: &str) -> Targets {
    configured
        .parse::<Targets>()
        .unwrap_or_default()
        .with_target(LOG_TARGET, tracing::Level::TRACE)
        .with_default(FOREIGN_DEFAULT_LEVEL)
}

/// The directives in force right now: the process's `RUST_LOG`, or a test's
/// level override when one is installed.
///
/// The environment is read once and cached; the test override is read per call
/// so `with_level` can raise or lower a subsystem for one test without a
/// restart. The override branch is compiled out of a production build.
fn current_directives() -> Directives {
    #[cfg(test)]
    if let Some(level) = capture::override_level() {
        return Directives::parse(&level);
    }
    static ENV: OnceLock<Directives> = OnceLock::new();
    ENV.get_or_init(|| {
        Directives::parse(&std::env::var(StdoutLogger::LEVEL_ENV).unwrap_or_default())
    })
    .clone()
}

/// Reads the `op` and `payload` fields off an event.
#[derive(Default)]
struct OpField {
    op: Option<String>,
    has_payload: bool,
}

impl Visit for OpField {
    fn record_str(&mut self, field: &Field, value: &str) {
        match field.name() {
            "op" => self.op = Some(value.to_string()),
            "payload" => self.has_payload = true,
            _ => {}
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        match field.name() {
            "op" => self.op = Some(format!("{value:?}")),
            "payload" => self.has_payload = true,
            _ => {}
        }
    }
}

/// Applies the `RUST_LOG` op-prefix rules to a native `tracing` event at the
/// subscriber.
///
/// Recorded map events carry a `payload` and were already filtered by whoever
/// emitted them — the per-instance logger (its own directives) or [`emit`]
/// (`RUST_LOG`). This filter governs only the events that reach `tracing`
/// directly, so `RUST_LOG` reaches a native producer without re-filtering, and
/// over-restricting, a map event. Foreign targets are left to [`foreign_filter`].
struct OpFilter;

impl<S: Subscriber> Filter<S> for OpFilter {
    fn enabled(&self, _metadata: &tracing::Metadata<'_>, _cx: &Context<'_, S>) -> bool {
        true
    }

    fn event_enabled(&self, event: &Event<'_>, _cx: &Context<'_, S>) -> bool {
        let metadata = event.metadata();
        // A module target inside this crate counts: a native producer that
        // forgets `target: LOG_TARGET` still gets `memory_mcp::…`, and its
        // events must not slip past the dial.
        if !metadata.target().starts_with(LOG_TARGET) {
            return true;
        }
        let mut field = OpField::default();
        event.record(&mut field);
        if field.has_payload {
            return true;
        }
        current_directives().is_event_enabled(
            from_tracing_level(metadata.level()),
            field.op.as_deref().unwrap_or(""),
        )
    }
}

/// Emit a recorded map event without constructing a logger.
///
/// Dynamic producers — a slice of fields, a bound map — cannot use `tracing`
/// field macros, so this is their facade. It is selected by the same
/// directives the subscriber's [`OpFilter`] uses, so a map event and a native
/// `tracing` event obey one rule and a deep module never has to build a logger
/// just to log one line.
pub fn emit(event: HashMap<String, Value>, level: LogLevel) {
    let event = sanitize_log_event(&event);
    let op = event.get("op").and_then(Value::as_str).unwrap_or("");
    // The subscriber would drop this too, but skipping the serialization here
    // keeps a filtered event free.
    if !current_directives().is_event_enabled(level, op) {
        return;
    }
    emit_traced(op, &event, level);
}

/// Record a failure a caller deliberately discarded, without changing its
/// control flow.
///
/// A best-effort write (a telemetry touch, a lease cleanup, a bookkeeping
/// marker) is still a fact worth seeing when it fails: the caller keeps its
/// best-effort semantics, but the outcome stops being invisible. The event
/// carries `op` and `error` like every other failure.
pub(crate) fn emit_best_effort_failure(op: &str, error: &dyn std::fmt::Display) {
    emit(
        HashMap::from([
            ("op".to_string(), Value::String(op.to_string())),
            ("error".to_string(), Value::String(error.to_string())),
        ]),
        LogLevel::Warn,
    );
}

/// Hand one recorded event to the `tracing` subscriber.
fn emit_traced(op: &str, event: &HashMap<String, Value>, level: LogLevel) {
    install();
    let payload = serde_json::to_string(event).unwrap_or_else(|_| "{}".to_string());
    // `op` travels as its own field as well as inside the payload: the
    // subscriber's `OpFilter` and a native `tracing` producer both read it
    // directly. `tracing::event!` embeds the level in the callsite, so it must
    // be a constant: one arm per level rather than a computed value.
    match level {
        LogLevel::Error => {
            tracing::event!(target: LOG_TARGET, tracing::Level::ERROR, op = op, payload = payload.as_str());
        }
        LogLevel::Warn => {
            tracing::event!(target: LOG_TARGET, tracing::Level::WARN, op = op, payload = payload.as_str());
        }
        LogLevel::Info => {
            tracing::event!(target: LOG_TARGET, tracing::Level::INFO, op = op, payload = payload.as_str());
        }
        LogLevel::Debug => {
            tracing::event!(target: LOG_TARGET, tracing::Level::DEBUG, op = op, payload = payload.as_str());
        }
        LogLevel::Trace => {
            tracing::event!(target: LOG_TARGET, tracing::Level::TRACE, op = op, payload = payload.as_str());
        }
    }
}

/// The operation name of the HTTP access log.
///
/// Named as a constant because it is the filter key: `RUST_LOG=http=error`
/// selects it, and a test asserting on the literal would otherwise be
/// asserting on a string no code emits.
pub const OP_HTTP_REQUEST: &str = "http.request";

/// Every operation name the HTTP runtime emits.
///
/// The inventory of what `RUST_LOG=http=…` is able to reach. An operation
/// name outside the `http` namespace reads as though the directive applies to
/// it and is not affected by it — the same dishonesty as a function named
/// `tracing_warn` that prints. Keeping the list next to the rule it encodes
/// means the check and the names cannot drift apart silently.
pub const HTTP_OPERATIONS: &[&str] = &[
    OP_HTTP_REQUEST,
    "http.admission.request_refused",
    "http.admission.subscription_refused",
    "http.scheduler.failed",
    "http.job.failed",
    "http.job.panicked",
    "http.job.not_run",
    "http.lease.claim_conflict",
    "http.lease.claim_failed",
    "http.lease.claim_terminal",
    "http.lease.provision_failed",
    "http.lease.release_failed",
    "http.runtime.activation_failed",
    "http.background_cleanup_secondary_failure",
    "http.runtime.binding_conflict",
    "http.runtime.recall_eviction",
    "http.auth.touch_failed",
    "http.auth.rejected",
    "http.readiness.changed",
    "http.serve_failed",
    "http.maintenance_failed",
    "http.quota.plan_load_failed",
    "http.quota.reserve_failed",
    "http.task.bind_failed",
    "http.task.requeue_failed",
    "http.task.reconcile_failed",
    "http.task.execution_failed",
    "http.task.delete_expired_failed",
    "http.app_session.bind_failed",
    "http.registry.missing_namespace_binding",
    "http.registry.orphan_namespace",
    "http.config.bind_unspecified",
    // Emitted from the runtime/bootstrap, runtime/storage and
    // embedding/backfill_scheduler sources. They were absent here while the
    // inventory scanner did not read those files, so the completeness test
    // passed on a list that did not cover them.
    "http.start",
    "http.embedding_policy_resolved",
    "http.entity_extractor_unavailable",
    "http.embedding.backfill_bind_failed",
    "http.embedding.backfill_completed",
    "http.embedding.backfill_declined",
    "http.embedding.backfill_disabled",
    "http.embedding.backfill_failed",
    "http.tenant_embedding_decision",
    "http.tenant_embedding_read_failed",
    "http.tenant_embedding_index_reconcile_skipped",
    "http.tenant_embedding_index_redefined",
    "http.tenant_embedding_index_reconcile_failed",
    "http.lifecycle.decay_failed",
    "http.lifecycle.archival_failed",
    "http.lifecycle.clock_restore_failed",
    "http.preflight.refused",
    "http.preflight.large_body",
    // Emitted by the allocator-attribution diagnostics: the startup-phase memory
    // marker in `runtime/bootstrap.rs`, and the glibc tunable line in the HTTP
    // binary. Both are one-shot startup events rather than per-request ones.
    "http.startup_memory",
    "http.glibc_tunables",
];

/// The closed registry of operation-name namespaces ([ADR-0081]).
///
/// The first dot-separated segment of every emitted `op` must be a member. A
/// new event picks an existing namespace; widening the list is a deliberate
/// edit to the filter-key vocabulary, which is why the test below scans the
/// source for names that the list cannot reach.
pub const OP_NAMESPACES: &[&str] = &[
    "assemble_context",
    "app_command",
    "cache",
    "config",
    "control",
    "db",
    "embedding",
    "explain",
    "extract",
    "fs_watch",
    "graph",
    "http",
    "ingest",
    "invalidate",
    "knowledge",
    "lifecycle",
    "main",
    "ner",
    "oidc",
    "open_app",
    "reembed",
    "resolve",
    "schema",
    "triple_extraction",
];

/// The namespace an operation name belongs to: its first dot-separated segment.
///
/// A bare name (`extract`) is its own namespace with an implicit default event,
/// so it is returned unchanged. Used by the registry lint below.
#[cfg(test)]
pub(crate) fn namespace_of(op: &str) -> &str {
    match op.split_once('.') {
        Some((namespace, _)) => namespace,
        None => op,
    }
}

/// Process-global file sink. When installed, all `StdoutLogger` instances
/// write to this file instead of stderr. Set once at startup via
/// [`install_log_file`]; never unset for the process lifetime.
static LOG_FILE_SINK: OnceLock<Mutex<File>> = OnceLock::new();

/// Installs a file-based log sink for the entire process.
///
/// Opens the file in append mode, creating it if it does not exist.
/// Parent directories are NOT created. Returns `Err` if the file cannot
/// be opened (missing directory, permission denied, etc.).
///
/// Calling this a second time returns `Err` with `ErrorKind::AlreadyExists`
/// (the first installation wins) without touching the filesystem.
pub fn install_log_file(path: &str) -> Result<(), io::Error> {
    // Check before opening so a second call never creates a stray file.
    if LOG_FILE_SINK.get().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "log file sink already installed",
        ));
    }
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    LOG_FILE_SINK.set(Mutex::new(file)).map_err(|_| {
        io::Error::new(
            io::ErrorKind::AlreadyExists,
            "log file sink already installed",
        )
    })
}

/// The path `MEMORY_LOG_FILE` names, or `None` when the variable is unset or
/// blank. A blank value means "unset", not "write to a file called nothing".
fn resolve_log_file_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Install the file sink named by `MEMORY_LOG_FILE`, if the variable is set.
///
/// Both entry points call this before anything logs, so the variable means the
/// same thing in the stdio and HTTP profiles. It used to be installed only by
/// the stdio runner, and an HTTP deployment that set it silently kept writing
/// to stderr. The fallback warning goes to stderr directly rather than through
/// the logger: the sink failed to install, so stderr is the only channel left,
/// and a `RUST_LOG` that filters warnings must not swallow the one diagnostic
/// that explains where the log *isn't* going.
pub fn install_log_file_from_env() {
    let Ok(raw) = std::env::var("MEMORY_LOG_FILE") else {
        return;
    };
    let Some(path) = resolve_log_file_path(&raw) else {
        return;
    };
    if let Err(err) = install_log_file(&path) {
        let mut event = HashMap::new();
        event.insert(
            "op".to_string(),
            serde_json::json!("main.log_file_open_failed"),
        );
        event.insert("path".to_string(), serde_json::json!(&path));
        event.insert("error".to_string(), serde_json::json!(err.to_string()));
        eprintln!(
            "{}",
            StdoutLogger::format_event_line(&event, LogLevel::Warn)
        );
    }
}

/// Logger that writes structured events to stderr (or to the file sink
/// installed via [`install_log_file`]).
#[derive(Clone)]
pub struct StdoutLogger {
    directives: Directives,
}

/// The `RUST_LOG` directive list: a default level plus per-`op`-prefix
/// overrides.
///
/// The single source of truth for what is enabled. The per-instance logger and
/// the subscriber's [`OpFilter`] both consult it, so a native `tracing` event
/// and a recorded map event cannot be filtered by different rules.
#[derive(Clone)]
struct Directives {
    default: LogLevel,
    overrides: Vec<(String, LogLevel)>,
}

impl Directives {
    /// Parse a comma-separated directive list: a bare level sets the default,
    /// and `prefix=level` sets it for events whose `op` starts with that prefix
    /// at a segment boundary. The most specific prefix wins.
    fn parse(configured: &str) -> Self {
        let mut directives = Self {
            default: LogLevel::parse(first_directive(configured)),
            overrides: Vec::new(),
        };
        // Every segment is examined, not every one after the first: a list may
        // lead with a directive (`oidc=debug,info`), and skipping the first
        // would silently drop the only rule in it.
        for directive in configured.split(',') {
            if let Some((prefix, level)) = directive.split_once('=') {
                let prefix = prefix.trim();
                if prefix.is_empty() {
                    continue;
                }
                // The same prefix twice is one directive written twice, so the
                // later replaces the earlier. Replacing rather than appending
                // means precedence cannot depend on written order.
                directives
                    .overrides
                    .retain(|(existing, _)| existing != prefix);
                directives
                    .overrides
                    .push((prefix.to_string(), LogLevel::parse(level)));
            }
        }
        directives
    }

    /// Whether an event with this `op` and level would be emitted.
    ///
    /// The most specific matching directive decides, so a broad one can be
    /// narrowed without repeating it. An event with no `op` uses the default
    /// level: it names no subsystem, so no subsystem rule can be about it.
    fn is_event_enabled(&self, level: LogLevel, op: &str) -> bool {
        let applicable = self
            .overrides
            .iter()
            .filter(|(prefix, _)| op == prefix || op.starts_with(&format!("{prefix}.")))
            .max_by_key(|(prefix, _)| prefix.len());
        let threshold = applicable.map_or(self.default, |(_, level)| *level);
        level >= threshold
    }

    fn is_enabled(&self, level: LogLevel) -> bool {
        level >= self.default
    }

    fn default_level(&self) -> LogLevel {
        self.default
    }
}

/// The default level from a directive list: the first segment that names a bare
/// level, ignoring `prefix=level` segments.
///
/// A list may lead with a directive rather than a level (`oidc=debug,info`),
/// and taking the whole string would parse it as an unknown level and fall
/// back to `info` by accident rather than by choice.
fn first_directive(configured: &str) -> &str {
    configured
        .split(',')
        .map(str::trim)
        .find(|directive| !directive.is_empty() && !directive.contains('='))
        .unwrap_or("")
}

impl StdoutLogger {
    /// The environment variable that sets how much this process reports.
    pub const LEVEL_ENV: &'static str = "RUST_LOG";

    /// Creates a logger at the level `RUST_LOG` names.
    ///
    /// Every binary builds its logger here, so the documented setting has one
    /// place it is read and no entry point can quietly bypass it. An unset or
    /// unparseable value leaves the logger at `info`: a deployment that cannot
    /// be diagnosed because it said nothing is worse than one that is slightly
    /// too chatty.
    ///
    /// The value is a comma-separated list of directives: a bare level sets the
    /// default, and `prefix=level` sets it for the events whose `op` starts
    /// with `prefix` at a segment boundary. The most specific prefix wins, so
    /// `oidc=error,oidc.callback_rejected=debug` quiets sign-ins except the
    /// one branch.
    #[must_use]
    pub fn from_env() -> Self {
        // A test override wins over the environment, so a test can observe an
        // event the deployment's level filters out without touching the
        // process environment. The `cfg!` keeps the override out of a
        // production build's behaviour: it is read, and only a test can set it.
        #[cfg(test)]
        if let Some(level) = capture::override_level() {
            return Self::from_directives(&level);
        }
        Self::from_env_with(|key| std::env::var(key).ok())
    }

    /// The deployment's `RUST_LOG` value as a string, for a caller that must
    /// pass it somewhere that takes a level *string* rather than a logger —
    /// `MemoryService::new`, whose `log_level` argument is a `String`.
    ///
    /// Reads the same variable `from_env` does, and takes the same test
    /// override first, so a test that installs `with_level` sees its own level
    /// here too without mutating the process environment. The fallback is
    /// `"info"`: an unset dial must still report, exactly as `from_env`
    /// defaults to `info`.
    #[must_use]
    pub fn directives_from_env() -> String {
        #[cfg(test)]
        if let Some(level) = capture::override_level() {
            return level;
        }
        std::env::var(Self::LEVEL_ENV).unwrap_or_else(|_| "info".to_string())
    }

    /// [`from_env`] with the environment read through `lookup`, so the
    /// behaviour can be exercised without mutating the process environment,
    /// which is global state the parallel test harness shares.
    ///
    /// A logger built this way is **bound** to `lookup`: it never consults the
    /// process-global level override.
    ///
    /// That distinction is not cosmetic. A test that supplies its own
    /// directives and then calls production code — which builds its logger
    /// from the environment — is asserting against production behaviour, and
    /// the level that code sees must be the one the test configured. Before
    /// this, `from_env_with` returned a logger whose `is_event_enabled` was
    /// still decided by `from_env`'s override check, so a parallel test in
    /// `with_level` could change this test's result: it failed roughly one run
    /// in eight, in a test that was correct.
    #[must_use]
    pub fn from_env_with<F>(lookup: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let configured = lookup(Self::LEVEL_ENV).unwrap_or_default();
        Self::from_directives(&configured)
    }

    /// Build a logger from a directive list. Alias of [`Self::new`], kept for
    /// the call sites that name the input for what it is.
    fn from_directives(configured: &str) -> Self {
        Self::new(configured)
    }

    /// Creates a logger from a level or a full `RUST_LOG`-style directive
    /// list.
    ///
    /// The value is the same comma-separated list `from_env` accepts: a bare
    /// level sets the default, `prefix=level` sets the level for the events
    /// whose `op` starts with that prefix at a segment boundary. Accepting the
    /// list here — rather than parsing only a bare level — is what lets a
    /// caller that already holds the deployment's `RUST_LOG` string (the stdio
    /// config, `MemoryService::build`, the HTTP runtime's service builders)
    /// hand it through unchanged; the rules used to die at this boundary.
    /// A bare level parses exactly as before.
    #[must_use]
    pub fn new(configured: &str) -> Self {
        Self {
            directives: Directives::parse(configured),
        }
    }

    /// The level this logger emits at and above, for events no directive names.
    #[must_use]
    pub fn level(&self) -> LogLevel {
        self.directives.default_level()
    }

    /// Whether an event with this `op` and level would be emitted.
    ///
    /// The most specific matching directive decides, so a broad one can be
    /// narrowed without repeating it. An event with no `op` uses the default
    /// level: it names no subsystem, so no subsystem rule can be about it.
    #[must_use]
    pub fn is_event_enabled(&self, level: LogLevel, op: &str) -> bool {
        self.directives.is_event_enabled(level, op)
    }

    /// Returns true if the provided `level` should be emitted given the
    /// currently configured minimum level.
    #[must_use]
    pub fn is_enabled(&self, level: LogLevel) -> bool {
        self.directives.is_enabled(level)
    }

    /// Logs an event if the level is enabled.
    ///
    /// The logger respects the configured minimum `level`. Messages with a
    /// severity lower than the configured level are dropped. `debug` and
    /// `trace` messages are emitted only when the logger is configured to
    /// `debug`/`trace` respectively (no global unconditional suppression).
    ///
    /// An event carrying an `op` is filtered by its own subsystem's level, so
    /// a directive can turn one subsystem up without turning up the hot paths
    /// that would drown it.
    pub fn log(&self, event: HashMap<String, Value>, level: LogLevel) {
        let event = sanitize_log_event(&event);
        let op = event.get("op").and_then(Value::as_str).unwrap_or("");
        if !self.is_event_enabled(level, op) {
            return;
        }
        emit_traced(op, &event, level);
    }

    /// Formats an event into a single human-readable line.
    #[must_use]
    pub fn format_event_line(event: &HashMap<String, Value>, level: LogLevel) -> String {
        let ts = Utc::now().to_rfc3339_opts(SecondsFormat::Micros, true);
        Self::format_event_line_with_ts(event, level, &ts)
    }

    /// Formats an event with a provided timestamp — a thin wrapper over
    /// [`render_human`], kept for callers and tests that inject a clock.
    pub(crate) fn format_event_line_with_ts(
        event: &HashMap<String, Value>,
        level: LogLevel,
        ts: &str,
    ) -> String {
        render_human(event, level, ts, false)
    }
}

/// Capture what the logger writes, for a test that has to observe a line
/// rather than an event.
///
/// The logger writes to stderr or to the process-wide file sink, neither of
/// which a test can read back. This records every rendered line in a buffer
/// while a capture is installed, with terminal color sequences removed so
/// assertions do not depend on whether the test runner has a TTY.
///
/// Each guard owns its buffer. An earlier version shared one and counted
/// holders, which made two tests running in parallel see each other's lines and
/// made a two-phase assertion in one test read the first phase twice. Here the
/// installed buffer is swapped per guard, so a test reads only what it caused —
/// at the cost of a test that captures twice needing to read the first
/// capture's lines before installing the second.
#[cfg(test)]
pub mod capture;

#[cfg(test)]
mod tests;
