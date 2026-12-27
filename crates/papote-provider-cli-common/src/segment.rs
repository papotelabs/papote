//! One segment: one CLI process, from its start to its last line. Its stdout is read line by
//! line into the segment's bounded channel ([`CHANNEL`]); the endpoint's calls join them there,
//! after the call they answer. The CLI's [`Flow`] turns what comes into Papote's events.
//! Dropping the segment kills the process tree, closes its route (held calls end) and deletes
//! its files; the provider's registry ([`crate::running`]) can kill the tree before that, at a
//! conversation's purge. [`crate::launch`] starts one.
//!
//! The CLI reads its prompt to the end of stdin, so it takes no message while it runs: the
//! person's messages sent meanwhile wait for the next segment (no inbox).

use crate::cli::{Cli, CliEndpoint, CliRoute};
use crate::memory::Watch;
use crate::running::Tree;
use crate::slots::Slot;
use crate::steps::{Flow, Out};
use crate::stream::Item;
use async_trait::async_trait;
use papote_core::outside::{SegmentEvent, SegmentStream};
use papote_core::provider::{ProviderError, ProviderErrorKind};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// The items the channel holds before the reading of stdout and the endpoint's calls wait for
/// the engine.
pub(crate) const CHANNEL: usize = 256;

/// How long a segment whose stdout ended waits for the end of its stderr, to quote it.
const STDERR_WAIT: Duration = Duration::from_millis(500);

/// A running segment of the CLI `C`.
pub struct Segment<C: Cli> {
    pub(crate) tree: Tree,
    pub(crate) rx: mpsc::Receiver<Item<C::Parsed>>,
    pub(crate) endpoint: Arc<CliEndpoint<C>>,
    pub(crate) route: Arc<CliRoute<C>>,
    pub(crate) run: String,
    /// The files written for it, deleted with the segment.
    pub(crate) files: Vec<PathBuf>,
    pub(crate) stderr: Arc<Mutex<Vec<u8>>>,
    pub(crate) stderr_task: Option<JoinHandle<()>>,
    pub(crate) tasks: Vec<JoinHandle<()>>,
    pub(crate) steps: C::Steps,
    pub(crate) pending: VecDeque<Result<SegmentEvent, ProviderError>>,
    pub(crate) over: bool,
    /// It resumes a session: an early end that says the session is gone is
    /// [`SegmentEvent::SessionLost`].
    pub(crate) resuming: bool,
    pub(crate) start_timeout: Duration,
    pub(crate) idle_timeout: Duration,
    /// The memory cap and what was read of the process tree.
    pub(crate) memory: Watch<Item<C::Parsed>>,
    /// The conversation's process slot, freed with the segment.
    pub(crate) _slot: Slot,
}

/// A failure of kind [`ProviderErrorKind::Unavailable`].
pub fn unavailable(message: impl Into<String>) -> ProviderError {
    ProviderError::new(ProviderErrorKind::Unavailable, message)
}

impl<C: Cli> Segment<C> {
    fn stderr_text(&self) -> String {
        let kept = crate::lock(&self.stderr);
        String::from_utf8_lossy(&kept).trim().to_owned()
    }

    fn stderr_tail(&self) -> String {
        let text = self.stderr_text();
        if text.is_empty() {
            text
        } else {
            format!(": {text}")
        }
    }

    /// Takes what `item` says into the pending events.
    async fn take(&mut self, item: Option<Item<C::Parsed>>) {
        match item {
            Some(Item::Line(parsed)) => {
                let outs = self.steps.on_parsed(parsed);
                self.queue(outs);
            }
            Some(Item::Request(request)) => {
                let outs = self.steps.before_request(&request.call_id);
                self.queue(outs);
                self.pending
                    .push_back(Ok(SegmentEvent::ToolRequest(request)));
            }
            Some(Item::TooLong) => {
                let said = format!("a line of {}'s output is over 4 MiB", C::BIN);
                let e = ProviderError::new(ProviderErrorKind::Other, said);
                self.pending.push_back(Err(e));
            }
            Some(Item::OverMemory(used)) => self.over_memory(used).await,
            None | Some(Item::Eof) => {
                let end = self.ended_early().await;
                self.pending.push_back(end);
            }
        }
    }

    /// The tree holds `used` bytes, over the cap: it is killed, whatever it was doing.
    async fn over_memory(&mut self, used: u64) {
        eprintln!(
            "papote-server: {} segment of {} killed at {} MiB",
            C::ID,
            self.run,
            used / (1024 * 1024)
        );
        if let Some(mut child) = self.tree.take() {
            let _ = child.kill().await;
        }
        let failure = self.memory.failure();
        self.pending.push_back(Err(failure));
    }

    fn queue(&mut self, outs: Vec<Out>) {
        for out in outs {
            self.pending.push_back(match out {
                Out::Event(event) => Ok(event),
                Out::Fail(mut e) => {
                    if e.kind == ProviderErrorKind::Unavailable {
                        e.message.push_str(&self.stderr_tail());
                    }
                    Err(e)
                }
            });
        }
    }

    /// Stdout ended before the turn did: the session to resume is gone, or the run failed (its
    /// last stream error or its stderr says why: no sign-in, a bad flag, a crash).
    async fn ended_early(&mut self) -> Result<SegmentEvent, ProviderError> {
        // On Windows maybe at the Job object's memory cap, which then names the cause.
        if self.memory.reached() {
            return Err(self.memory.failure());
        }
        if let Some(reading) = self.stderr_task.as_mut() {
            let _ = tokio::time::timeout(STDERR_WAIT, reading).await;
        }
        early_end::<C>(&self.steps, self.resuming, &self.stderr_text())
    }

    /// How long the next item may take: the idle timeout once the CLI has started, else the
    /// start timeout.
    fn wait_limit(&self) -> Duration {
        if self.steps.started() {
            self.idle_timeout
        } else {
            self.start_timeout
        }
    }
}

/// What a run whose stdout ended before its turn did reports: [`SegmentEvent::SessionLost`]
/// when it resumed a session, never started, and its stderr says the session is gone; else a
/// failure, in the words of its last stream error or of its stderr.
pub fn early_end<C: Cli>(
    steps: &C::Steps,
    resuming: bool,
    stderr: &str,
) -> Result<SegmentEvent, ProviderError> {
    let lower = stderr.to_ascii_lowercase();
    if resuming && !steps.started() && C::LOST_SESSION.iter().any(|w| lower.contains(w)) {
        return Ok(SegmentEvent::SessionLost);
    }
    let words = steps.last_error().unwrap_or(stderr);
    let mut e = C::classify(words);
    if e.kind == ProviderErrorKind::Other {
        e.kind = ProviderErrorKind::Unavailable;
    }
    e.message = if words.is_empty() {
        format!("{} ended without a result", C::LABEL)
    } else {
        format!("{} ended without a result: {words}", C::LABEL)
    };
    Err(e)
}

#[async_trait]
impl<C: Cli> SegmentStream for Segment<C> {
    async fn next_event(&mut self) -> Option<Result<SegmentEvent, ProviderError>> {
        loop {
            if let Some(next) = self.pending.pop_front() {
                let ends = matches!(
                    next,
                    Err(_) | Ok(SegmentEvent::Finished | SegmentEvent::SessionLost)
                );
                if ends {
                    self.over = true;
                    self.pending.clear();
                }
                return Some(next);
            }
            if self.over {
                return None;
            }
            // Over the cap: first, whatever waits in the channel.
            if let Some(used) = self.memory.tripped() {
                self.over_memory(used).await;
                continue;
            }
            let limit = self.wait_limit();
            match tokio::time::timeout(limit, self.rx.recv()).await {
                Ok(item) => self.take(item).await,
                // A Papote tool call may run long (a build): that is not the CLI idling.
                Err(_) if self.steps.started() && self.route.in_flight() > 0 => {}
                Err(_) => {
                    let said = if self.steps.started() {
                        format!("{} was silent for {} s", C::LABEL, limit.as_secs())
                    } else {
                        format!("{} did not start within {} s", C::LABEL, limit.as_secs())
                    };
                    let tail = self.stderr_tail();
                    self.pending
                        .push_back(Err(unavailable(format!("{said}{tail}"))));
                }
            }
        }
    }
}

impl<C: Cli> Drop for Segment<C> {
    fn drop(&mut self) {
        // The tree first, so a call held on the route never reaches a live process.
        self.tree.kill();
        for task in self.tasks.iter().chain(&self.stderr_task) {
            task.abort();
        }
        self.endpoint.unregister(&self.run, &self.route);
        for file in &self.files {
            // Small files in the app's own folder; they hold no secret.
            let _ = std::fs::remove_file(file);
        }
    }
}

#[cfg(test)]
#[path = "segment_tests.rs"]
mod tests;
