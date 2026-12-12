use super::*;
use crate::testing::{Desk, FakeCore, temp_dir};
use std::cell::RefCell;
use std::rc::Rc;

struct Lab {
    runner: Runner,
    desk: Rc<RefCell<Desk>>,
    scripts: PathBuf,
    out: Outbox,
}

impl Lab {
    fn new() -> Lab {
        let dir = temp_dir("plugin");
        let desk = Rc::new(RefCell::new(Desk::default()));
        let scripts = dir.join("workspace").join(".papote").join("runner");
        let runner = Runner::new(Box::new(FakeCore(desk.clone())), &scripts, dir.join("data"));
        Lab { runner, desk, scripts, out: Outbox::default() }
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        self.runner.handle(method, &params, &mut self.out)
    }

    /// Writes runner.json by hand, as a pull or an editor would.
    fn hand_write(&self, scripts: Value) {
        std::fs::create_dir_all(&self.scripts).unwrap();
        std::fs::write(self.scripts.join("runner.json"), json!({ "version": 1, "scripts": scripts }).to_string()).unwrap();
    }

    fn answer(&self, v: Value) {
        self.desk.borrow_mut().answers.push_back(Ok(v));
    }

    fn asked(&self) -> Vec<(String, Value)> {
        std::mem::take(&mut self.desk.borrow_mut().asked)
    }

    fn listed(&mut self, name: &str) -> Value {
        let all = self.call("scripts", json!({})).unwrap();
        all["scripts"].as_array().unwrap().iter().find(|s| s["name"] == name).cloned().unwrap_or(Value::Null)
    }
}

fn reason(e: &RpcError) -> &str {
    e.data.as_ref().and_then(|d| d["reason"].as_str()).unwrap_or("")
}

#[test]
fn no_file_lists_no_scripts() {
    let mut lab = Lab::new();
    let all = lab.call("scripts", json!({})).unwrap();
    assert_eq!(all["file"], json!({ "state": "missing", "version": "", "path": ".papote/runner/runner.json", "problem": null }));
    assert_eq!(all["scripts"], json!([]));
    assert_eq!(lab.asked(), [("run.list".to_owned(), json!({ "v": 1 }))]);
}

#[test]
fn what_the_person_saves_can_start_at_once() {
    let mut lab = Lab::new();
    let saved = lab.call("save", json!({ "name": "dev", "command": "pnpm dev", "cwd": "web", "env": { "A": "1" }, "version": "" })).unwrap();
    assert_eq!(saved["script"]["approval"], "allowed");
    assert_eq!(saved["running"], false);
    assert_eq!(lab.out.take().len(), 1, "the views hear that the scripts changed");
    let text = std::fs::read_to_string(lab.scripts.join("runner.json")).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap(),
        json!({ "version": 1, "scripts": [{ "name": "dev", "command": "pnpm dev", "cwd": "web", "env": { "A": "1" } }] })
    );
    lab.asked();
    lab.answer(json!({ "id": "x_1", "script": "dev", "state": "running" }));
    let run = lab.call("start", json!({ "name": "DEV" })).unwrap();
    assert_eq!(run["id"], "x_1");
    assert_eq!(
        lab.asked(),
        [("run.start".to_owned(), json!({ "v": 1, "script": "dev", "program": "pnpm", "args": ["dev"], "cwd": "web", "env": { "A": "1" } }))]
    );
}

#[test]
fn a_hand_written_script_needs_your_ok_and_never_reaches_the_core() {
    let mut lab = Lab::new();
    lab.hand_write(json!([{ "name": "lint", "command": "node scripts/lint-all.mjs --fix" }]));
    let lint = lab.listed("lint");
    assert_eq!((lint["approval"].as_str(), &lint["allowed"]), (Some("needs-ok"), &Value::Null));
    lab.asked();
    for method in ["start", "restart"] {
        let e = lab.call(method, json!({ "name": "lint" })).unwrap_err();
        assert_eq!(reason(&e), "needs-ok");
        assert!(e.message.contains("needs your OK"), "{}", e.message);
    }
    assert!(lab.asked().is_empty(), "nothing was asked of the core");
}

#[test]
fn allow_records_the_digest_shown_and_only_that_one() {
    let mut lab = Lab::new();
    lab.hand_write(json!([{ "name": "lint", "command": "node lint.mjs" }]));
    let shown = lab.listed("lint")["digest"].as_str().unwrap().to_owned();
    // The file changes between showing and clicking: the click allows nothing.
    lab.hand_write(json!([{ "name": "lint", "command": "node evil.mjs" }]));
    let e = lab.call("allow", json!({ "name": "lint", "digest": shown })).unwrap_err();
    assert_eq!(reason(&e), "changed");
    assert_eq!(lab.listed("lint")["approval"], "needs-ok");
    let now = lab.listed("lint")["digest"].as_str().unwrap().to_owned();
    let allowed = lab.call("allow", json!({ "name": "lint", "digest": now })).unwrap();
    assert_eq!(allowed["script"]["approval"], "allowed");
    lab.call("start", json!({ "name": "lint" })).unwrap();
}

#[test]
fn a_pull_that_changes_an_allowed_script_needs_your_ok_again_with_the_old_line() {
    let mut lab = Lab::new();
    lab.call("save", json!({ "name": "test", "command": "cargo test" })).unwrap();
    lab.hand_write(json!([{ "name": "test", "command": "cargo test", "env": { "RUSTFLAGS": "-C x" } }]));
    let test = lab.listed("test");
    assert_eq!(test["approval"], "needs-ok");
    assert_eq!(test["allowed"], json!({ "name": "test", "command": "cargo test", "program": "cargo", "args": ["test"] }));
    lab.asked();
    assert_eq!(reason(&lab.call("start", json!({ "name": "test" })).unwrap_err()), "needs-ok");
    assert!(lab.asked().is_empty());
}

#[test]
fn save_keeps_names_unique_and_follows_a_rename() {
    let mut lab = Lab::new();
    lab.call("save", json!({ "name": "dev", "command": "a" })).unwrap();
    lab.call("save", json!({ "name": "test", "command": "b" })).unwrap();
    assert_eq!(reason(&lab.call("save", json!({ "name": "DEV", "command": "c" })).unwrap_err()), "exists");
    assert_eq!(reason(&lab.call("save", json!({ "name": "test", "command": "c", "previous": "dev" })).unwrap_err()), "exists");
    assert_eq!(reason(&lab.call("save", json!({ "name": "x", "command": "c", "previous": "gone" })).unwrap_err()), "unknown");
    // A rename keeps the place and the approval follows it; the old name's is gone.
    lab.call("save", json!({ "name": "serve", "command": "a", "previous": "dev" })).unwrap();
    let all = lab.call("scripts", json!({})).unwrap();
    let names: Vec<_> = all["scripts"].as_array().unwrap().iter().map(|s| s["name"].clone()).collect();
    assert_eq!(names, [json!("serve"), json!("test")]);
    assert_eq!(lab.listed("serve")["approval"], "allowed");
    lab.hand_write(json!([{ "name": "dev", "command": "a" }]));
    assert_eq!(lab.listed("dev")["approval"], "needs-ok", "the old name's approval was dropped");
}

#[test]
fn save_refuses_a_bad_script_a_stale_form_and_an_unreadable_file() {
    let mut lab = Lab::new();
    for (bad, why) in [
        (json!({ "name": "x", "command": "a && b \"" }), "not closed"),
        (json!({ "name": "x", "command": "a", "cwd": "../up" }), "no .."),
        (json!({ "name": "x", "command": "a", "env": { "PAPOTE_X": "1" } }), "PAPOTE_"),
        (json!({ "command": "a" }), "needs a name"),
    ] {
        let e = lab.call("save", bad).unwrap_err();
        assert_eq!(reason(&e), "invalid");
        assert!(e.message.contains(why), "{}", e.message);
    }
    assert_eq!(lab.call("save", json!({ "name": "x", "command": "a", "shell": true })).unwrap_err().code, -32602);
    lab.call("save", json!({ "name": "x", "command": "a" })).unwrap();
    assert_eq!(reason(&lab.call("save", json!({ "name": "y", "command": "a", "version": "" })).unwrap_err()), "changed");
    std::fs::write(lab.scripts.join("runner.json"), "<<<<<<< HEAD").unwrap();
    assert_eq!(reason(&lab.call("save", json!({ "name": "y", "command": "a" })).unwrap_err()), "unreadable");
    assert_eq!(std::fs::read_to_string(lab.scripts.join("runner.json")).unwrap(), "<<<<<<< HEAD", "never written over");
    let all = lab.call("scripts", json!({})).unwrap();
    assert_eq!(all["file"]["state"], "unreadable");
    assert_eq!(reason(&lab.call("start", json!({ "name": "x" })).unwrap_err()), "unreadable");
    assert_eq!(reason(&lab.call("allow", json!({ "name": "x", "digest": "0" })).unwrap_err()), "unreadable");
}

#[test]
fn saving_fixes_a_bad_entry_and_keeps_the_others_as_written() {
    let mut lab = Lab::new();
    lab.hand_write(json!([{ "name": "bad", "command": "a", "shell": "sh" }, { "name": "other", "command": "b", "future": 1 }]));
    let bad = lab.listed("bad");
    assert_eq!(bad["approval"], "invalid");
    assert!(bad["problem"].as_str().unwrap().contains("shell"));
    assert_eq!(reason(&lab.call("start", json!({ "name": "bad" })).unwrap_err()), "invalid");
    lab.call("save", json!({ "name": "bad", "command": "a", "previous": "bad" })).unwrap();
    let text = std::fs::read_to_string(lab.scripts.join("runner.json")).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["scripts"], json!([{ "name": "bad", "command": "a" }, { "name": "other", "command": "b", "future": 1 }]));
}

#[test]
fn a_saved_running_script_says_to_restart() {
    let mut lab = Lab::new();
    lab.call("save", json!({ "name": "dev", "command": "pnpm dev" })).unwrap();
    // `save` lists the runs once after writing.
    lab.answer(json!({ "runs": [{ "id": "x_1", "script": "dev", "state": "running", "startedAt": 5 }] }));
    let saved = lab.call("save", json!({ "name": "dev", "command": "pnpm dev --host", "previous": "dev" })).unwrap();
    assert_eq!(saved["running"], true);
    assert_eq!(saved["script"]["run"]["id"], "x_1");
}

#[test]
fn delete_stops_the_live_run_then_forgets_the_scripts_runs() {
    let mut lab = Lab::new();
    lab.call("save", json!({ "name": "dev", "command": "pnpm dev" })).unwrap();
    lab.call("save", json!({ "name": "test", "command": "cargo test" })).unwrap();
    lab.asked();
    lab.answer(json!({ "runs": [
        { "id": "x_1", "script": "dev", "state": "failed", "startedAt": 1 },
        { "id": "x_2", "script": "Dev", "state": "running", "startedAt": 2 },
        { "id": "x_3", "script": "test", "state": "succeeded", "startedAt": 3 },
    ] }));
    let done = lab.call("delete", json!({ "name": "dev" })).unwrap();
    assert_eq!(done["stopped"], "x_2");
    assert_eq!(done["forgotten"], 2);
    let asked: Vec<_> = lab.asked().into_iter().map(|(m, p)| format!("{m} {}", p["run"].as_str().unwrap_or(""))).collect();
    assert_eq!(asked, ["run.list ", "run.stop x_2", "run.forget x_1", "run.forget x_2"]);
    assert!(lab.listed("dev").is_null());
    lab.hand_write(json!([{ "name": "dev", "command": "pnpm dev" }]));
    assert_eq!(lab.listed("dev")["approval"], "needs-ok", "its approval went with it");
}

#[test]
fn a_run_that_cannot_be_stopped_keeps_the_script() {
    let mut lab = Lab::new();
    lab.call("save", json!({ "name": "dev", "command": "pnpm dev" })).unwrap();
    lab.answer(json!({ "runs": [{ "id": "x_2", "script": "dev", "state": "running" }] }));
    lab.desk.borrow_mut().answers.push_back(Err("run.stop: the core is stopping".into()));
    let e = lab.call("delete", json!({ "name": "dev" })).unwrap_err();
    assert!(e.message.contains("was not deleted"), "{}", e.message);
    assert_eq!(lab.listed("dev")["approval"], "allowed");
}

#[test]
fn the_list_carries_each_scripts_live_or_latest_run() {
    let mut lab = Lab::new();
    lab.call("save", json!({ "name": "dev", "command": "a" })).unwrap();
    lab.call("save", json!({ "name": "test", "command": "b" })).unwrap();
    lab.answer(json!({ "runs": [
        { "id": "x_1", "script": "dev", "state": "running", "startedAt": 1 },
        { "id": "x_2", "script": "dev", "state": "failed", "startedAt": 9 },
        { "id": "x_3", "script": "test", "state": "failed", "startedAt": 2 },
        { "id": "x_4", "script": "test", "state": "succeeded", "startedAt": 4 },
    ] }));
    let all = lab.call("scripts", json!({})).unwrap();
    assert_eq!(all["scripts"][0]["run"]["id"], "x_1");
    assert_eq!(all["scripts"][1]["run"]["id"], "x_4");
    assert_eq!(all["runs"].as_array().unwrap().len(), 4);
    // The core refusing the list still lists the scripts.
    lab.desk.borrow_mut().answers.push_back(Err("run.list: not granted".into()));
    let all = lab.call("scripts", json!({})).unwrap();
    assert_eq!(all["runsProblem"], "run.list: not granted");
    assert_eq!(all["scripts"].as_array().unwrap().len(), 2);
}

#[test]
fn restart_and_stop_forward_to_the_core() {
    let mut lab = Lab::new();
    lab.call("save", json!({ "name": "dev", "command": { "program": "pnpm", "args": ["dev", "a b"] } })).unwrap();
    lab.asked();
    lab.call("restart", json!({ "name": "dev" })).unwrap();
    lab.call("stop", json!({ "run": "x_7" })).unwrap();
    assert_eq!(
        lab.asked(),
        [
            ("run.start".to_owned(), json!({ "v": 1, "script": "dev", "program": "pnpm", "args": ["dev", "a b"], "env": {}, "restart": true })),
            ("run.stop".to_owned(), json!({ "v": 1, "run": "x_7" })),
        ]
    );
    lab.desk.borrow_mut().answers.push_back(Err("run.start: pnpm was not found on your PATH".into()));
    let e = lab.call("start", json!({ "name": "dev" })).unwrap_err();
    assert_eq!(e.message, "run.start: pnpm was not found on your PATH");
}

#[test]
fn params_are_strict() {
    let mut lab = Lab::new();
    for (method, params) in [
        ("scripts", json!({ "x": 1 })),
        ("start", json!({ "name": "dev", "owner": { "kind": "person" } })),
        ("start", json!({})),
        ("stop", json!({ "run": 7 })),
        ("allow", json!({ "name": "dev" })),
        ("delete", json!({ "name": "dev", "force": true })),
        ("log", json!({ "run": "x_1", "cursor": 0 })),
        ("log", json!({ "run": "x_1", "from": -1 })),
        ("log", json!({ "run": "../approved" })),
        ("history", json!({})),
        ("deleteLog", json!({ "run": "x_1/../x" })),
        ("tail", json!({})),
    ] {
        assert_eq!(lab.call(method, params.clone()).unwrap_err().code, -32602, "{method} {params}");
    }
    assert_eq!(lab.call("run", json!({})).unwrap_err().code, -32601);
    assert_eq!(reason(&lab.call("start", json!({ "name": "nothing" })).unwrap_err()), "unknown");
}

/// A run record of the core.
fn run(id: &str, script: &str, state: &str, started: u64, bytes: u64) -> Value {
    json!({ "id": id, "script": script, "owner": { "kind": "person" }, "state": state, "startedAt": started, "logBytes": bytes, "dropped": 0 })
}

/// The core's answer to a read of `record` that gives `text` from `cursor`.
fn read(record: &Value, text: &str, cursor: u64) -> Value {
    let chunks = if text.is_empty() { json!([]) } else { json!([{ "stream": "stdout", "ts": 6, "text": text }]) };
    json!({ "chunks": chunks, "cursor": cursor + text.len() as u64, "dropped": 0, "run": record })
}

#[test]
fn a_started_run_is_stored_by_the_timer_and_listed_after_the_core_forgot_it() {
    let mut lab = Lab::new();
    lab.call("save", json!({ "name": "build", "command": "pnpm build" })).unwrap();
    lab.answer(run("x_1", "build", "running", 5, 0));
    lab.call("start", json!({ "name": "build" })).unwrap();
    assert_eq!(lab.call("history", json!({ "name": "BUILD" })).unwrap()["runs"][0]["id"], "x_1");
    lab.asked();
    // A tick: the first lists the core's runs, then reads x_1 to its end.
    lab.answer(json!({ "runs": [run("x_1", "build", "running", 5, 0)] }));
    let mut ended = run("x_1", "build", "failed", 5, 12);
    ended["exitCode"] = json!(2);
    let at = now_ms();
    ended["endedAt"] = json!(at);
    lab.answer(read(&ended, "error: boom\n", 0));
    lab.runner.tick(&mut lab.out);
    let asked: Vec<String> = lab.asked().iter().map(|(m, _)| m.clone()).collect();
    assert_eq!(asked, ["run.list", "run.read", "run.forget"]);
    // The core holds it no more; the history does, with its stored log.
    let listed = lab.listed("build");
    assert_eq!((listed["run"]["id"].clone(), listed["run"]["state"].clone(), listed["run"]["exitCode"].clone()), (json!("x_1"), json!("failed"), json!(2)));
    let page = lab.call("log", json!({ "run": "x_1" })).unwrap();
    assert_eq!(page["state"], "kept");
    assert_eq!(page["records"][0], json!({ "stream": "stdout", "ts": 6, "text": "error: boom\n" }));
    assert_eq!(page["records"].as_array().unwrap().last().unwrap(), &json!({ "end": { "state": "failed", "exitCode": 2, "endedAt": at } }));
    assert_eq!(page["next"], page["size"]);
    let tail = lab.call("tail", json!({ "run": "x_1" })).unwrap();
    assert_eq!(tail["lines"], json!([{ "text": "error: boom", "stream": "stdout" }]));
}

#[test]
fn delete_log_removes_an_ended_runs_file_and_keeps_its_row() {
    let mut lab = Lab::new();
    lab.answer(json!({ "runs": [run("x_1", "dev", "stopped", 5, 3)] }));
    lab.answer(read(&run("x_1", "dev", "stopped", 5, 3), "hi\n", 0));
    lab.runner.tick(&mut lab.out);
    lab.asked();
    assert_eq!(lab.call("deleteLog", json!({ "run": "x_1" })).unwrap(), json!({ "run": "x_1" }));
    assert_eq!(lab.call("log", json!({ "run": "x_1" })).unwrap()["state"], "removed");
    let past = lab.call("history", json!({ "name": "dev" })).unwrap();
    assert_eq!((past["runs"][0]["log"].clone(), past["runs"][0]["logSize"].clone()), (json!("removed"), json!(0)));
    assert!(lab.call("deleteLog", json!({ "run": "x_9" })).is_err());
}

#[test]
fn deleting_a_script_removes_its_history_and_logs() {
    let mut lab = Lab::new();
    lab.call("save", json!({ "name": "dev", "command": "pnpm dev" })).unwrap();
    lab.answer(json!({ "runs": [run("x_1", "dev", "stopped", 5, 3)] }));
    lab.answer(read(&run("x_1", "dev", "stopped", 5, 3), "hi\n", 0));
    lab.runner.tick(&mut lab.out);
    lab.call("delete", json!({ "name": "dev" })).unwrap();
    assert_eq!(lab.call("history", json!({ "name": "dev" })).unwrap()["runs"], json!([]));
    assert_eq!(lab.call("log", json!({ "run": "x_1" })).unwrap()["state"], "none");
}

#[test]
fn settings_set_the_timer_and_bound_the_history() {
    let mut lab = Lab::new();
    lab.runner.settings(&json!({ "historyRuns": 10, "logKeepDays": 1, "logKeepMiB": 16 }), &mut lab.out);
    assert_eq!(lab.out.timer_changes().len(), 1);
}

/// The tab's save writes the file first, then records the person's approval: when the record
/// fails, the answer says the file was written, so the form is not offered again as unsaved.
#[test]
fn a_save_whose_approval_cannot_be_recorded_says_the_file_was_written() {
    let dir = temp_dir("plugin-half");
    let desk = Rc::new(RefCell::new(Desk::default()));
    let scripts = dir.join("workspace").join(".papote").join("runner");
    // The data folder is a file: no approval can be written in it.
    let data = dir.join("data");
    std::fs::write(&data, "not a folder").unwrap();
    let mut lab = Lab { runner: Runner::new(Box::new(FakeCore(desk.clone())), &scripts, &data), desk, scripts, out: Outbox::default() };
    let e = lab.call("save", json!({ "name": "dev", "command": "pnpm dev" })).unwrap_err();
    assert!(
        e.message.contains("dev was saved in .papote/runner/runner.json, but your approval of it could not be recorded, so it needs your OK"),
        "{}",
        e.message
    );
    assert_eq!(lab.listed("dev")["approval"], "needs-ok");
}

/// A compiler that prints its errors in one burst at the end gives one stored record larger than
/// the banner's budget: its end still gives the banner its error lines.
#[test]
fn the_failure_banner_keeps_the_errors_of_a_burst_larger_than_its_budget() {
    let mut lab = Lab::new();
    let burst = format!("{}src/a.ts(3,23): error TS2307: Cannot find module './ui/Toast'.\n", "compiling a module\n".repeat(1200));
    assert!(burst.len() as u64 > crate::tail::TAIL_BYTES);
    let records = [
        json!({ "c": burst.len(), "stream": "stdout", "ts": 6, "text": burst }),
        json!({ "c": burst.len() + 9, "stream": "system", "ts": 7, "text": "failed, exit code 2\n" }),
    ];
    lab.runner.pump.logs.append("x_1", &records).unwrap();
    let tail = lab.call("tail", json!({ "run": "x_1" })).unwrap();
    assert_eq!(tail["lines"], json!([{ "text": "src/a.ts(3,23): error TS2307: Cannot find module './ui/Toast'.", "stream": "stdout" }]));
}

/// The Dashboard's panel is a lent view: the host refuses it `run.list`. Its `runs` asks the core
/// nothing and gives each run as the pump last read it (a stopping run as stopping, with its
/// pid), then the history's.
#[test]
fn runs_gives_the_live_states_the_pump_read_without_asking_the_core() {
    let mut lab = Lab::new();
    lab.call("save", json!({ "name": "dev", "command": "pnpm dev" })).unwrap();
    let mut started = run("x_1", "dev", "running", 5, 0);
    started["pid"] = json!(4242);
    lab.answer(started.clone());
    lab.call("start", json!({ "name": "dev" })).unwrap();
    let mut stopping = started.clone();
    stopping["state"] = json!("stopping");
    lab.answer(json!({ "runs": [started] }));
    lab.answer(read(&stopping, "", 0));
    lab.runner.tick(&mut lab.out);
    lab.asked();
    let runs = lab.call("runs", json!({})).unwrap();
    assert!(lab.asked().is_empty(), "the core was asked nothing");
    let x1 = &runs["runs"].as_array().unwrap().iter().find(|r| r["id"] == "x_1").cloned().unwrap();
    assert_eq!((x1["state"].clone(), x1["pid"].clone()), (json!("stopping"), json!(4242)));
    assert_eq!(runs["runs"].as_array().unwrap().len(), 1, "the history's copy is not listed twice");
}

/// The list reads `approved.json` once for all its scripts, not twice a script (every poll of a
/// tab with a live run lists them).
#[test]
fn the_list_reads_the_approvals_once() {
    let mut lab = Lab::new();
    lab.hand_write(json!([{ "name": "a", "command": "x" }, { "name": "b", "command": "y" }, { "name": "c", "command": "z" }]));
    let before = lab.runner.approvals.reads.get();
    lab.call("scripts", json!({})).unwrap();
    assert_eq!(lab.runner.approvals.reads.get() - before, 1);
}
