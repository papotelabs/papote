//! A graceful stop of the server (wiki: Updates and distribution › Stopping the server): on
//! SIGTERM (`docker stop`), Ctrl-C, Ctrl-Break or a closed console, and when the desktop app
//! closes the sidecar's stdin under `--exit-on-stdin-close`.
//!
//! The stop takes no new connection, refuses new actions and turns, lets the turns under way go
//! as a restart would leave them (`interrupted`, resumable: [`papote_core::engine::Engine::
//! shutdown`]), stops the plugins' processes (also when the turns run out of their share of
//! the time), and writes what Activity still queues. It is bounded by [`LIMIT`], well inside
//! Docker's 10 s grace before its SIGKILL; past it the server exits anyway, saying what was
//! still under way. Whatever is cut then is what a crash cuts, and the next start's `recover`
//! mends it. One line is logged when the stop begins, one when it ends.
//!
//! What sets it off is a [`Trigger`]: the binary fires it from the OS signals
//! ([`crate::os_signals`]) and stdin; a test fires it itself.

use crate::methods::App;
use papote_core::ids::ConversationId;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// How long the whole stop may take before the server exits anyway.
pub const LIMIT: Duration = Duration::from_secs(8);

/// Of [`LIMIT`], what the last write of Activity is kept; the turns and the plugins share the
/// rest ([`turns_then_plugins`]).
const FLUSH_SHARE: Duration = Duration::from_secs(1);

/// What set the stop off, and the exit code it asks for when the stop goes well.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopReason {
    /// For the log: `SIGTERM`, `Ctrl-C`, `stdin closed`.
    pub why: String,
    /// The exit code of a clean stop: 0, or 1 when stdin broke rather than closed.
    pub code: i32,
}

impl StopReason {
    /// A reason with exit code 0.
    pub fn clean(why: impl Into<String>) -> Self {
        Self {
            why: why.into(),
            code: 0,
        }
    }
}

/// Fires the stop once; whoever waits on [`Trigger::fired`] learns the first reason. Cheap to
/// clone: every clone fires the same stop.
#[derive(Debug, Clone)]
pub struct Trigger(Arc<watch::Sender<Option<StopReason>>>);

impl Default for Trigger {
    fn default() -> Self {
        Self(Arc::new(watch::channel(None).0))
    }
}

impl Trigger {
    /// Fires the stop with `reason`. `true` when this call fired it, `false` when it had been
    /// fired already (the first reason stands).
    pub fn fire(&self, reason: StopReason) -> bool {
        self.0.send_if_modified(|now| {
            if now.is_some() {
                return false;
            }
            *now = Some(reason);
            true
        })
    }

    /// Waits until the stop is fired, then returns its reason.
    pub async fn fired(&self) -> StopReason {
        let mut rx = self.0.subscribe();
        loop {
            if let Some(reason) = rx.borrow_and_update().clone() {
                return reason;
            }
            // The sender lives in `self`: it cannot be dropped while this waits.
            if rx.changed().await.is_err() {
                return StopReason::clean("the trigger is gone");
            }
        }
    }
}

/// How a stop ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Everything let go and was saved; that many turns were left interrupted.
    Clean {
        /// Turns interrupted, to be resumed.
        interrupted: usize,
    },
    /// The limit passed: these conversations were still held by an action or a turn.
    TimedOut {
        /// The conversations still under way.
        still: Vec<ConversationId>,
    },
    /// The store failed while the turns were marked interrupted: the next start's `recover`
    /// marks them.
    Failed(String),
}

impl Outcome {
    /// The process's exit code after this stop of `reason`: the reason's own when clean, 1
    /// otherwise.
    pub fn exit_code(&self, reason: &StopReason) -> i32 {
        match self {
            Outcome::Clean { .. } => reason.code,
            _ => 1,
        }
    }
}

/// Stops the server: no new connection (`accept`, the task of [`crate::serve`], is aborted),
/// then the engine and plugins, then Activity's last write, within `limit`. Logs one line as it
/// begins and one as it ends. Does not exit: the caller does, with [`Outcome::exit_code`].
pub async fn stop(
    app: &App,
    accept: JoinHandle<()>,
    reason: &StopReason,
    limit: Duration,
) -> Outcome {
    let began = Instant::now();
    eprintln!(
        "papote-server: stopping ({}): no new connection or turn; turns under way are interrupted",
        reason.why
    );
    accept.abort();
    // Awaited, so the listener is closed when the next line runs: cancelled is its end.
    let _ = accept.await;
    // No push goes out once the stop begins: what is on its way is dropped.
    app.push.shutdown();
    let released = turns_then_plugins(
        app.engine.release_turns(),
        app.engine.stop_plugins(),
        began,
        limit,
    )
    .await;
    let outcome = match released {
        Some(Ok(interrupted)) => Outcome::Clean { interrupted },
        Some(Err(e)) => Outcome::Failed(e.to_string()),
        None => Outcome::TimedOut {
            still: app.engine.in_progress(),
        },
    };
    let left = limit.saturating_sub(began.elapsed());
    let flushed = tokio::time::timeout(left, app.activity_writer.flush_logged())
        .await
        .is_ok();
    let took = began.elapsed().as_millis();
    let unwritten = if flushed {
        ""
    } else {
        "; Activity not written in time"
    };
    match &outcome {
        Outcome::Clean { interrupted } => eprintln!(
            "papote-server: stopped in {took} ms; {interrupted} turn(s) interrupted, to be resumed{unwritten}"
        ),
        Outcome::TimedOut { still } => {
            let list: Vec<String> = still.iter().map(ToString::to_string).collect();
            eprintln!(
                "papote-server: stop ran out of time after {took} ms, exiting anyway; still under way in {}: {}{unwritten}",
                list.len(),
                list.join(", ")
            );
        }
        Outcome::Failed(e) => eprintln!(
            "papote-server: stopped in {took} ms, but marking the turns interrupted failed ({e}); the next start marks them{unwritten}"
        ),
    }
    outcome
}

/// Waits for `turns` (the engine letting go) within half of what [`LIMIT`] leaves beside the
/// flush, then for `plugins` (their processes stopped) until only the flush's share is left.
/// The plugins are stopped whether or not the turns let go in time: a loop stuck in a wait must
/// not leave every runner, terminal and run process behind (on Linux nothing else stops them).
/// `None` when the turns ran out of time.
async fn turns_then_plugins<T>(
    turns: impl Future<Output = T>,
    plugins: impl Future<Output = ()>,
    began: Instant,
    limit: Duration,
) -> Option<T> {
    let flush = FLUSH_SHARE.min(limit / 2);
    let before_flush = limit.saturating_sub(flush);
    let released = tokio::time::timeout(before_flush / 2, turns).await.ok();
    let left = before_flush.saturating_sub(began.elapsed());
    if tokio::time::timeout(left, plugins).await.is_err() {
        eprintln!("papote-server: the plugins' processes were not all stopped in time");
    }
    released
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[tokio::test]
    async fn the_plugins_are_stopped_even_when_the_turns_run_out_of_time() {
        let stopped = AtomicBool::new(false);
        let began = Instant::now();
        let limit = Duration::from_millis(400);
        let released = turns_then_plugins(
            std::future::pending::<usize>(),
            async { stopped.store(true, Ordering::SeqCst) },
            began,
            limit,
        )
        .await;
        assert_eq!(released, None);
        assert!(
            stopped.load(Ordering::SeqCst),
            "the plugins were not stopped"
        );
        assert!(began.elapsed() < limit, "{:?}", began.elapsed());
    }

    #[tokio::test]
    async fn a_clean_release_leaves_the_plugins_the_rest_of_the_time() {
        let began = Instant::now();
        // 500 ms before the flush's share, 250 of them for the turns.
        let limit = Duration::from_millis(1_000);
        let released = turns_then_plugins(
            async { 2 },
            tokio::time::sleep(Duration::from_millis(300)),
            began,
            limit,
        )
        .await;
        assert_eq!(released, Some(2));
        // Longer than the turns' share, inside what is left before the flush: not cut.
        assert!(began.elapsed() >= Duration::from_millis(300));
    }

    #[tokio::test]
    async fn the_first_reason_stands_and_every_waiter_learns_it() {
        let trigger = Trigger::default();
        let waiter = trigger.clone();
        let waiting = tokio::spawn(async move { waiter.fired().await });
        assert!(trigger.fire(StopReason::clean("SIGTERM")));
        assert!(!trigger.fire(StopReason::clean("Ctrl-C")));
        assert_eq!(waiting.await.ok(), Some(StopReason::clean("SIGTERM")));
        // A late waiter learns it at once.
        assert_eq!(trigger.fired().await, StopReason::clean("SIGTERM"));
    }

    #[test]
    fn only_a_clean_stop_exits_with_its_reasons_code() {
        let broke = StopReason {
            why: "reading stdin failed".into(),
            code: 1,
        };
        let clean = Outcome::Clean { interrupted: 2 };
        assert_eq!(clean.exit_code(&StopReason::clean("SIGTERM")), 0);
        assert_eq!(clean.exit_code(&broke), 1);
        let late = Outcome::TimedOut { still: Vec::new() };
        assert_eq!(late.exit_code(&StopReason::clean("SIGTERM")), 1);
    }
}
