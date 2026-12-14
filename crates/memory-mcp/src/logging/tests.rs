use super::*;
use serde_json::json;

/// Serialises every test that asserts on the override stack's absolute
/// contents against the `with_level` callers that push to that same stack.
/// It is the lock `with_level` holds, so an absolute-contents assertion
/// cannot read a sibling test's directive as though it were its own.
async fn override_lock() -> tokio::sync::MutexGuard<'static, ()> {
    capture::SERIAL.lock().await
}

/// An override must be removed by identity, not by position.
///
/// The guard used to `pop()` the top of the stack, which is only right when
/// pushes and drops are strictly nested. They are not under a parallel test
/// harness: two tests install concurrently and drop in the opposite order,
/// and the second drop then removes the *first* test's directive. The stack
/// is left holding the wrong level, and a test that installed its own
/// `http=error` reads `http=info` — a correct test failing about one run in
/// ninety, on the one signal the suite uses to prove the filter works.
///
/// Driven here in the order that breaks it: the outer override outlives the
/// inner one, so a positional pop removes the wrong entry and the outer
/// test is left seeing the inner one's level.
#[tokio::test]
async fn an_override_is_removed_by_identity_not_by_position() {
    let _held = override_lock().await;
    // Distinct directives per test: the stack is process-global and the
    // harness runs tests in parallel, so two tests sharing a value would
    // remove each other's entry and both would be wrong.
    let outer = capture::LevelOverride::install("probe.a=info");
    assert_eq!(capture::override_level().as_deref(), Some("probe.a=info"));

    // The inner guard is dropped first, while the outer is still in force.
    {
        let _inner = capture::LevelOverride::install("probe.a=error");
        assert_eq!(
            capture::override_level().as_deref(),
            Some("probe.a=error"),
            "the innermost override is the one in force"
        );
    }

    // A positional pop would have removed `probe.a=error` here and left
    // `probe.a=info` on the stack, which is right by luck. The failure is
    // the reverse order: an override outliving one nested inside it.
    drop(outer);
    assert_eq!(
        capture::override_level(),
        None,
        "both overrides must be gone; a pop() that removed the wrong entry \
             would leave one behind and every later test would read it"
    );
}

/// The order that actually broke: an override installed *outside* another
/// that is dropped last.
#[tokio::test]
async fn an_outer_override_outliving_an_inner_one_is_restored_correctly() {
    let _held = override_lock().await;
    let inner_first = capture::LevelOverride::install("probe.b=error");
    // Installed second, so a positional pop on its drop would take
    // `probe.b=error` and leave `probe.b=info` behind.
    let second = capture::LevelOverride::install("probe.b=info");
    assert_eq!(capture::override_level().as_deref(), Some("probe.b=info"));

    drop(inner_first);
    assert_eq!(
        capture::override_level().as_deref(),
        Some("probe.b=info"),
        "dropping an override that is not on top must not disturb the one \
             that is; a pop() removes the top regardless, which left the wrong \
             directive in force for whichever test ran next"
    );

    drop(second);
    assert_eq!(capture::override_level(), None);
}

#[test]
fn log_level_parse_recognizes_valid_levels() {
    assert_eq!(LogLevel::parse("trace"), LogLevel::Trace);
    assert_eq!(LogLevel::parse("DEBUG"), LogLevel::Debug);
    assert_eq!(LogLevel::parse("info"), LogLevel::Info);
    assert_eq!(LogLevel::parse("WARN"), LogLevel::Warn);
    assert_eq!(LogLevel::parse("warning"), LogLevel::Warn);
    assert_eq!(LogLevel::parse("error"), LogLevel::Error);
}

#[test]
fn log_level_parse_defaults_to_info() {
    assert_eq!(LogLevel::parse("unknown"), LogLevel::Info);
    assert_eq!(LogLevel::parse(""), LogLevel::Info);
}

#[test]
fn log_level_as_str() {
    assert_eq!(LogLevel::Trace.as_str(), "trace");
    assert_eq!(LogLevel::Debug.as_str(), "debug");
    assert_eq!(LogLevel::Info.as_str(), "info");
    assert_eq!(LogLevel::Warn.as_str(), "warn");
    assert_eq!(LogLevel::Error.as_str(), "error");
}

#[test]
fn format_simple_event_contains_keys() {
    let mut event = HashMap::new();
    event.insert("op".to_string(), json!("schema.migrations"));
    event.insert("stage".to_string(), json!("start"));
    event.insert("source".to_string(), json!("filesystem"));

    let line = StdoutLogger::format_event_line_with_ts(
        &event,
        LogLevel::Info,
        "2026-01-01T00:00:00.000+00:00",
    );

    assert!(
        line.starts_with("2026-01-01T00:00:00.000+00:00  INFO  "),
        "{line}"
    );
    assert!(!line.contains("req="), "no request id, no token: {line}");
    assert!(line.contains("op=schema.migrations"));
    assert!(line.contains("stage=start"));
    assert!(line.contains("source=[redacted]"));
}

#[test]
fn format_object_and_array_and_quoting() {
    let mut event = HashMap::new();
    event.insert("name".to_string(), json!("Dmitry Ivanov"));
    event.insert("list".to_string(), json!(["a", "b", "c"]));
    event.insert("args".to_string(), json!({"scope": "org", "query": "ARR"}));

    let line = StdoutLogger::format_event_line_with_ts(
        &event,
        LogLevel::Info,
        "2026-01-01T00:00:00+00:00",
    );

    assert!(line.contains("name=[redacted]"));
    assert!(line.contains("list=[a,b,c]"));
    assert!(line.contains("args.query=[redacted]"));
    assert!(line.contains("args.scope=org"));
}

#[test]
fn format_truncates_long_values() {
    let long = "x".repeat(300);
    let mut event = HashMap::new();
    event.insert("long".to_string(), json!(long));

    let line = StdoutLogger::format_event_line_with_ts(
        &event,
        LogLevel::Info,
        "2026-01-01T00:00:00+00:00",
    );

    assert!(line.contains("..."));

    if let Some(pos) = line.find("long=") {
        let rest = &line[pos + 5..];
        let value = rest.split_whitespace().next().unwrap_or("");
        assert_eq!(value.len(), 200);
    } else {
        panic!("missing long=");
    }
}

#[test]
fn value_to_string_truncates_multibyte_utf8_without_panic() {
    // 10 repetitions of a 31-char Cyrillic string = 310 bytes (each char is 2 bytes).
    // Byte index 197 is guaranteed to land mid-character.
    let long_cyrillic = "абвгдежзийклмнопрстуфхцчшщъыьэюя".repeat(10);
    assert!(long_cyrillic.len() > 200);
    let result = value_to_string(&json!(long_cyrillic));
    assert!(result.ends_with("..."));
    // Must not panic — the truncation uses floor_char_boundary
}

#[test]
fn format_event_line_uses_current_timestamp() {
    let event = HashMap::new();
    let line = StdoutLogger::format_event_line(&event, LogLevel::Info);
    assert!(line.contains(" INFO "), "{line}");
    assert!(!line.contains('['), "no brackets: {line}");
}

#[test]
fn format_with_request_id_and_duration() {
    let mut event = HashMap::new();
    event.insert("op".to_string(), json!("extract.done"));
    event.insert("request_id".to_string(), json!("req_0042"));
    event.insert("duration_ms".to_string(), json!(152u64));
    event.insert("entities".to_string(), json!(3u64));

    let line = StdoutLogger::format_event_line_with_ts(
        &event,
        LogLevel::Info,
        "2026-04-12T20:03:59.608616+00:00",
    );

    assert!(
        line.starts_with("2026-04-12T20:03:59.608616+00:00  INFO  "),
        "{line}"
    );
    assert!(line.contains("req=req_0042"));
    assert!(line.contains("op=extract.done"));
    assert!(line.contains("duration_ms=152"));
    assert!(line.contains("entities=3"));
    // request_id must not appear again in the key-value section
    let after_op = line.split("op=extract.done").nth(1).unwrap_or("");
    assert!(!after_op.contains("request_id="));
}

#[test]
fn format_without_request_id_omits_the_token() {
    let mut event = HashMap::new();
    event.insert("op".to_string(), json!("main.startup"));

    let line = StdoutLogger::format_event_line_with_ts(
        &event,
        LogLevel::Info,
        "2026-04-12T20:03:59.608616+00:00",
    );

    assert!(!line.contains("req="), "no placeholder token: {line}");
}

#[test]
fn is_enabled_respects_configured_level() {
    let info_logger = StdoutLogger::new("info");
    assert!(info_logger.is_enabled(LogLevel::Info));
    assert!(!info_logger.is_enabled(LogLevel::Debug));
    assert!(!info_logger.is_enabled(LogLevel::Trace));

    let debug_logger = StdoutLogger::new("debug");
    assert!(debug_logger.is_enabled(LogLevel::Debug));
    assert!(!debug_logger.is_enabled(LogLevel::Trace));
    assert!(debug_logger.is_enabled(LogLevel::Info));

    let trace_logger = StdoutLogger::new("trace");
    assert!(trace_logger.is_enabled(LogLevel::Trace));
    assert!(trace_logger.is_enabled(LogLevel::Debug));
    assert!(trace_logger.is_enabled(LogLevel::Info));
}

/// `StdoutLogger::new` must accept the same directive list the rest of the
/// deployment writes. It used to parse only a bare level: every caller that
/// passed a raw `RUST_LOG` value (the stdio config, `MemoryService::build`)
/// silently lost every `prefix=level` rule, so the documented subsystem
/// dial did nothing for service-internal events.
#[test]
fn new_parses_a_directive_list_not_just_a_bare_level() {
    let logger = StdoutLogger::new("info,embedding.backfill_started=warn");

    assert!(
        !logger.is_event_enabled(LogLevel::Info, "embedding.backfill_started"),
        "the named op must be held back at its directive level"
    );
    assert!(
        logger.is_event_enabled(LogLevel::Info, "embedding.backfill_progress"),
        "an op no directive names keeps the default level"
    );
    assert!(
        logger.is_event_enabled(LogLevel::Warn, "embedding.backfill_started"),
        "the directive raises the op to warn, it does not silence it"
    );
}

/// A blank or whitespace-only `MEMORY_LOG_FILE` means "unset", not "write
/// to a file called nothing" — the sink must not be installed for it, and
/// a real path must survive trimming.
#[test]
fn memory_log_file_path_is_normalized() {
    assert_eq!(resolve_log_file_path(""), None);
    assert_eq!(resolve_log_file_path("   "), None);
    assert_eq!(
        resolve_log_file_path("  /tmp/log.txt  "),
        Some("/tmp/log.txt".to_string())
    );
}

/// A bare level behaves byte-for-byte as before — this is the whole
/// existing call surface (`new("error")`, `new("info")`) and it must not
/// move an inch.
#[test]
fn new_with_a_bare_level_parses_exactly_as_before() {
    let error_logger = StdoutLogger::new("error");
    assert!(!error_logger.is_enabled(LogLevel::Warn));
    assert!(error_logger.is_enabled(LogLevel::Error));
    assert!(error_logger.is_event_enabled(LogLevel::Error, "any.op"));

    let info_logger = StdoutLogger::new("info");
    assert!(info_logger.is_enabled(LogLevel::Info));
    assert!(!info_logger.is_enabled(LogLevel::Debug));
}

#[test]
fn value_to_string_handles_option_some() {
    let some_value = json!({"Some": "hello"});
    assert_eq!(value_to_string(&some_value), "hello");

    // Nested SurrealDB-style Some with String wrapper
    let some_nested = json!({"Some": {"String": "world"}});
    // This extracts the inner object which is {String=world}
    assert_eq!(value_to_string(&some_nested), "{String=world}");
}

#[test]
fn value_to_string_handles_option_none() {
    let none_value = json!({"None": null});
    assert_eq!(value_to_string(&none_value), "null");
}

#[test]
fn value_to_string_handles_result_ok() {
    let ok_value = json!({"Ok": "success"});
    assert_eq!(value_to_string(&ok_value), "success");

    let ok_nested = json!({"Ok": {"value": 42}});
    assert_eq!(value_to_string(&ok_nested), "{value=42}");
}

#[test]
fn value_to_string_handles_result_err() {
    let err_value = json!({"Err": "not found"});
    assert_eq!(value_to_string(&err_value), "Err(not found)");

    let err_nested = json!({"Err": {"code": 404}});
    assert_eq!(value_to_string(&err_nested), "Err({code=404})");
}

/// `RUST_LOG` is the deployment's only dial for how much it says, and the
/// README documents it as taking effect. It used not to: the HTTP binary
/// built its logger from a literal `"info"`, so an operator who set
/// `RUST_LOG=error` to quiet a deployment was ignored, and one who set
/// `RUST_LOG=debug` to see more saw nothing extra. Reading the variable
/// here — once, in the constructor every binary goes through — is what
/// makes the documented setting real.
#[test]
fn the_configured_level_comes_from_the_environment() {
    let logger = StdoutLogger::from_env_with(|key| match key {
        "RUST_LOG" => Some("warn".to_string()),
        _ => None,
    });
    assert!(
        !logger.is_enabled(LogLevel::Info),
        "info must be below warn"
    );
    assert!(logger.is_enabled(LogLevel::Warn));
}

/// An unset or unreadable variable must not silence the process. A
/// deployment that cannot be diagnosed because its log level defaulted to
/// nothing is worse than one that is slightly too chatty.
#[test]
fn an_unset_level_falls_back_to_info() {
    for absent in [
        |_key: &str| None,
        |_key: &str| Some("nonsense".to_string()),
        |_key: &str| Some(String::new()),
    ] {
        let logger = StdoutLogger::from_env_with(absent);
        assert!(
            logger.is_enabled(LogLevel::Info),
            "a deployment with no usable RUST_LOG must still report info"
        );
    }
}

/// One level for the whole process means a subsystem that needs detail —
/// an identity provider callback, a cache — cannot be turned up without
/// turning up everything, including the hot paths. Turning those up to
/// diagnose one sign-in is how a deployment ends up logging at `trace` and
/// filling its disk.
///
/// The selector is the `op` prefix, which every event already carries
/// (`ner.artifact_refresh.failed`, `oidc.callback_rejected`), so nothing
/// has to be annotated to become filterable.
#[test]
fn a_subsystem_can_be_turned_up_without_turning_up_the_rest() {
    let logger = StdoutLogger::from_env_with(|key| match key {
        "RUST_LOG" => Some("info,oidc=debug,ner=warn".to_string()),
        _ => None,
    });

    assert!(
        logger.is_event_enabled(LogLevel::Debug, "oidc.callback_rejected"),
        "the named subsystem takes its own level"
    );
    assert!(
        !logger.is_event_enabled(LogLevel::Debug, "ner.extract.done"),
        "a subsystem named at a lower level must not inherit the global one"
    );
    assert!(
        logger.is_event_enabled(LogLevel::Info, "http.request"),
        "an unnamed subsystem keeps the global level"
    );
    assert!(
        !logger.is_event_enabled(LogLevel::Debug, "http.request"),
        "an unnamed subsystem must not inherit a named subsystem's level"
    );
}

#[test]
fn preflight_debug_directive_selects_only_preflight_operations() {
    let logger = StdoutLogger::from_env_with(|key| match key {
        "RUST_LOG" => Some("http.preflight=debug".to_string()),
        _ => None,
    });

    assert!(logger.is_event_enabled(LogLevel::Debug, "http.preflight.refused"));
    assert!(logger.is_event_enabled(LogLevel::Debug, "http.preflight.large_body"));
    assert!(!logger.is_event_enabled(LogLevel::Debug, "http.request"));
    assert!(logger.is_event_enabled(LogLevel::Info, "http.request"));
}

/// A subsystem name matches whole segments. `ner` selects `ner.extract` and
/// not a subsystem whose name merely starts the same way: a bare prefix
/// match would quietly capture events from a subsystem nobody named, and
/// the level meant for one would then apply to the other.
///
/// `nerdb` is given no directive of its own, so the only thing that can
/// let a `trace` event through is `ner` matching a name it does not own.
#[test]
fn a_subsystem_name_matches_whole_segments() {
    let logger = StdoutLogger::from_env_with(|key| match key {
        "RUST_LOG" => Some("error,ner=trace".to_string()),
        _ => None,
    });

    assert!(logger.is_event_enabled(LogLevel::Trace, "ner.extract.done"));
    assert!(
        !logger.is_event_enabled(LogLevel::Trace, "nerdb.query.run"),
        "`ner` must not select `nerdb`: the segments differ"
    );
}

/// The most specific rule wins, so a specific directive can override a
/// broad one: `oidc=error,oidc.callback=debug` is the difference between
/// silencing sign-ins and reading them.
#[test]
fn the_most_specific_rule_wins() {
    let logger = StdoutLogger::from_env_with(|key| match key {
        "RUST_LOG" => Some("error,oidc=error,oidc.callback_rejected=debug".to_string()),
        _ => None,
    });

    assert!(logger.is_event_enabled(LogLevel::Debug, "oidc.callback_rejected"));
    assert!(
        !logger.is_event_enabled(LogLevel::Info, "oidc.authorize"),
        "a sibling op must keep the broader rule"
    );
}

/// A malformed directive must not take the rest of the string down with it:
/// an operator who mistypes one segment still needs the others honoured.
#[test]
fn a_malformed_directive_does_not_disable_the_rest() {
    let logger = StdoutLogger::from_env_with(|key| match key {
        "RUST_LOG" => Some("info,=nonsense,oidc=debug,,=also-nonsense".to_string()),
        _ => None,
    });

    assert!(
        logger.is_event_enabled(LogLevel::Debug, "oidc.callback_rejected"),
        "a valid directive after a malformed one still applies"
    );
    assert!(logger.is_event_enabled(LogLevel::Info, "http.request"));
}

/// Sub-millisecond steps are the ones worth timing. The stages of an
/// identity callback — unseal, exchange, validate — are often under a
/// millisecond, and truncating each to `0ms` reports every one of them as
/// zero, which is indistinguishable from a stage that was never measured.
/// That is exactly the signal needed to tell a cache hit from a query.
#[test]
fn a_sub_millisecond_duration_is_still_reported() {
    let event = serde_json::json!({
        "op": "oidc.callback_stage",
        "stage": "unseal",
        "duration_ms": 0.42,
    });
    let event: std::collections::HashMap<String, Value> = event
        .as_object()
        .expect("object")
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    let line = StdoutLogger::format_event_line(&event, LogLevel::Debug);

    assert!(
        line.contains("duration_ms=0.42"),
        "a sub-millisecond step must not be reported as zero: {line}"
    );
}

/// A duration given as a whole number still renders as a whole number:
/// the sub-millisecond support must not add a decimal to every line.
#[test]
fn a_whole_duration_is_unchanged() {
    let mut event = std::collections::HashMap::new();
    event.insert("op".to_string(), Value::from("oidc.callback_stage"));
    event.insert("duration_ms".to_string(), Value::from(271u64));

    let line = StdoutLogger::format_event_line(&event, LogLevel::Info);

    assert!(line.contains("duration_ms=271"), "{line}");
}

/// Colour is for a human at a terminal and nothing else. `clig.dev`:
/// disable it when the destination is not a TTY, when `NO_COLOR` is set,
/// or when the terminal is dumb — and never write escape codes into a file.
///
/// `always` is the explicit override an operator uses when a wrapper hides
/// the TTY check, but it still cannot colour a file sink or defeat
/// `NO_COLOR`.
#[test]
fn ansi_is_on_only_for_a_colour_terminal() {
    use ColorMode::{Always, Auto, Never};

    // auto: on only for a real, colour-capable terminal.
    assert!(use_ansi(false, true, false, "xterm-256color", Auto));
    assert!(
        !use_ansi(false, false, false, "xterm-256color", Auto),
        "not a TTY"
    );
    assert!(
        !use_ansi(false, true, true, "xterm-256color", Auto),
        "NO_COLOR"
    );
    assert!(!use_ansi(false, true, false, "dumb", Auto), "TERM=dumb");
    assert!(
        !use_ansi(true, true, false, "xterm-256color", Auto),
        "file sink"
    );

    // always: overrides the TTY and TERM checks, but not NO_COLOR or a sink.
    assert!(use_ansi(false, false, false, "dumb", Always));
    assert!(
        !use_ansi(false, false, true, "dumb", Always),
        "NO_COLOR wins"
    );
    assert!(
        !use_ansi(true, true, false, "xterm-256color", Always),
        "sink wins"
    );

    // never: off everywhere.
    assert!(!use_ansi(false, true, false, "xterm-256color", Never));
}

fn event(pairs: &[(&str, Value)]) -> HashMap<String, Value> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), v.clone()))
        .collect()
}

/// The line an operator reads: unbracketed microsecond timestamp, a
/// right-aligned level, then `k=v` tokens with the operation first and the
/// correlation id next. Nested objects are flattened to dotted keys so a
/// payload does not hide behind `args={…}`.
#[test]
fn render_human_flattens_and_orders_fields() {
    let event = event(&[
        ("op", json!("ingest.done")),
        ("request_id", json!("req_0042")),
        ("duration_ms", json!(152u64)),
        ("args", json!({"source_id": "note-1"})),
        ("result", json!({"episode_id": "episode:x"})),
    ]);

    let line = render_human(&event, LogLevel::Info, "2026-10-06T12:34:56.789012Z", false);

    assert_eq!(
        line,
        "2026-10-06T12:34:56.789012Z  INFO  op=ingest.done  req=req_0042  \
             duration_ms=152  args.source_id=[redacted]  result.episode_id=[redacted]"
    );
}

/// The reference's spacing: one separator, level right-aligned in width
/// five, so a five-character level gets a single leading space and a
/// four-character one gets two. Alignment is what lets a column of levels
/// be scanned.
#[test]
fn render_human_aligns_every_level() {
    for (level, rendered) in [
        (LogLevel::Info, " INFO"),
        (LogLevel::Warn, " WARN"),
        (LogLevel::Debug, "DEBUG"),
        (LogLevel::Error, "ERROR"),
        (LogLevel::Trace, "TRACE"),
    ] {
        let line = render_human(
            &event(&[("op", json!("x"))]),
            level,
            "2026-10-06T12:34:56.789012Z",
            false,
        );
        assert!(
            line.contains(&format!("Z {rendered} ")),
            "{level:?} must be right-aligned in width five: {line}"
        );
    }
}

/// `req=-` was noise on every line that had no request: the field is simply
/// absent when there is no correlation id.
#[test]
fn render_human_omits_an_absent_request_id() {
    let line = render_human(
        &event(&[("op", json!("main.startup"))]),
        LogLevel::Info,
        "2026-10-06T12:34:56.789012Z",
        false,
    );
    assert!(!line.contains("req="), "no request id, no token: {line}");
}

/// Values keep the existing quoting/truncation/artifact rules, so nested
/// flattening does not change how a leaf is rendered.
#[test]
fn render_human_reuses_value_rendering() {
    let event = event(&[
        ("op", json!("resolve.done")),
        ("name", json!("Dmitry Ivanov")),
        ("list", json!(["a", "b", "c"])),
        ("args", json!({"nested": {"deep": true}})),
    ]);

    let line = render_human(&event, LogLevel::Info, "2026-10-06T12:34:56.789012Z", false);

    assert!(line.contains("name=[redacted]"), "{line}");
    assert!(line.contains("list=[a,b,c]"), "{line}");
    assert!(line.contains("args.nested.deep=true"), "{line}");
}

/// No ANSI when the caller says not to; escape codes only when told.
#[test]
fn render_human_only_colours_when_asked() {
    let event = event(&[("op", json!("x"))]);
    let plain = render_human(
        &event,
        LogLevel::Error,
        "2026-10-06T12:34:56.789012Z",
        false,
    );
    let coloured = render_human(&event, LogLevel::Error, "2026-10-06T12:34:56.789012Z", true);

    assert!(!plain.contains('\u{1b}'), "{plain}");
    assert!(coloured.contains('\u{1b}'), "{coloured}");
    assert!(coloured.contains("ERROR"), "{coloured}");
}

/// JSON mode is one object per line, machine-parseable, with the metadata
/// folded in beside the payload so a collector needs no second source.
/// Asserted by parsing, not string-comparison: key order is not a promise.
#[test]
fn render_json_is_one_object_per_event() {
    let event = event(&[
        ("op", json!("ingest.done")),
        ("request_id", json!("req_0042")),
        ("duration_ms", json!(152u64)),
        ("args", json!({"source_id": "note-1"})),
    ]);

    let line = render_json(&event, LogLevel::Info, "2026-10-06T12:34:56.789012Z");

    assert!(!line.contains('\n'), "one object per line: {line}");
    let parsed: Value = serde_json::from_str(&line).expect("valid NDJSON object");
    assert_eq!(parsed["timestamp"], "2026-10-06T12:34:56.789012Z");
    assert_eq!(parsed["level"], "info");
    assert_eq!(parsed["op"], "ingest.done");
    assert_eq!(parsed["request_id"], "req_0042");
    assert_eq!(parsed["duration_ms"], 152);
    assert_eq!(parsed["args"]["source_id"], "[redacted]");
}

#[test]
fn render_human_redacts_memory_content_queries_and_error_details() {
    let event = event(&[
        ("op", json!("assemble_context.failed")),
        ("query", json!("private query canary")),
        ("content", json!("private content canary")),
        ("error", json!("provider echoed private content canary")),
        ("error_code", json!("transient")),
    ]);

    let line = render_human(&event, LogLevel::Warn, "2026-10-06T12:34:56.789012Z", false);

    assert!(!line.contains("private query canary"), "{line}");
    assert!(!line.contains("private content canary"), "{line}");
    assert!(line.contains("error_code=transient"), "{line}");
    assert!(line.contains("query=[redacted]"), "{line}");
}

#[test]
fn render_json_redacts_nested_source_ids_and_caller_tags() {
    let event = event(&[(
        "details",
        json!({
            "source_id": "private-source-id-canary",
            "episode_id": "private-episode-id-canary",
            "canonical_name": "private-name-canary",
            "aliases": ["private-alias-canary"],
            "policy_tags": ["private-tag-canary"],
            "safe_count": 3,
        }),
    )]);

    let line = render_json(&event, LogLevel::Info, "2026-10-06T12:34:56.789012Z");
    let parsed: Value = serde_json::from_str(&line).expect("valid NDJSON object");

    assert!(!line.contains("private-source-id-canary"), "{line}");
    assert!(!line.contains("private-episode-id-canary"), "{line}");
    assert!(!line.contains("private-name-canary"), "{line}");
    assert!(!line.contains("private-alias-canary"), "{line}");
    assert!(!line.contains("private-tag-canary"), "{line}");
    assert_eq!(parsed["details"]["source_id"], "[redacted]");
    assert_eq!(parsed["details"]["safe_count"], 3);
}

/// `MEMORY_LOG_FORMAT=json` selects the machine format; anything else,
/// including a typo, stays human-readable.
#[test]
fn log_format_parse_selects_json() {
    assert_eq!(LogFormat::parse("json"), LogFormat::Json);
    assert_eq!(LogFormat::parse("  JSON "), LogFormat::Json);
    assert_eq!(LogFormat::parse("text"), LogFormat::Text);
    assert_eq!(LogFormat::parse(""), LogFormat::Text);
    assert_eq!(LogFormat::parse("yaml"), LogFormat::Text);
}

/// A buffer the formatter writes into, so a test can read the emitted line
/// without touching stderr or a file.
#[derive(Clone, Default)]
struct SharedBuf(std::sync::Arc<Mutex<Vec<u8>>>);

impl SharedBuf {
    fn contents(&self) -> String {
        String::from_utf8(self.0.lock().expect("buffer").clone()).expect("utf8")
    }
}

struct SharedBufGuard(std::sync::Arc<Mutex<Vec<u8>>>);

impl Write for SharedBufGuard {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("buffer").extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for SharedBuf {
    type Writer = SharedBufGuard;

    fn make_writer(&'a self) -> Self::Writer {
        SharedBufGuard(self.0.clone())
    }
}

fn subscriber_with(buffer: SharedBuf, format: LogFormat) -> impl Subscriber + Send + Sync {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .event_format(MemoryFormat { format })
                .with_writer(buffer)
                .with_ansi(false)
                .with_filter(OpFilter),
        )
        .with(foreign_filter(""))
}

/// Our events carry the serialised map in `payload`; the formatter flattens
/// it through the same renderer the pure tests assert on.
#[test]
fn format_event_renders_our_payload() {
    let buffer = SharedBuf::default();
    let subscriber = subscriber_with(buffer.clone(), LogFormat::Text);
    tracing::subscriber::with_default(subscriber, || {
        tracing::event!(
            target: LOG_TARGET,
            tracing::Level::INFO,
            payload = r#"{"op":"ingest.done","request_id":"req_1","args":{"source_id":"note-1"}}"#
        );
    });

    let line = buffer.contents();
    assert!(line.contains("op=ingest.done"), "{line}");
    assert!(line.contains("req=req_1"), "{line}");
    assert!(line.contains("args.source_id=[redacted]"), "{line}");
}

/// `MEMORY_LOG_FORMAT=json` yields one parseable object per event.
#[test]
fn format_event_renders_the_json_mode() {
    let buffer = SharedBuf::default();
    let subscriber = subscriber_with(buffer.clone(), LogFormat::Json);
    tracing::subscriber::with_default(subscriber, || {
        tracing::event!(
            target: LOG_TARGET,
            tracing::Level::INFO,
            payload = r#"{"op":"x"}"#
        );
    });

    let parsed: Value = serde_json::from_str(buffer.contents().trim()).expect("json");
    assert_eq!(parsed["op"], "x");
    assert_eq!(parsed["level"], "info");
}

/// A native event's fields keep their JSON types in the machine format, so
/// a collector reads `attempt` as a number rather than a string.
///
/// The level is set through `with_level` so the test is serialized against
/// the other level-sensitive tests: `OpFilter` reads the process-global
/// override, and an unrelated test's override must not drop this event.
#[tokio::test]
async fn a_native_event_keeps_value_types_in_json() {
    let buffer = SharedBuf::default();
    let subscriber = subscriber_with(buffer.clone(), LogFormat::Json);
    capture::with_level("info", || async {
        tracing::subscriber::with_default(subscriber, || {
            tracing::warn!(target: LOG_TARGET, op = "main.x", attempt = 3, ratio = 1.5, ok = true);
        });
    })
    .await;

    let parsed: Value = serde_json::from_str(buffer.contents().trim()).expect("json");
    assert_eq!(parsed["attempt"], 3);
    assert_eq!(parsed["ratio"], 1.5);
    assert_eq!(parsed["ok"], true);
}

/// A third-party event (no `payload` field) is rendered from its own
/// fields, not dropped to nothing.
#[test]
fn format_event_renders_a_foreign_event() {
    let buffer = SharedBuf::default();
    let subscriber = subscriber_with(buffer.clone(), LogFormat::Text);
    tracing::subscriber::with_default(subscriber, || {
        tracing::warn!(
            target: "surrealdb::kvs",
            count = 8,
            message = "memory content canary"
        );
    });

    let line = buffer.contents();
    assert!(line.contains("surrealdb::kvs:"), "{line}");
    assert!(!line.contains("memory content canary"), "{line}");
    assert!(line.contains("[redacted]"), "{line}");
    assert!(line.contains("count=8"), "{line}");
}

/// The ambient correlation id lands on an own event that names none.
#[tokio::test]
async fn an_own_event_without_a_request_id_gets_the_ambient_one() {
    let buffer = SharedBuf::default();
    let subscriber = subscriber_with(buffer.clone(), LogFormat::Text);
    crate::logging::correlation::scope("req_x", async move {
        tracing::subscriber::with_default(subscriber, || {
            tracing::event!(
                target: LOG_TARGET,
                tracing::Level::INFO,
                payload = r#"{"op":"ingest.done"}"#
            );
        });
    })
    .await;

    let line = buffer.contents();
    assert!(line.contains("req=req_x"), "{line}");
    assert!(line.contains("op=ingest.done"), "{line}");
}

/// An event that already carries a `request_id` keeps it.
#[tokio::test]
async fn an_explicit_request_id_is_not_overwritten() {
    let buffer = SharedBuf::default();
    let subscriber = subscriber_with(buffer.clone(), LogFormat::Text);
    crate::logging::correlation::scope("req_ambient", async move {
        tracing::subscriber::with_default(subscriber, || {
            tracing::event!(
                target: LOG_TARGET,
                tracing::Level::INFO,
                payload = r#"{"op":"ingest.done","request_id":"req_own"}"#
            );
        });
    })
    .await;

    let line = buffer.contents();
    assert!(line.contains("req=req_own"), "{line}");
    assert!(!line.contains("req_ambient"), "{line}");
}

/// A foreign event is stamped with the ambient id, not an active span.
#[tokio::test]
async fn a_foreign_event_carries_the_ambient_request_id() {
    let buffer = SharedBuf::default();
    let subscriber = subscriber_with(buffer.clone(), LogFormat::Text);
    crate::logging::correlation::scope("req_x", async move {
        tracing::subscriber::with_default(subscriber, || {
            tracing::warn!(target: "surrealdb::kvs", message = "level-0 slowdown");
        });
    })
    .await;

    let line = buffer.contents();
    assert!(line.contains("req=req_x"), "{line}");
    assert!(line.contains("surrealdb::kvs:"), "{line}");
}

/// The `Targets` policy keeps third-party noise below its default out while
/// letting its warnings through.
#[test]
fn foreign_events_below_the_policy_are_dropped() {
    let buffer = SharedBuf::default();
    let subscriber = subscriber_with(buffer.clone(), LogFormat::Text);
    tracing::subscriber::with_default(subscriber, || {
        tracing::info!(target: "noisy_dep", "should not appear");
        tracing::error!(target: "noisy_dep", "should appear");
    });

    let line = buffer.contents();
    assert!(!line.contains("should not appear"), "{line}");
    assert!(!line.contains("should appear"), "{line}");
    assert!(line.contains("ERROR noisy_dep: [redacted]"), "{line}");
}

/// A native `tracing` producer — a migrated module, or a span — is rendered
/// in the same shape as a recorded map event: its own fields, `op` first,
/// not the foreign `target: message` shape.
///
/// Serialized through `with_level` because `OpFilter` reads the
/// process-global override.
#[tokio::test]
async fn format_event_renders_a_native_op_event() {
    let buffer = SharedBuf::default();
    let subscriber = subscriber_with(buffer.clone(), LogFormat::Text);
    capture::with_level("info", || async {
        tracing::subscriber::with_default(subscriber, || {
            tracing::warn!(target: LOG_TARGET, op = "http.lease.claim_failed", attempt = 3);
        });
    })
    .await;

    let line = buffer.contents();
    assert!(line.contains("op=http.lease.claim_failed"), "{line}");
    assert!(line.contains("attempt=3"), "{line}");
    assert!(
        !line.contains("memory_mcp:"),
        "a native event must not fall through to the foreign shape: {line}"
    );
}

/// `RUST_LOG` selects a native event too: the subscriber's `OpFilter` applies
/// the same op-prefix rules the logger does, so a producer that emits
/// `tracing` directly cannot bypass the documented dial.
#[tokio::test]
async fn a_native_event_is_filtered_by_rust_log() {
    let buffer = SharedBuf::default();
    let subscriber = subscriber_with(buffer.clone(), LogFormat::Text);

    capture::with_level("error,http=info", || async {
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(target: LOG_TARGET, op = "http.lease.claim_failed");
            tracing::info!(target: LOG_TARGET, op = "embedding.backfill_started");
        });
    })
    .await;

    let line = buffer.contents();
    assert!(line.contains("http.lease.claim_failed"), "{line}");
    assert!(
        !line.contains("embedding.backfill_started"),
        "a native op outside the directive must be held at the default level: {line}"
    );
}

/// `RUST_LOG` is the one dial for a recorded map event too: the subscriber
/// drops a map event emitted through [`emit`] exactly as it drops a native
/// one, so no producer can force a level by choosing a logger.
#[tokio::test]
async fn emit_is_governed_by_rust_log() {
    let guard = capture::install();

    capture::with_level("error", || async {
        let mut event = HashMap::new();
        event.insert("op".to_string(), json!("cache.emit_governed"));
        emit(event, LogLevel::Warn);
    })
    .await;
    assert!(
        !guard
            .lines()
            .iter()
            .any(|line| line.contains("cache.emit_governed")),
        "RUST_LOG=error must silence a warn map event"
    );

    guard.clear();
    capture::with_level("info", || async {
        let mut event = HashMap::new();
        event.insert("op".to_string(), json!("cache.emit_governed"));
        emit(event, LogLevel::Warn);
    })
    .await;
    assert!(
        guard
            .lines()
            .iter()
            .any(|line| line.contains("cache.emit_governed")),
        "RUST_LOG=info must admit a warn map event"
    );
}

/// A recorded map event is filtered by the logger that emitted it, not
/// re-checked by the subscriber: `RUST_LOG` is the dial for the process
/// logger (`from_env`) and for `emit`, and a logger built at an explicit
/// level keeps that level. Otherwise `new("warn")` under `RUST_LOG=error`
/// would silently lose its own warnings, which is not the documented
/// semantics.
#[tokio::test]
async fn a_loggers_own_level_is_not_overridden_by_rust_log() {
    let guard = capture::install();
    // A distinct op per test: every live capture receives every rendered
    // line, so two tests sharing this literal would read each other's
    // emission through their overlapping guards. See `TEST_ONLY_OP`.
    capture::with_level("error", || async {
        let logger = StdoutLogger::new("warn");
        let mut event = HashMap::new();
        event.insert("op".to_string(), json!("cache.logger_level"));
        logger.log(event, LogLevel::Warn);
    })
    .await;

    assert!(
        guard
            .lines()
            .iter()
            .any(|line| line.contains("cache.logger_level")),
        "a warn-level logger's warn event must still be emitted under RUST_LOG=error"
    );
}

/// The one dial an operator has over foreign output: a `target=level` list
/// raises a noisy dependency without touching this service's events, and a
/// malformed list is ignored rather than taking the service's own events
/// down with it.
#[test]
fn foreign_filter_defaults_quiet_and_honours_overrides() {
    let default = foreign_filter("");
    assert!(default.would_enable(LOG_TARGET, &tracing::Level::TRACE));
    assert!(default.would_enable("surrealdb", &tracing::Level::WARN));
    assert!(
        !default.would_enable("surrealdb", &tracing::Level::INFO),
        "foreign info stays out by default"
    );

    let raised = foreign_filter("surrealdb=info");
    assert!(raised.would_enable("surrealdb", &tracing::Level::INFO));
    assert!(raised.would_enable(LOG_TARGET, &tracing::Level::TRACE));

    let malformed = foreign_filter("=not-a-target");
    assert!(malformed.would_enable(LOG_TARGET, &tracing::Level::TRACE));
    assert!(!malformed.would_enable("surrealdb", &tracing::Level::INFO));
}

/// The test capture observes the same line the formatter emits — the seam
/// the rest of the suite asserts through.
#[test]
fn format_event_records_for_capture() {
    let guard = capture::install();
    let buffer = SharedBuf::default();
    let subscriber = subscriber_with(buffer, LogFormat::Text);
    tracing::subscriber::with_default(subscriber, || {
        tracing::event!(
            target: LOG_TARGET,
            tracing::Level::INFO,
            payload = r#"{"op":"capture.probe"}"#
        );
    });

    assert!(
        guard
            .lines()
            .iter()
            .any(|line| line.contains("op=capture.probe")),
        "capture must see the emitted line"
    );
}

/// The shared best-effort-failure event carries `op` and `error` at `WARN`.
/// Every site that discards a `Result` relies on this shape.
#[tokio::test]
async fn a_best_effort_failure_names_its_operation_and_redacts_error_text() {
    let recorded = capture::with_level("warn", || async {
        let sink = capture::install();
        emit_best_effort_failure("db.migration_mark_failed", &"disk gone canary");
        sink.lines()
    })
    .await;
    assert!(
        recorded
            .iter()
            .any(|line| line.contains("op=db.migration_mark_failed")
                && line.contains("error=[redacted]")
                && line.contains("WARN")),
        "the shared helper must emit op and error at WARN: {recorded:?}"
    );
    assert!(
        recorded
            .iter()
            .all(|line| !line.contains("disk gone canary")),
        "raw error details must not escape through the shared helper: {recorded:?}"
    );
}

#[tokio::test]
async fn emit_redacts_values_before_a_tracing_subscriber_observes_them() {
    let buffer = SharedBuf::default();
    let event = HashMap::from([
        ("op".to_string(), json!("ingest.failed")),
        ("content".to_string(), json!("private content canary")),
        (
            "error".to_string(),
            json!("provider echoed private content canary"),
        ),
        ("error_code".to_string(), json!("transient")),
    ]);

    capture::with_level("info", || async {
        let subscriber = subscriber_with(buffer.clone(), LogFormat::Text);
        tracing::subscriber::with_default(subscriber, || emit(event, LogLevel::Warn));
    })
    .await;

    let line = buffer.contents();
    assert!(!line.contains("private content canary"), "{line}");
    assert!(line.contains("error_code=transient"), "{line}");
    assert!(line.contains("error=[redacted]"), "{line}");
}

/// The first segment of every emitted operation name must be a member of
/// [`OP_NAMESPACES`]; a name outside the registry is a filter key no
/// documented directive can select ([ADR-0081]).
///
/// This is a lint, not scenario coverage (AGENTS.md): it reads the source
/// through the idioms this codebase emits operations with — an `op` key
/// value, an `op:` struct field, a native `op =`, a `format!` template's
/// static prefix, and the first argument of the log helpers — rather than
/// parsing Rust. A producer that builds an `op` some other way is not
/// seen; the registry and ADR-0081 stay the contract.
#[test]
fn every_emitted_operation_names_a_registered_namespace() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut drift = Vec::new();
    for path in rust_sources(&root) {
        let source = std::fs::read_to_string(&path).expect("source reads");
        for op in op_literals(&source) {
            if !OP_NAMESPACES.contains(&namespace_of(&op)) {
                drift.push(format!("{}: {op}", path.display()));
            }
        }
    }
    drift.sort();
    drift.dedup();
    assert!(
        drift.is_empty(),
        "these operations name a namespace outside OP_NAMESPACES (ADR-0081): {drift:?}"
    );
}

#[test]
fn op_namespaces_are_lowercase_snake_case_and_unique() {
    let mut seen = std::collections::BTreeSet::new();
    for namespace in OP_NAMESPACES {
        let mut chars = namespace.chars();
        assert!(
            matches!(chars.next(), Some(c) if c.is_ascii_lowercase())
                && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
            "`{namespace}` is not lowercase snake_case"
        );
        assert!(seen.insert(*namespace), "`{namespace}` is registered twice");
    }
}

/// The idiom detector proves it recognises the shapes the codebase writes,
/// so the lint above is not passing by collecting nothing.
#[test]
fn an_operation_is_recognized_by_the_idioms_that_emit_it() {
    for (before, literal, expected) in [
        (
            "x.insert(\"op\".to_string(), json!(",
            "main.done",
            Some("main.done"),
        ),
        (
            "ctx.record(ToolEvent { op: ",
            "main.start",
            Some("main.start"),
        ),
        ("json!({\"op\": ", "main.event", Some("main.event")),
        (
            "tracing::warn!(target: LOG_TARGET, op = ",
            "main.native",
            Some("main.native"),
        ),
        (
            "log_event(",
            "extract.from_episode.start",
            Some("extract.from_episode.start"),
        ),
        (
            "x.insert(\"op\".to_string(), Value::String(format!(",
            "db.{op_name}.retry",
            Some("db"),
        ),
        ("let message = ", "not an operation", None),
    ] {
        assert_eq!(
            classify_op(before, literal),
            expected.map(str::to_string),
            "before: {before:?}, literal: {literal:?}"
        );
    }
}

/// Every operation name in one source file, found by the idioms above.
fn op_literals(source: &str) -> Vec<String> {
    let bytes = source.as_bytes();
    let mut ops = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'r'
            && let Some(end) = raw_string_end(bytes, i)
        {
            i = end;
            continue;
        }
        if bytes[i] != b'"' || is_char_literal(bytes, i) {
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut j = start;
        while j < bytes.len() {
            match bytes[j] {
                b'\\' => j += 2,
                b'"' => break,
                _ => j += 1,
            }
        }
        if j >= bytes.len() {
            break;
        }
        if let Some(op) = classify_op(&source[..i], &source[start..j]) {
            ops.push(op);
        }
        i = j + 1;
    }
    ops
}

/// The byte after a raw string beginning at `i`, if one begins there.
fn raw_string_end(bytes: &[u8], i: usize) -> Option<usize> {
    let mut j = i + 1;
    let mut hashes = 0;
    while j < bytes.len() && bytes[j] == b'#' {
        hashes += 1;
        j += 1;
    }
    if j >= bytes.len() || bytes[j] != b'"' {
        return None;
    }
    j += 1;
    while j < bytes.len() {
        if bytes[j] == b'"' {
            let mut k = j + 1;
            let mut seen = 0;
            while seen < hashes && k < bytes.len() && bytes[k] == b'#' {
                seen += 1;
                k += 1;
            }
            if seen == hashes {
                return Some(k);
            }
        }
        j += 1;
    }
    Some(bytes.len())
}

/// `'"'` — the double-quote character literal — is not the start of a string.
fn is_char_literal(bytes: &[u8], i: usize) -> bool {
    i > 0 && i + 1 < bytes.len() && bytes[i - 1] == b'\'' && bytes[i + 1] == b'\''
}

/// The operation a string literal names, by the code that precedes it, or
/// `None` when the literal is not an operation.
fn classify_op(before: &str, literal: &str) -> Option<String> {
    let compact: String = before.chars().filter(|c| !c.is_whitespace()).collect();
    // The last 200 characters — sliced on a char boundary, since the source
    // is UTF-8 and a fixed byte cut can split a multi-byte character.
    let start = compact
        .char_indices()
        .rev()
        .nth(199)
        .map(|(i, _)| i)
        .unwrap_or(0);
    let window = &compact[start..];

    for call in [
        "log_event(",
        "log_claim_event(",
        "log_op(",
        "WarningEvent::new(",
        "RequestWarning::new(",
        // Wrappers introduced with the coverage work: a literal first
        // argument is an operation name here too, and the runbook promises
        // every emitted `op` is checked.
        "emit_best_effort_failure(",
        "log_failure(",
    ] {
        if window.ends_with(call) {
            return Some(literal.to_string());
        }
    }

    if let Some(without_format) = window.strip_suffix("format!(") {
        if !is_op_position(without_format) {
            return None;
        }
        let static_prefix = literal.split('{').next().unwrap_or("");
        let static_prefix = static_prefix.trim_end_matches('.');
        return (!static_prefix.is_empty()).then(|| static_prefix.to_string());
    }

    is_op_position(window).then(|| literal.to_string())
}

/// Whether the text immediately before a literal is an `op` position: an
/// `op` key whose value is only wrappers away from the literal.
fn is_op_position(text: &str) -> bool {
    for marker in ["\"op\".to_string(),", "\"op\".into(),", "\"op\":"] {
        if let Some(idx) = text.rfind(marker)
            && is_wrapper_chain(&text[idx + marker.len()..])
        {
            return true;
        }
    }
    for marker in ["op:", "op="] {
        if let Some(idx) = text.rfind(marker)
            && !text[..idx]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
            && is_wrapper_chain(&text[idx + marker.len()..])
        {
            return true;
        }
    }
    false
}

/// Whether the text between an `op` key and the literal is only value
/// wrappers, so `json!("x")` reads as an op and `json!(count)` does not.
fn is_wrapper_chain(mut tail: &str) -> bool {
    const WRAPPERS: [&str; 6] = [
        "serde_json::Value::String(",
        "serde_json::json!(",
        "Value::String(",
        "String::from(",
        "format!(",
        "json!(",
    ];
    loop {
        match WRAPPERS.iter().find_map(|w| tail.strip_prefix(w)) {
            Some(rest) => tail = rest,
            None => return tail.is_empty(),
        }
    }
}

/// Every `*.rs` under `root`, recursively.
fn rust_sources(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    out
}
