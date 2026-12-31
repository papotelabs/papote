//! What [`crate::claude_status::ServerClaudeStatus`] shares with the tasks it starts: the last
//! `/usage` reading and the refresh's Detect, each run in a task of its own
//! ([`crate::joined_task`]), one at a time, joined by the requests that ask while it runs. A
//! task's result is kept by its end even when the request that started it answered already, and
//! that end always clears the task's slot (a panic and a dropped task included), so no answer
//! stays `planPending` once nothing runs.
//!
//! A reading is stale-while-revalidate: when a plan is known already (the last `/usage` plan,
//! or else the conversations' reports), a request starts or joins the reading without waiting
//! for it and answers that plan with `planPending`. A refresh's Detect is always waited for, and
//! a reading only when no plan is known at all.
//!
//! A request waits for a task at most until [`STATUS_BUDGET`] after the task's origin, never
//! from its own arrival: a plugin's handler calls queue one after another, so a call queued
//! behind the one that started the work has been waiting since then, and the plugin host's limit
//! counts that wait. A reading's origin is the start of a refresh that started less than
//! [`STATUS_BUDGET`] before it or still runs (the refresh's `cli.inspect` and the `quota.read`
//! queued behind it end within one budget), else its own start.

use crate::claude_status::{REFRESH_EVERY, STATUS_BUDGET, USAGE_EVERY, UsageReader, detect_failed};
use crate::joined_task::{self, Running};
use crate::provider_admin::ProviderAdmin;
use papote_core::outside::PlanUsage;
use papote_core::plugin::claude_status::ClaudeStatusUnavailable;
use papote_core::provider_list::ClaudeCheck;
use papote_core::store::Store;
use papote_core::time::Timestamp;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::time::Instant;

/// The `/usage` readings: the last plan and the one running, if any.
#[derive(Default)]
struct Reading {
    /// When the last reading started, successful or not.
    tried: Option<Instant>,
    /// The last plan read, `reported_at` set.
    plan: Option<PlanUsage>,
    /// A failure was logged and no success since: not logged again.
    failure_logged: bool,
    /// The reading under way, with the instant until which requests may wait for it: a request
    /// joins it rather than start another.
    running: Option<(Instant, Running)>,
}

/// The refreshes: when the last started, the one running, and how the last one ended.
#[derive(Default)]
struct Refreshing {
    /// When the last refresh started.
    last: Option<Instant>,
    /// The refresh under way, with when it started.
    running: Option<(Instant, Running)>,
    /// The last refresh that ended: when it started, and its Detect's failure if it failed.
    ended: Option<(Instant, Result<(), ClaudeStatusUnavailable>)>,
}

/// How a request's refresh went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refreshed {
    /// Not asked, or one ran less than [`REFRESH_EVERY`] ago: nothing ran for this request.
    Skipped,
    /// The Detect that started then ended in time, applied.
    Done(Instant),
    /// The Detect is still running past the request's deadline: the detection held answers,
    /// and the refresh reads `/usage` once its Detect ends.
    Late,
}

impl Refreshed {
    /// When the refresh this request waited for started, if one ended for it.
    pub(crate) fn started(self) -> Option<Instant> {
        match self {
            Self::Done(started) => Some(started),
            Self::Skipped | Self::Late => None,
        }
    }
}

/// The state behind `claude.status`, shared with the tasks it starts.
pub(crate) struct Inner {
    pub(crate) store: Arc<dyn Store>,
    pub(crate) providers: Arc<ProviderAdmin>,
    reader: Arc<dyn UsageReader>,
    reading: Mutex<Reading>,
    refreshing: Mutex<Refreshing>,
}

/// Never held across an await; a panic elsewhere leaves the data whole (each write is one
/// assignment), so a poisoned lock is read as it is.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// The `claude` that `/usage` may run: only a signed-in one with no problem.
pub(crate) fn program_of(check: &ClaudeCheck) -> Option<PathBuf> {
    let usable = check.sign_in.is_some() && check.problem.is_none();
    check.path.clone().filter(|_| usable)
}

impl Inner {
    pub(crate) fn new(
        store: Arc<dyn Store>,
        providers: Arc<ProviderAdmin>,
        reader: Arc<dyn UsageReader>,
    ) -> Self {
        Self {
            store,
            providers,
            reader,
            reading: Mutex::default(),
            refreshing: Mutex::default(),
        }
    }

    /// Runs the provider Detect for a `refresh`, unless one ran less than [`REFRESH_EVERY`]
    /// ago; one running is joined. Waits for it until `deadline`, and at most [`STATUS_BUDGET`]
    /// after the refresh started (see the module): past it, [`Refreshed::Late`],
    /// and the Detect goes on, then reads `/usage` itself. A failed Detect is the error of the
    /// requests that waited for it, and logged.
    pub(crate) async fn refresh(
        self: &Arc<Self>,
        deadline: Instant,
    ) -> Result<Refreshed, ClaudeStatusUnavailable> {
        let (started, running) = {
            let mut refreshing = lock(&self.refreshing);
            match &refreshing.running {
                Some((started, running)) => (*started, running.clone()),
                None if refreshing.last.is_some_and(|t| t.elapsed() < REFRESH_EVERY) => {
                    return Ok(Refreshed::Skipped);
                }
                None => {
                    let started = Instant::now();
                    let running = self.start_refresh(started);
                    refreshing.last = Some(started);
                    refreshing.running = Some((started, running.clone()));
                    (started, running)
                }
            }
        };
        if !running
            .ended_by(deadline.min(started + STATUS_BUDGET))
            .await
        {
            return Ok(Refreshed::Late);
        }
        match &lock(&self.refreshing).ended {
            Some((at, Err(e))) if *at == started => Err(e.clone()),
            _ => Ok(Refreshed::Done(started)),
        }
    }

    /// The refresh's task: the Detect, then, once applied, a `/usage` reading newer than it.
    fn start_refresh(self: &Arc<Self>, started: Instant) -> Running {
        let (work, end) = (self.clone(), self.clone());
        joined_task::spawn(
            async move {
                work.providers.detect().await.map_err(detect_failed)?;
                let (check, _) = work.providers.claude().await;
                if let Some(program) = program_of(&check) {
                    // Started, not waited for: the requests join it.
                    work.start_reading(&program, Some(started));
                }
                Ok::<(), ClaudeStatusUnavailable>(())
            },
            move |out| {
                let result = out.unwrap_or_else(|| {
                    Err(ClaudeStatusUnavailable(
                        "the detection ended without an answer".into(),
                    ))
                });
                if let Err(e) = &result {
                    eprintln!("papote-server: claude.status: a refresh's Detect failed: {e}");
                }
                let mut refreshing = lock(&end.refreshing);
                refreshing.running = None;
                refreshing.ended = Some((started, result));
            },
        )
    }

    /// The plan `/usage` last gave, and whether a reading still runs as this answers. Read
    /// again when the reading is older than [`USAGE_EVERY`], or than the refresh that started
    /// at `refreshed`, and never without a signed-in `claude` (`program`). A reading under way
    /// is joined, never doubled. When a plan is known already (the last one `/usage` gave, or
    /// `reported` by the conversations), it is not waited for: the caller answers that plan as
    /// pending and a later request gets the new one. Else it is waited for until `deadline`
    /// and at most until the instant it keeps (see the module), then answered as still
    /// running. A failure keeps the previous plan and is logged once.
    pub(crate) async fn usage_plan(
        self: &Arc<Self>,
        program: Option<&Path>,
        refreshed: Option<Instant>,
        reported: bool,
        deadline: Instant,
    ) -> (Option<PlanUsage>, bool) {
        let Some(program) = program else {
            return (None, false);
        };
        if let Some((until, running)) = self.start_reading(program, refreshed) {
            let known = reported || lock(&self.reading).plan.is_some();
            if !known {
                running.ended_by(deadline.min(until)).await;
            }
        }
        let reading = lock(&self.reading);
        (reading.plan.clone(), reading.running.is_some())
    }

    /// Where a reading starting now counts its wait from: a refresh's start when it still runs
    /// or started less than [`STATUS_BUDGET`] ago, else now.
    fn wait_origin(&self) -> Instant {
        let now = Instant::now();
        let refreshing = lock(&self.refreshing);
        match (&refreshing.running, refreshing.last) {
            (Some((started, _)), _) => *started,
            (None, Some(started)) if now.saturating_duration_since(started) < STATUS_BUDGET => {
                started
            }
            _ => now,
        }
    }

    /// The reading under way, else a new one when one is due, else `None`; with the instant
    /// until which requests may wait for it.
    fn start_reading(
        self: &Arc<Self>,
        program: &Path,
        refreshed: Option<Instant>,
    ) -> Option<(Instant, Running)> {
        // Before the reading's lock: the two are never held together.
        let origin = self.wait_origin();
        let mut reading = lock(&self.reading);
        if let Some(running) = &reading.running {
            return Some(running.clone());
        }
        let due = reading.tried.is_none_or(|t| match refreshed {
            Some(started) => t < started,
            None => t.elapsed() >= USAGE_EVERY,
        });
        if !due {
            return None;
        }
        reading.tried = Some(Instant::now());
        let (work, end) = (self.clone(), self.clone());
        let (program, shown) = (program.to_owned(), program.display().to_string());
        let running = joined_task::spawn(
            async move { work.reader.read(&program).await },
            move |out| end.finish_reading(out.flatten(), &shown),
        );
        let joined = (origin + STATUS_BUDGET, running);
        reading.running = Some(joined.clone());
        Some(joined)
    }

    /// Keeps what the reading of `claude` at `program` gave (`None`: no plan, a panic or a
    /// dropped task) and frees the slot for the next one.
    fn finish_reading(&self, plan: Option<PlanUsage>, program: &str) {
        let mut reading = lock(&self.reading);
        reading.running = None;
        match plan {
            Some(mut plan) => {
                plan.reported_at = Some(now());
                reading.plan = Some(plan);
                reading.failure_logged = false;
            }
            None if !reading.failure_logged => {
                reading.failure_logged = true;
                eprintln!(
                    "papote-server: claude -p /usage gave no plan ({program}); the plan comes from the conversations' reports"
                );
            }
            None => {}
        }
    }
}

fn now() -> Timestamp {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    Timestamp(i64::try_from(ms).unwrap_or(i64::MAX))
}
