use std::sync::{Arc, Mutex, OnceLock};

/// One test's captured lines, shared between the guard that owns it and
/// the logger that writes into it.
type Buffer = Arc<Mutex<Vec<String>>>;

/// Every buffer currently capturing.
///
/// A list, not one slot: the harness runs tests in parallel, and a single
/// slot meant a test that installed a capture while another was running
/// silently stole its output — the other asserted on an empty buffer and
/// failed for a reason that had nothing to do with its own code. Every live
/// capture receives every line, so a parallel test cannot take another's
/// output away. A test asserts only on what it can attribute to itself,
/// which is what `clear` is for between phases of one test.
static ACTIVE: OnceLock<Mutex<Vec<Buffer>>> = OnceLock::new();

/// Ends the capture when dropped.
pub struct CaptureGuard {
    lines: Buffer,
}

impl CaptureGuard {
    /// The lines written since this guard was installed.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        self.lines.lock().map_or_default(|lines| lines.clone())
    }

    /// Forget the lines written so far, keeping the capture installed.
    ///
    /// For a test that checks two phases of one event: the second phase
    /// must not read the first one's lines.
    pub fn clear(&self) {
        self.lines
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clear();
    }
}

impl Drop for CaptureGuard {
    fn drop(&mut self) {
        let id = Arc::as_ptr(&self.lines);
        if let Some(slot) = ACTIVE.get()
            && let Ok(mut active) = slot.lock()
        {
            active.retain(|buffer| Arc::as_ptr(buffer) != id);
        }
    }
}

/// Starts capturing log output into a buffer of its own.
pub fn install() -> CaptureGuard {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let slot = ACTIVE.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut active) = slot.lock() {
        active.push(lines.clone());
    }
    CaptureGuard { lines }
}

/// Record a rendered line into every buffer currently capturing.
pub(crate) fn record(line: &str) {
    let Some(slot) = ACTIVE.get() else { return };
    let Ok(active) = slot.lock() else { return };
    let line = strip_ansi_csi(line);
    for buffer in active.iter() {
        if let Ok(mut lines) = buffer.lock() {
            lines.push(line.clone());
        }
    }
}

fn strip_ansi_csi(line: &str) -> String {
    let mut plain = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for sequence_byte in chars.by_ref() {
                if ('@'..='~').contains(&sequence_byte) {
                    break;
                }
            }
        } else {
            plain.push(character);
        }
    }
    plain
}

#[test]
fn captured_lines_ignore_terminal_color_sequences() {
    let capture = install();
    record("\u{1b}[2mINFO\u{1b}[0m  op=example\u{1b}[0m");

    assert_eq!(capture.lines(), ["INFO  op=example"]);
}

/// Run `body` with a level override in effect, then restore.
///
/// The logger reads `RUST_LOG` per call rather than caching it, so this is
/// what lets a test observe an event that the default level filters out
/// without mutating the process environment — which is global state the
/// parallel test harness shares, and which other tests read.
///
/// Overrides are a stack, not a single slot. A single slot meant one test's
/// `with_level` overwrote another's, and the test that lost it saw the
/// deployment's level instead of its own — which is how a lease-scheduler
/// test asserting on its own log line failed intermittently while passing
/// on its own. Last override wins, and it is restored on the way out
/// including on unwind.
///
/// The whole region is then held under [`SERIAL`]: `override_level` reads
/// the *top* of that stack, so two tests installing concurrently each read
/// the other's directive. A test asserting "quiet at error" found its own
/// events emitted because a sibling's `http=debug` sat on top and reset the
/// default to `info`. One lock makes the override unambiguous for the
/// duration.
pub async fn with_level<F, Fut, T>(level: &str, body: F) -> T
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = T>,
{
    let _serialized = SERIAL.lock().await;
    let _guard = LevelOverride::install(level);
    body().await
}

/// One region at a time for every `with_level` caller. See `with_level`.
pub(crate) static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Restores the previous override when dropped, including on unwind.
///
/// The guard remembers *what it pushed* and removes that entry, rather than
/// popping the top of the stack. Popping the top is only correct when
/// pushes and drops are strictly nested, and under a parallel test
/// harness they are not: two tests can install concurrently and drop in the
/// opposite order, and the second drop then removes the first test's level.
/// The stack is left holding the wrong directive, and a test that passed its
/// own `http=error` sees `http=info` instead — which is how a correct test
/// failed about one run in ninety.
///
/// Removing by value rather than by position also means an override that
/// was never pushed (a poisoned lock, a failed install) cannot remove
/// someone else's.
pub(crate) struct LevelOverride {
    slot: &'static Mutex<Vec<String>>,
    level: String,
    pushed: bool,
}

impl LevelOverride {
    pub(crate) fn install(level: &str) -> Self {
        let slot = OVERRIDE_LEVEL.get_or_init(|| Mutex::new(Vec::new()));
        let pushed = slot
            .lock()
            .map(|mut current| {
                current.push(level.to_string());
            })
            .is_ok();
        LevelOverride {
            slot,
            level: level.to_string(),
            pushed,
        }
    }
}

impl Drop for LevelOverride {
    fn drop(&mut self) {
        if !self.pushed {
            return;
        }
        if let Ok(mut current) = self.slot.lock()
            && let Some(position) = current.iter().rposition(|held| *held == self.level)
        {
            current.remove(position);
        }
    }
}

/// The level a test has in force, if any, taking precedence over
/// `RUST_LOG`.
pub(crate) fn override_level() -> Option<String> {
    OVERRIDE_LEVEL
        .get()
        .and_then(|slot| slot.lock().ok().and_then(|stack| stack.last().cloned()))
}

/// A stack, not a single slot: overrides nest, and the innermost one is
/// the level in force. See `with_level`.
static OVERRIDE_LEVEL: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
