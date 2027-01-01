use super::*;
use crate::store::Store;
use papote_plugin_sdk::Server;
use std::cell::Cell;
use std::rc::Rc;

pub(super) struct Fixture {
    pub(super) dir: tempfile::TempDir,
    pub(super) server: Server<Qa>,
    pub(super) clock: Rc<Cell<u64>>,
}

pub(super) fn fixture() -> Fixture {
    fixture_with(Box::new(NoConversations))
}

/// A fixture whose core answers `conversation.list` with `core`.
pub(super) fn fixture_with(core: Box<dyn Conversations>) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let clock = Rc::new(Cell::new(1_000_000));
    let (now, mut n, mut m) = (Rc::clone(&clock), 0, 0);
    let qa = Qa::new(
        Store::new(dir.path().join("ws/.papote/qa")),
        Sources {
            now: Box::new(move || now.get()),
            finding_id: Box::new(move || {
                n += 1;
                format!("f_{n}")
            }),
            run_suffix: Box::new(move || {
                m += 1;
                format!("a{m}")
            }),
        },
    )
    .with_conversations(core);
    Fixture {
        dir,
        server: Server::new(qa),
        clock,
    }
}

impl Fixture {
    pub(super) fn qa_dir(&self) -> std::path::PathBuf {
        self.dir.path().join("ws/.papote/qa")
    }

    pub(super) fn ask(&mut self, method: &str, params: Value) -> Value {
        let line = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let answer = self.server.handle(&line.to_string()).expect("an answer");
        serde_json::from_str(&answer).unwrap()
    }

    pub(super) fn result(&mut self, method: &str, params: Value) -> Value {
        let answer = self.ask(method, params);
        assert!(answer.get("error").is_none(), "{answer}");
        answer["result"].clone()
    }

    pub(super) fn error(&mut self, method: &str, params: Value) -> String {
        let answer = self.ask(method, params);
        answer["error"]["message"]
            .as_str()
            .expect("an error")
            .to_owned()
    }

    /// A tool's answer: its JSON when it worked, its error text when it did not.
    pub(super) fn call(&mut self, name: &str, arguments: Value) -> Result<Value, String> {
        self.call_with(name, arguments, json!({}))
    }

    /// [`Fixture::call`] made by the conversation `conversation`, as the host says in `_meta`.
    pub(super) fn call_in(&mut self, conversation: &str, name: &str, arguments: Value) -> Value {
        let meta = json!({ "papote/conversation": { "id": conversation, "title": "QA" } });
        self.call_with(name, arguments, meta).unwrap()
    }

    pub(super) fn call_with(
        &mut self,
        name: &str,
        arguments: Value,
        meta: Value,
    ) -> Result<Value, String> {
        let r = self.result(
            "tools/call",
            json!({ "name": name, "arguments": arguments, "_meta": meta }),
        );
        let text = r["content"][0]["text"].as_str().unwrap().to_owned();
        if r["isError"] == true {
            Err(text)
        } else {
            Ok(serde_json::from_str(&text).unwrap())
        }
    }

    pub(super) fn tool(&mut self, name: &str, arguments: Value) -> Value {
        self.call(name, arguments).unwrap()
    }

    /// Writes the scenario "Sign in" (id `sign-in`) beside the store, unless it is there.
    pub(super) fn ensure_scenario(&self) {
        let path = self.qa_dir().join("scenarios/sign-in.md");
        if !path.exists() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, SIGN_IN).unwrap();
        }
    }

    /// Creates and begins a run of "Sign in" in one call, a second later than the last.
    pub(super) fn begin(&mut self) -> String {
        self.ensure_scenario();
        self.clock.set(self.clock.get() + 1000);
        let r = self.tool("begin_run", run_args());
        r["runId"].as_str().unwrap().to_owned()
    }

    /// Saves an (empty) file of the run `run`, as the browser would, and answers its evidence path.
    pub(super) fn shot(&self, run: &str, name: &str) -> String {
        let path = format!("runs/{run}/{name}");
        let file = self.qa_dir().join(&path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, b"x").unwrap();
        path
    }

    pub(super) fn report(&mut self, run: &str, title: &str) -> Value {
        self.shot(run, "a.png");
        self.tool("add_finding", finding_args(run, title))
    }

    pub(super) fn events(&mut self) -> usize {
        let sent = self.server.outbox().take();
        sent.iter()
            .filter(|m| m.contains("\"view.event\"") && m.contains("\"changed\""))
            .count()
    }

    pub(super) fn settings(&mut self, settings: Value) {
        let note = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "settings": settings } });
        assert!(self.server.handle(&note.to_string()).is_none());
    }

    pub(super) fn file(&self, name: &str) -> Value {
        let text = std::fs::read_to_string(self.qa_dir().join(name)).unwrap();
        serde_json::from_str(&text).unwrap()
    }
}

const SIGN_IN: &str = "---\nname: Sign in\nscript: dev\ntags: [auth, smoke]\n---\n## Goal\nA user signs in.\n## Steps\n1. Open the app\n2. Click Sign in\n## Expected\nThe home page opens.\n";

pub(super) fn run_args() -> Value {
    json!({ "scenario": "sign-in", "branch": "dev", "toCommit": "bbb", "target": "http://localhost:1420" })
}

pub(super) fn finding_args(run: &str, title: &str) -> Value {
    json!({
        "runId": run, "kind": "bug", "severity": "high", "title": title,
        "expected": "It opens", "actual": "It crashes", "steps": ["Open the tab", "Click Save"],
        "evidence": [{ "kind": "screenshot", "path": format!("runs/{run}/a.png"), "caption": "The crash" }],
    })
}

pub(super) fn titles(v: &Value) -> Vec<String> {
    let list = v["findings"].as_array().unwrap();
    list.iter()
        .map(|x| x["title"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn lists_its_tools_and_refuses_an_unknown_method() {
    let mut f = fixture();
    let listed = f.result("tools/list", json!({}));
    let names: Vec<&str> = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "list_scenarios",
            "read_scenario",
            "save_scenario",
            "move_scenario",
            "begin_run",
            "add_finding",
            "end_run",
            "last_run",
            "list_findings",
            "mark_fixed",
            "read_batch"
        ]
    );
    assert!(f.error("nothing", json!({})).contains("nothing"));
    for gone in ["automation", "stopRun", "automation.current"] {
        assert!(f.error(gone, json!({})).contains(gone));
    }
    assert!(
        f.call("nothing", json!({}))
            .unwrap_err()
            .contains("Unknown tool")
    );
}

#[test]
fn a_finding_is_added_listed_and_linked_to_its_run() {
    let mut f = fixture();
    let run = f.begin();
    f.events();
    let added = f.report(&run, "Save crashes");
    assert_eq!(added, json!({ "id": "f_1" }));
    assert_eq!(f.events(), 1);
    let listed = f.tool("list_findings", json!({}));
    let finding = &listed["findings"][0];
    assert_eq!(finding["fingerprint"], "bug:save crashes");
    assert_eq!(finding["state"], "new");
    assert_eq!(finding["runId"], json!(run));
    assert_eq!(finding["createdAt"], 1_001_000);
    assert_eq!(finding["steps"], json!(["Open the tab", "Click Save"]));
    assert_eq!(f.tool("last_run", json!({}))["findingIds"], json!(["f_1"]));
    assert_eq!(f.file("findings.json")["version"], 1);
}

#[test]
fn the_same_open_problem_is_skipped_as_a_duplicate_until_it_is_fixed() {
    let mut f = fixture();
    let run = f.begin();
    f.report(&run, "Save  crashes");
    let again = f.report(&run, "  save CRASHES ");
    assert_eq!(again, json!({ "skipped": "duplicate", "id": "f_1" }));
    let conversation = json!({ "id": "c_1", "title": "Fix it" });
    f.result(
        "markFixing",
        json!({ "id": "f_1", "conversation": conversation }),
    );
    assert_eq!(f.report(&run, "Save crashes")["skipped"], "duplicate");
    f.result("markFixed", json!({ "id": "f_1" }));
    assert_eq!(f.report(&run, "Save crashes"), json!({ "id": "f_2" }));
    let all = f.tool("list_findings", json!({}));
    assert_eq!(all["findings"].as_array().unwrap().len(), 2);
}

#[test]
fn an_ignored_problem_is_skipped_until_it_is_restored() {
    let mut f = fixture();
    let run = f.begin();
    f.report(&run, "Save crashes");
    f.result("ignore", json!({ "id": "f_1", "reason": "Known" }));
    let skipped = f.report(&run, "Save crashes");
    assert_eq!(skipped, json!({ "skipped": "ignored" }));
    f.result("restore", json!({ "id": "f_1" }));
    assert_eq!(f.report(&run, "save crashes")["skipped"], "duplicate");
}

#[test]
fn a_finding_that_is_wrong_is_refused_and_names_what() {
    let mut f = fixture();
    let run = f.begin();
    let with = |key: &str, value: Value| {
        let mut args = finding_args(&run, "T");
        args[key] = value;
        args
    };
    let cases = [
        ("kind", json!("typo"), "kind must be one of"),
        ("severity", json!("urgent"), "severity must be one of"),
        ("title", json!("   "), "title is empty"),
        ("title", json!("x".repeat(201)), "title is longer than 200"),
        ("steps", json!("one"), "steps must be a list"),
        ("steps", json!([1]), "steps must be a list"),
        ("evidence", json!([{ "kind": "gif" }]), "evidence's kind"),
        (
            "evidence",
            json!([{ "kind": "log", "colour": 1 }]),
            "unknown argument",
        ),
        ("colour", json!(1), "unknown argument"),
    ];
    for (key, value, expected) in cases {
        let why = f.call("add_finding", with(key, value)).unwrap_err();
        assert!(why.contains(expected), "{key}: {why}");
    }
    assert_eq!(f.tool("list_findings", json!({}))["findings"], json!([]));
}

#[test]
fn evidence_must_stay_inside_the_qa_folder() {
    let mut f = fixture();
    let run = f.begin();
    let bad = [
        "/etc/passwd",
        "C:/x.png",
        "..\\x.png",
        "../x.png",
        "a/../../x.png",
        "a//b.png",
        "./a.png",
        "",
    ];
    for path in bad {
        let mut args = finding_args(&run, "T");
        args["evidence"] = json!([{ "kind": "screenshot", "path": path }]);
        let why = f.call("add_finding", args).unwrap_err();
        assert!(why.contains("evidence path"), "{path}: {why}");
    }
    let mut args = finding_args(&run, "T");
    let video = f.shot(&run, "b.webm");
    args["evidence"] = json!([
        { "kind": "log", "text": "boom" },
        { "kind": "video", "path": video },
    ]);
    f.tool("add_finding", args);
}

#[path = "evidence_check_tests.rs"]
mod evidence_check_tests;

#[test]
fn a_finding_goes_only_to_a_running_run() {
    let mut f = fixture();
    let why = f.call("add_finding", finding_args("r1x", "T")).unwrap_err();
    assert!(why.contains("runs/r1x/run.json does not exist"), "{why}");
    let run = f.begin();
    f.tool("end_run", json!({ "runId": run, "state": "done" }));
    let why = f.call("add_finding", finding_args(&run, "T")).unwrap_err();
    assert!(why.contains("not running"), "{why}");
}

#[test]
fn findings_are_listed_newest_first_and_by_state() {
    let mut f = fixture();
    let run = f.begin();
    f.report(&run, "One");
    f.clock.set(f.clock.get() + 10);
    f.report(&run, "Two");
    f.result("markFixed", json!({ "id": "f_1" }));
    assert_eq!(titles(&f.tool("list_findings", json!({}))), ["Two", "One"]);
    let fixed = f.tool("list_findings", json!({ "state": "fixed" }));
    assert_eq!(titles(&fixed), ["One"]);
    assert!(f.call("list_findings", json!({ "state": "old" })).is_err());
    assert_eq!(titles(&f.result("findings", json!({}))), ["Two", "One"]);
}

#[path = "handler_tests.rs"]
mod handlers;

#[path = "run_tests.rs"]
mod runs_tests;

#[path = "scenario_handler_tests.rs"]
mod scenario_handlers;

#[path = "finding_tests.rs"]
mod findings_tests;

#[path = "scenario_parse_tests.rs"]
mod scenario_parse;

#[path = "scenario_ops_tests.rs"]
mod scenario_ops;

#[path = "scenario_dir_ops_tests.rs"]
mod scenario_dir_ops;

#[path = "scenario_read_tests.rs"]
mod scenario_read;

#[path = "run_more_tests.rs"]
mod runs_more;

#[path = "prompt_more_tests.rs"]
mod prompt_more;

#[path = "evidence_tests.rs"]
mod evidence_tests;

#[path = "batch_ops_tests.rs"]
mod batch_tests;

#[path = "run_watch_tests.rs"]
mod run_watch_tests;

#[path = "prune_tests.rs"]
mod prune_tests;

#[path = "known_tests.rs"]
mod known_tests;

#[path = "tester_agent_tests.rs"]
mod tester_agent_tests;

#[path = "batch_page_tests.rs"]
mod batch_page_tests;

#[path = "worktree_call_tests.rs"]
mod worktree_calls;

#[path = "worktree_tab_tests.rs"]
mod worktree_tab;
