//! The engine-backed run under the real scheduler and the real automations: **Run now** runs
//! an unattended turn and hands the plugin its note, a stop ends it as `Stopped`, and a
//! revoke purges its hidden conversation. Over the core's fakes: a scripted provider, stores
//! in memory.

// Test helpers panic on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::automation_scheduler::{FactSource, Ports, Scheduler};
use papote_core::automation::memory::MemoryAutomations;
use papote_core::automation::schedule::FixedOffset;
use papote_core::automation::{
    AutomationAgents, AutomationBackend, AutomationStore, Automations, OpenedRun, RunFacts,
};
use papote_core::engine::{DEFAULT_SYSTEM_PROMPT, EngineConfig};
use papote_core::fakes::{
    CountingIds, FakeClock, MemoryStore, RecordingSink, Script, ScriptedProvider,
};
use papote_core::general::GeneralSettings;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::fake::FakePlugins;
use papote_core::plugin::names::PluginId;
use papote_core::provider::ProviderEvent;
use papote_core::providers::Providers;
use papote_core::store::Store;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// The Dashboard's backend and the workspace's agents, faked.
#[derive(Default)]
struct Plugin {
    /// Each `automation.finished` sent.
    finished: Mutex<Vec<Value>>,
}

#[async_trait]
impl AutomationBackend for Plugin {
    async fn finished(&self, _: &WorkspaceSlug, _: &PluginId, p: Value) -> Result<Value, String> {
        self.finished.lock().unwrap().push(p);
        Ok(json!({ "written": true }))
    }

    fn changed(&self, _: &WorkspaceSlug, _: &PluginId, _: Value) {}

    /// The file holds the one automation as synced.
    async fn current(&self, _: &WorkspaceSlug, _: &PluginId, _: &str) -> Result<Value, String> {
        Ok(json!({ "automation": entry() }))
    }
}

/// The one automation the plugin lists.
fn entry() -> Value {
    json!({ "key": "p_1", "title": "Markets", "prompt": "Recap the markets.",
        "agent": "assistant", "trigger": { "kind": "manual" } })
}

#[async_trait]
impl AutomationAgents for Plugin {
    async fn agent_names(&self, _: &WorkspaceSlug) -> Option<BTreeSet<String>> {
        Some(BTreeSet::from(["assistant".to_owned()]))
    }
}

/// Nothing holds a run back.
struct Facts;

#[async_trait]
impl FactSource for Facts {
    async fn facts(&self, _: &WorkspaceSlug, _: &PluginId) -> RunFacts {
        RunFacts {
            folder: true,
            plugin: true,
            capability: true,
            agents: None,
            providers: BTreeSet::from(["fake".to_owned()]),
        }
    }

    async fn holders(&self) -> (Vec<(WorkspaceSlug, PluginId)>, bool) {
        (Vec::new(), true)
    }

    async fn holds(&self, _: &WorkspaceSlug, _: &PluginId) -> Result<bool, String> {
        Ok(false)
    }
}

struct World {
    engine: Arc<Engine>,
    store: Arc<MemoryStore>,
    provider: Arc<ScriptedProvider>,
    records: Arc<MemoryAutomations>,
    plugin: Arc<Plugin>,
    automations: Arc<Automations>,
    runs: Arc<EngineRuns>,
    at: AutomationRef,
    // Kept: the automations hold it weakly.
    _scheduler: Arc<Scheduler>,
}

async fn world() -> World {
    let store = Arc::new(MemoryStore::default());
    let provider = Arc::new(ScriptedProvider::default());
    let clock = Arc::new(FakeClock::default());
    let ports = papote_core::engine::Ports {
        store: store.clone(),
        providers: Providers::new(provider.clone(), "fake-model").into(),
        plugins: Arc::new(FakePlugins::default()),
        clock: clock.clone(),
        ids: Arc::new(CountingIds::default()),
        sink: Arc::new(RecordingSink::default()),
    };
    let config = EngineConfig {
        system_prompt: DEFAULT_SYSTEM_PROMPT.into(),
        max_tokens: 1024,
    };
    let engine = Arc::new(Engine::new(ports, config));
    let slug = engine.create_workspace("Dev", None).await.unwrap().slug;
    let records = Arc::new(MemoryAutomations::default());
    let plugin = Arc::new(Plugin::default());
    let automations = Automations::new(records.clone(), plugin.clone(), plugin.clone());
    let automations = Arc::new(automations);
    let zone = Arc::new(FixedOffset(3600));
    let runs = EngineRuns::new(&engine, records.clone(), clock.clone(), zone.clone());
    let scheduler = Scheduler::new(Ports {
        store: records.clone(),
        automations: Arc::downgrade(&automations),
        launcher: runs.clone(),
        upkeep: runs.clone(),
        clock,
        zone,
        facts: Arc::new(Facts),
        general: Arc::new(GeneralSettings::default()),
        first_retry: std::time::Duration::from_millis(1),
    });
    automations.set_run_starter(scheduler.clone());
    automations.set_run_stopper(runs.clone());
    let at = AutomationRef {
        workspace: slug,
        plugin: PluginId::parse("dashboard").unwrap(),
        key: "p_1".into(),
    };
    let synced = automations
        .sync(&at.workspace, &at.plugin, &[entry()])
        .await;
    assert_eq!(synced.unwrap().refused, []);
    World {
        engine,
        store,
        provider,
        records,
        plugin,
        automations,
        runs,
        at,
        _scheduler: scheduler,
    }
}

impl World {
    /// The person presses **Run now**: whether a run started.
    async fn run_now(&self) -> bool {
        let (ws, plugin) = (&self.at.workspace, &self.at.plugin);
        let states = self.automations.states(ws, plugin, None).await.unwrap();
        let ran = self.automations.run_now(&self.at, &states[0].hash).await;
        ran.unwrap().1
    }

    fn finished(&self) -> Vec<Value> {
        self.plugin.finished.lock().unwrap().clone()
    }

    /// The conversation of the automation's newest run.
    async fn conversation(&self) -> ConversationId {
        let runs = self.records.automation_runs(&self.at).await.unwrap();
        runs[0].conversation.clone()
    }
}

/// Lets the scheduler's tasks run until `done` holds.
async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..5_000 {
        if done() {
            return;
        }
        tokio::task::yield_now().await;
    }
    panic!("never: {what}");
}

fn hanging() -> Script {
    Script::Hang(vec![Ok(ProviderEvent::TextDelta("Half a no".into()))])
}

#[tokio::test]
async fn run_now_runs_an_unattended_turn_and_hands_the_plugin_its_note() {
    let w = world().await;
    w.provider.push_text("# Markets\nAll flat.");
    assert!(w.run_now().await);
    until("the plugin is told", || !w.finished().is_empty()).await;

    let id = w.conversation().await;
    let told = &w.finished()[0];
    assert_eq!(told["ok"], true);
    assert_eq!(told["text"], "# Markets\nAll flat.");
    assert_eq!(told["conversation"], id.as_str());
    let runs = w.records.automation_runs(&w.at).await.unwrap();
    let end = runs[0].end.clone().unwrap();
    assert!(end.ok && end.error.is_none());
    // The run's conversation: hidden, titled by Papote on the local clock, readable by its id.
    assert!(w.store.all_conversations().await.unwrap().is_empty());
    let snapshot = w.engine.conversation_snapshot(&id).await.unwrap();
    assert_eq!(snapshot.conversation.title, "Markets · 1 Jan 01:00");
    assert!(snapshot.conversation.automation.is_some());
    assert_eq!(snapshot.turns.len(), 1);
    assert_eq!(w.provider.requests().len(), 1);
    // Nothing is going any more: there is nothing to stop.
    assert!(!w.automations.stop(&w.at).await);
}

#[tokio::test]
async fn a_stop_ends_the_run_as_stopped_and_a_revoke_purges_it() {
    let w = world().await;
    w.provider.push(hanging());
    assert!(w.run_now().await);
    until("the model is called", || w.provider.requests().len() == 1).await;
    let id = w.conversation().await;

    assert!(w.automations.stop(&w.at).await);
    until("the plugin is told", || !w.finished().is_empty()).await;
    let told = &w.finished()[0];
    assert_eq!(
        (&told["ok"], &told["error"]),
        (&json!(false), &json!("Stopped"))
    );
    assert!(told.get("text").is_none());
    let runs = w.records.automation_runs(&w.at).await.unwrap();
    let end = runs[0].end.clone().unwrap();
    assert_eq!((end.ok, end.error.as_deref()), (false, Some("Stopped")));
    assert!(!w.automations.stop(&w.at).await, "nothing left to stop");
    // Still readable until its automation is turned off, which purges it.
    assert!(w.store.conversation(&id).await.unwrap().is_some());
    w.automations.revoke(&w.at).await.unwrap();
    assert!(w.store.conversation(&id).await.unwrap().is_none());
    assert!(w.store.messages(&id).await.unwrap().is_empty());
    assert!(w.store.deleted_conversations().await.unwrap().is_empty());
}

/// What the scheduler would be told, kept; it answers `record`.
struct Opened<'a> {
    world: &'a World,
    record: bool,
    /// The run, and how many model calls had been made when it was told.
    told: Mutex<Vec<(OpenedRun, usize)>>,
}

#[async_trait]
impl RunOpened for Opened<'_> {
    async fn opened(&self, run: OpenedRun) -> bool {
        let calls = self.world.provider.requests().len();
        self.told.lock().unwrap().push((run, calls));
        self.record
    }
}

fn automation() -> Automation {
    serde_json::from_value(entry()).unwrap()
}

#[tokio::test]
async fn a_launch_tells_its_run_open_once_before_any_model_call() {
    let w = world().await;
    w.provider.push_text("The note.");
    let opened = Opened {
        world: &w,
        record: true,
        told: Mutex::default(),
    };
    let outcome = w.runs.launch(&w.at, &automation(), &opened).await;
    let done = RunOutcome::Done {
        text: "The note.".into(),
    };
    assert_eq!(outcome, done);
    let told = opened.told.lock().unwrap().clone();
    assert_eq!(told.len(), 1, "once");
    assert_eq!(told[0].1, 0, "before any model call");
    let turn = w.store.turn(&told[0].0.run).await.unwrap().unwrap();
    assert_eq!(turn.conversation_id, told[0].0.conversation);
    assert!(turn.unattended);
}

#[tokio::test]
async fn a_run_that_cannot_be_recorded_runs_nothing_and_leaves_nothing() {
    let w = world().await;
    w.provider.push_text("Never asked for.");
    let opened = Opened {
        world: &w,
        record: false,
        told: Mutex::default(),
    };
    let outcome = w.runs.launch(&w.at, &automation(), &opened).await;
    assert!(matches!(outcome, RunOutcome::Failed { .. }), "{outcome:?}");
    assert!(w.provider.requests().is_empty(), "no model was called");
    let told = opened.told.lock().unwrap().clone();
    let id = &told[0].0.conversation;
    assert!(w.store.conversation(id).await.unwrap().is_none());
    assert!(w.store.turns(id).await.unwrap().is_empty());
    // An agent the workspace lacks: no run opens at all.
    let mut unknown = automation();
    unknown.agent = "nobody".into();
    let outcome = w.runs.launch(&w.at, &unknown, &opened).await;
    assert!(matches!(outcome, RunOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(opened.told.lock().unwrap().len(), 1, "not told again");
}

#[tokio::test]
async fn an_opening_whose_conversation_cannot_be_removed_marks_it_for_the_cleanup() {
    let w = world().await;
    let opened = Opened {
        world: &w,
        record: true,
        told: Mutex::default(),
    };
    // An empty prompt: the engine saves the conversation, then refuses its turn; the store
    // refuses to remove the conversation too.
    let mut blank = automation();
    blank.prompt = " ".into();
    w.store.fail_purges(true);
    let outcome = w.runs.launch(&w.at, &blank, &opened).await;
    assert!(matches!(outcome, RunOutcome::Failed { .. }), "{outcome:?}");
    assert!(opened.told.lock().unwrap().is_empty(), "never told open");
    let marked = w.records.automation_cleanups().await.unwrap();
    assert_eq!(marked.len(), 1, "{marked:?}");
    assert_eq!(marked[0].automation, w.at);
    // The cleanup's next pass removes it once the store answers again.
    w.store.fail_purges(false);
    let gone = w.runs.forget_runs(&marked).await;
    assert_eq!(gone, [marked[0].conversation.clone()]);
    let left = w.store.conversation(&marked[0].conversation).await;
    assert!(left.unwrap().is_none());
}
