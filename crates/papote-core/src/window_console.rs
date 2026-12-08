//! The console of the person's Papote desktop window, kept in memory for
//! `papote.window_console` ([`crate::window_console_tool`]).
//!
//! The shell reports its console errors, warnings, uncaught exceptions and unhandled promise
//! rejections over `windowConsole.report`, in batches; the server feeds them here. Nothing is
//! written to disk or to the log. The store is keyed by the id of a page load (`window`, made
//! once per load by the shell), so a reload starts a new window and the entries from just
//! before it stay readable:
//!
//! - each window keeps its last [`MAX_ENTRIES`] entries (the oldest are dropped and counted);
//! - at most [`MAX_WINDOWS`] windows are kept, the one reported least recently goes first;
//! - text and stack are cut ([`MAX_TEXT_CHARS`], [`MAX_STACK_LINES`], [`MAX_STACK_CHARS`]) and
//!   secrets are redacted again here ([`redact`]), whatever the shell did before sending.

use crate::secret_text::HexRuns;
use crate::time::{Clock, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};
use ts_rs::TS;

/// Entries one window keeps.
pub const MAX_ENTRIES: usize = 200;
/// Windows (page loads) kept at once.
pub const MAX_WINDOWS: usize = 3;
/// Characters of a window id kept; the server refuses a longer one (`windowConsole.report`).
pub const MAX_WINDOW_ID: usize = 64;
/// Characters of an entry's text kept.
pub const MAX_TEXT_CHARS: usize = 4000;
/// Lines of an entry's stack kept.
pub const MAX_STACK_LINES: usize = 8;
/// Characters of an entry's stack kept.
pub const MAX_STACK_CHARS: usize = 2000;
/// Characters of a text or a stack read before it is redacted and cut: generous, so a secret
/// that straddles the cut is still whole when the rules run, and bounded, so a page logging
/// megabytes costs no more than this.
const READ_CHARS: usize = 2 * MAX_TEXT_CHARS;
/// What a secret is replaced by.
pub use crate::secret_text::REDACTED;

/// How serious an entry is: `error` is `console.error`, an uncaught error or an unhandled
/// rejection; `warn` is `console.warn`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ConsoleLevel {
    /// An error.
    Error,
    /// A warning.
    Warn,
}

impl ConsoleLevel {
    /// The word the wire and the tool's output use.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
        }
    }
}

/// Where an entry came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ConsoleSource {
    /// A call of `console.error` or `console.warn`.
    Console,
    /// An uncaught error (`window.onerror`).
    Error,
    /// An unhandled promise rejection.
    Unhandledrejection,
}

impl ConsoleSource {
    /// The word the wire and the tool's output use.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Console => "console",
            Self::Error => "error",
            Self::Unhandledrejection => "unhandledrejection",
        }
    }
}

/// One console entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleEntry {
    /// When the window logged it.
    pub time: Timestamp,
    /// How serious.
    pub level: ConsoleLevel,
    /// Where it came from.
    pub source: ConsoleSource,
    /// The message.
    pub text: String,
    /// The stack, a few lines.
    pub stack: Option<String>,
}

/// One page load of the window and what it reported, as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowLog {
    /// The id the shell made for this page load.
    pub id: String,
    /// When its first report arrived.
    pub first_seen: Timestamp,
    /// When its latest report arrived.
    pub last_report: Timestamp,
    /// How many entries were dropped for the limit of [`MAX_ENTRIES`].
    pub dropped: u64,
    /// The entries kept, oldest first.
    pub entries: Vec<ConsoleEntry>,
}

struct Window {
    id: String,
    first_seen: Timestamp,
    last_report: Timestamp,
    dropped: u64,
    entries: VecDeque<ConsoleEntry>,
}

/// The windows' consoles, in memory. One is shared by the server (which feeds it) and the
/// engine (whose tool reads it).
pub struct WindowConsole {
    clock: Arc<dyn Clock>,
    windows: Mutex<Vec<Window>>,
}

impl WindowConsole {
    /// An empty store; `clock` dates the reports.
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            windows: Mutex::new(Vec::new()),
        }
    }

    /// Keeps `entries` for window `window`, after cutting and redacting each. A window not seen
    /// before is added, the least recently reported one leaving when [`MAX_WINDOWS`] are kept.
    /// Only the batch's last [`MAX_ENTRIES`] are read (the others count as dropped), and the
    /// id is cut to [`MAX_WINDOW_ID`]: the work is bounded whatever the caller sends.
    pub fn report(&self, window: &str, entries: Vec<ConsoleEntry>) {
        let now = self.clock.now();
        let window = cut_chars(window, MAX_WINDOW_ID);
        let skipped = entries.len().saturating_sub(MAX_ENTRIES);
        let entries: Vec<ConsoleEntry> = entries.into_iter().skip(skipped).map(sanitized).collect();
        let mut windows = self.windows.lock().unwrap_or_else(PoisonError::into_inner);
        let at = match windows.iter().position(|w| w.id == window) {
            Some(at) => at,
            None => {
                if windows.len() >= MAX_WINDOWS
                    && let Some(oldest) = windows
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, w)| w.last_report)
                        .map(|(i, _)| i)
                {
                    windows.remove(oldest);
                }
                windows.push(Window {
                    id: window,
                    first_seen: now,
                    last_report: now,
                    dropped: 0,
                    entries: VecDeque::new(),
                });
                windows.len() - 1
            }
        };
        let w = &mut windows[at];
        w.last_report = now;
        w.dropped += skipped as u64;
        for entry in entries {
            if w.entries.len() >= MAX_ENTRIES {
                w.entries.pop_front();
                w.dropped += 1;
            }
            w.entries.push_back(entry);
        }
    }

    /// The windows, the one reported last first.
    pub fn windows(&self) -> Vec<WindowLog> {
        let windows = self.windows.lock().unwrap_or_else(PoisonError::into_inner);
        let mut logs: Vec<WindowLog> = windows
            .iter()
            .map(|w| WindowLog {
                id: w.id.clone(),
                first_seen: w.first_seen,
                last_report: w.last_report,
                dropped: w.dropped,
                entries: w.entries.iter().cloned().collect(),
            })
            .collect();
        // Stable: windows reported at the same time keep the later-made one first.
        logs.reverse();
        logs.sort_by_key(|w| std::cmp::Reverse((w.last_report, w.first_seen)));
        logs
    }
}

/// `entry` with its text and stack redacted, then cut. Only the first [`READ_CHARS`] of each
/// are read.
fn sanitized(entry: ConsoleEntry) -> ConsoleEntry {
    let text = cut_chars(&redact(&cut_chars(&entry.text, READ_CHARS)), MAX_TEXT_CHARS);
    let stack = entry.stack.and_then(|s| {
        let redacted = redact(&cut_chars(&s, READ_CHARS));
        let lines: Vec<&str> = redacted.lines().take(MAX_STACK_LINES).collect();
        let stack = cut_chars(&lines.join("\n"), MAX_STACK_CHARS);
        (!stack.trim().is_empty()).then_some(stack)
    });
    ConsoleEntry {
        text,
        stack,
        ..entry
    }
}

/// The first `max` characters of `text`, cut on a character boundary.
fn cut_chars(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => text[..at].to_owned(),
        None => text.to_owned(),
    }
}

/// `text` with the secrets it holds written as `[redacted]`, by the redactor the export
/// shares ([`crate::secret_text`]), runs of 32 or more hex characters included. The shell does
/// the same before it sends; this is the second net.
pub fn redact(text: &str) -> String {
    crate::secret_text::redact(text, HexRuns::Redact)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::FakeClock;

    fn store() -> (WindowConsole, Arc<FakeClock>) {
        let clock = Arc::new(FakeClock::default());
        (WindowConsole::new(clock.clone()), clock)
    }

    fn entry(n: usize) -> ConsoleEntry {
        ConsoleEntry {
            time: Timestamp(n as i64),
            level: ConsoleLevel::Error,
            source: ConsoleSource::Console,
            text: format!("e{n}"),
            stack: None,
        }
    }

    #[test]
    fn a_window_keeps_its_last_200_entries_and_counts_the_dropped() {
        let (s, _) = store();
        s.report("w", (0..150).map(entry).collect());
        s.report("w", (150..230).map(entry).collect());
        let w = &s.windows()[0];
        assert_eq!(w.entries.len(), MAX_ENTRIES);
        assert_eq!(w.dropped, 30);
        assert_eq!(w.entries[0].text, "e30");
        assert_eq!(w.entries[199].text, "e229");
    }

    #[test]
    fn a_batch_past_the_limit_is_read_from_its_end_and_a_long_id_is_cut() {
        let (s, _) = store();
        let id = "w".repeat(MAX_WINDOW_ID * 100);
        s.report(&id, (0..MAX_ENTRIES + 7).map(entry).collect());
        let w = &s.windows()[0];
        assert_eq!(w.id.len(), MAX_WINDOW_ID);
        assert_eq!(w.dropped, 7);
        assert_eq!(w.entries.len(), MAX_ENTRIES);
        assert_eq!(w.entries[0].text, "e7");
        s.report(&id, vec![entry(1000)]);
        assert_eq!(s.windows().len(), 1, "the same window, by its cut id");
    }

    #[test]
    fn a_secret_straddling_the_cut_is_still_redacted() {
        let (s, _) = store();
        let mut e = entry(1);
        e.text = format!(
            "{}token=abcdefgh{}",
            "x".repeat(MAX_TEXT_CHARS - 8),
            "y".repeat(1 << 20)
        );
        s.report("w", vec![e]);
        let text = &s.windows()[0].entries[0].text;
        assert!(text.ends_with("token=[r"), "{}", &text[text.len() - 20..]);
    }

    #[test]
    fn a_fourth_window_replaces_the_one_reported_least_recently() {
        let (s, _) = store();
        for id in ["a", "b", "c"] {
            s.report(id, vec![entry(1)]);
        }
        // `a` reports again: `b` is now the oldest.
        s.report("a", vec![entry(2)]);
        s.report("d", vec![entry(3)]);
        let ids: Vec<String> = s.windows().into_iter().map(|w| w.id).collect();
        assert_eq!(ids, ["d", "a", "c"]);
        let a = &s.windows()[1];
        assert_eq!(a.entries.len(), 2);
        assert!(a.first_seen < a.last_report);
    }

    #[test]
    fn text_and_stack_are_cut_on_char_boundaries() {
        let (s, _) = store();
        let mut e = entry(1);
        e.text = "é".repeat(MAX_TEXT_CHARS + 10);
        e.stack = Some(
            (0..20)
                .map(|i| format!("at f{i}"))
                .collect::<Vec<_>>()
                .join("\n"),
        );
        let mut long_stack = entry(2);
        long_stack.stack = Some("ü".repeat(MAX_STACK_CHARS + 5));
        s.report("w", vec![e, long_stack, entry(3)]);
        let w = &s.windows()[0];
        assert_eq!(w.entries[0].text.chars().count(), MAX_TEXT_CHARS);
        let stack = w.entries[0].stack.as_deref().unwrap_or_default();
        assert_eq!(stack.lines().count(), MAX_STACK_LINES);
        assert!(stack.ends_with("at f7"));
        let stack = w.entries[1].stack.as_deref().unwrap_or_default();
        assert_eq!(stack.chars().count(), MAX_STACK_CHARS);
        assert_eq!(w.entries[2].stack, None);
    }

    #[test]
    fn secrets_are_redacted_before_they_are_stored() {
        let (s, _) = store();
        let mut e = entry(1);
        e.text = "failed with token=abc123 here, launch 0123456789abcdef0123456789abcdef".into();
        e.stack = Some("at fetch (Bearer abc.def-ghi.jkl-mno)".into());
        s.report("w", vec![e]);
        let w = &s.windows()[0];
        assert_eq!(
            w.entries[0].text,
            "failed with token=[redacted] here, launch [redacted]"
        );
        assert_eq!(
            w.entries[0].stack.as_deref(),
            Some("at fetch (Bearer [redacted])")
        );
    }

    #[test]
    fn windows_come_newest_first() {
        let (s, clock) = store();
        s.report("old", vec![entry(1)]);
        clock.advance(1000);
        s.report("new", vec![entry(2)]);
        let ids: Vec<String> = s.windows().into_iter().map(|w| w.id).collect();
        assert_eq!(ids, ["new", "old"]);
    }
}
