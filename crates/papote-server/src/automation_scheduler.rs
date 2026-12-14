//! The automations' scheduler (wiki: Automated notes › Triggers and the schedule): one per
//! server, it decides when each approved automation runs and gives each run a place.
//!
//! - **It knows the automations plugins listed** (`automation.sync`), kept by the core's
//!   [`Automations`]. At the server's start it wakes the plugins granted
//!   `capability:automation`, so they list theirs without a view having opened.
//! - **It looks** at each plugin's automations ([`Scheduler::look_at`]): when the plugin
//!   lists them or the person approves one (the core tells it, [`RunStarter::review`]), and
//!   on its own timer ([`Scheduler::spawn`]). A look keeps each approved automation's next
//!   due time in the store ([`papote_core::automation::schedule::look`]), so a restart finds
//!   it, and starts what came due. The first look at a plugin since the server started is
//!   the catch-up: what came due while Papote was closed runs once, and the **At Papote
//!   start** ones run. A plugin reload, a window reload or a workspace switch only bring
//!   later looks.
//! - **A due time that comes while the automation still runs** (or waits for a place) is
//!   skipped: recorded, never queued, and the next is computed as if it had run.
//! - **Nothing blocked runs** ([`RunFacts::blocked`]); the next due time is tried again.
//! - **Run now** ([`RunStarter::start_run`]) takes a place like a due run, and moves no due
//!   time.
//!
//! The places and what a run does in one are in [`crate::automation_lanes`]. Before anything
//! else, the runs a closed Papote left open are failed ([`Scheduler::begin`]).

use crate::automation_lanes::{Job, Places, Submitted};
use async_trait::async_trait;
use papote_core::automation::schedule::{self, LocalZone, Seen};
use papote_core::automation::{
    Automation, AutomationRef, AutomationSchedule, AutomationStore, Automations, RunFacts,
    RunLauncher, RunStarter, Trigger,
};
use papote_core::general::GeneralSource;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::names::PluginId;
use papote_core::time::{Clock, Timestamp};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tokio::sync::{Notify, OnceCell, oneshot};
use tokio::task::JoinHandle;

/// The longest the timer waits between two looks: a zone change or a clock set is noticed
/// within it.
const LONGEST_WAIT: Duration = Duration::from_secs(30);
/// The shortest it waits, so a due time it could not handle is not retried in a loop.
const SHORTEST_WAIT: Duration = Duration::from_millis(250);

/// What the scheduler asks about where automations would run.
#[async_trait]
pub(crate) trait FactSource: Send + Sync {
    /// The facts for the automations of `plugin` in `ws`, read now.
    async fn facts(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> RunFacts;

    /// Every plugin granted `capability:automation`, with its workspace: those to wake at
    /// the server's start.
    async fn holders(&self) -> Vec<(WorkspaceSlug, PluginId)>;
}

/// What the scheduler works through.
pub(crate) struct Ports {
    /// The approvals, runs and schedules.
    pub store: Arc<dyn AutomationStore>,
    /// The automations listed, and the way to their plugins. Weak: the service holds the
    /// scheduler as its [`RunStarter`].
    pub automations: Weak<Automations>,
    /// What runs an automation once (slice 1d: the engine's unattended turn).
    pub launcher: Arc<dyn RunLauncher>,
    /// Now.
    pub clock: Arc<dyn Clock>,
    /// This computer's local time, for daily triggers.
    pub zone: Arc<dyn LocalZone>,
    /// Why an automation cannot run at all.
    pub facts: Arc<dyn FactSource>,
    /// `automationConcurrency` and `automationRunsKept`, read at each use.
    pub general: Arc<dyn GeneralSource>,
}

/// What the looks remember since the server started. Its lock is held over each look and
/// each write of a schedule, so two looks never both start the same due run.
#[derive(Default)]
pub(crate) struct Book {
    /// The plugins looked at: the first look at one is the catch-up.
    looked_at: HashSet<(WorkspaceSlug, PluginId)>,
    /// What the last look at each automation remembered.
    seen: HashMap<AutomationRef, Seen>,
}

/// The scheduler. One per server; nothing runs before [`Scheduler::begin`].
pub struct Scheduler {
    pub(crate) ports: Ports,
    /// Itself, for the tasks its runs go on.
    pub(crate) me: Weak<Scheduler>,
    begun: OnceCell<()>,
    pub(crate) book: tokio::sync::Mutex<Book>,
    pub(crate) places: Mutex<Places>,
    /// Wakes the timer when a look outside it changed a due time.
    wake: Notify,
}

impl Scheduler {
    /// A scheduler over `ports`, not yet looking at anything.
    pub(crate) fn new(ports: Ports) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            ports,
            me: me.clone(),
            begun: OnceCell::new(),
            book: tokio::sync::Mutex::default(),
            places: Mutex::default(),
            wake: Notify::new(),
        })
    }

    /// Once, before anything else the scheduler does: the runs left open by a Papote that
    /// closed are failed ("Papote closed during the run"). They are not run again for that:
    /// only a due time starts a run.
    pub(crate) async fn begin(&self) {
        let fail_open = || async {
            let now = self.ports.clock.now();
            match self.ports.store.fail_open_automation_runs(now).await {
                Ok(failed) if failed.is_empty() => {}
                Ok(failed) => eprintln!(
                    "papote-server: automations: {} run(s) were going when Papote closed",
                    failed.len()
                ),
                Err(e) => eprintln!(
                    "papote-server: automations: the runs left open could not be failed: {e}"
                ),
            }
        };
        self.begun.get_or_init(fail_open).await;
    }

    /// The timer: begins, wakes the plugins that may list automations, then looks at every
    /// automation at each due time, at least every [`LONGEST_WAIT`]. Call it once the server
    /// has started and the workspaces' plugins are read. It runs for the process's life.
    pub fn spawn(self: &Arc<Self>) -> JoinHandle<()> {
        let scheduler = self.clone();
        tokio::spawn(async move {
            scheduler.begin().await;
            scheduler.wake_plugins().await;
            loop {
                let soonest = scheduler.tick().await;
                let now = scheduler.ports.clock.now();
                let wait = soonest.map_or(LONGEST_WAIT, |due| {
                    let ms = u64::try_from(due.0.saturating_sub(now.0)).unwrap_or(0);
                    Duration::from_millis(ms).clamp(SHORTEST_WAIT, LONGEST_WAIT)
                });
                tokio::select! {
                    () = tokio::time::sleep(wait) => {}
                    () = scheduler.wake.notified() => {}
                }
            }
        })
    }

    /// Settings › General changed: the timer looks again now, so a raised
    /// `automationConcurrency` gives waiting runs their places at once.
    pub(crate) fn settings_changed(&self) {
        self.wake.notify_one();
    }

    /// Starts, in the background, the backend of each plugin granted `capability:automation`:
    /// it lists its automations when it starts, which brings the first look at them.
    async fn wake_plugins(&self) {
        let Some(automations) = self.ports.automations.upgrade() else {
            return;
        };
        let holders = self.ports.facts.holders().await;
        if holders.is_empty() {
            return;
        }
        tokio::spawn(async move {
            let waking = holders
                .iter()
                .map(|(ws, plugin)| automations.wake(ws, plugin));
            let woken = futures_util::future::join_all(waking).await;
            for ((ws, plugin), woken) in holders.iter().zip(woken) {
                if let Err(e) = woken {
                    eprintln!(
                        "papote-server: automations: {plugin} in {ws} could not be started \
                         to list its automations: {e}"
                    );
                }
            }
        });
    }

    /// One look at every automation listed: what came due starts or is skipped, and waiting
    /// runs take the places a raised `automationConcurrency` opened. Answers the soonest due
    /// time kept, for the timer.
    pub(crate) async fn tick(&self) -> Option<Timestamp> {
        self.begin().await;
        self.fill_places();
        let automations = self.ports.automations.upgrade()?;
        let mut soonest = None;
        for (ws, plugin) in automations.listed_pairs() {
            let next = self.look_at(&automations, &ws, &plugin, true).await;
            soonest = [soonest, next].into_iter().flatten().min();
        }
        soonest
    }

    /// Looks at the automations `plugin` lists in `ws`: sets each approved one's next due
    /// time, drops the schedule of one no longer approved, and starts or skips what came
    /// due. With `tell`, the plugin is sent the states that changed; without, the caller
    /// sends them. Answers the soonest due time kept.
    async fn look_at(
        &self,
        automations: &Automations,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        tell: bool,
    ) -> Option<Timestamp> {
        let listed = automations.listed_by(ws, plugin);
        if listed.is_empty() {
            return None;
        }
        let mut book = self.book.lock().await;
        let store = &self.ports.store;
        let kept = match (
            store.automation_approvals(ws, plugin).await,
            store.automation_schedules(ws, plugin).await,
        ) {
            (Ok(approvals), Ok(schedules)) => (approvals, schedules),
            (Err(e), _) | (_, Err(e)) => {
                eprintln!("papote-server: automations: {plugin} in {ws} not looked at: {e}");
                return None;
            }
        };
        let (approvals, schedules) = kept;
        let first = book.looked_at.insert((ws.clone(), plugin.clone()));
        // Read only when something came due: most looks find nothing.
        let mut facts: Option<RunFacts> = None;
        let (mut changed, mut soonest) = (Vec::new(), None);
        for automation in &listed {
            let at = AutomationRef {
                workspace: ws.clone(),
                plugin: plugin.clone(),
                key: automation.key.clone(),
            };
            let kept = schedules.get(&at.key).copied().unwrap_or_default();
            let approved = approvals.get(&at.key) == Some(&automation.hash());
            if !approved {
                // Not running on this computer: nothing is due, and a later approval starts
                // from then.
                book.seen.remove(&at);
                if kept != AutomationSchedule::default()
                    && self.keep(&at, AutomationSchedule::default()).await
                {
                    changed.push(at.key);
                }
                continue;
            }
            let now = self.ports.clock.now();
            let zone = self.ports.zone.as_ref();
            let last = book.seen.get(&at).copied();
            let look = schedule::look(&automation.trigger, kept.next_due, last, now, zone);
            book.seen.insert(at.clone(), look.seen);
            let mut next = AutomationSchedule {
                next_due: look.next_due,
                ..kept
            };
            let at_start = first && automation.trigger == Trigger::Start;
            if look.came_due.is_some() || at_start {
                if facts.is_none() {
                    facts = Some(self.ports.facts.facts(ws, plugin).await);
                }
                let blocked = facts.as_ref().and_then(|f| f.blocked(automation));
                // Blocked: not run, and tried again at the next due time.
                if blocked.is_none() && !self.start_due(&at, automation) {
                    // Its last run is still going: skipped, never queued.
                    next.last_skipped = look.came_due.or(next.last_skipped);
                }
            }
            if next != kept && self.keep(&at, next).await {
                changed.push(at.key);
            }
            soonest = [soonest, next.next_due].into_iter().flatten().min();
        }
        drop(book);
        if tell && !changed.is_empty() {
            automations.notify_changed(ws, plugin, &changed).await;
        }
        soonest
    }

    /// Gives the due run of `at` a place, or a wait for one; `false` when the automation
    /// already runs or waits.
    fn start_due(&self, at: &AutomationRef, automation: &Automation) -> bool {
        let job = Job {
            at: at.clone(),
            automation: automation.clone(),
            due: true,
            tell: None,
        };
        !matches!(self.submit(job), Submitted::Refused)
    }

    /// Writes the schedule of `at`; `false`, logged, when the store failed.
    async fn keep(&self, at: &AutomationRef, schedule: AutomationSchedule) -> bool {
        match self.ports.store.set_automation_schedule(at, schedule).await {
            Ok(()) => true,
            Err(e) => {
                let (key, ws) = (&at.key, &at.workspace);
                eprintln!("papote-server: automations: the schedule of {key} in {ws}: {e}");
                false
            }
        }
    }

    /// The run a due time of `at` started is recorded as started at `started`: "every N
    /// hours" counts from there, so a run that waited for a place does not bring the next
    /// one closer. Other triggers keep what the look computed.
    pub(crate) async fn count_from(
        &self,
        at: &AutomationRef,
        trigger: &Trigger,
        started: Timestamp,
    ) {
        if !matches!(trigger, Trigger::Every { .. }) {
            return;
        }
        let _book = self.book.lock().await;
        let schedules = self
            .ports
            .store
            .automation_schedules(&at.workspace, &at.plugin);
        let Ok(schedules) = schedules.await else {
            return;
        };
        let kept = schedules.get(&at.key).copied().unwrap_or_default();
        let next = AutomationSchedule {
            next_due: schedule::next_due(trigger, started, self.ports.zone.as_ref()),
            ..kept
        };
        if next != kept {
            self.keep(at, next).await;
        }
    }
}

#[async_trait]
impl RunStarter for Scheduler {
    /// **Run now**: a place like any run's, and no due time moved. With a place free, it
    /// answers once the run is recorded as started; with none, the run waits and `true` is
    /// answered at once.
    async fn start_run(&self, at: &AutomationRef, automation: &Automation) -> Result<bool, String> {
        self.begin().await;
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
        };
        match self.submit(job) {
            Submitted::Refused => Ok(false),
            Submitted::Waiting => Ok(true),
            Submitted::Started => told
                .await
                .unwrap_or_else(|_| Err("the run ended before it was recorded".to_owned())),
        }
    }

    async fn review(&self, ws: &WorkspaceSlug, plugin: &PluginId) {
        self.begin().await;
        if let Some(automations) = self.ports.automations.upgrade() {
            self.look_at(&automations, ws, plugin, false).await;
            self.wake.notify_one();
        }
    }

    async fn run_facts(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Option<RunFacts> {
        Some(self.ports.facts.facts(ws, plugin).await)
    }
}

#[cfg(test)]
#[path = "automation_lanes_tests.rs"]
mod lanes_tests;
#[cfg(test)]
#[path = "automation_scheduler_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "automation_scheduler_world.rs"]
mod world;
