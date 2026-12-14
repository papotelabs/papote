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
//!   skipped: recorded, never queued, and the next is computed as if it had run. A schedule
//!   the store could not write is kept in memory and written again at the next look, so a
//!   decision taken on a due time stands.
//! - **Nothing blocked runs** ([`RunFacts::blocked`]); the next due time is tried again.
//! - **Run now** ([`RunStarter::start_run`]) takes a place like a due run, and moves no due
//!   time.
//!
//! The places and what a run does in one are in [`crate::automation_lanes`]; what the timer
//! keeps right besides (the start, the cleanups, the facts told again) in
//! [`crate::automation_upkeep`]. Nothing is admitted before the runs a closed Papote left
//! open are failed ([`Scheduler::begin`]).

use crate::automation_lanes::{Job, Places, Submitted};
use crate::automation_upkeep::{FactsSeen, Unended};
use async_trait::async_trait;
use papote_core::automation::schedule::{self, LocalZone, Seen};
use papote_core::automation::{
    Automation, AutomationRef, AutomationSchedule, AutomationStore, Automations, RunFacts,
    RunLauncher, RunStarter, Trigger,
};
use papote_core::general::GeneralSource;
use papote_core::ids::{RunId, WorkspaceSlug};
use papote_core::plugin::names::PluginId;
use papote_core::time::{Clock, Timestamp};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tokio::sync::{Notify, OnceCell, oneshot};
use tokio::task::JoinHandle;

/// The longest the timer waits between two looks: a zone change or a clock set is noticed
/// within it.
pub(crate) const LONGEST_WAIT: Duration = Duration::from_secs(30);
/// The shortest it waits, so a due time it could not handle is not retried in a loop.
const SHORTEST_WAIT: Duration = Duration::from_millis(250);
/// The first wait before a step of the start that failed (the runs left open, a plugin's
/// wake) is tried again; it doubles up to [`LONGEST_WAIT`].
pub(crate) const FIRST_RETRY: Duration = Duration::from_secs(1);

/// What the scheduler asks about where automations would run.
#[async_trait]
pub(crate) trait FactSource: Send + Sync {
    /// The facts for the automations of `plugin` in `ws`, read now.
    async fn facts(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> RunFacts;

    /// Every plugin granted `capability:automation`, with its workspace: those to wake at
    /// the server's start; and whether every workspace and its plugins could be read (`false`:
    /// some holders may be missing, the caller reads them again).
    async fn holders(&self) -> (Vec<(WorkspaceSlug, PluginId)>, bool);

    /// Whether `plugin` still holds `capability:automation` in `ws` (`false` too when the
    /// workspace is gone). `Err` when that could not be read: not an answer either way.
    async fn holds(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Result<bool, String>;
}

/// What the timer keeps right in what runs automations, besides the scheduler's own.
#[async_trait]
pub(crate) trait Upkeep: Send + Sync {
    /// Closes the runs whose end the engine could not write when they ended.
    async fn close_left(&self);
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
    /// What the timer keeps right in the runs' engine.
    pub upkeep: Arc<dyn Upkeep>,
    /// Now.
    pub clock: Arc<dyn Clock>,
    /// This computer's local time, for daily triggers.
    pub zone: Arc<dyn LocalZone>,
    /// Why an automation cannot run at all.
    pub facts: Arc<dyn FactSource>,
    /// `automationConcurrency` and `automationRunsKept`, read at each use.
    pub general: Arc<dyn GeneralSource>,
    /// The first wait of a retry at the start ([`FIRST_RETRY`]; shorter in tests).
    pub first_retry: Duration,
}

/// What the looks remember since the server started. Its lock is held over each look and
/// each write of a schedule, so two looks never both start the same due run.
#[derive(Default)]
pub(crate) struct Book {
    /// The plugins looked at: the first look at one is the catch-up.
    looked_at: HashSet<(WorkspaceSlug, PluginId)>,
    /// What the last look at each automation remembered.
    seen: HashMap<AutomationRef, Seen>,
    /// The schedules decided but not yet written (the store failed): they stand over the
    /// store's until written, so a due time started or skipped is not taken again. A revoke
    /// leaves an empty one, so a schedule a look going on wrote after it stands for nothing.
    unsaved: HashMap<AutomationRef, AutomationSchedule>,
    /// The due times a run's start set ([`Scheduler::count_from`]) when the store could not be
    /// read: the next look at the automation takes them while the approval that launched the
    /// run stands, so a run that waited for its place never brings the next one closer.
    recount: HashMap<AutomationRef, Recount>,
}

/// A due time counted from a run's start, not yet taken into the schedule.
#[derive(Debug, Clone)]
struct Recount {
    /// The approval the run was launched under.
    approved: String,
    /// The due time counted from its start.
    next_due: Option<Timestamp>,
}

/// The scheduler. One per server; nothing runs before [`Scheduler::begin`] succeeded.
pub struct Scheduler {
    pub(crate) ports: Ports,
    /// Itself, for the tasks its runs go on.
    pub(crate) me: Weak<Scheduler>,
    pub(crate) begun: OnceCell<()>,
    pub(crate) book: tokio::sync::Mutex<Book>,
    pub(crate) places: Mutex<Places>,
    /// The runs whose end the store could not record, written again on the timer.
    pub(crate) unended: Mutex<Unended>,
    /// The runs that broke (their launcher panicked) whose history could not be read to fail
    /// them, by run, with their automation: tried again on the timer.
    pub(crate) broken: Mutex<HashMap<RunId, AutomationRef>>,
    /// How many times each automation was turned off since the server started
    /// ([`Scheduler::generation`]).
    pub(crate) generations: Mutex<HashMap<AutomationRef, u64>>,
    /// The facts last told to the plugins.
    pub(crate) facts_seen: tokio::sync::Mutex<FactsSeen>,
    /// Set when a grant, a provider or an agent may have changed: the next tick reads the
    /// facts again at once.
    pub(crate) facts_moved: AtomicBool,
    /// Wakes the timer when a look outside it changed a due time.
    pub(crate) wake: Notify,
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
            unended: Mutex::default(),
            broken: Mutex::default(),
            generations: Mutex::default(),
            facts_seen: tokio::sync::Mutex::default(),
            facts_moved: AtomicBool::new(false),
            wake: Notify::new(),
        })
    }

    /// The timer: begins (until it can), cleans up what an earlier start left, wakes the
    /// plugins that may list automations, then looks at every automation at each due time,
    /// at least every [`LONGEST_WAIT`]. Call it once the server has started and the
    /// workspaces' plugins are read. It runs for the process's life.
    pub fn spawn(self: &Arc<Self>) -> JoinHandle<()> {
        let scheduler = self.clone();
        tokio::spawn(async move {
            scheduler.begin_until_done().await;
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

    /// How many times `at` was turned off (or no longer listed) since the server started. A
    /// job, a run's start or a due time counted from it, made under another count, belongs to
    /// an approval that is gone, though the same definition may be approved again since.
    pub(crate) fn generation(&self, at: &AutomationRef) -> u64 {
        let generations = self.generations.lock().unwrap_or_else(|p| p.into_inner());
        generations.get(at).copied().unwrap_or(0)
    }

    /// Settings › General changed: the timer looks again now, so a raised
    /// `automationConcurrency` gives waiting runs their places at once.
    pub(crate) fn settings_changed(&self) {
        self.wake.notify_one();
    }

    /// One look at every automation listed: the upkeep first, then what came due starts or
    /// is skipped, and waiting runs take the places a raised `automationConcurrency` opened.
    /// Answers the soonest due time kept, for the timer. Nothing while not begun.
    pub(crate) async fn tick(&self) -> Option<Timestamp> {
        if self.begin().await.is_err() {
            return None;
        }
        self.upkeep().await;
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
        // The list is read under the book's lock, as the approvals are: a look that took an
        // older list never undoes the schedule a newer one's approval made since.
        let mut book = self.book.lock().await;
        let listed = automations.listed_by(ws, plugin);
        if listed.is_empty() {
            return None;
        }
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
            let stored = schedules.get(&at.key).copied().unwrap_or_default();
            let mut kept = book.unsaved.get(&at).copied().unwrap_or(stored);
            let approved = approvals.get(&at.key) == Some(&automation.hash());
            let recount = book.recount.remove(&at);
            if let Some(recount) =
                recount.filter(|r| approved && approvals.get(&at.key) == Some(&r.approved))
            {
                kept.next_due = recount.next_due;
            }
            if !approved {
                // Not running on this computer: nothing is due, and a later approval starts
                // from then.
                book.seen.remove(&at);
                let none = AutomationSchedule::default();
                if kept != none || stored != none {
                    if self.keep_in(&mut book, &at, none).await && stored != none {
                        changed.push(at.key);
                    }
                } else {
                    book.unsaved.remove(&at);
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
            if next != stored {
                if self.keep_in(&mut book, &at, next).await {
                    changed.push(at.key);
                }
            } else {
                book.unsaved.remove(&at);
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
            generation: self.generation(at),
        };
        !matches!(self.submit(job), Submitted::Refused)
    }

    /// Writes the schedule of `at`, under the book's lock. `false`, logged, when the store
    /// failed: the schedule is then kept unsaved, standing over the store's until written.
    async fn keep_in(&self, book: &mut Book, at: &AutomationRef, next: AutomationSchedule) -> bool {
        match self.ports.store.set_automation_schedule(at, next).await {
            Ok(()) => {
                book.unsaved.remove(at);
                true
            }
            Err(e) => {
                let (key, ws) = (&at.key, &at.workspace);
                eprintln!("papote-server: automations: the schedule of {key} in {ws}: {e}");
                book.unsaved.insert(at.clone(), next);
                false
            }
        }
    }

    /// The run a due time of `at` started, under the approval `approved`, is recorded as
    /// started at `started`: "every N hours" counts from there, so a run that waited for a
    /// place does not bring the next one closer. Other triggers keep what the look computed,
    /// and so does an automation approved again meanwhile (another trigger, maybe), or turned
    /// off since its job was made (`generation`, [`Scheduler::generation`]), the same definition
    /// approved again notwithstanding: the schedule its look made stands.
    pub(crate) async fn count_from(
        &self,
        at: &AutomationRef,
        trigger: &Trigger,
        approved: &str,
        generation: u64,
        started: Timestamp,
    ) {
        if !matches!(trigger, Trigger::Every { .. }) {
            return;
        }
        let next_due = schedule::next_due(trigger, started, self.ports.zone.as_ref());
        let mut book = self.book.lock().await;
        // Under the book's lock, as a revoke counts it.
        if self.generation(at) != generation {
            return;
        }
        let store = &self.ports.store;
        let (approvals, schedules) = match (
            store.automation_approvals(&at.workspace, &at.plugin).await,
            store.automation_schedules(&at.workspace, &at.plugin).await,
        ) {
            (Ok(approvals), Ok(schedules)) => (approvals, schedules),
            (Err(e), _) | (_, Err(e)) => {
                let (key, ws) = (&at.key, &at.workspace);
                eprintln!(
                    "papote-server: automations: the next due time of {key} in {ws} (taken at \
                     the next look): {e}"
                );
                let approved = approved.to_owned();
                book.recount
                    .insert(at.clone(), Recount { approved, next_due });
                return;
            }
        };
        book.recount.remove(at);
        if approvals.get(&at.key).map(String::as_str) != Some(approved) {
            return;
        }
        let stored = schedules.get(&at.key).copied().unwrap_or_default();
        let kept = book.unsaved.get(at).copied().unwrap_or(stored);
        let next = AutomationSchedule { next_due, ..kept };
        if next != stored {
            self.keep_in(&mut book, at, next).await;
        }
    }
}

#[async_trait]
impl RunStarter for Scheduler {
    /// **Run now**: a place like any run's, and no due time moved. With a place free, it
    /// answers once the run is recorded as started; with none, the run waits and `true` is
    /// answered at once. Refused while the scheduler has not begun.
    async fn start_run(&self, at: &AutomationRef, automation: &Automation) -> Result<bool, String> {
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
            generation: self.generation(at),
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
        if self.begin().await.is_err() {
            return;
        }
        if let Some(automations) = self.ports.automations.upgrade() {
            self.look_at(&automations, ws, plugin, false).await;
            self.wake.notify_one();
        }
    }

    async fn run_facts(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Option<RunFacts> {
        Some(self.ports.facts.facts(ws, plugin).await)
    }

    /// Under the book's lock, so a look going on writes its schedule before, never after. That
    /// write may still restore what the revoke removed: the empty schedule left in its place
    /// stands over it, so the next look drops it, or starts a new approval afresh.
    /// Its jobs still waiting or opening, and a due time a run of it counts later, belong to
    /// the approval turned off: the count moves, so none of them counts any more.
    async fn revoked(&self, at: &AutomationRef) {
        let mut book = self.book.lock().await;
        *self
            .generations
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(at.clone())
            .or_default() += 1;
        book.unsaved
            .insert(at.clone(), AutomationSchedule::default());
        book.recount.remove(at);
        book.seen.remove(at);
        drop(book);
        self.wake.notify_one();
    }
}

#[cfg(test)]
#[path = "automation_scheduler_flaky.rs"]
mod flaky;
#[cfg(test)]
#[path = "automation_lanes_tests.rs"]
mod lanes_tests;
#[cfg(test)]
#[path = "automation_scheduler_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "automation_upkeep_tests.rs"]
mod upkeep_tests;
#[cfg(test)]
#[path = "automation_scheduler_world.rs"]
mod world;
