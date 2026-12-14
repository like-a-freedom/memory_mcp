use super::{
    LogFormat, LogLevel,
    redaction::{sanitize_log_event, sanitize_log_value},
};
use serde_json::Value;
use std::collections::HashMap;

/// Render a foreign (`tracing`-originated) event in the same shape.
pub(super) fn render_foreign(
    target: &str,
    fields: &[(String, Value)],
    request_id: Option<&str>,
    level: LogLevel,
    ts: &str,
    ansi: bool,
    format: LogFormat,
) -> String {
    // rmcp logs outbound error values at WARN before the caller receives the
    // response. Those values may contain caller-supplied IDs, names, or source
    // metadata. The MCP response remains detailed; only dependency diagnostics
    // are redacted here. Application-level tool events retain the safe error
    // code and request correlation needed to investigate the failure.
    let sanitized_fields = fields
        .iter()
        .map(|(key, value)| (key.clone(), sanitize_log_value(key, value)))
        .collect::<Vec<_>>();
    let redacted_fields;
    let fields = if target.starts_with("rmcp::") {
        redacted_fields = vec![(
            "message".to_string(),
            Value::String("MCP diagnostic details redacted".to_string()),
        )];
        redacted_fields.as_slice()
    } else {
        sanitized_fields.as_slice()
    };

    let message = fields
        .iter()
        .find(|(key, _)| key == "message")
        .map(|(_, value)| value_to_string(value));

    match format {
        LogFormat::Text => {
            let level_text = level_field(level, ansi);
            let mut parts = Vec::with_capacity(fields.len() + 1);
            if let Some(message) = message {
                parts.push(message);
            }
            if let Some(request_id) = request_id {
                parts.push(key_token("req", &quote_if_needed(request_id), ansi));
            }
            for (key, value) in fields {
                if key == "message" {
                    continue;
                }
                parts.push(key_token(
                    key,
                    &quote_if_needed(&value_to_string(value)),
                    ansi,
                ));
            }
            let separator = if parts.is_empty() { "" } else { " " };
            format!("{ts} {level_text} {target}:{separator}{}", parts.join(" "))
        }
        LogFormat::Json => {
            let mut object = serde_json::Map::with_capacity(fields.len() + 3);
            object.insert("target".to_string(), Value::String(target.to_string()));
            if let Some(request_id) = request_id {
                object.insert(
                    "request_id".to_string(),
                    Value::String(request_id.to_string()),
                );
            }
            let mut mapped = serde_json::Map::with_capacity(fields.len());
            for (key, value) in fields {
                mapped.insert(key.clone(), value.clone());
            }
            object.insert("fields".to_string(), Value::Object(mapped));
            insert_meta(&mut object, level, ts);
            Value::Object(object).to_string()
        }
    }
}

/// The right-aligned, uppercased level, coloured when `ansi`.
fn level_field(level: LogLevel, ansi: bool) -> String {
    let text = format!("{:>5}", level.as_str().to_uppercase());
    if ansi {
        format!("{}{text}{ANSI_RESET}", level_ansi(level))
    } else {
        text
    }
}

/// Write `timestamp` and `level` last, so a payload or field set cannot
/// overwrite the metadata a collector relies on.
fn insert_meta(object: &mut serde_json::Map<String, Value>, level: LogLevel, ts: &str) {
    object.insert("timestamp".to_string(), Value::String(ts.to_string()));
    object.insert(
        "level".to_string(),
        Value::String(level.as_str().to_string()),
    );
}

/// Converts a JSON value to a string representation.
///
/// Objects are flattened to key=value pairs, arrays to comma-separated lists.
/// Long values are truncated to MAX_LEN characters.
///
/// Special handling for Rust artifacts:
/// - `Some(value)` → extracts inner value
/// - `None` → "null"
/// - `Ok(value)` → extracts inner value
/// - `Err(value)` → formats as "Err(error_msg)"
pub(super) fn value_to_string(value: &Value) -> String {
    const MAX_LEN: usize = 200;

    let s = match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
        Value::Array(arr) => {
            let elems: Vec<String> = arr.iter().map(value_to_string).collect();
            format!("[{}]", elems.join(","))
        }
        Value::Object(map) => {
            // Handle Rust Option/Result artifacts from serde
            if let Some(Value::String(inner)) = map.get("Some") {
                return inner.clone();
            }
            if let Some(inner) = map.get("Some") {
                return value_to_string(inner);
            }
            if map.contains_key("None") {
                return "null".to_string();
            }
            if let Some(Value::String(inner)) = map.get("Ok") {
                return inner.clone();
            }
            if let Some(inner) = map.get("Ok") {
                return value_to_string(inner);
            }
            if let Some(Value::String(err)) = map.get("Err") {
                return format!("Err({})", err);
            }
            if let Some(inner) = map.get("Err") {
                return format!("Err({})", value_to_string(inner));
            }

            let mut pairs = Vec::with_capacity(map.len());
            let mut keys: Vec<_> = map.keys().cloned().collect();
            keys.sort();
            for k in keys {
                if let Some(v) = map.get(&k) {
                    pairs.push(format!("{}={}", k, value_to_string(v)));
                }
            }
            format!("{{{}}}", pairs.join(","))
        }
    };

    if s.len() > MAX_LEN {
        let end = s
            .char_indices()
            .map(|(index, _)| index)
            .take_while(|&index| index <= MAX_LEN - 3)
            .last()
            .unwrap_or(0);
        format!("{}...", &s[..end])
    } else {
        s
    }
}

/// Quotes a string if it contains special characters.
fn quote_if_needed(s: &str) -> String {
    if s.contains(char::is_whitespace) || s.contains('=') || s.contains('"') {
        format!("\"{}\"", s.replace('"', "'"))
    } else {
        s.to_string()
    }
}

/// Render a `duration_ms` value for the line.
///
/// Whole numbers keep their integral form so an existing whole-millisecond line
/// reads the same as before; a fractional one keeps its fraction, which is the
/// only part that distinguishes a sub-millisecond stage from an unmeasured one.
fn render_duration(value: &Value) -> Option<String> {
    match value {
        Value::Number(number) => {
            if let Some(whole) = number.as_u64() {
                Some(whole.to_string())
            } else {
                number.as_f64().map(|fractional| format!("{fractional}"))
            }
        }
        _ => None,
    }
}

/// ANSI reset, used after every coloured span.
const ANSI_RESET: &str = "\u{1b}[0m";
/// Dim, for the timestamp and field keys: present but not competing with the
/// value it names.
const ANSI_DIM: &str = "\u{1b}[2m";

/// The SGR colour for a level. Deliberately minimal — colour marks severity,
/// it does not decorate.
fn level_ansi(level: LogLevel) -> &'static str {
    match level {
        LogLevel::Error => "\u{1b}[31m",
        LogLevel::Warn => "\u{1b}[33m",
        LogLevel::Info => "\u{1b}[32m",
        LogLevel::Debug => "\u{1b}[34m",
        LogLevel::Trace => "\u{1b}[90m",
    }
}

/// One `key=value` token, with the key dimmed when colour is on.
fn key_token(key: &str, value: &str, ansi: bool) -> String {
    if ansi {
        format!("{ANSI_DIM}{key}{ANSI_RESET}={value}")
    } else {
        format!("{key}={value}")
    }
}

/// Whether an object is a serialized `Option`/`Result` artifact rather than a
/// real nested object, in which case it is rendered as one value instead of
/// being flattened into `key.Some=…`.
fn is_option_or_result(map: &serde_json::Map<String, Value>) -> bool {
    ["Some", "None", "Ok", "Err"]
        .iter()
        .any(|key| map.contains_key(*key))
}

/// Flatten one field into tokens. Objects become dotted keys; leaves keep the
/// existing quoting/truncation rules.
fn flatten_value(prefix: &str, value: &Value, ansi: bool, out: &mut Vec<String>) {
    match value {
        Value::Object(map) if !is_option_or_result(map) => {
            if map.is_empty() {
                out.push(key_token(prefix, "{}", ansi));
                return;
            }
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for key in keys {
                if let Some(inner) = map.get(key) {
                    flatten_value(&format!("{prefix}.{key}"), inner, ansi, out);
                }
            }
        }
        _ => {
            let rendered = quote_if_needed(&value_to_string(value));
            out.push(key_token(prefix, &rendered, ansi));
        }
    }
}

/// Render one recorded event as a human-readable line.
///
/// Pure: the timestamp is passed in, so the exact line an operator reads is
/// assertable without a clock. Layout is `<ts> <LEVEL:>5  <tokens>` — a single
/// space separator and the level right-aligned in width five, so the columns
/// line up.
#[must_use]
pub(crate) fn render_human(
    event: &HashMap<String, Value>,
    level: LogLevel,
    ts: &str,
    ansi: bool,
) -> String {
    let sanitized = sanitize_log_event(event);
    let event = &sanitized;
    let level_text = level_field(level, ansi);

    let mut tokens = Vec::with_capacity(event.len());
    // An empty `op` is a native event that names no operation; it is not a
    // token. A map event always carries a non-empty one.
    if let Some(op) = event
        .get("op")
        .and_then(Value::as_str)
        .filter(|op| !op.is_empty())
    {
        tokens.push(key_token("op", op, ansi));
    }
    if let Some(request_id) = event.get("request_id").and_then(Value::as_str) {
        tokens.push(key_token("req", request_id, ansi));
    }
    if let Some(ms) = event.get("duration_ms").and_then(render_duration) {
        tokens.push(key_token("duration_ms", &ms, ansi));
    }
    const SPECIAL: [&str; 3] = ["op", "request_id", "duration_ms"];
    let mut keys: Vec<&String> = event
        .keys()
        .filter(|key| !SPECIAL.contains(&key.as_str()))
        .collect();
    keys.sort();
    for key in keys {
        if let Some(value) = event.get(key) {
            flatten_value(key, value, ansi, &mut tokens);
        }
    }

    let timestamp = if ansi {
        format!("{ANSI_DIM}{ts}{ANSI_RESET}")
    } else {
        ts.to_string()
    };
    format!("{timestamp} {level_text}  {}", tokens.join("  "))
}

/// Render one recorded event as a single NDJSON object.
///
/// Pure, like [`render_human`]. Metadata (`timestamp`, `level`) is folded in
/// beside the payload so a collector parses one line and has the whole event.
#[must_use]
pub(crate) fn render_json(event: &HashMap<String, Value>, level: LogLevel, ts: &str) -> String {
    let sanitized = sanitize_log_event(event);
    let event = &sanitized;
    let mut object = serde_json::Map::with_capacity(event.len() + 2);
    for (key, value) in event {
        object.insert(key.clone(), value.clone());
    }
    // Metadata is written last, so a payload key of the same name cannot
    // overwrite what a collector reads.
    insert_meta(&mut object, level, ts);
    Value::Object(object).to_string()
}
