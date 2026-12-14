use super::*;
use crate::automation::memory::MemoryAutomations;
use crate::automation::{AutomationRun, AutomationSchedule, RunEnd};
use crate::fakes::block_on;
use crate::ids::{ConversationId, RunId};
use crate::time::Timestamp;

/// The backend, the agents, the scheduler and the run, all recorded.
#[derive(Default)]
struct World {
    agents: Mutex<Option<BTreeSet<String>>>,
    changed: Mutex<Vec<Value>>,
    finished: Mutex<Vec<Value>>,
    /// What the backend answers `automation.finished`.
    answer: Mutex<Option<Result<Value, String>>>,
    started: Mutex<Vec<String>>,
    stopped: Mutex<Vec<String>>,
    forgotten: Mutex<Vec<RunId>>,
}

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

#[async_trait]
impl AutomationAgents for World {
    async fn agent_names(&self, _ws: &WorkspaceSlug) -> Option<BTreeSet<String>> {
        held(&self.agents).clone()
    }
}

#[async_trait]
impl AutomationBackend for World {
    async fn finished(
        &self,
        _ws: &WorkspaceSlug,
        _plugin: &PluginId,
        params: Value,
    ) -> Result<Value, String> {
        held(&self.finished).push(params);
        let answer = held(&self.answer).clone();
        answer.unwrap_or_else(|| Ok(json!({ "written": true })))
    }

    fn changed(&self, _ws: &WorkspaceSlug, _plugin: &PluginId, params: Value) {
        held(&self.changed).push(params);
    }
}

#[async_trait]
impl RunStarter for World {
    async fn start_run(&self, at: &AutomationRef, _: &Automation) -> Result<bool, String> {
        held(&self.started).push(at.key.clone());
        Ok(true)
    }
}

#[async_trait]
impl RunStopper for World {
    async fn stop_run(&self, at: &AutomationRef) -> bool {
        held(&self.stopped).push(at.key.clone());
        at.key == "running"
    }

    async fn forget_runs(&self, runs: &[AutomationRun]) {
        held(&self.forgotten).extend(runs.iter().map(|r| r.run.clone()));
    }
}

struct Setup {
    automations: Automations,
    store: Arc<MemoryAutomations>,
    world: Arc<World>,
    ws: WorkspaceSlug,
    plugin: PluginId,
}

impl Setup {
    fn at(&self, key: &str) -> AutomationRef {
        reference(&self.ws, &self.plugin, key)
    }

    async fn sync(&self, entries: Value) -> Synced {
        let entries = entries.as_array().cloned().unwrap_or_default();
        let synced = self
            .automations
            .sync(&self.ws, &self.plugin, &entries)
            .await;
        synced.unwrap_or_else(|e| panic!("{e}"))
    }

    async fn state(&self, key: &str) -> AutomationState {
        let state = self.automations.state(&self.at(key)).await;
        state.unwrap_or_else(|e| panic!("{e}"))
    }

    fn changes(&self) -> usize {
        held(&self.world.changed).len()
    }
}

fn setup() -> Setup {
    let world = Arc::new(World::default());
    *held(&world.agents) = Some(BTreeSet::from(["assistant".to_owned()]));
    let store = Arc::new(MemoryAutomations::default());
    let automations = Automations::new(store.clone(), world.clone(), world.clone());
    automations.set_run_starter(world.clone());
    automations.set_run_stopper(world.clone());
    Setup {
        automations,
        store,
        world,
        ws: WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}")),
        plugin: PluginId::parse("dashboard").unwrap_or_else(|e| panic!("{e}")),
    }
}

fn entry(key: &str, prompt: &str) -> Value {
    json!({ "key": key, "title": key, "prompt": prompt, "agent": "assistant",
            "trigger": { "kind": "manual" } })
}

fn run(at: &AutomationRef, id: &str, started: i64) -> AutomationRun {
    AutomationRun {
        automation: at.clone(),
        run: RunId::parse(id).unwrap_or_else(|e| panic!("{e}")),
        conversation: ConversationId::parse("c_01JD3X9A2K0000000000000000")
            .unwrap_or_else(|e| panic!("{e}")),
        started_at: Timestamp(started),
        end: None,
    }
}

const RUN_A: &str = "r_01JD3X9A2K0000000000000001";

/// Each test runs on the fakes' executor: the core has no runtime of its own.
macro_rules! tests {
    ($($name:ident => $body:ident),* $(,)?) => {
        $(#[test]
        fn $name() {
            block_on($body());
        })*
    };
}

tests! {
    a_bad_entry_is_refused_alone_and_the_others_are_kept => bad_entry,
    sync_never_approves_and_removes_the_keys_no_longer_listed => sync_removes,
    what_a_restart_forgot_is_still_removed_and_unreadable_agents_change_nothing => restart,
    approve_with_a_stale_hash_is_refused_changed_since_shown => stale_hash,
    run_now_approves_then_starts_a_run_unless_one_is_going => run_now,
    revoke_turns_it_off_here_and_keeps_it_listed => revoke,
    a_plugin_reads_states_and_stops_but_never_approves => plugin_requests,
    an_agent_gone_since_the_sync_blocks_its_automations => agent_gone,
    finished_is_written_or_says_why_not => finished,
}

async fn bad_entry() {
    let s = setup();
    let mut other_agent = entry("ghost", "Recap");
    other_agent["agent"] = json!("nobody");
    let mut bad_trigger = entry("often", "Recap");
    bad_trigger["trigger"] = json!({ "kind": "every", "hours": 0 });
    let synced = s
        .sync(json!([
            entry("a", "Recap the news"),
            entry("long", &"x".repeat(4_001)),
            bad_trigger,
            other_agent,
            entry("b", "Recap the weather"),
        ]))
        .await;
    let kept: Vec<&str> = synced.states.iter().map(|st| st.key.as_str()).collect();
    assert_eq!(kept, ["a", "b"]);
    let refused: Vec<(usize, Option<&str>, &str)> = synced
        .refused
        .iter()
        .map(|r| (r.index, r.key.as_deref(), r.reason.as_str()))
        .collect();
    assert_eq!(
        refused,
        [
            (1, Some("long"), "prompt"),
            (2, Some("often"), "trigger"),
            (3, Some("ghost"), "unknown-agent"),
        ]
    );
    assert!(synced.refused.iter().all(|r| r.code == -32602));
    // The wire answer names them beside the states.
    let answer = s
        .automations
        .request(
            &s.ws,
            &s.plugin,
            AUTOMATION_SYNC,
            json!({ "automations": [entry("a", "Recap the news"), entry("", "x")] }),
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(answer["states"].as_array().map(Vec::len), Some(1));
    assert_eq!(answer["refused"][0]["reason"], "key");
    assert_eq!(answer["refused"][0]["code"], -32602);
}

async fn sync_removes() {
    let s = setup();
    let synced = s
        .sync(json!([entry("a", "One"), entry("running", "Two")]))
        .await;
    assert!(synced.states.iter().all(|st| !st.approved));
    assert!(synced.removed.is_empty());
    assert_eq!(s.changes(), 1, "the new states are told once");
    // The same list again changes nothing: nothing is told.
    s.sync(json!([entry("a", "One"), entry("running", "Two")]))
        .await;
    assert_eq!(s.changes(), 1);
    // Both approved by the person, one with a run and a schedule.
    for key in ["a", "running"] {
        let hash = s.state(key).await.hash;
        let approved = s.automations.approve(&s.at(key), &hash).await;
        assert!(approved.is_ok_and(|st| st.approved));
    }
    let going = s.at("running");
    assert_eq!(
        s.store.start_automation_run(&run(&going, RUN_A, 10)).await,
        Ok(true)
    );
    let due = AutomationSchedule {
        next_due: Some(Timestamp(99)),
        last_skipped: None,
    };
    assert_eq!(s.store.set_automation_schedule(&going, due).await, Ok(()));
    assert!(s.state("running").await.running.is_some());
    // A sync with a changed prompt: the approval no longer stands, and none is given.
    let synced = s.sync(json!([entry("a", "Another prompt")])).await;
    assert_eq!(synced.removed, ["running"]);
    assert_eq!(synced.states.len(), 1);
    assert!(
        !synced.states[0].approved,
        "a changed automation is not approved"
    );
    // The dropped key went with its approval, its run (stopped first) and its schedule.
    assert_eq!(*held(&s.world.stopped), ["running"]);
    assert_eq!(held(&s.world.forgotten).len(), 1);
    assert_eq!(s.store.automation_runs(&going).await, Ok(Vec::new()));
    let approvals = s.store.automation_approvals(&s.ws, &s.plugin).await;
    assert_eq!(
        approvals.map(|a| a.into_keys().collect::<Vec<_>>()),
        Ok(vec!["a".to_owned()])
    );
    let schedules = s.store.automation_schedules(&s.ws, &s.plugin).await;
    assert_eq!(schedules.map(|sch| sch.len()), Ok(0));
    // Listed again with what was approved: the approval of `a` stands again, `running` has none.
    let synced = s
        .sync(json!([entry("a", "One"), entry("running", "Two")]))
        .await;
    let approved: Vec<bool> = synced.states.iter().map(|st| st.approved).collect();
    assert_eq!(approved, [true, false]);
}

async fn restart() {
    let s = setup();
    // An approval from before a restart: nothing is listed in memory yet.
    let old = s.at("old");
    assert_eq!(s.store.approve_automation(&old, "h", "h").await, Ok(true));
    *held(&s.world.agents) = None;
    let entries = [entry("a", "One")];
    let refused = s.automations.sync(&s.ws, &s.plugin, &entries).await;
    assert!(
        matches!(refused, Err(AutomationError::Unavailable(_))),
        "{refused:?}"
    );
    assert_eq!(
        s.store
            .automation_approvals(&s.ws, &s.plugin)
            .await
            .map(|a| a.len()),
        Ok(1)
    );
    *held(&s.world.agents) = Some(BTreeSet::from(["assistant".to_owned()]));
    // A refused entry's key is still listed by the plugin: its approval is kept.
    let synced = s.sync(json!([entry("old", "")])).await;
    assert!(synced.removed.is_empty() && synced.states.is_empty());
    let synced = s.sync(json!([entry("a", "One")])).await;
    assert_eq!(synced.removed, ["old"]);
}

async fn stale_hash() {
    let s = setup();
    s.sync(json!([entry("a", "One")])).await;
    let shown = s.state("a").await.hash;
    // The file changed after the panel was drawn.
    s.sync(json!([entry("a", "Two")])).await;
    let told = s.changes();
    let stale = s.automations.approve(&s.at("a"), &shown).await;
    assert_eq!(stale, Err(AutomationError::ChangedSinceShown));
    assert!(stale.is_err_and(|e| e.to_string().starts_with("changed since shown")));
    assert!(!s.state("a").await.approved);
    assert_eq!(s.changes(), told, "a refused approval changes nothing");
    let unknown = s.automations.approve(&s.at("nope"), &shown).await;
    assert_eq!(unknown, Err(AutomationError::Unknown("nope".into())));
    // The hash now shown approves, and the plugin is told.
    let current = s.state("a").await.hash;
    let approved = s.automations.approve(&s.at("a"), &current).await;
    assert!(approved.is_ok_and(|st| st.approved && st.hash == current));
    assert_eq!(s.changes(), told + 1);
    let last = held(&s.world.changed).last().cloned().unwrap_or_default();
    assert_eq!(last["states"][0]["key"], "a");
    assert_eq!(last["states"][0]["approved"], true);
}

async fn run_now() {
    let s = setup();
    s.sync(json!([entry("a", "One")])).await;
    let hash = s.state("a").await.hash;
    let stale = s.automations.run_now(&s.at("a"), "other").await;
    assert_eq!(stale, Err(AutomationError::ChangedSinceShown));
    assert!(
        held(&s.world.started).is_empty(),
        "a stale panel starts nothing"
    );
    let (state, started) = s
        .automations
        .run_now(&s.at("a"), &hash)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(state.approved && started);
    assert_eq!(*held(&s.world.started), ["a"]);
    // A run going on: approved again, nothing more started.
    assert_eq!(
        s.store
            .start_automation_run(&run(&s.at("a"), RUN_A, 10))
            .await,
        Ok(true)
    );
    let again = s.automations.run_now(&s.at("a"), &hash).await;
    assert!(again.is_ok_and(|(state, started)| state.running.is_some() && !started));
    assert_eq!(held(&s.world.started).len(), 1);
    // Without a scheduler bound, nothing starts and nothing fails.
    s.automations.set_run_starter(Arc::new(NoRunStarter));
    let ended = RunEnd {
        at: Timestamp(20),
        ok: true,
        error: None,
    };
    let id = RunId::parse(RUN_A).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(s.store.end_automation_run(&id, ended).await, Ok(true));
    let idle = s.automations.run_now(&s.at("a"), &hash).await;
    assert!(idle.is_ok_and(|(state, started)| state.last.is_some() && !started));
}

async fn revoke() {
    let s = setup();
    s.sync(json!([entry("a", "One")])).await;
    let hash = s.state("a").await.hash;
    assert!(s.automations.approve(&s.at("a"), &hash).await.is_ok());
    assert_eq!(
        s.store
            .start_automation_run(&run(&s.at("a"), RUN_A, 10))
            .await,
        Ok(true)
    );
    let told = s.changes();
    assert_eq!(s.automations.revoke(&s.at("a")).await, Ok(()));
    let state = s.state("a").await;
    assert!(!state.approved && state.running.is_none() && state.last.is_none());
    assert_eq!(state.hash, hash, "still listed, as it was");
    assert_eq!(*held(&s.world.stopped), ["a"]);
    assert_eq!(held(&s.world.forgotten).len(), 1);
    assert_eq!(s.changes(), told + 1);
    // One not listed is revoked all the same, and nobody is told.
    assert_eq!(s.automations.revoke(&s.at("gone")).await, Ok(()));
    assert_eq!(s.changes(), told + 1);
}

async fn plugin_requests() {
    let s = setup();
    s.sync(json!([entry("a", "One"), entry("running", "Two")]))
        .await;
    let ask = |method: &'static str, params: Value| {
        s.automations.request(&s.ws, &s.plugin, method, params)
    };
    let all = ask(AUTOMATION_STATE, json!({})).await;
    assert_eq!(
        all.map(|a| a["states"].as_array().map(Vec::len)),
        Ok(Some(2))
    );
    let one = ask(AUTOMATION_STATE, json!({ "keys": ["running", "nope"] })).await;
    assert_eq!(
        one.map(|a| a["states"][0]["key"].clone()),
        Ok(json!("running"))
    );
    // Stopped through the seam; `false` when nothing runs.
    assert_eq!(
        ask(AUTOMATION_STOP, json!({ "key": "running" })).await,
        Ok(json!({ "stopped": true }))
    );
    assert_eq!(
        ask(AUTOMATION_STOP, json!({ "key": "a" })).await,
        Ok(json!({ "stopped": false }))
    );
    s.automations.set_run_stopper(Arc::new(NoRunStopper));
    assert_eq!(
        ask(AUTOMATION_STOP, json!({ "key": "running" })).await,
        Ok(json!({ "stopped": false }))
    );
    // What the person alone may do is no request of a plugin's.
    let hash = s.state("a").await.hash;
    for method in [
        "automation.approve",
        "automation.runNow",
        "automation.revoke",
        "automation.finished",
    ] {
        let params = json!({ "workspace": "dev", "plugin": "dashboard", "key": "a", "hash": hash });
        let answer = ask(method, params).await;
        assert_eq!(answer, Err(AutomationError::NoMethod(method.into())));
    }
    assert!(!s.state("a").await.approved);
    for (method, bad) in [
        (AUTOMATION_SYNC, json!({})),
        (
            AUTOMATION_SYNC,
            json!({ "automations": [], "approve": true }),
        ),
        (AUTOMATION_STATE, json!({ "keys": "a" })),
        (AUTOMATION_STOP, json!({})),
    ] {
        let answer = ask(method, bad).await;
        assert!(
            matches!(answer, Err(AutomationError::Invalid(_))),
            "{method}: {answer:?}"
        );
    }
}

async fn agent_gone() {
    let s = setup();
    s.sync(json!([entry("a", "One")])).await;
    assert_eq!(s.state("a").await.blocked, None);
    *held(&s.world.agents) = Some(BTreeSet::new());
    let blocked = s.state("a").await.blocked;
    assert_eq!(
        blocked.map(|b| (b.reason, b.name)),
        Some((
            AutomationBlockedReason::UnknownAgent,
            Some("assistant".to_owned())
        ))
    );
}

async fn finished() {
    let s = setup();
    let finished = AutomationFinished {
        key: "a".into(),
        run: RunId::parse(RUN_A).unwrap_or_else(|e| panic!("{e}")),
        conversation: ConversationId::parse("c_01JD3X9A2K0000000000000000")
            .unwrap_or_else(|e| panic!("{e}")),
        ok: true,
        text: Some("# Recap".into()),
        error: None,
    };
    assert_eq!(
        s.automations.finished(&s.ws, &s.plugin, &finished).await,
        Ok(())
    );
    assert_eq!(
        *held(&s.world.finished),
        [
            json!({ "key": "a", "run": RUN_A, "conversation": "c_01JD3X9A2K0000000000000000",
                 "ok": true, "text": "# Recap" })
        ]
    );
    for (answer, why) in [
        (
            Ok(json!({ "error": "the output is over 32 KB" })),
            "the output is over 32 KB",
        ),
        (
            Ok(json!({ "written": false })),
            "the plugin answered neither `written` nor an `error`",
        ),
        (
            Ok(json!({})),
            "the plugin answered neither `written` nor an `error`",
        ),
        (
            Err("plugin unavailable: it failed".to_owned()),
            "plugin unavailable: it failed",
        ),
    ] {
        *held(&s.world.answer) = Some(answer);
        let told = s.automations.finished(&s.ws, &s.plugin, &finished).await;
        assert_eq!(told, Err(why.to_owned()));
    }
}
