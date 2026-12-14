//! The places automated runs take (wiki: Automated notes › Limits, "Runs at once, all of
//! Papote"), and what a run does in one.
//!
//! At most `automationConcurrency` runs go on at once across every workspace: each goes on a
//! **lane**, a task that runs one job, then the next one waiting, and ends when none waits.
//! A job that finds no lane free waits its turn; an automation has one job at most, running
//! or waiting, so a second one for it is refused ([`Submitted::Refused`]).
//!
//! A job, on its lane ([`Scheduler::run`]):
//! 1. is dropped when its automation changed or lost its approval while it waited;
//! 2. is handed to the [`RunLauncher`](papote_core::automation::RunLauncher), which opens the
//!    run: the scheduler records it as started and tells the plugin (`automation.changed`);
//! 3. when the launcher returns, the plugin is sent `automation.finished` and writes the
//!    output: one it could not write fails the run;
//! 4. the run is recorded as ended, the runs past `automationRunsKept` are purged with their
//!    conversations, and the plugin is told again.

use crate::automation_scheduler::Scheduler;
use async_trait::async_trait;
use papote_core::automation::{
    Automation, AutomationFinished, AutomationRef, AutomationRun, Automations, OpenedRun, RunEnd,
    RunOpened, RunOutcome,
};
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::oneshot;

/// Where a **Run now** hears how its run started: `true` once recorded, `false` when the
/// automation had a run going after all, or why none started.
type Tell = oneshot::Sender<Result<bool, String>>;

/// One run to make.
pub(crate) struct Job {
    /// The automation.
    pub at: AutomationRef,
    /// As it was listed and approved when the job was made.
    pub automation: Automation,
    /// Whether a due time made it (not **Run now**): "every N hours" then counts from its
    /// start.
    pub due: bool,
    /// Who waits to hear that it started, if any.
    pub tell: Option<Tell>,
}

/// The lanes going and the jobs waiting for one.
#[derive(Default)]
pub(crate) struct Places {
    lanes: usize,
    waiting: VecDeque<Job>,
    /// The automations with a job, running or waiting.
    held: HashSet<AutomationRef>,
}

/// What became of a job handed in.
pub(crate) enum Submitted {
    /// It took a lane.
    Started,
    /// Every lane is taken: it waits for one.
    Waiting,
    /// Its automation already runs or waits: there is no second job.
    Refused,
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Scheduler {
    fn lanes_allowed(&self) -> usize {
        let allowed = self.ports.general.general().automation_concurrency_now();
        usize::try_from(allowed).unwrap_or(usize::MAX)
    }

    /// Hands in a job: a lane when one is free, else a wait for one.
    pub(crate) fn submit(&self, job: Job) -> Submitted {
        let allowed = self.lanes_allowed();
        let mut places = held(&self.places);
        if !places.held.insert(job.at.clone()) {
            return Submitted::Refused;
        }
        if places.lanes >= allowed {
            places.waiting.push_back(job);
            return Submitted::Waiting;
        }
        places.lanes += 1;
        drop(places);
        self.open_lane(job);
        Submitted::Started
    }

    /// Gives waiting jobs the lanes a raised `automationConcurrency` allows.
    pub(crate) fn fill_places(&self) {
        let allowed = self.lanes_allowed();
        loop {
            let job = {
                let mut places = held(&self.places);
                if places.lanes >= allowed {
                    return;
                }
                let Some(job) = places.waiting.pop_front() else {
                    return;
                };
                places.lanes += 1;
                job
            };
            self.open_lane(job);
        }
    }

    fn open_lane(&self, job: Job) {
        if let Some(scheduler) = self.me.upgrade() {
            tokio::spawn(scheduler.lane(job));
        }
    }

    /// One lane: `job`, then the jobs waiting, one after another; it ends when none waits or
    /// a lowered `automationConcurrency` allows it no longer.
    async fn lane(self: Arc<Self>, mut job: Job) {
        loop {
            let at = job.at.clone();
            // On a task of its own: a launcher that panics ends its run, never the lane.
            let scheduler = self.clone();
            let run = tokio::spawn(async move { scheduler.run(job).await });
            if let Err(e) = run.await {
                let (key, ws) = (&at.key, &at.workspace);
                eprintln!("papote-server: automations: the run of {key} in {ws} broke: {e}");
                self.fail_left_open(&at).await;
            }
            let allowed = self.lanes_allowed();
            let next = {
                let mut places = held(&self.places);
                places.held.remove(&at);
                let next = if places.lanes > allowed {
                    None
                } else {
                    places.waiting.pop_front()
                };
                if next.is_none() {
                    places.lanes -= 1;
                }
                next
            };
            match next {
                Some(waiting) => job = waiting,
                None => return,
            }
        }
    }

    /// One job, from the launcher's start to the run recorded as ended.
    async fn run(&self, job: Job) {
        let Job {
            at,
            automation,
            due,
            tell,
        } = job;
        let Some(automations) = self.ports.automations.upgrade() else {
            return;
        };
        let opening = Opening {
            scheduler: self,
            automations: &automations,
            at: &at,
            automation: &automation,
            due,
            tell: Mutex::new(tell),
            opened: Mutex::default(),
        };
        if let Err(why) = self.still_approved(&automations, &at, &automation).await {
            opening.tell(Err(why));
            return;
        }
        let launcher = self.ports.launcher.clone();
        let outcome = launcher.launch(&at, &automation, &opening).await;
        let Some(opened) = held(&opening.opened).take() else {
            let why = match outcome {
                RunOutcome::Failed { error } => error,
                RunOutcome::Done { .. } => "the run gave an output without being opened".into(),
            };
            let (key, ws) = (&at.key, &at.workspace);
            eprintln!("papote-server: automations: no run of {key} in {ws}: {why}");
            opening.tell(Err(why));
            return;
        };
        self.close(&automations, &at, opened, outcome).await;
    }

    /// Whether `automation` is still the one listed for `at`, approved on this computer: a
    /// job may have waited for its place while the person changed or turned it off.
    async fn still_approved(
        &self,
        automations: &Automations,
        at: &AutomationRef,
        automation: &Automation,
    ) -> Result<(), String> {
        let hash = automation.hash();
        if automations.listed(at).is_none_or(|now| now.hash() != hash) {
            return Err("the automation changed or is no longer listed".to_owned());
        }
        let store = &self.ports.store;
        let approvals = store.automation_approvals(&at.workspace, &at.plugin);
        let approvals = approvals.await.map_err(|e| e.to_string())?;
        if approvals.get(&at.key) != Some(&hash) {
            return Err("the automation is not approved on this computer".to_owned());
        }
        Ok(())
    }

    /// The launcher returned for the run `opened`: the plugin writes the output, the run is
    /// recorded as ended, the runs past `automationRunsKept` are purged and the plugin told.
    async fn close(
        &self,
        automations: &Automations,
        at: &AutomationRef,
        opened: OpenedRun,
        outcome: RunOutcome,
    ) {
        let (text, error) = match outcome {
            RunOutcome::Done { text } => (Some(text), None),
            RunOutcome::Failed { error } => (None, Some(error)),
        };
        let finished = AutomationFinished {
            key: at.key.clone(),
            run: opened.run.clone(),
            conversation: opened.conversation,
            ok: error.is_none(),
            text,
            error: error.clone(),
        };
        // Before the end is recorded: an output the plugin could not write fails the run.
        let written = automations.finished(&at.workspace, &at.plugin, &finished);
        let error = error.or(written.await.err());
        let end = RunEnd {
            at: self.ports.clock.now(),
            ok: error.is_none(),
            error,
        };
        let store = &self.ports.store;
        let (key, ws) = (&at.key, &at.workspace);
        // `false`: already ended (stopped) or gone (turned off meanwhile); that end stands.
        if let Err(e) = store.end_automation_run(&opened.run, end).await {
            eprintln!("papote-server: automations: the end of the run of {key} in {ws}: {e}");
        }
        let kept = self.ports.general.general().automation_runs_kept_now();
        let kept = usize::try_from(kept).unwrap_or(usize::MAX);
        match store.purge_automation_runs(at, kept).await {
            Ok(purged) if purged.is_empty() => {}
            Ok(purged) => automations.forget_runs(&purged).await,
            Err(e) => eprintln!("papote-server: automations: the purge of {key} in {ws}: {e}"),
        }
        let changed = std::slice::from_ref(&at.key);
        automations.notify_changed(ws, &at.plugin, changed).await;
    }

    /// A run that broke (its launcher panicked) may be left recorded as going, which would
    /// hold its automation back until the next start: it is failed now.
    async fn fail_left_open(&self, at: &AutomationRef) {
        let store = &self.ports.store;
        let runs = store.automation_runs(at).await.unwrap_or_default();
        for run in runs.iter().filter(|run| run.end.is_none()) {
            let end = RunEnd {
                at: self.ports.clock.now(),
                ok: false,
                error: Some("The run ended unexpectedly".to_owned()),
            };
            if let Err(e) = store.end_automation_run(&run.run, end).await {
                eprintln!("papote-server: automations: a broken run could not be ended: {e}");
            }
        }
        if let Some(automations) = self.ports.automations.upgrade() {
            let changed = std::slice::from_ref(&at.key);
            automations
                .notify_changed(&at.workspace, &at.plugin, changed)
                .await;
        }
    }
}

/// What the launcher of one job tells its opened run to.
struct Opening<'a> {
    scheduler: &'a Scheduler,
    automations: &'a Automations,
    at: &'a AutomationRef,
    automation: &'a Automation,
    due: bool,
    tell: Mutex<Option<Tell>>,
    /// The run recorded as started.
    opened: Mutex<Option<OpenedRun>>,
}

impl Opening<'_> {
    /// Tells who waits, once; nobody may be waiting.
    fn tell(&self, started: Result<bool, String>) {
        if let Some(tell) = held(&self.tell).take() {
            let _ = tell.send(started);
        }
    }
}

#[async_trait]
impl RunOpened for Opening<'_> {
    async fn opened(&self, run: OpenedRun) -> bool {
        let ports = &self.scheduler.ports;
        let started_at = ports.clock.now();
        let record = AutomationRun {
            automation: self.at.clone(),
            run: run.run.clone(),
            conversation: run.conversation.clone(),
            started_at,
            end: None,
        };
        match ports.store.start_automation_run(&record).await {
            Ok(true) => {}
            // A run is going after all (the store's word), or a launcher opened twice.
            Ok(false) => {
                self.tell(Ok(false));
                return false;
            }
            Err(e) => {
                self.tell(Err(e.to_string()));
                return false;
            }
        }
        *held(&self.opened) = Some(run);
        if self.due {
            let trigger = &self.automation.trigger;
            self.scheduler
                .count_from(self.at, trigger, started_at)
                .await;
        }
        let changed = std::slice::from_ref(&self.at.key);
        let (ws, plugin) = (&self.at.workspace, &self.at.plugin);
        self.automations.notify_changed(ws, plugin, changed).await;
        self.tell(Ok(true));
        true
    }
}
