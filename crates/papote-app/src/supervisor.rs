//! Keeps one sidecar running and answers the shell's `launch` calls.
//!
//! A loop owns the sidecar: it makes a fresh token, starts the sidecar, publishes
//! `Ready { port, token }`, and when the sidecar stops asks the [`RestartPolicy`] whether and
//! when to start again, with a new token and port. The shell calls `launch` on each reconnect,
//! so after a restart it gets the new values. A failure that a restart cannot fix
//! ([`FailureKind::permanent`]: a port in use, another API...) gives up at once. When it gives
//! up, the reason is published and `on_give_up` is called, so the window can say so plainly;
//! the loop then waits for [`Handle::retry`] (the boot screen's **Retry**), which starts over
//! with a fresh policy, or for the app to close.
//!
//! [`Handle::shutdown`] stops the sidecar, giving it the server's whole graceful stop
//! ([`STOP_GRACE`]). The loop then waits: the app exits, or, when an update's install failed
//! after the stop, [`Handle::resume`] starts the sidecar again.
//!
//! Every start, line, stop and give-up is told to the boot [`Tracker`]. Starting is behind the
//! [`Starter`] trait so this logic is tested with fakes.

use crate::boot_status::{BootFailure, Tracker};
use crate::policy::{Next, RestartPolicy};
use crate::token::LaunchToken;
use async_trait::async_trait;
use papote_core::boot::FailureKind;
use serde::{Serialize, Serializer, ser::SerializeStruct};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::Instant;

/// What the shell needs to connect: the port on 127.0.0.1 and this start's token. Serialized
/// as `{ "port": n, "token": "hex" }`, the shape `shell/src/api/launch.ts` checks. `Debug`
/// hides the token.
#[derive(Clone, PartialEq, Eq)]
pub struct Launch {
    /// The sidecar's port.
    pub port: u16,
    /// The token it was given.
    pub token: LaunchToken,
}

impl fmt::Debug for Launch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Launch")
            .field("port", &self.port)
            .field("token", &self.token)
            .finish()
    }
}

impl Serialize for Launch {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut st = s.serialize_struct("Launch", 2)?;
        st.serialize_field("port", &self.port)?;
        st.serialize_field("token", self.token.expose())?;
        st.end()
    }
}

/// A started sidecar, as the loop holds it.
#[async_trait]
pub trait Running: Send {
    /// Resolves when the sidecar exits on its own, with how (a clause for the person).
    async fn exited(&mut self) -> String;
    /// Stops it: closes its stdin, waits up to `grace`, then kills its tree.
    async fn stop(self: Box<Self>, grace: Duration);
}

/// Starts a sidecar with a token and waits for its ready line, telling `tracker` the
/// start-up lines on the way.
#[async_trait]
pub trait Starter: Send + Sync + 'static {
    /// Returns the announced port and the running sidecar, or why it did not start.
    async fn start(
        &self,
        token: &LaunchToken,
        tracker: &Tracker,
    ) -> Result<(u16, Box<dyn Running>), BootFailure>;
}

/// Where the sidecar is, as `launch` sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Starting, the first time or again after a stop.
    Starting,
    /// Running and ready.
    Ready(Launch),
    /// Stopped or failed to start; starting again after a delay.
    Restarting {
        /// Why the last run ended.
        failure: BootFailure,
    },
    /// No more restarts until Retry: the reason is shown to the person.
    GaveUp {
        /// Why the last run ended.
        failure: BootFailure,
    },
    /// Stopped by [`Handle::shutdown`]: the app is closing, or an update is installing.
    Stopped,
}

/// The shell's side of the loop: cloneable, kept in Tauri's state.
#[derive(Clone)]
pub struct Handle {
    /// Shared with the loop, so Retry can leave `GaveUp` at once.
    status: Arc<watch::Sender<Status>>,
    stop: Arc<watch::Sender<bool>>,
    retry: Arc<watch::Sender<u64>>,
    /// Set by [`Handle::hold_back`]: this app never runs a sidecar (a remote backend).
    held_back: Arc<AtomicBool>,
}

/// The bound of the server's own graceful stop, `LIMIT` in `papote-server`'s `shutdown.rs`
/// (wiki: Updates and distribution › The graceful stop): in it the server interrupts the turns
/// under way, stops the plugins' processes and writes what Activity still queues. The app does
/// not depend on the server crate, so the number is repeated here; a test holds the two equal.
pub const SERVER_STOP_LIMIT: Duration = Duration::from_secs(8);

/// How long the loop gives a stopping sidecar before killing its tree: the server's whole
/// graceful stop, and a second for it to log its last line and exit. Shorter, the kill would cut
/// the stop and lose what Activity still queued.
pub const STOP_GRACE: Duration = Duration::from_secs(SERVER_STOP_LIMIT.as_secs() + 1);

/// How long [`Handle::shutdown`]'s callers (the app's exit, an update's install) wait for the
/// loop: [`STOP_GRACE`], and a second for the kill that may follow it.
pub const STOP_WAIT: Duration = Duration::from_secs(STOP_GRACE.as_secs() + 1);

/// What a run that ended on its own says.
fn crashed(how: String) -> BootFailure {
    BootFailure::new(FailureKind::Crashed, how)
}

/// Builds the loop. The caller spawns the returned future on the runtime; it runs until every
/// [`Handle`] is gone (a stopped loop waits for [`Handle::resume`]).
pub fn supervise(
    starter: Arc<dyn Starter>,
    mut policy: RestartPolicy,
    tracker: Arc<Tracker>,
    on_give_up: impl Fn(&BootFailure) + Send + 'static,
) -> (Handle, impl Future<Output = ()> + Send + 'static) {
    let status_tx = Arc::new(watch::Sender::new(Status::Starting));
    let (stop_tx, stop_rx) = watch::channel(false);
    let (retry_tx, mut retry_rx) = watch::channel(0u64);
    let held_back = Arc::new(AtomicBool::new(false));
    let handle = Handle {
        status: status_tx.clone(),
        stop: Arc::new(stop_tx),
        retry: Arc::new(retry_tx),
        held_back: held_back.clone(),
    };
    let mut run = Supervision {
        starter,
        tracker,
        status: status_tx,
        stop: stop_rx,
    };
    let task = async move {
        loop {
            // Held back before the first start ([`Handle::hold_back`]): no sidecar ever runs.
            // The flag itself is read, not the stop it comes with: a stop alone (the app
            // closing as it starts) goes through the start, which marks the loop `Stopped`.
            let held_back = held_back.load(Ordering::SeqCst);
            if !held_back && let Some(failure) = run.until_give_up(&mut policy).await {
                // Retries asked before this give-up do not count.
                retry_rx.borrow_and_update();
                run.status.send_replace(Status::GaveUp {
                    failure: failure.clone(),
                });
                run.tracker.gave_up(&failure);
                on_give_up(&failure);
                if run.retry_asked(&mut retry_rx).await {
                    // `Handle::retry` has already set `Starting`.
                    policy.reset();
                    continue;
                }
            }
            // Stopped: the app exits, or an update's install failed after stopping it.
            if !run.resumed().await {
                return;
            }
            run.status.send_replace(Status::Starting);
            policy.reset();
        }
    };
    (handle, task)
}

/// The loop's own side: what starts the sidecar, what is told of it, and the stop it obeys.
/// Each `async` step answers `None` or `false` once a stop was asked for, the status then
/// `Stopped`.
struct Supervision {
    starter: Arc<dyn Starter>,
    tracker: Arc<Tracker>,
    status: Arc<watch::Sender<Status>>,
    stop: watch::Receiver<bool>,
}

impl Supervision {
    /// Marks the loop stopped, unless [`Handle::resume`] already took the stop back (its
    /// `Starting` stands, so a `launch` meanwhile waits for the new start).
    fn stopped(&self) {
        if *self.stop.borrow() {
            self.status.send_replace(Status::Stopped);
        }
    }

    /// Starts the sidecar again and again, as `policy` allows, until a failure it gives up on.
    async fn until_give_up(&mut self, policy: &mut RestartPolicy) -> Option<BootFailure> {
        loop {
            let (failure, ran_for) = self.attempt().await?;
            let next = if failure.kind.permanent() {
                Next::GiveUp
            } else {
                policy.after_stop(ran_for)
            };
            let Next::RestartAfter(delay) = next else {
                return Some(failure);
            };
            self.tracker.restarting(&failure, delay);
            self.status.send_replace(Status::Restarting { failure });
            if !self.pause(delay).await {
                return None;
            }
            self.status.send_replace(Status::Starting);
        }
    }

    /// One run of the sidecar, from its start to its end: why it ended, and how long it ran
    /// once ready (none when it never was).
    async fn attempt(&mut self) -> Option<(BootFailure, Option<Duration>)> {
        self.tracker.attempt_begins();
        let token = match LaunchToken::generate() {
            Ok(t) => t,
            Err(e) => {
                let failure = BootFailure::new(FailureKind::CouldNotStart, format!("{e}."));
                return Some((failure, None));
            }
        };
        let begun = Instant::now();
        let started = tokio::select! {
            started = self.starter.start(&token, &self.tracker) => started,
            _ = stop_requested(&mut self.stop) => {
                self.stopped();
                return None;
            }
        };
        let (port, mut running) = match started {
            Ok(started) => started,
            Err(failure) => return Some((failure, None)),
        };
        self.status
            .send_replace(Status::Ready(Launch { port, token }));
        self.tracker.ready();
        tokio::select! {
            how = running.exited() => Some((crashed(how), Some(begun.elapsed()))),
            _ = stop_requested(&mut self.stop) => {
                running.stop(STOP_GRACE).await;
                self.stopped();
                None
            }
        }
    }

    /// Waits `delay` before a restart; `false` when stopped meanwhile.
    async fn pause(&mut self, delay: Duration) -> bool {
        tokio::select! {
            _ = tokio::time::sleep(delay) => true,
            _ = stop_requested(&mut self.stop) => {
                self.stopped();
                false
            }
        }
    }

    /// Waits, after a give-up, for Retry; `false` when stopped meanwhile or every handle is
    /// gone (the app is closing).
    async fn retry_asked(&mut self, retry: &mut watch::Receiver<u64>) -> bool {
        tokio::select! {
            asked = retry.changed() => {
                if asked.is_err() {
                    self.stopped();
                }
                asked.is_ok()
            }
            _ = stop_requested(&mut self.stop) => {
                self.stopped();
                false
            }
        }
    }

    /// Waits, once stopped, for [`Handle::resume`]; `false` when every handle is gone.
    async fn resumed(&mut self) -> bool {
        // Checked first: with the handles gone the flag may still read "not stopped".
        if self.stop.has_changed().is_err() {
            return false;
        }
        self.stop.wait_for(|stop| !*stop).await.map(|_| ()).is_ok()
    }
}

/// Resolves once a stop is asked for (or the handle is gone). The guard `wait_for` returns is
/// dropped here, so the loop future stays `Send`.
async fn stop_requested(rx: &mut watch::Receiver<bool>) {
    let _ = rx.wait_for(|stop| *stop).await.map(|_| ());
}

impl Handle {
    /// The current port and token, waiting up to `wait` while the sidecar starts or restarts.
    /// The error text is shown to the person.
    pub async fn launch(&self, wait: Duration) -> Result<Launch, String> {
        let mut rx = self.status.subscribe();
        let settled = tokio::time::timeout(
            wait,
            rx.wait_for(|s| !matches!(s, Status::Starting | Status::Restarting { .. })),
        )
        .await;
        match settled {
            Err(_elapsed) => Err("Papote's backend is still starting.".into()),
            Ok(Err(_closed)) => Err("Papote's backend is not running.".into()),
            Ok(Ok(status)) => match &*status {
                Status::Ready(launch) => Ok(launch.clone()),
                Status::GaveUp { failure } => {
                    Err(format!("Papote's backend stopped: {}", failure.reason))
                }
                _ => Err("Papote is closing.".into()),
            },
        }
    }

    /// Starts over after a give-up, with a fresh restart policy: the status is `Starting` when
    /// this returns, so a `launch` right after waits for the new start. Returns false, doing
    /// nothing, when the loop has not given up (starting, running or closing).
    pub fn retry(&self) -> bool {
        let asked = self.status.send_if_modified(|s| {
            let gave_up = matches!(s, Status::GaveUp { .. });
            if gave_up {
                *s = Status::Starting;
            }
            gave_up
        });
        if asked {
            self.retry.send_modify(|n| *n = n.wrapping_add(1));
        }
        asked
    }

    /// The current status (tests read it; the app goes through `launch`).
    #[cfg(test)]
    pub fn status(&self) -> Status {
        self.status.borrow().clone()
    }

    /// Starts the sidecar again after [`Handle::shutdown`], with a fresh restart policy and a new
    /// token: an update's install that failed once the sidecar was stopped leaves Papote
    /// running, and it needs its backend. Once the loop is `Stopped`, the status is `Starting`
    /// when this returns (a loop still stopping sets it itself as it resumes). Returns false,
    /// doing nothing, when no stop was asked for or the loop was held back (no sidecar is ever
    /// started then: there is none to start).
    pub fn resume(&self) -> bool {
        if self.held_back.load(Ordering::SeqCst) {
            return false;
        }
        let resumed = self
            .stop
            .send_if_modified(|stop| std::mem::replace(stop, false));
        if resumed {
            self.status.send_if_modified(|s| {
                let stopped = *s == Status::Stopped;
                if stopped {
                    *s = Status::Starting;
                }
                stopped
            });
        }
        resumed
    }

    /// Before the loop's task is spawned: keeps it from ever starting a sidecar (the app uses a
    /// remote backend). The status is `Stopped`, so a later [`Handle::shutdown`] returns at once;
    /// [`Handle::resume`] does nothing.
    pub fn hold_back(&self) {
        self.held_back.store(true, Ordering::SeqCst);
        self.stop.send_replace(true);
        self.status.send_replace(Status::Stopped);
    }

    /// Stops the sidecar and waits, up to `wait` ([`STOP_WAIT`] in the app), for the loop to
    /// say it has: `Stopped`, which a loop that gave up reaches at once too.
    pub async fn shutdown(&self, wait: Duration) {
        self.stop.send_replace(true);
        let mut rx = self.status.subscribe();
        let _ = tokio::time::timeout(wait, rx.wait_for(|s| *s == Status::Stopped)).await;
    }
}

#[cfg(test)]
#[path = "supervisor_tests.rs"]
mod tests;
