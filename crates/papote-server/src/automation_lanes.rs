//! The places automated runs take (wiki: Automated notes › Limits, "Runs at once, all of
//! Papote"), and what a run does in one.
//!
//! At most `automationConcurrency` runs go on at once across every workspace: each goes on a
//! **lane**, a task that runs one job, then the next one waiting, and ends when none waits.
//! A job that finds no lane free waits its turn; an automation has one job at most, running
//! or waiting, so a second one for it is refused ([`Submitted::Refused`]).
//!
//! A job, on its lane ([`Scheduler::run`]):
//! 1. is dropped when its automation changed or lost its approval while it waited, when
//!    something now holds it back (the facts read again, the plugin's grant included), or
//!    when the plugin's file no longer holds the definition approved (`automation.current`);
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
use papote_core::ids::RunId;
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::oneshot;

/// Where a **Run now** hears how its run started: `true` once recorded, `false` when the
/// automation had a run going after all, or why none started.
type Tell = oneshot::Sender<Result<bool, String>>;

/// Why a job of an approval turned off since is not run.
const TURNED_OFF: &str = "the automation was turned off since the run was asked for";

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
    /// [`Scheduler::generation`] of `at` when the job was made: a job of an approval turned off
    /// since never runs, the same definition approved again notwithstanding.
    pub generation: u64,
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
    /// `automationConcurrency` now. Read under the places' lock, so each decision on a lane
    /// counts with the limit of that moment: the settings' own lock is a leaf (it never waits
    /// on the scheduler), so the order places → settings cannot deadlock.
    fn lanes_allowed(&self) -> usize {
        let allowed = self.ports.general.general().automation_concurrency_now();
        usize::try_from(allowed).unwrap_or(usize::MAX)
    }

    /// Hands in a job: a lane when one is free, else a wait for one.
    pub(crate) fn submit(&self, job: Job) -> Submitted {
        let mut places = held(&self.places);
        if !places.held.insert(job.at.clone()) {
            return Submitted::Refused;
        }
        if places.lanes >= self.lanes_allowed() {
            places.waiting.push_back(job);
            return Submitted::Waiting;
        }
        places.lanes += 1;
        drop(places);
        self.open_lane(job);
        Submitted::Started
    }

    /// **Run now** of the approval standing at `generation` ([`Scheduler::generation`]): a place
    /// like any run's, and no due time moved. With a place free, it answers once the run is
    /// recorded as started; with none, the run waits and `true` is answered at once. Refused
    /// while the scheduler has not begun. A job of an approval turned off since never runs.
    pub(crate) async fn run_now_of(
        &self,
        at: &AutomationRef,
        automation: &Automation,
        generation: u64,
    ) -> Result<bool, String> {
        self.begin()
            .await
            .map_err(|e| format!("automations are not ready yet: {e}"))?;
        let facts = self.ports.facts.facts(&at.workspace, &at.plugin).await;
        if let Some(blocked) = facts.blocked(automation) {
            return Err(blocked.to_string());
        }
        let (tell, told) = oneshot::channel();
        let job = Job {
            at: at.clone(),
            automation: automation.clone(),
            due: false,
            tell: Some(tell),
            generation,
        };
        match self.submit(job) {
            Submitted::Refused => Ok(false),
            Submitted::Waiting => Ok(true),
            Submitted::Started => told
                .await
                .unwrap_or_else(|_| Err("the run ended before it was recorded".to_owned())),
        }
    }

    /// Gives waiting jobs the lanes a raised `automationConcurrency` allows.
    pub(crate) fn fill_places(&self) {
        loop {
            let job = {
                let mut places = held(&self.places);
                if places.lanes >= self.lanes_allowed() {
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
            // On a task of its own: a launcher that panics ends its run, never the lane. The
            // run it recorded as started, if any, is known here to be failed.
            let recorded: Arc<Mutex<Option<RunId>>> = Arc::default();
            let scheduler = self.clone();
            let kept = recorded.clone();
            let run = tokio::spawn(async move { scheduler.run(job, &kept).await });
            if let Err(e) = run.await {
                let (key, ws) = (&at.key, &at.workspace);
                eprintln!("papote-server: automations: the run of {key} in {ws} broke: {e}");
                let left = held(&recorded).take();
                if let Some(run) = left {
                    self.fail_left_open(&at, &run).await;
                }
            }
            let next = {
                let mut places = held(&self.places);
                places.held.remove(&at);
                let next = if places.lanes > self.lanes_allowed() {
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

    /// One job, from the launcher's start to the run recorded as ended. The run recorded as
    /// started is put in `recorded` at once.
    async fn run(&self, job: Job, recorded: &Mutex<Option<RunId>>) {
        let Job {
            at,
            automation,
            due,
            tell,
            generation,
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
            generation,
            tell: Mutex::new(tell),
            opened: Mutex::default(),
            recorded,
        };
        let launchable = if self.generation(&at) == generation {
            self.may_launch(&automations, &at, &automation).await
        } else {
            Err(TURNED_OFF.to_owned())
        };
        if let Err(why) = launchable {
            let (key, ws) = (&at.key, &at.workspace);
            eprintln!("papote-server: automations: the run of {key} in {ws} not launched: {why}");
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
        self.close(&automations, &at, &automation, opened, outcome)
            .await;
    }

    /// Whether the job for `automation` may still launch now, as it may have waited for its
    /// place: it is still the one listed for `at`, approved on this computer; nothing holds
    /// it back now (the facts read again, the plugin's grant of `capability:automation`
    /// included); and the plugin's file holds that definition now (a teammate's edit not
    /// yet synced never runs the old prompt). Else why not.
    async fn may_launch(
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
        let facts = self.ports.facts.facts(&at.workspace, &at.plugin).await;
        if let Some(blocked) = facts.blocked(automation) {
            return Err(blocked.to_string());
        }
        automations.still_current(at, &hash).await
    }

    /// The launcher returned for the run `opened` of `automation`: the plugin writes the
    /// output, the run is recorded as ended, the runs past `automationRunsKept` are purged
    /// and the plugin told.
    async fn close(
        &self,
        automations: &Automations,
        at: &AutomationRef,
        automation: &Automation,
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
            // The definition it ran: a plugin whose automation changed since drops the output.
            hash: Some(automation.hash()),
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
        // `false`: already ended (stopped) or gone (turned off meanwhile); that end stands. A
        // failure keeps the end, written again by run id on the timer; the plugin, which may
        // have saved the output already, is not sent `automation.finished` again.
        if let Err(e) = store.end_automation_run(&opened.run, end.clone()).await {
            eprintln!("papote-server: automations: the end of the run of {key} in {ws}: {e}");
            self.end_later(at, &opened.run, end);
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

    /// The run `run` of `at` broke (its launcher panicked) and may be left recorded as going,
    /// which would hold its automation back until the next start: it is failed now, it alone,
    /// never a later run of `at`. One no longer in the history (turned off meanwhile) is done.
    /// A history that cannot be read keeps the run for the timer to try again
    /// ([`Scheduler::fail_broken_again`]); an end that cannot be written is written again as
    /// any run's ([`Scheduler::end_later`]). While that run stays open, the store admits no
    /// other run of `at`.
    async fn fail_left_open(&self, at: &AutomationRef, run: &RunId) {
        let store = &self.ports.store;
        let runs = match store.automation_runs(at).await {
            Ok(runs) => runs,
            Err(e) => {
                let (key, ws) = (&at.key, &at.workspace);
                eprintln!(
                    "papote-server: automations: the broken run of {key} in {ws} (tried again): {e}"
                );
                held(&self.broken).insert(run.clone(), at.clone());
                return;
            }
        };
        let open = runs.iter().any(|r| &r.run == run && r.end.is_none());
        if open {
            let end = RunEnd {
                at: self.ports.clock.now(),
                ok: false,
                error: Some("The run ended unexpectedly".to_owned()),
            };
            if let Err(e) = store.end_automation_run(run, end.clone()).await {
                eprintln!("papote-server: automations: a broken run could not be ended: {e}");
                self.end_later(at, run, end);
            }
        }
        if let Some(automations) = self.ports.automations.upgrade() {
            let changed = std::slice::from_ref(&at.key);
            automations
                .notify_changed(&at.workspace, &at.plugin, changed)
                .await;
        }
    }

    /// [`Scheduler::fail_left_open`] again for each broken run whose history could not be
    /// read; those still unreadable are kept for the next tick.
    pub(crate) async fn fail_broken_again(&self) {
        let broken: Vec<(RunId, AutomationRef)> = std::mem::take(&mut *held(&self.broken))
            .into_iter()
            .collect();
        for (run, at) in broken {
            self.fail_left_open(&at, &run).await;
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
    /// The job's [`Job::generation`].
    generation: u64,
    tell: Mutex<Option<Tell>>,
    /// The run recorded as started.
    opened: Mutex<Option<OpenedRun>>,
    /// Its id, kept by the lane for a launcher that panics.
    recorded: &'a Mutex<Option<RunId>>,
}

impl Opening<'_> {
    /// Tells who waits, once; nobody may be waiting.
    fn tell(&self, started: Result<bool, String>) {
        if let Some(tell) = held(&self.tell).take() {
            let _ = tell.send(started);
        }
    }

    /// What **Run now** hears when the store refused to record the run approved as
    /// `approved`: an error when that approval is gone, `Ok(false)` (not started, a run is
    /// going) when it still stands.
    async fn refused_why(&self, approved: &str) -> Result<bool, String> {
        let store = &self.scheduler.ports.store;
        let (ws, plugin) = (&self.at.workspace, &self.at.plugin);
        match store.automation_approvals(ws, plugin).await {
            Ok(now) if now.get(&self.at.key).map(String::as_str) == Some(approved) => Ok(false),
            Ok(_) => Err("the automation is no longer approved on this computer".to_owned()),
            Err(e) => Err(e.to_string()),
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
        let approved = self.automation.hash();
        // Turned off since the job was made, then maybe approved again: not this job's run.
        if self.scheduler.generation(self.at) != self.generation {
            self.tell(Err(TURNED_OFF.to_owned()));
            return false;
        }
        match ports.store.start_automation_run(&record, &approved).await {
            // Turned off while the start was written, then approved again: the store took it
            // under the approval given since, which is not this job's. It ends at once.
            Ok(true) if self.scheduler.generation(self.at) != self.generation => {
                let end = RunEnd {
                    at: ports.clock.now(),
                    ok: false,
                    error: Some(TURNED_OFF.to_owned()),
                };
                if ports
                    .store
                    .end_automation_run(&run.run, end.clone())
                    .await
                    .is_err()
                {
                    self.scheduler.end_later(self.at, &run.run, end);
                }
                self.tell(Err(TURNED_OFF.to_owned()));
                return false;
            }
            Ok(true) => {}
            // Refused: the approval is gone or changed (a revoke came first), or a run is
            // going after all (the store's word), or a launcher opened twice.
            Ok(false) => {
                self.tell(self.refused_why(&approved).await);
                return false;
            }
            Err(e) => {
                self.tell(Err(e.to_string()));
                return false;
            }
        }
        *held(self.recorded) = Some(run.run.clone());
        *held(&self.opened) = Some(run);
        if self.due {
            let trigger = &self.automation.trigger;
            self.scheduler
                .count_from(self.at, trigger, &approved, self.generation, started_at)
                .await;
        }
        let changed = std::slice::from_ref(&self.at.key);
        let (ws, plugin) = (&self.at.workspace, &self.at.plugin);
        self.automations.notify_changed(ws, plugin, changed).await;
        self.tell(Ok(true));
        true
    }
}
