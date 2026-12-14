use super::AdminApiError;

// ─── Idempotency ids ──────────────────────────────────────

/// An idempotency operation id: a lowercase RFC 4122 v4 UUID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationId(String);

impl OperationId {
    /// Validate a canonical lowercase v4 UUID.
    pub fn parse(raw: &str) -> Option<Self> {
        let bytes = raw.as_bytes();
        if bytes.len() != 36 {
            return None;
        }
        for (index, byte) in bytes.iter().enumerate() {
            if matches!(index, 8 | 13 | 18 | 23) {
                if *byte != b'-' {
                    return None;
                }
            } else if !byte.is_ascii_digit() && !matches!(byte, b'a'..=b'f') {
                return None;
            }
        }
        if bytes[14] != b'4' || !matches!(bytes[19], b'8' | b'9' | b'a' | b'b') {
            return None;
        }
        Some(Self(raw.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

// ─── Browser host primitives ──────────────────────────────
//
// The four functions below are the only place this crate calls into the browser
// directly. They used to go through `dioxus::document::eval`, which the web
// renderer implements with `new Function`. The shipped CSP allows WebAssembly
// compilation only, so all four were blocked, and a blocked call is a
// WebAssembly trap rather than a recoverable error: it aborted the scheduler
// tick that raised it, which is why every interactive flow died silently.
//
// Calling the platform APIs directly removes the dynamic code entirely.
// `gloo-timers`, `js-sys`, `wasm-bindgen-futures` and `web-sys` are already
// compiled into this crate's WebAssembly through `dioxus-web` and `gloo-net`,
// so naming them adds no crate to the lock file and no byte to the bundle.
//
// One trap is worth naming because it is invisible at compile time: the standard
// library's clock has no `wasm32-unknown-unknown` implementation, so
// `std::time::SystemTime::now()` compiles and then panics with "time not
// implemented on this platform" the first time it runs. Nothing in this crate
// may use `std::time`, `std::thread`, `std::fs` or `std::net` for the same
// reason; the browser APIs are the only available source.

/// Generate one operation id for a single deliberate user action.
///
/// Call this once per action the operator takes and reuse the value for every
/// manual retry of that action: a fresh id per retry would defeat the backend
/// idempotency record.
///
/// The 16 bytes come from the window's `crypto.getRandomValues`, a
/// secure-context API this deployment always provides (TLS is required, and
/// loopback counts as secure). There is deliberately no `Math.random` fallback.
pub fn fresh_operation_id() -> Result<OperationId, AdminApiError> {
    let window = web_sys::window().ok_or_else(AdminApiError::no_crypto)?;
    let crypto = window.crypto().map_err(|_| AdminApiError::no_crypto())?;
    let mut bytes = [0u8; 16];
    crypto
        .get_random_values_with_u8_array(&mut bytes)
        .map_err(|_| AdminApiError::no_crypto())?;
    OperationId::parse(&format_v4(bytes)).ok_or_else(AdminApiError::no_crypto)
}

/// Render 16 random bytes as a canonical lowercase v4 UUID.
///
/// The version and variant bits are set here rather than trusted from the
/// source, so the result always satisfies [`OperationId::parse`].
fn format_v4(mut bytes: [u8; 16]) -> String {
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// Yield to the browser event loop for `millis`.
///
/// Infallible by design: `setTimeout` is part of the environment, so a polling
/// loop no longer needs a "no event loop" escape hatch that cannot fire.
pub async fn sleep_ms(millis: u32) {
    gloo_timers::future::TimeoutFuture::new(millis).await;
}

/// Copy a value to the clipboard through the browser, without persisting it.
///
/// The value goes straight to `navigator.clipboard.writeText`: it is never
/// interpolated into executable source, and nothing is written to
/// `localStorage`, `sessionStorage` or `IndexedDB` on the way.
///
/// `navigator.clipboard` exists only in a secure context, which is checked
/// first. Without that check an insecure origin would trap the task instead of
/// reporting an unavailable clipboard.
pub async fn copy_to_clipboard(value: &str) -> Result<(), AdminApiError> {
    let window = web_sys::window().ok_or_else(AdminApiError::clipboard_unavailable)?;
    if !window.is_secure_context() {
        return Err(AdminApiError::clipboard_unavailable());
    }
    let promise = window.navigator().clipboard().write_text(value);
    wasm_bindgen_futures::JsFuture::from(promise)
        .await
        .map(|_| ())
        .map_err(|_| AdminApiError::clipboard_unavailable())
}

/// Current wall clock in milliseconds since the Unix epoch.
///
/// Read from the browser's `Date.now()`. The standard library's clock is not
/// implemented on `wasm32-unknown-unknown` — `SystemTime::now()` panics there —
/// so the browser is the only source of wall clock this crate has.
///
/// `Date.now()` is an integer-valued `f64` milliseconds since the epoch. A
/// non-finite reading, or one outside the representable range, is reported as
/// unknown rather than truncated into a wrong instant, and callers then fall
/// back to the server-reported status.
///
/// This is display only: it labels key expiry and never influences an
/// authorization decision.
pub fn browser_now_millis() -> Option<i64> {
    millis_to_i64(js_sys::Date::now())
}

/// Accept a browser millisecond reading only when it names a real instant.
fn millis_to_i64(millis: f64) -> Option<i64> {
    if !millis.is_finite() || millis < 0.0 || millis > i64::MAX as f64 {
        return None;
    }
    Some(millis as i64)
}
