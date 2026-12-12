//! The progress of the handler call being served (wiki: Plugin runtime › Long handler calls): a
//! view's call that asked for progress carries `params._meta.progressToken`, and each
//! `notifications/progress` the
//! component sends for that token gives the call a full handler limit from then, never past
//! [`papote_core::plugin::handler_progress::HANDLER_PROGRESS_CAP`] from its start.
//!
//! The call's two clocks read [`ProgressWindow::left`] beside its budget and keep the larger:
//! the epoch deadline's callback, which ends guest code past it, and the wait of
//! [`crate::plugin::Plugin::handle`]. The component is still served one message at a time, so a
//! long handler holds up every other message to this plugin, tool calls included.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use papote_core::plugin::handler_progress::{HandlerProgress, PROGRESS_NOTIFICATION};
use serde_json::Value;

/// The window of the call being served, when it carries a progress token.
#[derive(Debug, Default)]
pub struct ProgressWindow(Mutex<Option<Window>>);

#[derive(Debug, Clone, Copy)]
struct Window {
    token: u64,
    /// The time a report gives: the handler limit.
    window: Duration,
    /// The call's end however much it reports.
    cap_at: Instant,
    /// The end the last report gave; `None` before any.
    until: Option<Instant>,
}

impl ProgressWindow {
    fn inner(&self) -> MutexGuard<'_, Option<Window>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The call about to be served carries `token`: each of its reports gives it `window`
    /// more, within `cap` from now.
    pub fn open(&self, token: u64, window: Duration, cap: Duration) {
        *self.inner() = Some(Window {
            token,
            window,
            cap_at: Instant::now() + cap,
            until: None,
        });
    }

    /// The call ended: reports no longer count.
    pub fn close(&self) {
        *self.inner() = None;
    }

    /// Reads `line`, a notification the component sent: a valid `notifications/progress` for
    /// the open call's token moves its end. Anything else is left alone.
    pub fn heard(&self, line: &str) {
        if !line.contains(PROGRESS_NOTIFICATION) {
            return;
        }
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return;
        };
        if message.get("method").and_then(Value::as_str) != Some(PROGRESS_NOTIFICATION) {
            return;
        }
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let Ok((token, _)) = HandlerProgress::from_plugin(&params) else {
            return;
        };
        let mut inner = self.inner();
        if let Some(open) = inner.as_mut().filter(|w| w.token == token) {
            open.until = Some((Instant::now() + open.window).min(open.cap_at));
        }
    }

    /// The time the last report gives the call, with `extra` beyond it but never past the cap;
    /// zero when no call is open or none reported.
    pub fn left(&self, extra: Duration) -> Duration {
        let Some(w) = *self.inner() else {
            return Duration::ZERO;
        };
        let Some(until) = w.until else {
            return Duration::ZERO;
        };
        (until + extra)
            .min(w.cap_at)
            .saturating_duration_since(Instant::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(token: u64) -> String {
        format!(
            r#"{{"jsonrpc":"2.0","method":"notifications/progress","params":{{"progressToken":{token},"progress":1}}}}"#
        )
    }

    #[test]
    fn a_report_for_the_open_call_gives_it_a_window() {
        let w = ProgressWindow::default();
        assert_eq!(w.left(Duration::ZERO), Duration::ZERO);
        w.open(7, Duration::from_secs(15), Duration::from_secs(600));
        assert_eq!(
            w.left(Duration::ZERO),
            Duration::ZERO,
            "none before a report"
        );
        w.heard(&report(8));
        w.heard(r#"{"jsonrpc":"2.0","method":"status.changed","params":{"progressToken":7}}"#);
        w.heard(
            r#"{"jsonrpc":"2.0","method":"notifications/progress","params":{"progressToken":7}}"#,
        );
        assert_eq!(
            w.left(Duration::ZERO),
            Duration::ZERO,
            "another token, or no progress"
        );
        w.heard(&report(7));
        let left = w.left(Duration::ZERO);
        assert!(
            left > Duration::from_secs(14) && left <= Duration::from_secs(15),
            "{left:?}"
        );
        w.close();
        assert_eq!(w.left(Duration::ZERO), Duration::ZERO);
        w.heard(&report(7));
        assert_eq!(
            w.left(Duration::ZERO),
            Duration::ZERO,
            "after the call, ignored"
        );
    }

    #[test]
    fn no_report_gives_past_the_cap() {
        let w = ProgressWindow::default();
        w.open(7, Duration::from_secs(15), Duration::from_millis(100));
        w.heard(&report(7));
        assert!(w.left(Duration::from_secs(1)) <= Duration::from_millis(100));
        std::thread::sleep(Duration::from_millis(150));
        w.heard(&report(7));
        assert_eq!(w.left(Duration::from_secs(1)), Duration::ZERO);
    }
}
