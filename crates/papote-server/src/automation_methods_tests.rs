use super::*;
use papote_core::automation::memory::MemoryAutomations;
use papote_core::automation::{Automation, AutomationBackend, RunStarter};
use std::sync::Mutex;

/// The plugin's backend, the workspace's agents and the scheduler, as the methods need them.
#[derive(Default)]
struct World {
    changed: Mutex<Vec<Value>>,
    started: Mutex<Vec<String>>,
}

#[async_trait]
impl AutomationBackend for World {
    async fn finished(&self, _: &WorkspaceSlug, _: &PluginId, _: Value) -> Result<Value, String> {
        Ok(json!({ "written": true }))
    }

    fn changed(&self, _: &WorkspaceSlug, _: &PluginId, params: Value) {
        self.changed
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(params);
    }
}

#[async_trait]
impl AutomationAgents for World {
    async fn agent_names(&self, _: &WorkspaceSlug) -> Option<BTreeSet<String>> {
        Some(BTreeSet::from(["assistant".to_owned()]))
    }
}

#[async_trait]
impl RunStarter for World {
    async fn start_run(&self, at: &AutomationRef, _: &Automation) -> Result<bool, String> {
        self.started
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(at.key.clone());
        Ok(true)
    }
}

fn entry(prompt: &str) -> Value {
    json!({ "key": "p1", "title": "Markets", "prompt": prompt, "agent": "assistant",
            "trigger": { "kind": "every", "hours": 6 } })
}

/// The automations with what the Dashboard synced: one note, `p1`. Its hash now.
async fn synced(prompt: &str) -> (Automations, Arc<World>, String) {
    let world = Arc::new(World::default());
    let store = Arc::new(MemoryAutomations::default());
    let automations = Automations::new(store, world.clone(), world.clone());
    let hash = sync(&automations, prompt).await;
    (automations, world, hash)
}

/// What the plugin does when its file changes; the hash of `p1` after.
async fn sync(automations: &Automations, prompt: &str) -> String {
    let ws = WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}"));
    let plugin = PluginId::parse("dashboard").unwrap_or_else(|e| panic!("{e}"));
    let synced = automations.sync(&ws, &plugin, &[entry(prompt)]).await;
    let synced = synced.unwrap_or_else(|e| panic!("{e}"));
    assert!(!synced.states[0].approved, "a sync never approves");
    synced.states[0].hash.clone()
}

fn params(key: &str, hash: Option<&str>) -> Value {
    let mut p = json!({ "workspace": "dev", "plugin": "dashboard", "key": key });
    if let Some(hash) = hash {
        p["hash"] = json!(hash);
    }
    p
}

#[tokio::test]
async fn approve_takes_the_hash_shown_and_refuses_a_stale_one() {
    let (automations, world, shown) = synced("Recap the news").await;
    // The file changed after the panel was drawn: what it shows is not what would run.
    let current = sync(&automations, "Buy everything").await;
    let stale = approve(&automations, params("p1", Some(&shown))).await;
    let stale = stale
        .err()
        .unwrap_or_else(|| panic!("a stale hash approved"));
    assert_eq!(stale.code, codes::CONFLICT);
    assert!(
        stale.message.starts_with("changed since shown"),
        "{stale:?}"
    );
    assert_eq!(stale.data, Some(json!({ "reason": "changed-since-shown" })));
    // The hash it shows now approves.
    let approved = approve(&automations, params("p1", Some(&current))).await;
    let approved = approved.unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(approved["state"]["approved"], true);
    assert_eq!(approved["state"]["hash"], json!(current));
    let told = world
        .changed
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    assert_eq!(
        told.last().map(|t| t["states"][0]["approved"].clone()),
        Some(json!(true))
    );
}

#[tokio::test]
async fn run_now_approves_and_asks_for_a_run() {
    let (automations, world, hash) = synced("Recap the news").await;
    let stale = run_now(&automations, params("p1", Some("0000"))).await;
    assert_eq!(stale.err().map(|e| e.code), Some(codes::CONFLICT));
    // No scheduler bound: approved, nothing started.
    let idle = run_now(&automations, params("p1", Some(&hash))).await;
    let idle = idle.unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        (&idle["state"]["approved"], &idle["started"]),
        (&json!(true), &json!(false))
    );
    automations.set_run_starter(world.clone());
    let run = run_now(&automations, params("p1", Some(&hash))).await;
    assert_eq!(run.map(|r| r["started"].clone()), Ok(json!(true)));
    let started = world
        .started
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    assert_eq!(started, ["p1"]);
}

#[tokio::test]
async fn revoke_turns_it_off_on_this_computer() {
    let (automations, _world, hash) = synced("Recap the news").await;
    assert!(
        approve(&automations, params("p1", Some(&hash)))
            .await
            .is_ok()
    );
    assert_eq!(
        revoke(&automations, params("p1", None)).await,
        Ok(json!({}))
    );
    let ws = WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}"));
    let plugin = PluginId::parse("dashboard").unwrap_or_else(|e| panic!("{e}"));
    let states = automations.states(&ws, &plugin, None).await;
    let states = states.unwrap_or_else(|e| panic!("{e}"));
    assert!(!states[0].approved, "still listed, not approved");
    // Twice, or for a key not listed, is the same.
    assert_eq!(
        revoke(&automations, params("gone", None)).await,
        Ok(json!({}))
    );
}

#[tokio::test]
async fn bad_params_and_unknown_keys_are_refused() {
    let (automations, _world, hash) = synced("Recap the news").await;
    let unknown = approve(&automations, params("nope", Some(&hash))).await;
    assert_eq!(unknown.err().map(|e| e.code), Some(codes::NOT_FOUND));
    for bad in [
        json!({}),
        params("p1", None),
        json!({ "workspace": "dev", "plugin": "Not A Plugin", "key": "p1", "hash": hash }),
        json!({ "workspace": "dev", "plugin": "dashboard", "key": "p1", "hash": hash, "x": 1 }),
    ] {
        let answer = approve(&automations, bad.clone()).await;
        assert_eq!(
            answer.err().map(|e| e.code),
            Some(codes::INVALID_PARAMS),
            "{bad}"
        );
    }
    let extra = revoke(&automations, params("p1", Some(&hash))).await;
    assert_eq!(extra.err().map(|e| e.code), Some(codes::INVALID_PARAMS));
}
