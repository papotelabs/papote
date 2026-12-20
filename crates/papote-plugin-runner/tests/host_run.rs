//! The `papote:plugin/run` import through the real runner and the plugin host (wiki: Runner
//! plugin, Where the processes live): refused without the `host: run` grant; with it, an
//! agent's tool call reaches the core's runs, held when the approval mode asks; the call of a
//! view marked `actsForPerson` starts and reads runs as the person when the grant holds
//! `run.person` (`terminal.person` does not stand for it); the plugin never names the owner.

use crate::host_lab;

use host_lab::{Lab, built_runner, id, slow_timeouts, ws};
use papote_core::fakes::{CountingIds, FakeClock, RecordingSink};
use papote_core::ids::ConversationId;
use papote_core::plugin::PluginHost;
use papote_core::plugin::run::RunDesk;
use papote_core::plugin::view_ref::ViewRef;
use papote_plugin_host::{Host, RunLink, RunTables, Sandbox};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

const CONVERSATION: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8GA";

struct Rig {
    _lab: Lab,
    host: Host,
    tables: Arc<RunTables>,
    desk: Arc<RunDesk>,
    sink: Arc<RecordingSink>,
    _workspace: tempfile::TempDir,
}

/// A host whose plugin asks for `host`, granted as asked, over the core's runs, its workspace
/// a temporary folder. Its `runner` tab acts for the person when `host` asks for `run.person`
/// or `terminal.person` (one of which the manifest reader requires of it); so does the `quick`
/// panel it lends to the Dashboard, while its `plain` panel never does.
fn rig(host: Value) -> Rig {
    let acts = host.as_array().is_some_and(|h| {
        h.iter()
            .any(|c| c == "run.person" || c == "terminal.person")
    });
    let tabs = json!({ "shell.tab": [
        { "id": "runner", "title": "Runner", "view": "dist/tab.js", "actsForPerson": acts }
    ], "dashboard.panel": [
        { "id": "quick", "view": "dist/quick.js", "actsForPerson": acts },
        { "id": "plain", "view": "dist/plain.js" }
    ] });
    let lab = Lab::with_contributions(json!({ "host": host }), tabs);
    let tables = Arc::new(RunTables::new(
        Arc::new(CountingIds::default()),
        Arc::new(FakeClock::default()),
    ));
    let desk = Arc::new(RunDesk::default());
    let sandbox = Sandbox {
        runner: built_runner(),
        app_data: lab.app_data(),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: RunLink::new(tables.clone()).with_desk(desk.clone()),
    };
    let (host, sink) = lab.host_in(sandbox, slow_timeouts(), |_| {});
    let workspace = tempfile::tempdir().unwrap();
    host.set_workspace_folder(&ws(), Some(workspace.path().to_path_buf()));
    Rig {
        _lab: lab,
        host,
        tables,
        desk,
        sink,
        _workspace: workspace,
    }
}

fn conversation() -> ConversationId {
    ConversationId::parse(CONVERSATION).unwrap()
}

/// `run.start` params of a script that prints `hello` and ends.
fn hello() -> Value {
    if cfg!(windows) {
        json!({ "script": "hello", "program": "cmd", "args": ["/d", "/s", "/c", "echo hello"] })
    } else {
        json!({ "script": "hello", "program": "sh", "args": ["-c", "echo hello"] })
    }
}

impl Rig {
    /// The plugin's `runs` tool, called by a turn of the conversation during a call whose
    /// approval mode asks when `asks`: the core's answer, or `{ "error": … }`.
    async fn tool(&self, asks: bool, method: &str, params: Value) -> Value {
        let _call = self.desk.begin(&conversation(), &id(), asks);
        let args = json!({ "method": method, "params": params });
        let outcome = self
            .host
            .call_tool_for(&conversation(), None, &ws(), &id(), "runs", &args)
            .await
            .unwrap();
        if outcome.is_error {
            return json!({ "error": outcome.content });
        }
        serde_json::from_str(&outcome.content).unwrap()
    }

    /// The plugin's `runs` handler, called by the Runner tab.
    async fn view(&self, method: &str, params: Value) -> Value {
        self.view_of("shell.tab:runner", method, params).await
    }

    /// The plugin's `runs` handler, called by the view the shell names `view`.
    async fn view_of(&self, view: &str, method: &str, params: Value) -> Value {
        let view = ViewRef::parse(view).unwrap();
        let args = json!({ "method": method, "params": params });
        self.host
            .call_view(&ws(), id().as_str(), Some(&view), "runs", args)
            .await
            .unwrap()
    }
}

fn error(answer: &Value) -> &str {
    answer["error"].as_str().unwrap_or_default()
}

#[tokio::test]
async fn a_plugin_without_the_grant_is_refused() {
    let r = rig(json!(["terminal"]));
    let answer = r.tool(false, "run.list", json!({})).await;
    assert!(error(&answer).contains("is not granted runs"), "{answer}");
}

#[tokio::test]
async fn an_agents_start_is_held_when_the_approval_mode_asks() {
    let r = rig(json!(["run"]));
    let answer = r.tool(true, "run.start", hello()).await;
    assert!(error(&answer).contains("holds this call"), "{answer}");
    assert!(r.tables.runs(&ws(), &id()).list().is_empty(), "nothing ran");

    let started = r.tool(false, "run.start", hello()).await;
    let owner = json!({ "kind": "agent", "conversation": CONVERSATION });
    assert_eq!(started["owner"], owner, "{started}");

    // The plugin cannot name whom it acts for, and the import carries no other family.
    let named = r
        .tool(false, "run.list", json!({ "owner": "person" }))
        .await;
    assert!(!error(&named).is_empty(), "{named}");
    let other = r.tool(false, "terminal.list_sessions", json!({})).await;
    assert!(error(&other).contains("is not a run request"), "{other}");
}

#[tokio::test]
async fn the_tab_starts_as_the_person_and_reads_with_a_cursor() {
    let r = rig(json!(["run", "run.person"]));
    let started = r.view("run.start", hello()).await;
    assert_eq!(started["owner"], json!({ "kind": "person" }), "{started}");
    let run = started["id"].as_str().unwrap().to_owned();

    let (mut text, mut cursor) = (String::new(), 0);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let read = r
            .view("run.read", json!({ "run": run, "cursor": cursor }))
            .await;
        for chunk in read["chunks"].as_array().unwrap() {
            text.push_str(chunk["text"].as_str().unwrap());
        }
        cursor = read["cursor"].as_u64().unwrap();
        if read["run"]["state"] == "succeeded" && read["chunks"].as_array().unwrap().is_empty() {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "{read}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(text.contains("hello"), "{text}");
    let listed = r.view("run.list", json!({})).await;
    assert_eq!(listed["runs"][0]["logBytes"], json!(cursor), "{listed}");

    // The plugin stores the log, then has the core forget the ended run.
    let forgot = r.view("run.forget", json!({ "run": run })).await;
    assert_eq!(forgot, json!({}), "{forgot}");
    assert!(
        r.view("run.list", json!({})).await["runs"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_lent_panel_marked_acting_starts_as_the_person_and_another_does_not() {
    let r = rig(json!(["run", "run.person"]));
    let started = r
        .view_of("dashboard.panel:quick", "run.start", hello())
        .await;
    assert_eq!(started["owner"], json!({ "kind": "person" }), "{started}");

    let refused = r
        .view_of("dashboard.panel:plain", "run.start", hello())
        .await;
    assert!(
        error(&refused).contains("does not act for the person"),
        "{refused}"
    );
    assert_eq!(r.tables.runs(&ws(), &id()).list().len(), 1, "one run");
}

#[tokio::test]
async fn terminal_person_does_not_act_for_the_person_in_the_runs() {
    let r = rig(json!(["run", "terminal", "terminal.person"]));
    for acting in ["shell.tab:runner", "dashboard.panel:quick"] {
        let answer = r.view_of(acting, "run.list", json!({})).await;
        assert!(error(&answer).contains("run.person"), "{acting}: {answer}");
    }
}

impl Rig {
    /// Has the plugin make `method` on each tick of its timer `pump`, and the first answer to
    /// it (a tick serves no message, as a backend `pump` does).
    ///
    /// The timer is stopped while the request changes: ticks and calls are served one at a
    /// time, so once `timer_clear` returns no tick comes until `timer_set`, and every answer
    /// counted after it is the new request's. With the timer left running, a tick between the
    /// change and the count was taken for the old request's, and the next one answered
    /// instead: for `run.forget`, a run already forgotten.
    async fn on_tick(&self, method: &str, params: Value) -> Value {
        let seen = || {
            let events = self.sink.events();
            events
                .into_iter()
                .filter(|e| e.name == "tick_run" && e.plugin == id())
                .map(|e| e.data["result"].clone())
                .collect::<Vec<_>>()
        };
        let pump = |tool: &'static str, args: Value| async move {
            self.host
                .call_tool(&ws(), &id(), tool, &args)
                .await
                .unwrap()
        };
        pump("timer_clear", json!({ "id": "pump" })).await;
        pump("tick_runs", json!({ "method": method, "params": params })).await;
        let before = seen().len();
        pump("timer_set", json!({ "id": "pump", "every_ms": 50 })).await;
        let end = tokio::time::Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(answer) = seen().get(before) {
                return answer.clone();
            }
            assert!(
                tokio::time::Instant::now() < end,
                "no tick answered {method}"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }
}

#[tokio::test]
async fn a_timers_tick_lists_reads_and_forgets_but_neither_starts_nor_stops() {
    let r = rig(json!(["run"]));
    let started = r.tool(false, "run.start", hello()).await;
    let run = started["id"].as_str().unwrap().to_owned();

    let listed = r.on_tick("run.list", json!({})).await;
    assert_eq!(listed["runs"][0]["id"], json!(run), "{listed}");

    // Read to the end, as the pump does, by the cursor each answer gives back.
    let (mut text, mut cursor) = (String::new(), 0);
    let end = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let read = r
            .on_tick("run.read", json!({ "run": run, "cursor": cursor }))
            .await;
        for chunk in read["chunks"].as_array().unwrap() {
            text.push_str(chunk["text"].as_str().unwrap());
        }
        cursor = read["cursor"].as_u64().unwrap();
        if read["run"]["state"] == "succeeded" && read["chunks"].as_array().unwrap().is_empty() {
            break;
        }
        assert!(tokio::time::Instant::now() < end, "{read}");
    }
    assert!(text.contains("hello"), "{text}");

    // Starting and stopping need someone to act for: refused on a tick.
    for (method, params) in [("run.start", hello()), ("run.stop", json!({ "run": run }))] {
        let answer = r.on_tick(method, params).await;
        assert!(
            error(&answer).contains("answered only while"),
            "{method}: {answer}"
        );
    }
    assert_eq!(
        r.tables.runs(&ws(), &id()).list().len(),
        1,
        "nothing started"
    );

    // The pump stores the ended run, then has the core forget it.
    let forgot = r.on_tick("run.forget", json!({ "run": run })).await;
    assert_eq!(forgot, json!({}), "{forgot}");
    assert!(r.tables.runs(&ws(), &id()).list().is_empty());
}
