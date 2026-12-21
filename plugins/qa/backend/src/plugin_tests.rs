use super::*;
use crate::store::Store;
use papote_plugin_sdk::Server;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The core's automations, faked: each request is kept in `calls`. While `down`, each is refused
/// as for a plugin without the grant; while `refuse`, the entry is refused alone; `running` is the
/// conversation of the run the core says is going; `stop_fails` makes `automation.stop` fail.
#[derive(Clone, Default)]
struct Core {
    calls: Rc<RefCell<Vec<(String, Value)>>>,
    down: Rc<Cell<bool>>,
    refuse: Rc<Cell<bool>>,
    stop_fails: Rc<Cell<bool>>,
    running: Rc<RefCell<Option<String>>>,
}

impl Core {
    fn state(&self) -> Value {
        let mut state = json!({ "key": "run-qa", "approved": false, "hash": "h" });
        if let Some(c) = &*self.running.borrow() {
            state["running"] = json!({ "startedAt": 1, "conversation": c });
        }
        state
    }

    /// The lists sent with `automation.sync`, oldest first.
    fn synced(&self) -> Vec<Value> {
        let calls = self.calls.borrow();
        let sent = calls.iter().filter(|(m, _)| m == "automation.sync");
        sent.map(|(_, p)| p["automations"].clone()).collect()
    }

    fn count(&self, method: &str) -> usize {
        self.calls
            .borrow()
            .iter()
            .filter(|(m, _)| m == method)
            .count()
    }
}

impl crate::automate::Automations for Core {
    fn request(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        self.calls
            .borrow_mut()
            .push((method.to_owned(), params.clone()));
        if self.down.get() {
            return Err(format!("{method}: plugin qa is not granted automations"));
        }
        Ok(match method {
            "automation.sync" if self.refuse.get() => json!({
                "states": [],
                "refused": [{ "index": 0, "key": "run-qa", "reason": "unknown-agent", "message": "no qa.tester" }],
            }),
            "automation.state" if self.refuse.get() => json!({ "states": [] }),
            "automation.sync" | "automation.state" => json!({ "states": [self.state()] }),
            "automation.stop" if self.stop_fails.get() => return Err("the core is gone".into()),
            "automation.stop" => json!({ "stopped": true }),
            other => panic!("the backend sent the core {other}"),
        })
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    server: Server<Qa>,
    clock: Rc<Cell<u64>>,
    core: Core,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::default();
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
    .with_automations(Box::new(core.clone()));
    Fixture {
        dir,
        server: Server::new(qa),
        clock,
        core,
    }
}

impl Fixture {
    fn qa_dir(&self) -> std::path::PathBuf {
        self.dir.path().join("ws/.papote/qa")
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        let line = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let answer = self.server.handle(&line.to_string()).expect("an answer");
        serde_json::from_str(&answer).unwrap()
    }

    fn result(&mut self, method: &str, params: Value) -> Value {
        let answer = self.ask(method, params);
        assert!(answer.get("error").is_none(), "{answer}");
        answer["result"].clone()
    }

    fn error(&mut self, method: &str, params: Value) -> String {
        let answer = self.ask(method, params);
        answer["error"]["message"]
            .as_str()
            .expect("an error")
            .to_owned()
    }

    /// A tool's answer: its JSON when it worked, its error text when it did not.
    fn call(&mut self, name: &str, arguments: Value) -> Result<Value, String> {
        let r = self.result(
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        );
        let text = r["content"][0]["text"].as_str().unwrap().to_owned();
        if r["isError"] == true {
            Err(text)
        } else {
            Ok(serde_json::from_str(&text).unwrap())
        }
    }

    fn tool(&mut self, name: &str, arguments: Value) -> Value {
        self.call(name, arguments).unwrap()
    }

    fn begin(&mut self) -> String {
        self.clock.set(self.clock.get() + 1000);
        let r = self.tool("begin_run", run_args());
        r["runId"].as_str().unwrap().to_owned()
    }

    fn report(&mut self, run: &str, title: &str) -> Value {
        self.tool("add_finding", finding_args(run, title))
    }

    fn events(&mut self) -> usize {
        let sent = self.server.outbox().take();
        sent.iter()
            .filter(|m| m.contains("\"view.event\"") && m.contains("\"changed\""))
            .count()
    }

    fn settings(&mut self, settings: Value) {
        let note = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "settings": settings } });
        assert!(self.server.handle(&note.to_string()).is_none());
    }

    fn file(&self, name: &str) -> Value {
        let text = std::fs::read_to_string(self.qa_dir().join(name)).unwrap();
        serde_json::from_str(&text).unwrap()
    }
}

fn run_args() -> Value {
    json!({ "branch": "dev", "fromCommit": "aaa", "toCommit": "bbb", "target": "http://localhost:1420", "instances": 2 })
}

fn finding_args(run: &str, title: &str) -> Value {
    json!({
        "runId": run, "kind": "bug", "severity": "high", "title": title,
        "expected": "It opens", "actual": "It crashes", "steps": ["Open the tab", "Click Save"],
        "evidence": [{ "kind": "screenshot", "path": "runs/x/a.png", "caption": "The crash" }],
    })
}

fn titles(v: &Value) -> Vec<String> {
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
            "begin_run",
            "add_finding",
            "end_run",
            "last_run",
            "list_findings",
            "mark_fixed"
        ]
    );
    assert!(f.error("nothing", json!({})).contains("nothing"));
    assert!(
        f.call("nothing", json!({}))
            .unwrap_err()
            .contains("Unknown tool")
    );
}

#[test]
fn a_run_begins_ends_and_is_the_last_run() {
    let mut f = fixture();
    assert_eq!(f.tool("last_run", json!({})), Value::Null);
    let id = f.begin();
    assert_eq!(id, "r1001000a1");
    assert_eq!(f.events(), 1);
    let last = f.tool("last_run", json!({}));
    assert_eq!(last["id"], json!(id));
    assert_eq!(last["state"], "running");
    assert_eq!(last["findingIds"], json!([]));
    assert_eq!(last["instances"], 2);
    f.clock.set(1_005_000);
    let end = json!({ "runId": id, "state": "done", "costMicros": 1_500_000 });
    let ended = f.tool("end_run", end);
    assert_eq!(ended["state"], "done");
    assert_eq!(ended["endedAt"], 1_005_000);
    assert_eq!(ended["costMicros"], 1_500_000);
    assert_eq!(f.tool("last_run", json!({}))["toCommit"], "bbb");
    assert_eq!(f.events(), 1);
}

#[test]
fn a_run_cannot_begin_while_another_runs_and_says_which() {
    let mut f = fixture();
    let id = f.begin();
    let why = f.call("begin_run", run_args()).unwrap_err();
    assert!(why.contains(&id) && why.contains("still running"), "{why}");
    f.tool("end_run", json!({ "runId": id, "state": "stopped" }));
    f.begin();
}

#[test]
fn a_run_with_bad_arguments_is_refused_and_not_kept() {
    let mut f = fixture();
    let ok = json!({ "branch": "dev", "target": "t", "instances": 1 });
    let with = |key: &str, value: Value| {
        let mut args = ok.clone();
        args[key] = value;
        args
    };
    let mut without_branch = ok.clone();
    without_branch.as_object_mut().unwrap().remove("branch");
    let mut without_target = ok.clone();
    without_target.as_object_mut().unwrap().remove("target");
    for bad in [
        with("instances", json!(5)),
        with("commits", json!("abc")),
        with("colour", json!("red")),
        without_branch,
        without_target,
    ] {
        assert!(f.call("begin_run", bad).is_err());
    }
    assert_eq!(f.tool("last_run", json!({})), Value::Null);
    assert_eq!(f.events(), 0);
}

#[test]
fn a_run_ends_once_and_only_with_an_ending_state() {
    let mut f = fixture();
    let id = f.begin();
    let running = json!({ "runId": id, "state": "running" });
    assert!(f.call("end_run", running).is_err());
    f.tool("end_run", json!({ "runId": id, "state": "failed" }));
    let again = json!({ "runId": id, "state": "done" });
    let why = f.call("end_run", again).unwrap_err();
    assert!(why.contains("already failed"), "{why}");
    let unknown = json!({ "runId": "r1nope0", "state": "done" });
    let why = f.call("end_run", unknown).unwrap_err();
    assert!(
        why.contains("runs/r1nope0/run.json does not exist"),
        "{why}"
    );
    let evil = json!({ "runId": "../evil", "state": "done" });
    let why = f.call("end_run", evil).unwrap_err();
    assert!(why.contains("not a run id"), "{why}");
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
    args["evidence"] = json!([
        { "kind": "log", "text": "boom" },
        { "kind": "video", "path": "runs/a/b.webm" },
    ]);
    f.tool("add_finding", args);
}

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

#[path = "automate_tests.rs"]
mod automate;

#[path = "finding_tests.rs"]
mod findings_tests;
