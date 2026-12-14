//! The world the scheduler's tests run in: a store that outlives each start of Papote, a
//! clock and a zone the test sets, the facts it sets, and fakes of the unattended run and of
//! the plugin's backend.

// Test helpers panic on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::flaky::Flaky;
use super::{FactSource, Ports, Scheduler, Upkeep};
use async_trait::async_trait;
use papote_core::automation::memory::MemoryAutomations;
use papote_core::automation::schedule::LocalZone;
use papote_core::automation::{
    Automation, AutomationAgents, AutomationBackend, AutomationError, AutomationRef, AutomationRun,
    AutomationSchedule, AutomationState, AutomationStore, Automations, OpenedRun, RunFacts,
    RunLauncher, RunOpened, RunOutcome, RunStopper,
};
use papote_core::general::GeneralSettings;
use papote_core::ids::{ConversationId, RunId, WorkspaceSlug};
use papote_core::plugin::names::PluginId;
use papote_core::time::{Clock, Timestamp, parse_rfc3339};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicI32, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Semaphore;

pub(super) const HOUR: i64 = 3_600_000;

/// Saturday 10 January 2026, 06:00 in the world's zone (UTC+1).
const START: &str = "2026-01-10T05:00:00Z";

pub(super) fn t(text: &str) -> Timestamp {
    Timestamp(parse_rfc3339(text).unwrap())
}

pub(super) fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// A clock the test sets: it moves only when told.
pub(super) struct TestClock(pub AtomicI64);

impl Clock for TestClock {
    fn now(&self) -> Timestamp {
        Timestamp(self.0.load(Ordering::SeqCst))
    }
}

/// A zone the test moves: one offset, in seconds.
pub(super) struct TestZone(pub AtomicI32);

impl LocalZone for TestZone {
    fn offset_seconds(&self, _at: Timestamp) -> i32 {
        self.0.load(Ordering::SeqCst)
    }
}

/// The facts the test sets, the plugins holding `capability:automation`, how many reads
/// of one plugin's grant fail next, and how many reads of the holders find none of them.
pub(super) struct TestFacts(
    pub Mutex<RunFacts>,
    pub Mutex<Vec<(WorkspaceSlug, PluginId)>>,
    pub AtomicUsize,
    pub AtomicUsize,
);

#[async_trait]
impl FactSource for TestFacts {
    async fn facts(&self, _: &WorkspaceSlug, _: &PluginId) -> RunFacts {
        held(&self.0).clone()
    }

    async fn holders(&self) -> (Vec<(WorkspaceSlug, PluginId)>, bool) {
        if take_one(&self.3) {
            return (Vec::new(), false);
        }
        (held(&self.1).clone(), true)
    }

    async fn holds(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Result<bool, String> {
        if take_one(&self.2) {
            return Err("grants: failing on purpose".into());
        }
        Ok(held(&self.1).contains(&(ws.clone(), plugin.clone())))
    }
}

/// The unattended run, faked: it opens its run, waits at the gate when there is one, and
/// ends with an output, or with the failure set.
#[derive(Default)]
pub(super) struct Launcher {
    made: AtomicUsize,
    /// The keys whose run opened, in order.
    launched: Mutex<Vec<String>>,
    going: AtomicUsize,
    /// The most runs going at once.
    pub peak: AtomicUsize,
    gate: Mutex<Option<Arc<Semaphore>>>,
    /// Why each run fails, when it does.
    pub failure: Mutex<Option<String>>,
    /// How many times the engine was asked to close the runs it left unclosed.
    pub closed_left: AtomicUsize,
    /// Whether each run panics once open (past the gate, when there is one).
    pub panics: std::sync::atomic::AtomicBool,
}

#[async_trait]
impl Upkeep for Launcher {
    async fn close_left(&self) {
        self.closed_left.fetch_add(1, Ordering::SeqCst);
    }
}

impl Launcher {
    /// From now on each run waits for a permit of the gate answered before it ends.
    pub(super) fn hold_runs(&self) -> Arc<Semaphore> {
        let gate = Arc::new(Semaphore::new(0));
        *held(&self.gate) = Some(gate.clone());
        gate
    }

    /// The keys whose run opened, in order.
    pub(super) fn launched(&self) -> Vec<String> {
        held(&self.launched).clone()
    }
}

#[async_trait]
impl RunLauncher for Launcher {
    async fn launch(
        &self,
        at: &AutomationRef,
        _automation: &Automation,
        opened: &dyn RunOpened,
    ) -> RunOutcome {
        let n = self.made.fetch_add(1, Ordering::SeqCst) + 1;
        let run = OpenedRun {
            run: RunId::parse(&format!("r_01JD3X9A2K{n:016}")).unwrap(),
            conversation: ConversationId::parse(&format!("c_01JD3X9A2K{n:016}")).unwrap(),
        };
        if !opened.opened(run).await {
            return RunOutcome::Failed {
                error: "not opened".into(),
            };
        }
        held(&self.launched).push(at.key.clone());
        let going = self.going.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(going, Ordering::SeqCst);
        let gate = held(&self.gate).clone();
        if let Some(gate) = gate {
            gate.acquire().await.unwrap().forget();
        }
        self.going.fetch_sub(1, Ordering::SeqCst);
        assert!(!self.panics.load(Ordering::SeqCst), "the launcher broke");
        match held(&self.failure).clone() {
            Some(error) => RunOutcome::Failed { error },
            None => RunOutcome::Done { text: "out".into() },
        }
    }
}

/// The Dashboard's backend, the workspace's agents and what disposes of purged runs.
#[derive(Default)]
pub(super) struct Plugin {
    /// Each `automation.changed` sent.
    pub changed: Mutex<Vec<Value>>,
    /// Each `automation.finished` sent.
    pub finished: Mutex<Vec<Value>>,
    /// Why the plugin cannot write an output, when it cannot.
    pub cannot_write: Mutex<Option<String>>,
    /// The purged runs handed over.
    pub forgotten: Mutex<Vec<RunId>>,
    /// How many of the next disposals fail.
    pub forget_fails: AtomicUsize,
    /// The plugin's file: what `automation.current` reads, as last synced unless the test
    /// edits it.
    pub file: Mutex<Vec<Value>>,
    /// The wakes asked for, and how many of the next fail.
    pub wakes: AtomicUsize,
    pub wake_fails: AtomicUsize,
}

/// Takes one from `n` when it is not zero: whether it was.
fn take_one(n: &AtomicUsize) -> bool {
    n.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
        .is_ok()
}

#[async_trait]
impl AutomationBackend for Plugin {
    async fn finished(&self, _: &WorkspaceSlug, _: &PluginId, p: Value) -> Result<Value, String> {
        held(&self.finished).push(p);
        Ok(match held(&self.cannot_write).clone() {
            Some(error) => json!({ "error": error }),
            None => json!({ "written": true }),
        })
    }

    fn changed(&self, _: &WorkspaceSlug, _: &PluginId, params: Value) {
        held(&self.changed).push(params);
    }

    async fn current(&self, _: &WorkspaceSlug, _: &PluginId, key: &str) -> Result<Value, String> {
        let file = held(&self.file);
        let entry = file.iter().find(|e| e["key"] == key).cloned();
        Ok(json!({ "automation": entry }))
    }

    async fn wake(&self, _: &WorkspaceSlug, _: &PluginId) -> Result<(), String> {
        self.wakes.fetch_add(1, Ordering::SeqCst);
        if take_one(&self.wake_fails) {
            return Err("the backend did not start".into());
        }
        Ok(())
    }
}

#[async_trait]
impl AutomationAgents for Plugin {
    async fn agent_names(&self, _: &WorkspaceSlug) -> Option<BTreeSet<String>> {
        Some(BTreeSet::from(["assistant".to_owned()]))
    }
}

#[async_trait]
impl RunStopper for Plugin {
    async fn stop_run(&self, _: &AutomationRef) -> bool {
        false
    }

    async fn forget_runs(&self, runs: &[AutomationRun]) -> Vec<ConversationId> {
        if take_one(&self.forget_fails) {
            return Vec::new();
        }
        held(&self.forgotten).extend(runs.iter().map(|r| r.run.clone()));
        runs.iter().map(|r| r.conversation.clone()).collect()
    }
}

/// What outlives a Papote: the store, the clock, the computer.
pub(super) struct World {
    /// The store, read by the test as it is.
    pub store: Arc<MemoryAutomations>,
    /// The same store, as Papote writes to it: it fails where the test says.
    pub flaky: Arc<Flaky>,
    pub clock: Arc<TestClock>,
    pub zone: Arc<TestZone>,
    pub facts: Arc<TestFacts>,
    pub launcher: Arc<Launcher>,
    pub plugin: Arc<Plugin>,
    /// Settings › General, as each start of Papote reads it.
    pub general: GeneralSettings,
    ws: WorkspaceSlug,
    dashboard: PluginId,
}

/// One start of the server.
pub(super) struct Papote<'a> {
    world: &'a World,
    pub automations: Arc<Automations>,
    pub scheduler: Arc<Scheduler>,
}

impl World {
    /// Nothing listed, nothing holding a run back, the clock at [`START`].
    pub(super) fn new() -> Self {
        let facts = RunFacts {
            folder: true,
            plugin: true,
            capability: true,
            agents: Some(BTreeSet::from(["assistant".to_owned()])),
            providers: BTreeSet::from(["anthropic".to_owned()]),
        };
        let flaky = Arc::new(Flaky::default());
        Self {
            store: flaky.inner.clone(),
            flaky,
            clock: Arc::new(TestClock(AtomicI64::new(t(START).0))),
            zone: Arc::new(TestZone(AtomicI32::new(3600))),
            facts: Arc::new(TestFacts(
                Mutex::new(facts),
                Mutex::default(),
                AtomicUsize::new(0),
                AtomicUsize::new(0),
            )),
            launcher: Arc::default(),
            plugin: Arc::default(),
            general: GeneralSettings::default(),
            ws: WorkspaceSlug::parse("dev").unwrap(),
            dashboard: PluginId::parse("dashboard").unwrap(),
        }
    }

    /// Papote starts: a new scheduler over what the last one left in the store.
    pub(super) fn start(&self) -> Papote<'_> {
        let plugin = self.plugin.clone();
        let automations = Automations::new(self.flaky.clone(), plugin.clone(), plugin.clone());
        let automations = Arc::new(automations);
        automations.set_run_stopper(plugin);
        let scheduler = Scheduler::new(Ports {
            store: self.flaky.clone(),
            automations: Arc::downgrade(&automations),
            launcher: self.launcher.clone(),
            upkeep: self.launcher.clone(),
            clock: self.clock.clone(),
            zone: self.zone.clone(),
            facts: self.facts.clone(),
            general: Arc::new(self.general.clone()),
            first_retry: Duration::from_millis(1),
        });
        automations.set_run_starter(scheduler.clone());
        Papote {
            world: self,
            automations,
            scheduler,
        }
    }

    pub(super) fn at(&self, key: &str) -> AutomationRef {
        AutomationRef {
            workspace: self.ws.clone(),
            plugin: self.dashboard.clone(),
            key: key.to_owned(),
        }
    }

    pub(super) fn now(&self) -> Timestamp {
        self.clock.now()
    }

    /// Time passes.
    pub(super) fn pass(&self, ms: i64) {
        self.clock.0.fetch_add(ms, Ordering::SeqCst);
    }

    /// The schedule the store keeps of `key`.
    pub(super) async fn schedule(&self, key: &str) -> AutomationSchedule {
        let all = self.store.automation_schedules(&self.ws, &self.dashboard);
        all.await.unwrap().get(key).copied().unwrap_or_default()
    }

    /// The runs of `key`, newest first.
    pub(super) async fn runs(&self, key: &str) -> Vec<AutomationRun> {
        self.store.automation_runs(&self.at(key)).await.unwrap()
    }

    /// A teammate's edit of the plugin's file, not synced yet.
    pub(super) fn edit_file(&self, entries: &[Value]) {
        *held(&self.plugin.file) = entries.to_vec();
    }

    /// The workspace and the plugin the automations are in.
    pub(super) fn pair(&self) -> (WorkspaceSlug, PluginId) {
        (self.ws.clone(), self.dashboard.clone())
    }
}

impl Papote<'_> {
    /// The plugin lists its automations, as it does whenever it starts or its file changes.
    pub(super) async fn sync(&self, entries: &[Value]) {
        self.world.edit_file(entries);
        let (ws, plugin) = (&self.world.ws, &self.world.dashboard);
        let synced = self.automations.sync(ws, plugin, entries).await.unwrap();
        assert_eq!(synced.refused, [], "every entry is valid");
        settle().await;
    }

    pub(super) async fn state(&self, key: &str) -> AutomationState {
        let (ws, plugin) = (&self.world.ws, &self.world.dashboard);
        let states = self.automations.states(ws, plugin, None).await.unwrap();
        states.into_iter().find(|s| s.key == key).unwrap()
    }

    /// The person approves `key` as its panel shows it.
    pub(super) async fn approve(&self, key: &str) {
        let hash = self.state(key).await.hash;
        let at = self.world.at(key);
        assert!(self.automations.approve(&at, &hash).await.unwrap().approved);
        settle().await;
    }

    /// The person presses **Run now** on `key`: whether a run started, or waits for a place.
    pub(super) async fn run_now(&self, key: &str) -> Result<bool, AutomationError> {
        let hash = self.state(key).await.hash;
        let ran = self.automations.run_now(&self.world.at(key), &hash).await;
        settle().await;
        ran.map(|(_, started)| started)
    }

    /// The timer's look, and the runs it started as far as they go.
    pub(super) async fn tick(&self) -> Option<Timestamp> {
        let soonest = self.scheduler.tick().await;
        settle().await;
        soonest
    }
}

/// Lets the tasks the scheduler started run as far as they can.
pub(super) async fn settle() {
    for _ in 0..200 {
        tokio::task::yield_now().await;
    }
}

pub(super) fn entry(key: &str, trigger: Value) -> Value {
    json!({ "key": key, "title": key, "prompt": "Recap the news", "agent": "assistant",
            "trigger": trigger })
}

pub(super) fn every(key: &str, hours: u32) -> Value {
    entry(key, json!({ "kind": "every", "hours": hours }))
}
