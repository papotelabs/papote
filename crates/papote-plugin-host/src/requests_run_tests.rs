//! `run.*` as a runner's requests reach the host: the grant, the caller taken from the message,
//! and start, stop, list and read for the person and for agents, on the platform shell (`cmd`
//! on Windows, `sh` elsewhere) started in a temporary workspace folder.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::callers::Caller as Message;
use papote_core::fakes::{CountingIds, FakeClock};
use papote_core::plugin::run::RunDesk;
use std::sync::Mutex;
use std::time::Duration;

const A: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8GA";
const B: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8GB";
/// Message ids: an agent of A, of B, the person, a view that does not act for the person.
const AGENT_A: u64 = 1;
const AGENT_B: u64 = 2;
const PERSON: u64 = 3;
const VIEW: u64 = 4;

struct Rig {
    access: RunAccess,
    tables: Arc<RunTables>,
    desk: Arc<RunDesk>,
    settings: Arc<Mutex<Value>>,
    _workspace: tempfile::TempDir,
    _entered: Vec<crate::callers::Entered<'static>>,
}

/// A plugin `runner` in `main` granted `run` when `granted`, `run.person` when `person`, its
/// workspace folder temporary, with the four callers waiting for answers.
fn rig(granted: bool, person: bool) -> Rig {
    let tables = Arc::new(RunTables::new(
        Arc::new(CountingIds::default()),
        Arc::new(FakeClock::default()),
    ));
    let desk = Arc::new(RunDesk::default());
    let workspace = tempfile::tempdir().unwrap();
    // Leaked so the entries outlive the rig's borrow; a test's process is short.
    let callers: &'static Callers = Box::leak(Box::default());
    let entered = vec![
        callers.enter(AGENT_A, Message::Tool(conv(A), None)),
        callers.enter(AGENT_B, Message::Tool(conv(B), None)),
        callers.enter(PERSON, Message::Person),
        callers.enter(VIEW, Message::View(None)),
    ];
    let settings = Arc::new(Mutex::new(json!({})));
    let read = settings.clone();
    let folder = workspace.path().to_path_buf();
    let access = RunAccess {
        link: RunLink::new(tables.clone()).with_desk(desk.clone()),
        granted: Arc::new(move || granted),
        person_granted: Arc::new(move || person),
        callers: callers.clone(),
        settings: Arc::new(move || Some(read.lock().unwrap().clone())),
        folder: Arc::new(move || Some(folder.clone())),
        ws: WorkspaceSlug::parse("main").unwrap(),
        plugin: PluginId::parse("runner").unwrap(),
    };
    Rig {
        access,
        tables,
        desk,
        settings,
        _workspace: workspace,
        _entered: entered,
    }
}

fn conv(id: &str) -> ConversationId {
    ConversationId::parse(id).unwrap()
}

/// `run.start` params for the script `name` running the platform shell with `windows` or
/// `unix`.
fn shell(name: &str, windows: &str, unix: &str) -> Value {
    if cfg!(windows) {
        json!({ "script": name, "program": "cmd", "args": ["/d", "/s", "/c", windows] })
    } else {
        json!({ "script": name, "program": "sh", "args": ["-c", unix] })
    }
}

/// A script that keeps running for about 30 seconds.
fn long(name: &str) -> Value {
    shell(name, "ping -n 30 127.0.0.1 >nul", "sleep 30")
}

impl Rig {
    async fn ask(&self, from: u64, method: &str, params: Value) -> Answer {
        let relayed = json!({ "serving": from, "params": params });
        answer(self.access.clone(), method.into(), relayed).await
    }

    /// `run.start` by an agent of `conversation` (message `from`) during a tool call whose
    /// approval mode asks when `asks`.
    async fn agent(&self, from: u64, conversation: &str, method: &str, p: Value) -> Answer {
        let plugin = self.access.plugin.clone();
        let _call = self.desk.begin(&conv(conversation), &plugin, false);
        self.ask(from, method, p).await
    }

    async fn runs(&self) -> Vec<Value> {
        let listed = self.ask(PERSON, RUN_LIST, json!({})).await.unwrap();
        listed["runs"].as_array().cloned().unwrap_or_default()
    }

    /// Reads `run` from `cursor` until it has ended: the text read and the last cursor.
    async fn read_to_end(&self, run: &str, mut cursor: u64) -> (String, u64) {
        let mut text = String::new();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        loop {
            let read = self
                .ask(AGENT_B, RUN_READ, json!({ "run": run, "cursor": cursor }))
                .await
                .unwrap();
            for chunk in read["chunks"].as_array().unwrap() {
                text.push_str(chunk["text"].as_str().unwrap());
            }
            cursor = read["cursor"].as_u64().unwrap();
            let ended = !matches!(read["run"]["state"].as_str(), Some("running" | "stopping"));
            if ended && read["chunks"].as_array().is_some_and(Vec::is_empty) {
                return (text, cursor);
            }
            assert!(tokio::time::Instant::now() < deadline, "the run ends");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

fn error_of(answer: &Answer) -> (i64, String) {
    answer.clone().err().unwrap_or_default()
}

#[tokio::test]
async fn a_plugin_without_the_grant_is_refused() {
    let r = rig(false, false);
    let (code, why) = error_of(&r.ask(PERSON, RUN_LIST, json!({})).await);
    assert_eq!(code, REFUSED);
    assert!(why.contains("is not granted runs"), "{why}");
}

#[tokio::test]
async fn a_view_starts_as_the_person_and_reads_from_a_cursor() {
    let r = rig(true, true);
    let p = shell("hello", "echo hello& echo again", "echo hello; echo again");
    let started = r.ask(PERSON, RUN_START, p).await.unwrap();
    assert_eq!(started["owner"], json!({ "kind": "person" }));
    assert_eq!(started["script"], "hello");
    let id = started["id"].as_str().unwrap().to_owned();
    assert!(id.starts_with("x_"), "{id}");

    // Another conversation's agent reads it (Decision 6), from the start to the end.
    let (text, end) = r.read_to_end(&id, 0).await;
    assert!(text.contains("hello") && text.contains("again"), "{text}");
    assert!(
        text.contains("succeeded, exit code 0"),
        "the last system line: {text}"
    );

    // From the end, nothing; from a cursor inside, exactly what came after it.
    let (rest, same) = r.read_to_end(&id, end).await;
    assert_eq!((rest.as_str(), same), ("", end));
    let at = text.find("again").unwrap() as u64;
    let (tail, _) = r.read_to_end(&id, at).await;
    assert!(tail.starts_with("again"), "{tail}");

    let one = r
        .ask(PERSON, RUN_READ, json!({ "run": id, "maxBytes": 3 }))
        .await
        .unwrap();
    assert!(one["cursor"].as_u64().unwrap() <= 8, "{one}");
    assert_eq!(one["run"]["state"], "succeeded");
}

#[tokio::test]
async fn the_person_needs_run_person_and_a_plain_view_is_refused() {
    let r = rig(true, false);
    let (code, why) = error_of(&r.ask(PERSON, RUN_LIST, json!({})).await);
    assert_eq!(code, REFUSED);
    assert!(why.contains("run.person"), "{why}");

    let r = rig(true, true);
    let (_, why) = error_of(&r.ask(VIEW, RUN_LIST, json!({})).await);
    assert!(why.contains("does not act for the person"), "{why}");
}

/// A timer's tick (`serving` null) may list, read and forget, and nothing else.
#[tokio::test]
async fn a_timers_tick_reads_but_does_not_start_or_stop() {
    // Without `run.person`: a tick acts for no one, so it does not need it.
    let r = rig(true, false);
    let tick = |method: &'static str, params: Value| {
        let relayed = json!({ "serving": null, "params": params });
        answer(r.access.clone(), method.into(), relayed)
    };
    for (method, params) in [
        (RUN_START, shell("dev", "echo x", "echo x")),
        (RUN_STOP, json!({ "run": "x_01HZX3K9Q4M7T2B8C5D6E7F8GA" })),
    ] {
        let (code, why) = error_of(&tick(method, params).await);
        assert_eq!(code, REFUSED, "{method}");
        assert!(why.contains("answered only while"), "{method}: {why}");
    }

    let r2 = rig(true, true);
    let started = r2
        .ask(PERSON, RUN_START, shell("hi", "echo hi", "echo hi"))
        .await
        .unwrap();
    let id = started["id"].as_str().unwrap().to_owned();
    let on_tick = |method: &'static str, params: Value| {
        let relayed = json!({ "serving": null, "params": params });
        answer(r2.access.clone(), method.into(), relayed)
    };
    let listed = on_tick(RUN_LIST, json!({})).await.unwrap();
    assert_eq!(listed["runs"].as_array().unwrap().len(), 1, "{listed}");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let read = on_tick(RUN_READ, json!({ "run": id })).await.unwrap();
        if !matches!(read["run"]["state"].as_str(), Some("running" | "stopping")) {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "the run ends");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    on_tick(RUN_FORGET, json!({ "run": id })).await.unwrap();
    let listed = on_tick(RUN_LIST, json!({})).await.unwrap();
    assert!(listed["runs"].as_array().unwrap().is_empty(), "{listed}");

    // Not granted `run`: a tick is refused too.
    let none = rig(false, false);
    let relayed = json!({ "serving": null, "params": {} });
    let refused = answer(none.access.clone(), RUN_LIST.into(), relayed).await;
    assert!(error_of(&refused).1.contains("is not granted runs"));
}

#[tokio::test]
async fn an_agents_start_is_held_for_the_approval_mode() {
    let r = rig(true, true);
    let plugin = r.access.plugin.clone();
    let call = r.desk.begin(&conv(A), &plugin, true);
    let p = json!({ "script": "dev", "program": "pnpm", "args": ["dev"], "cwd": "web" });
    let (code, why) = error_of(&r.ask(AGENT_A, RUN_START, p).await);
    assert_eq!(code, REFUSED);
    assert!(
        why.contains("holds this call until the person allows the start"),
        "{why}"
    );
    let hold = call.take().unwrap();
    assert_eq!(hold.action, RunAction::Start);
    assert_eq!((hold.script.as_str(), hold.cwd.as_str()), ("dev", "web"));
    assert_eq!(hold.argv, ["pnpm", "dev"]);
    assert!(r.runs().await.is_empty(), "nothing started");
    drop(call);

    // Outside a tool call nobody could be asked.
    let (_, why) = error_of(&r.ask(AGENT_A, RUN_START, long("dev")).await);
    assert!(why.contains("only during its tool call"), "{why}");
}

#[tokio::test]
async fn an_agents_start_runs_as_its_conversation_and_stops_its_own_freely() {
    let r = rig(true, false);
    let started = r.agent(AGENT_A, A, RUN_START, long("dev")).await.unwrap();
    assert_eq!(
        started["owner"],
        json!({ "kind": "agent", "conversation": A })
    );
    let id = started["id"].as_str().unwrap().to_owned();

    // A second start of the script is refused before anyone is asked.
    let plugin = r.access.plugin.clone();
    let call = r.desk.begin(&conv(A), &plugin, true);
    let (_, why) = error_of(&r.ask(AGENT_A, RUN_START, long("DEV")).await);
    assert!(why.contains(&format!("already running, as {id}")), "{why}");
    assert!(call.take().is_none());

    // B's agent stopping A's run asks; A's own does not.
    let other = r.desk.begin(&conv(B), &plugin, true);
    let (_, why) = error_of(&r.ask(AGENT_B, RUN_STOP, json!({ "run": id })).await);
    assert!(why.contains("allows the stop"), "{why}");
    let held = other.take().unwrap();
    assert_eq!(held.started_by.as_deref(), Some("another conversation"));
    let stopped = r
        .ask(AGENT_A, RUN_STOP, json!({ "run": id }))
        .await
        .unwrap();
    assert_eq!(stopped["state"], "stopped");
    drop(call);
}

#[tokio::test]
async fn an_agent_stopping_the_persons_run_is_held() {
    let r = rig(true, true);
    let started = r.ask(PERSON, RUN_START, long("dev")).await.unwrap();
    let id = started["id"].as_str().unwrap().to_owned();
    let plugin = r.access.plugin.clone();
    let call = r.desk.begin(&conv(A), &plugin, true);
    let (_, why) = error_of(&r.ask(AGENT_A, RUN_STOP, json!({ "run": id })).await);
    assert!(why.contains("allows the stop"), "{why}");
    assert_eq!(call.take().unwrap().started_by.as_deref(), Some("you"));
    drop(call);
    let stopped = r.agent(AGENT_A, A, RUN_STOP, json!({ "run": id })).await;
    assert_eq!(stopped.unwrap()["state"], "stopped", "once allowed");
}

#[tokio::test]
async fn agents_may_start_off_refuses_an_agent_but_not_the_person() {
    let r = rig(true, true);
    *r.settings.lock().unwrap() = json!({ "agentsMayStart": false });
    let (_, why) = error_of(&r.agent(AGENT_A, A, RUN_START, long("dev")).await);
    assert!(why.contains("agentsMayStart"), "{why}");
    let started = r.ask(PERSON, RUN_START, long("dev")).await.unwrap();
    assert_eq!(started["state"], "running");
    r.tables.end(&r.access.ws, &r.access.plugin).await;
    assert!(r.tables.existing(&r.access.ws, &r.access.plugin).is_none());
}

#[tokio::test]
async fn the_params_are_strict() {
    let r = rig(true, true);
    let mut owner = long("dev");
    owner["owner"] = json!({ "kind": "person" });
    assert_eq!(
        error_of(&r.ask(AGENT_A, RUN_START, owner).await).0,
        INVALID_PARAMS
    );
    let v2 = json!({ "v": 2 });
    assert_eq!(
        error_of(&r.ask(PERSON, RUN_LIST, v2).await).0,
        INVALID_PARAMS
    );
    let bad_id = json!({ "run": "r_01HZX3K9Q4M7T2B8C5D6E7F8GA" });
    assert_eq!(
        error_of(&r.ask(PERSON, RUN_READ, bad_id).await).0,
        INVALID_PARAMS
    );
    let unknown = json!({ "run": "x_01HZX3K9Q4M7T2B8C5D6E7F8GA" });
    let (code, why) = error_of(&r.ask(PERSON, RUN_STOP, unknown).await);
    assert_eq!(code, REFUSED);
    assert!(why.contains("no run"), "{why}");
    assert_eq!(
        error_of(&r.ask(PERSON, "run.nothing", json!({})).await).0,
        NO_METHOD
    );

    // The folder stays in the workspace: no `..`, no network path, said for the person. A
    // backslash path is a network one only on Windows: elsewhere it is a folder's name.
    let windows_only: &[&str] = if cfg!(windows) {
        &[r"\\server\share"]
    } else {
        &[]
    };
    for &cwd in ["..", "//server/share"].iter().chain(windows_only) {
        let mut p = long("dev");
        p["cwd"] = cwd.into();
        let (code, why) = error_of(&r.ask(PERSON, RUN_START, p).await);
        assert_eq!(code, REFUSED, "{cwd}");
        assert!(why.contains("outside the workspace"), "{cwd}: {why}");
    }
    let too_many = json!({ "script": "x", "program": "x", "args": vec!["a"; 1001] });
    assert_eq!(
        error_of(&r.ask(PERSON, RUN_START, too_many).await).0,
        INVALID_PARAMS
    );
    let missing = json!({ "script": "x", "program": "no-such-program-papote" });
    let (_, why) = error_of(&r.ask(PERSON, RUN_START, missing).await);
    assert!(why.contains("was not found on your PATH"), "{why}");
}

fn restarting(mut p: Value) -> Value {
    p["restart"] = json!(true);
    p
}

#[tokio::test]
async fn an_agents_restart_is_one_card_and_the_old_run_lives_until_it_is_allowed() {
    let r = rig(true, true);
    let first = r.ask(PERSON, RUN_START, long("dev")).await.unwrap();
    let old = first["id"].as_str().unwrap().to_owned();
    let plugin = r.access.plugin.clone();

    let call = r.desk.begin(&conv(A), &plugin, true);
    let (code, why) = error_of(&r.ask(AGENT_A, RUN_START, restarting(long("dev"))).await);
    assert_eq!(code, REFUSED);
    assert!(why.contains("allows the restart"), "{why}");
    let hold = call.take().unwrap();
    assert_eq!(hold.action, RunAction::Restart);
    assert_eq!(hold.tool(), RUN_START);
    assert_eq!(hold.run.as_deref(), Some(old.as_str()));
    assert_eq!(hold.started_by.as_deref(), Some("you"), "another's run");
    drop(call);
    let runs = r.runs().await;
    assert_eq!(runs.len(), 1, "nothing new started");
    assert_eq!(runs[0]["state"], "running", "the old run is untouched");

    // Allowed: the call runs again under a ticket that does not ask.
    let new = r
        .agent(AGENT_A, A, RUN_START, restarting(long("dev")))
        .await
        .unwrap();
    assert_ne!(new["id"].as_str().unwrap(), old);
    assert_eq!(new["state"], "running");
    let runs = r.runs().await;
    let state_of = |id: &str| runs.iter().find(|x| x["id"] == id).unwrap()["state"].clone();
    assert_eq!(state_of(&old), "stopped");
    r.tables.end(&r.access.ws, &r.access.plugin).await;
}

#[tokio::test]
async fn a_restart_of_an_agents_own_run_is_held_too_and_without_restart_it_is_refused() {
    let r = rig(true, false);
    r.agent(AGENT_A, A, RUN_START, long("dev")).await.unwrap();
    let plugin = r.access.plugin.clone();
    let call = r.desk.begin(&conv(A), &plugin, true);
    let _ = r.ask(AGENT_A, RUN_START, restarting(long("dev"))).await;
    let hold = call.take().unwrap();
    assert_eq!(hold.action, RunAction::Restart);
    assert_eq!(hold.started_by.as_deref(), Some("this conversation"));
    let (_, why) = error_of(&r.ask(AGENT_A, RUN_START, long("dev")).await);
    assert!(why.contains("already running"), "{why}");
    assert!(call.take().is_none(), "a plain start asks nothing");
    drop(call);
    r.tables.end(&r.access.ws, &r.access.plugin).await;
}

#[tokio::test]
async fn the_persons_restart_stops_the_old_run_and_a_restart_without_one_starts_fresh() {
    let r = rig(true, true);
    let fresh = r
        .ask(PERSON, RUN_START, restarting(long("dev")))
        .await
        .unwrap();
    assert_eq!(fresh["state"], "running", "no live run: a plain start");
    // An agent's restart with no live run is the start's hold.
    let plugin = r.access.plugin.clone();
    r.ask(PERSON, RUN_STOP, json!({ "run": fresh["id"] }))
        .await
        .unwrap();
    let call = r.desk.begin(&conv(A), &plugin, true);
    let _ = r.ask(AGENT_A, RUN_START, restarting(long("dev"))).await;
    assert_eq!(call.take().unwrap().action, RunAction::Start);
    drop(call);

    let second = r.ask(PERSON, RUN_START, long("dev")).await.unwrap();
    let third = r
        .ask(PERSON, RUN_START, restarting(long("dev")))
        .await
        .unwrap();
    assert_ne!(second["id"], third["id"]);
    let runs = r.runs().await;
    let state = |id: &Value| runs.iter().find(|x| &x["id"] == id).unwrap()["state"].clone();
    assert_eq!(state(&second["id"]), "stopped");
    assert_eq!(state(&third["id"]), "running");
    r.tables.end(&r.access.ws, &r.access.plugin).await;
}

#[tokio::test]
async fn forget_drops_an_ended_run_and_refuses_a_live_one() {
    let r = rig(true, true);
    let started = r.ask(PERSON, RUN_START, long("dev")).await.unwrap();
    let id = started["id"].as_str().unwrap().to_owned();
    let (code, why) = error_of(&r.ask(AGENT_B, RUN_FORGET, json!({ "run": id })).await);
    assert_eq!(code, REFUSED);
    assert!(why.contains(&id), "{why}");
    assert_eq!(r.runs().await.len(), 1);

    r.ask(PERSON, RUN_STOP, json!({ "run": id })).await.unwrap();
    // Open to an agent, not held, with no tool call asking.
    let forgot = r
        .ask(AGENT_B, RUN_FORGET, json!({ "v": 1, "run": id }))
        .await;
    assert_eq!(forgot.unwrap(), json!({}));
    assert!(r.runs().await.is_empty());
    let (code, _) = error_of(&r.ask(PERSON, RUN_FORGET, json!({ "run": id })).await);
    assert_eq!(code, REFUSED, "an unknown run");

    for bad in [json!({ "run": id, "x": 1 }), json!({ "run": id, "v": 2 })] {
        assert_eq!(
            error_of(&r.ask(PERSON, RUN_FORGET, bad).await).0,
            INVALID_PARAMS
        );
    }
}
