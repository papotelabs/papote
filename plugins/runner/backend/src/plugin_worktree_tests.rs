//! An agent's start of a `worktree` script against a stand-in core: where it runs, under which
//! name, how its run is labelled in every answer, and what is refused before the core is asked.

use crate::plugin::Runner;
use crate::testing::{Desk, FakeCore, temp_dir};
use papote_plugin_sdk::{Outbox, RpcError, ToolCall};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

const WS: &str = r"C:\projects\papote";
const MINE: &str = r"C:\projects\papote\.papote\work\fix-login";

struct Lab {
    runner: Runner,
    desk: Rc<RefCell<Desk>>,
    scripts: PathBuf,
    out: Outbox,
}

impl Lab {
    fn new() -> Lab {
        let dir = temp_dir("worktree-runs");
        let desk = Rc::new(RefCell::new(Desk::default()));
        let scripts = dir.join("workspace").join(".papote").join("runner");
        let runner = Runner::new(Box::new(FakeCore(desk.clone())), &scripts, dir.join("data"));
        Lab { runner, desk, scripts, out: Outbox::default() }
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        self.runner.handle(method, &params, &mut self.out)
    }

    /// Calls tool `name` from a conversation working in `folder` of the workspace [`WS`]: its
    /// answer and whether it failed.
    fn tool(&mut self, name: &str, arguments: Value, folder: &str) -> (Value, bool) {
        let meta = json!({ "papote/workingFolder": folder, "papote/workspaceFolder": WS });
        let result = self.runner.tool(ToolCall { name, arguments: &arguments, meta: &meta }, &mut self.out);
        (serde_json::from_str(&result.text).unwrap_or(Value::String(result.text)), result.is_error)
    }

    fn on(&self, method: &str, answer: Value) {
        self.desk.borrow_mut().by_method.entry(method.to_owned()).or_default().push_back(Ok(answer));
    }

    /// The `run.start` requests sent, in order.
    fn starts(&self) -> Vec<Value> {
        let asked = std::mem::take(&mut self.desk.borrow_mut().asked);
        asked.into_iter().filter(|(m, _)| m == "run.start").map(|(_, p)| p).collect()
    }
}

fn record(id: &str, script: &str) -> Value {
    json!({ "id": id, "script": script, "state": "running", "pid": 7, "startedAt": 1000, "owner": { "kind": "agent", "conversation": "c_1", "title": "Fix login" } })
}

/// The person saves the worktree script `preview` (in `shell`), which may start at once.
fn with_preview(lab: &mut Lab) {
    lab.call("save", json!({ "name": "preview", "command": "node tools/dev/worktree-preview.mjs", "cwd": "shell", "worktree": true })).unwrap();
}

#[test]
fn an_agent_in_its_worktree_starts_a_run_of_its_own_there() {
    let mut lab = Lab::new();
    with_preview(&mut lab);
    lab.on("run.start", record("x_1", "preview@fix-login"));
    let (said, failed) = lab.tool("start", json!({ "name": "preview" }), MINE);
    assert!(!failed, "{said}");
    let sent = lab.starts();
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0]["script"].as_str(), sent[0]["cwd"].as_str()), (Some("preview@fix-login"), Some(".papote/work/fix-login/shell")));
    assert_eq!(sent[0]["program"], "node");
    assert_eq!(said["run"]["script"], "preview");
    assert_eq!(said["run"]["worktree"], ".papote/work/fix-login");
    assert!(said["run"].get("runName").is_none(), "{said}");
    // The core's list labels it too: under its script, in list_runs (filtered by the script's
    // name), list_scripts and the tab, beside the workspace's run, which stays the script's `run`.
    let listed = json!({ "runs": [record("x_1", "preview@fix-login"), record("x_2", "preview")] });
    for _ in 0..3 {
        lab.on("run.list", listed.clone());
    }
    let (runs, _) = lab.tool("list_runs", json!({ "script": "Preview" }), MINE);
    let worktrees: Vec<&Value> = runs["runs"].as_array().unwrap().iter().map(|r| &r["worktree"]).collect();
    assert_eq!(worktrees.len(), 2, "{runs}");
    assert!(worktrees.contains(&&json!(".papote/work/fix-login")) && worktrees.contains(&&Value::Null), "{runs}");
    let (scripts, _) = lab.tool("list_scripts", json!({}), MINE);
    let preview = &scripts["scripts"][0];
    assert_eq!((preview["run"]["id"].as_str(), preview["worktree"].as_bool()), (Some("x_2"), Some(true)));
    assert_eq!(preview["worktreeRuns"][0]["worktree"], ".papote/work/fix-login");
    let tab = lab.call("scripts", json!({})).unwrap();
    assert_eq!(tab["scripts"][0]["run"]["id"], "x_2");
    assert_eq!(tab["scripts"][0]["worktreeRuns"][0]["id"], "x_1");
    assert_eq!(tab["scripts"][0]["worktreeRuns"][0]["runName"], "preview@fix-login");
}

#[test]
fn restart_restarts_only_the_run_in_the_callers_folder() {
    let mut lab = Lab::new();
    with_preview(&mut lab);
    lab.on("run.start", record("x_3", "preview@fix-login"));
    let (said, failed) = lab.tool("restart", json!({ "name": "PREVIEW" }), MINE);
    assert!(!failed, "{said}");
    let sent = lab.starts();
    assert_eq!((sent[0]["script"].as_str(), sent[0]["restart"].as_bool()), (Some("preview@fix-login"), Some(true)));
    // Another folder is another run.
    lab.on("run.start", record("x_4", "preview@other"));
    lab.tool("restart", json!({ "name": "preview" }), r"C:\projects\papote\.papote\work\other");
    assert_eq!(lab.starts()[0]["script"], "preview@other");
}

#[test]
fn the_workspace_folder_the_tab_and_a_plain_script_run_as_written() {
    let mut lab = Lab::new();
    with_preview(&mut lab);
    lab.call("save", json!({ "name": "dev", "command": "pnpm dev", "cwd": "web" })).unwrap();
    // A conversation with no folder of its own works in the workspace folder.
    lab.tool("start", json!({ "name": "preview" }), r"c:\projects\PAPOTE\");
    // The tab acts for the person, in the workspace folder.
    lab.call("start", json!({ "name": "preview" })).unwrap();
    // A script without the mark ignores the caller's folder.
    lab.tool("start", json!({ "name": "dev" }), MINE);
    let sent: Vec<(String, String)> = lab.starts().iter().map(|p| (p["script"].as_str().unwrap().to_owned(), p["cwd"].as_str().unwrap().to_owned())).collect();
    assert_eq!(sent, [("preview".into(), "shell".into()), ("preview".into(), "shell".into()), ("dev".into(), "web".into())]);
}

#[test]
fn a_folder_that_cannot_be_placed_is_refused_before_the_core_is_asked() {
    let mut lab = Lab::new();
    with_preview(&mut lab);
    for (folder, says) in [
        (r"C:\elsewhere\.papote\work\x", "not inside the workspace folder"),
        (r"C:\projects\papote\.papote\work\..\..\x", ".."),
        ("relative/x", "not an absolute path"),
    ] {
        let (said, failed) = lab.tool("start", json!({ "name": "preview" }), folder);
        assert!(failed && said.as_str().unwrap().contains(says), "{folder}: {said}");
    }
    assert!(lab.starts().is_empty());
}

#[test]
fn a_call_that_does_not_name_the_workspace_folder_starts_nothing() {
    let mut lab = Lab::new();
    with_preview(&mut lab);
    lab.call("save", json!({ "name": "dev", "command": "pnpm dev" })).unwrap();
    // A Papote older than the plugin names the working folder only: nothing is guessed, not even
    // when it looks like the workspace's.
    for meta in [json!({ "papote/workingFolder": MINE }), json!({ "papote/workingFolder": WS }), json!({})] {
        let result = lab.runner.tool(ToolCall { name: "start", arguments: &json!({ "name": "preview" }), meta: &meta }, &mut lab.out);
        assert!(result.is_error && result.text.contains("did not name the workspace folder (papote/workspaceFolder)"), "{}", result.text);
    }
    assert!(lab.starts().is_empty());
    // A script without the mark needs neither folder.
    lab.on("run.start", record("x_1", "dev"));
    let result = lab.runner.tool(ToolCall { name: "start", arguments: &json!({ "name": "dev" }), meta: &json!({}) }, &mut lab.out);
    assert!(!result.is_error, "{}", result.text);
    assert_eq!(lab.starts()[0]["script"], "dev");
}

#[test]
fn a_run_name_taken_by_another_script_is_refused() {
    let mut lab = Lab::new();
    with_preview(&mut lab);
    lab.call("save", json!({ "name": "preview@fix-login", "command": "node y.mjs" })).unwrap();
    let (said, failed) = lab.tool("start", json!({ "name": "preview" }), MINE);
    assert!(failed && said.as_str().unwrap().contains("the name of another script"), "{said}");
    assert!(lab.starts().is_empty());
}

#[test]
fn the_mark_added_by_hand_needs_the_persons_ok_again() {
    let mut lab = Lab::new();
    lab.call("save", json!({ "name": "preview", "command": "node x.mjs" })).unwrap();
    std::fs::write(
        lab.scripts.join("runner.json"),
        json!({ "version": 1, "scripts": [{ "name": "preview", "command": "node x.mjs", "worktree": true }] }).to_string(),
    )
    .unwrap();
    let (said, failed) = lab.tool("start", json!({ "name": "preview" }), MINE);
    assert!(!failed && said["started"] == false && said["message"].as_str().unwrap().contains("needs the person's OK"), "{said}");
    let listed = lab.call("scripts", json!({})).unwrap();
    assert_eq!(listed["scripts"][0]["approval"], "needs-ok");
    assert_eq!(listed["scripts"][0]["worktree"], true);
    assert_eq!(listed["scripts"][0]["allowed"]["worktree"], Value::Null, "the old one had no mark");
}

#[test]
fn a_worktree_runs_history_row_stays_its_scripts_once_the_core_forgot_it() {
    let mut lab = Lab::new();
    with_preview(&mut lab);
    lab.on("run.start", record("x_1", "preview@fix-login"));
    lab.tool("start", json!({ "name": "preview" }), MINE);
    // The run ended and the core forgot it, and its folder is gone: the history still has it,
    // labelled, ended as any run.
    // Papote stopped it, its folder's conversation ending: the row says so, and so do the tools.
    let mut ended = record("x_1", "preview@fix-login");
    ended["state"] = json!("stopped");
    ended["endedAt"] = json!(2000);
    ended["stoppedBy"] = json!("worktree-end");
    lab.on("run.read", json!({ "run": ended, "chunks": [], "cursor": 0, "dropped": 0 }));
    lab.runner.tick(&mut lab.out);
    let history = lab.call("history", json!({ "name": "preview" })).unwrap();
    let run = &history["runs"][0];
    assert_eq!((run["id"].as_str(), run["state"].as_str()), (Some("x_1"), Some("stopped")));
    assert_eq!((run["script"].as_str(), run["worktree"].as_str()), (Some("preview"), Some(".papote/work/fix-login")));
    assert_eq!((run["endedOnRestart"].as_bool(), run["stoppedBy"].as_str()), (Some(false), Some("worktree-end")));
    let (read, failed) = lab.tool("read_run", json!({ "run": "x_1" }), MINE);
    assert!(!failed, "{read}");
    assert_eq!((read["script"].as_str(), read["worktree"].as_str()), (Some("preview"), Some(".papote/work/fix-login")));
    assert_eq!(read["stoppedBy"], "worktree-end");
    lab.on("run.list", json!({ "runs": [] }));
    let (runs, _) = lab.tool("list_runs", json!({}), MINE);
    assert_eq!(runs["runs"][0]["stoppedBy"], "worktree-end", "{runs}");
    let tab = lab.call("scripts", json!({})).unwrap();
    assert_eq!(tab["scripts"][0]["run"], Value::Null, "the workspace's run is not the worktree's");
    assert_eq!(tab["scripts"][0]["worktreeRuns"], json!([]));
    assert!(tab["runs"].as_array().unwrap().iter().any(|r| r["id"] == "x_1" && r["worktree"] == ".papote/work/fix-login"));
}
