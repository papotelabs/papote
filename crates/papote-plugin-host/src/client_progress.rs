//! A view's handler call that reports progress ([`papote_core::plugin::handler_progress`]) on the
//! host's side: the token put in its `params._meta`, the reports the process's reader hands
//! over by token, and the wait that each report moves on and that passes them to the view.
//!
//! The token is the message's JSON-RPC id, so the reader finds the call without another table
//! than this one; an entry lives exactly as long as the host waits for that answer. A report is
//! kept as the newest one only (a `watch`), so a process that floods costs nothing but the
//! parse: the wait reads the newest, moves the deadline and forwards at most one each
//! [`PROGRESS_FORWARD_GAP`].

use crate::callers::Callers;
use crate::host::lock;
use papote_core::plugin::handler_progress::{
    HandlerProgress, PROGRESS_FORWARD_GAP, PROGRESS_TOKEN, ProgressSink,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{oneshot, watch};
use tokio::time::Instant;

/// The calls waiting with a progress token, by token (their message id).
pub(crate) type Progresses = Arc<Mutex<HashMap<u64, watch::Sender<Option<HandlerProgress>>>>>;

/// How a call with progress is timed and where its reports go.
#[derive(Clone)]
pub(crate) struct ProgressWait {
    /// The longest silence: from the request, then from each report. The handler timeout.
    pub window: Duration,
    /// The longest the call may run, reports or not.
    pub cap: Duration,
    /// Where the reports go; `None`: they only move the deadline.
    pub sink: Option<ProgressSink>,
}

/// Why a call with progress ran out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expired {
    /// No answer nor report within the window.
    Silent,
    /// The cap was reached.
    Capped,
}

/// `params` with `_meta.progressToken` set to `token`. A `_meta` that is not an object is the
/// view's own and is replaced; `params` that is not an object is left alone (a handler's are
/// always one).
pub(crate) fn with_token(mut params: Value, token: u64) -> Value {
    if let Some(object) = params.as_object_mut() {
        let meta = object.entry("_meta").or_insert_with(|| json!({}));
        match meta.as_object_mut() {
            Some(meta) => {
                meta.insert(PROGRESS_TOKEN.into(), token.into());
            }
            None => *meta = json!({ PROGRESS_TOKEN: token }),
        }
    }
    params
}

/// Hands a `notifications/progress` the process sent to the call waiting on its token. One
/// that does not read, or whose token no call waits on (unknown, finished), is ignored, as MCP
/// asks.
pub(crate) fn deliver(progresses: &Progresses, params: &Value) {
    let Ok((token, report)) = HandlerProgress::from_plugin(params) else {
        return;
    };
    if let Some(tx) = lock(progresses).get(&token) {
        tx.send_replace(Some(report));
    }
}

/// Records call `token` as waiting for progress until the guard is dropped.
pub(crate) fn register(
    progresses: &Progresses,
    token: u64,
) -> (Registered, watch::Receiver<Option<HandlerProgress>>) {
    let (tx, rx) = watch::channel(None);
    lock(progresses).insert(token, tx);
    let guard = Registered {
        progresses: progresses.clone(),
        token,
    };
    (guard, rx)
}

/// Forgets its call's token when dropped: later reports for it are ignored.
pub(crate) struct Registered {
    progresses: Progresses,
    token: u64,
}

impl Drop for Registered {
    fn drop(&mut self) {
        lock(&self.progresses).remove(&self.token);
    }
}

/// Waits for `rx`, the answer of message `id`, while the call has time left: [`ProgressWait::window`]
/// since the request or the last report, within [`ProgressWait::cap`] since the request. Both
/// clocks stop while the process waits for the person on this message's behalf
/// ([`Callers::hold`]), as [`crate::client::answered_within`]'s does. Reports go to the sink,
/// at most one each [`PROGRESS_FORWARD_GAP`], the newest waiting one when the gap ends; none
/// after the answer.
pub(crate) async fn answered_with_progress<T>(
    callers: &Callers,
    id: u64,
    rx: &mut oneshot::Receiver<T>,
    reports: &mut watch::Receiver<Option<HandlerProgress>>,
    wait: &ProgressWait,
) -> Result<Result<T, oneshot::error::RecvError>, Expired> {
    // Time not held: since the request, and since the last report.
    let (mut total, mut quiet) = (Duration::ZERO, Duration::ZERO);
    let mut forward = Forward::new(wait.sink.clone());
    // A sender gone (it never is while registered) stops the reports, not the wait.
    let mut open = true;
    loop {
        let changed = callers.changed();
        tokio::pin!(changed);
        let held = callers.is_held(id);
        let left = wait
            .window
            .saturating_sub(quiet)
            .min(wait.cap.saturating_sub(total));
        let started = Instant::now();
        let flush = forward.due();
        tokio::select! {
            biased;
            answer = &mut *rx => return Ok(answer),
            () = tokio::time::sleep(left), if !held => {
                total += started.elapsed();
                if total >= wait.cap {
                    return Err(Expired::Capped);
                }
                // A wait that ran late sees the window's end before a report delivered within
                // it: that report broke the silence. The cap, checked first, still holds.
                if !open || !reports.has_changed().unwrap_or(false) {
                    return Err(Expired::Silent);
                }
                quiet = Duration::ZERO;
                forward.offer_newest(reports);
            }
            seen = reports.changed(), if open => {
                let spent = if held { Duration::ZERO } else { started.elapsed() };
                total += spent;
                match seen {
                    Ok(()) => {
                        quiet = Duration::ZERO;
                        forward.offer_newest(reports);
                    }
                    Err(_) => {
                        quiet += spent;
                        open = false;
                    }
                }
            }
            () = tokio::time::sleep_until(flush.unwrap_or_else(Instant::now)), if flush.is_some() => {
                let spent = if held { Duration::ZERO } else { started.elapsed() };
                (total, quiet) = (total + spent, quiet + spent);
                forward.flush();
            }
            () = &mut changed => {
                let spent = if held { Duration::ZERO } else { started.elapsed() };
                (total, quiet) = (total + spent, quiet + spent);
            }
        }
    }
}

/// The reports passed on to the sink, at most one each [`PROGRESS_FORWARD_GAP`].
struct Forward {
    sink: Option<ProgressSink>,
    last: Option<Instant>,
    waiting: Option<HandlerProgress>,
}

impl Forward {
    fn new(sink: Option<ProgressSink>) -> Self {
        Self {
            sink,
            last: None,
            waiting: None,
        }
    }

    /// When the report waiting may go; `None` when none waits.
    fn due(&self) -> Option<Instant> {
        self.waiting.as_ref()?;
        Some(
            self.last
                .map_or_else(Instant::now, |t| t + PROGRESS_FORWARD_GAP),
        )
    }

    /// Offers the newest of `reports`, marked as seen.
    fn offer_newest(&mut self, reports: &mut watch::Receiver<Option<HandlerProgress>>) {
        if let Some(report) = reports.borrow_and_update().clone() {
            self.offer(report);
        }
    }

    /// Sends `report` now if the gap since the last allows, else keeps it as the newest.
    fn offer(&mut self, report: HandlerProgress) {
        if self.sink.is_none() {
            return;
        }
        let now = Instant::now();
        if self.last.is_none_or(|t| now >= t + PROGRESS_FORWARD_GAP) {
            self.send(report, now);
        } else {
            self.waiting = Some(report);
        }
    }

    /// Sends the report waiting, if any.
    fn flush(&mut self) {
        if let Some(report) = self.waiting.take() {
            self.send(report, Instant::now());
        }
    }

    fn send(&mut self, report: HandlerProgress, now: Instant) {
        self.waiting = None;
        self.last = Some(now);
        if let Some(sink) = &self.sink {
            sink(report);
        }
    }
}

#[cfg(test)]
#[path = "client_progress_tests.rs"]
mod tests;
