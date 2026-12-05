//! What the boot screen shows while Papote starts: the step, the count, the details log and,
//! when it could not start, why. [`Tracker`] holds it; every change is sent to the shell as a
//! `boot-status` event carrying the whole [`BootStatus`] (as `update-status` does), and the
//! `boot_status` command answers it for a page that loads after the first events.
//!
//! Times: the log lines carry wall-clock milliseconds (shown as `09:41:03.020`); how long the
//! current step and what it waits on have lasted is given as elapsed milliseconds at the moment
//! the status was made, so the shell's own timer (the 15 s "taking longer than usual") does not
//! depend on two clocks agreeing.

use papote_core::boot::{BootLine, BootStep, FailureKind};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::time::Instant;
use ts_rs::TS;

/// The event the shell listens to; its payload is a [`BootStatus`].
pub const EVENT: &str = "boot-status";

/// The most log lines a status carries (the oldest are dropped); the log file keeps them all.
pub const MAX_LOG: usize = 100;

/// Why the server could not start, in words for the person. `reason` reads after
/// "Papote couldn't start:" (e.g. "port 4317 is already used by another program.").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct BootFailure {
    /// What kind of failure.
    pub kind: FailureKind,
    /// Why, a clause ending with a period.
    pub reason: String,
}

impl BootFailure {
    /// A failure of `kind` saying `reason`.
    pub fn new(kind: FailureKind, reason: impl Into<String>) -> Self {
        Self {
            kind,
            reason: reason.into(),
        }
    }
}

/// Where the start stands. Serialized with a `kind` tag: `{"kind":"starting"}`,
/// `{"kind":"ready"}`, `{"kind":"failed","failure":{"kind":"port-in-use","reason":"..."}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum BootPhase {
    /// Starting, the first time or again after a stop (see `attempt`).
    Starting,
    /// The server is ready: `window.__PAPOTE_LAUNCH__()` answers at once.
    Ready,
    /// No more tries until Retry (`boot_retry`).
    Failed {
        /// Why.
        failure: BootFailure,
    },
}

/// `done` of `total` in the current step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct BootProgress {
    /// Items done.
    pub done: u32,
    /// Items in all.
    pub total: u32,
}

/// What the current step waits on now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BootWaiting {
    /// What is waited on ("calendar 1.2.0", "the database …").
    pub text: String,
    /// How long it has been waited on when the status was made.
    #[ts(type = "number")]
    pub elapsed_ms: u64,
}

/// Which part of Papote a log line is from: the app itself, or the server during a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum LogSource {
    /// The desktop app (starting, restarting, giving up).
    App,
    /// The server, in its `server` step.
    Server,
    /// The server, loading plugins.
    Plugins,
    /// The server, in its `workspace` step (the Activity log, added plugins, recovery).
    Workspace,
}

impl LogSource {
    /// Its name, as serialized and as the log file shows it.
    pub fn name(self) -> &'static str {
        match self {
            LogSource::App => "app",
            LogSource::Server => "server",
            LogSource::Plugins => "plugins",
            LogSource::Workspace => "workspace",
        }
    }
}

impl From<BootStep> for LogSource {
    fn from(step: BootStep) -> Self {
        match step {
            BootStep::Server => LogSource::Server,
            BootStep::Plugins => LogSource::Plugins,
            BootStep::Workspace => LogSource::Workspace,
        }
    }
}

/// How a log line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum LogLevel {
    /// Plain.
    Info,
    /// Something went wrong (a stop, a restart, the failure).
    Warn,
}

/// One line of the details log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BootLogLine {
    /// When, in milliseconds since the Unix epoch (the shell shows local `HH:MM:SS.mmm`).
    #[ts(type = "number")]
    pub at_ms: u64,
    /// From where.
    pub source: LogSource,
    /// How it is drawn.
    pub level: LogLevel,
    /// The line, one printable line.
    pub text: String,
}

/// What the shell gets from `boot_status`, `boot_retry` and the `boot-status` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BootStatus {
    /// Orders the statuses: strictly greater than the one before (starting at 1). Events may
    /// arrive out of order; the shell keeps the status with the highest `seq`.
    #[ts(type = "number")]
    pub seq: u64,
    /// Which start this is: 1 for the first, one more for each restart or Retry.
    pub attempt: u32,
    /// Where the start stands.
    pub phase: BootPhase,
    /// The step under way; null before the server's first step and once ready or failed.
    pub step: Option<BootStep>,
    /// How long the step has lasted when the status was made; null without a step.
    #[ts(type = "number | null")]
    pub step_elapsed_ms: Option<u64>,
    /// How far the step is, when it counts (plugins).
    pub progress: Option<BootProgress>,
    /// What the step waits on now, if anything.
    pub waiting: Option<BootWaiting>,
    /// The details log, oldest first, at most [`MAX_LOG`] lines, across restarts.
    pub log: Vec<BootLogLine>,
    /// The log file **Open logs** opens; null when it could not be made.
    pub log_file: Option<String>,
}

/// Receives each status made (the Tauri event in the app).
pub type Emit = Box<dyn Fn(&BootStatus) + Send + Sync>;
/// Receives each log line added (the log file in the app).
pub type LogSink = Box<dyn Fn(&BootLogLine) + Send + Sync>;

/// Holds the boot status and tells of each change. The supervision loop and the sidecar's
/// reader call it; the commands read it.
pub struct Tracker {
    inner: Mutex<Inner>,
    emit: Emit,
    sink: LogSink,
    wall_ms: fn() -> u64,
    log_file: Option<String>,
}

struct Inner {
    seq: u64,
    attempt: u32,
    phase: BootPhase,
    step: Option<(BootStep, Instant)>,
    progress: Option<BootProgress>,
    waiting: Option<(String, Instant)>,
    log: VecDeque<BootLogLine>,
    /// Some start reached ready: the boot screen has handed over to the shell.
    been_ready: bool,
}

impl Tracker {
    /// A tracker before the first start. `wall_ms` gives the time for log lines.
    pub fn new(emit: Emit, sink: LogSink, wall_ms: fn() -> u64, log_file: Option<String>) -> Self {
        Self {
            inner: Mutex::new(Inner {
                seq: 0,
                attempt: 0,
                phase: BootPhase::Starting,
                step: None,
                progress: None,
                waiting: None,
                log: VecDeque::new(),
                been_ready: false,
            }),
            emit,
            sink,
            wall_ms,
            log_file,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The status now, with the next `seq`.
    pub fn status(&self) -> BootStatus {
        let mut inner = self.lock();
        self.snapshot(&mut inner)
    }

    fn snapshot(&self, inner: &mut Inner) -> BootStatus {
        inner.seq += 1;
        let ms = |since: Instant| u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX);
        BootStatus {
            seq: inner.seq,
            attempt: inner.attempt,
            phase: inner.phase.clone(),
            step: inner.step.map(|(s, _)| s),
            step_elapsed_ms: inner.step.map(|(_, since)| ms(since)),
            progress: inner.progress,
            waiting: inner.waiting.as_ref().map(|(text, since)| BootWaiting {
                text: text.clone(),
                elapsed_ms: ms(*since),
            }),
            log: inner.log.iter().cloned().collect(),
            log_file: self.log_file.clone(),
        }
    }

    /// Applies `change` (which may add a line), then tells the status and the line.
    fn change(&self, change: impl FnOnce(&mut Inner) -> Option<(LogSource, LogLevel, String)>) {
        let (status, line) = {
            let mut inner = self.lock();
            let line = change(&mut inner).map(|(source, level, text)| BootLogLine {
                at_ms: (self.wall_ms)(),
                source,
                level,
                text,
            });
            if let Some(line) = &line {
                inner.log.push_back(line.clone());
                while inner.log.len() > MAX_LOG {
                    inner.log.pop_front();
                }
            }
            (self.snapshot(&mut inner), line)
        };
        if let Some(line) = &line {
            (self.sink)(line);
        }
        (self.emit)(&status);
    }

    /// A start begins: a new attempt, no step yet.
    pub fn attempt_begins(&self) {
        self.change(|inner| {
            inner.attempt = inner.attempt.saturating_add(1);
            inner.phase = BootPhase::Starting;
            inner.step = None;
            inner.progress = None;
            inner.waiting = None;
            let text = if inner.attempt == 1 {
                "starting papote-server".to_owned()
            } else {
                format!("starting papote-server (attempt {})", inner.attempt)
            };
            Some((LogSource::App, LogLevel::Info, text))
        });
    }

    /// A start-up line from the server (`boot`, `ready` and `failed` are the reader's and are
    /// ignored here).
    pub fn server_line(&self, line: &BootLine) {
        let now = Instant::now();
        self.change(|inner| {
            let source = inner
                .step
                .map_or(LogSource::Server, |(s, _)| LogSource::from(s));
            match line {
                BootLine::Step { step } => {
                    inner.step = Some((*step, now));
                    inner.progress = None;
                    inner.waiting = None;
                    None
                }
                BootLine::Progress { done, total } => {
                    inner.progress = Some(BootProgress {
                        done: *done,
                        total: *total,
                    });
                    inner.waiting = None;
                    None
                }
                BootLine::Waiting { text } => {
                    inner.waiting = Some((text.clone(), now));
                    None
                }
                BootLine::Log { text } => {
                    inner.waiting = None;
                    Some((source, LogLevel::Info, text.clone()))
                }
                BootLine::Boot { .. } | BootLine::Ready { .. } | BootLine::Failed { .. } => None,
            }
        });
    }

    /// Whether any start of this run reached ready. The boot screen hands over to the shell on
    /// the first ready status and is gone after, so a later give-up has no screen to show it
    /// (the app then falls back to a dialog).
    pub fn has_been_ready(&self) -> bool {
        self.lock().been_ready
    }

    /// The server is ready.
    pub fn ready(&self) {
        self.change(|inner| {
            inner.phase = BootPhase::Ready;
            inner.been_ready = true;
            inner.step = None;
            inner.progress = None;
            inner.waiting = None;
            Some((
                LogSource::App,
                LogLevel::Info,
                "papote-server is ready".into(),
            ))
        });
    }

    /// The server stopped (or failed to start) and starts again after `delay`.
    pub fn restarting(&self, failure: &BootFailure, delay: Duration) {
        self.change(|inner| {
            inner.phase = BootPhase::Starting;
            inner.step = None;
            inner.progress = None;
            inner.waiting = None;
            let text = format!(
                "{} Starting again in {} ms.",
                failure.reason,
                delay.as_millis()
            );
            Some((LogSource::App, LogLevel::Warn, text))
        });
    }

    /// No more tries until Retry.
    pub fn gave_up(&self, failure: &BootFailure) {
        self.change(|inner| {
            inner.phase = BootPhase::Failed {
                failure: failure.clone(),
            };
            inner.step = None;
            inner.progress = None;
            inner.waiting = None;
            let text = format!("Papote couldn't start: {}", failure.reason);
            Some((LogSource::App, LogLevel::Warn, text))
        });
    }
}

#[cfg(test)]
#[path = "boot_status_tests.rs"]
mod tests;
