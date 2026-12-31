// The scenario tools called from a conversation's own worktree (`.papote/work/fix`), as the core
// says in `_meta`: its scenarios are written and read there, its runs kept in the main checkout.
// A child of plugin_tests.rs, which holds the fixture; worktree_tests.rs places the folder.
use super::*;
use std::path::PathBuf;

pub(super) const WT: &str = ".papote/work/fix";

pub(super) fn input(name: &str) -> Value {
    json!({
        "dir": "auth", "name": name, "script": "dev", "tags": ["wt"], "goal": "A goal",
        "steps": ["One", "Two"], "expected": "It works",
    })
}

impl Fixture {
    pub(super) fn ws(&self) -> PathBuf {
        self.dir.path().join("ws")
    }

    /// The worktree `.papote/work/fix`, made, and its scenarios folder.
    pub(super) fn worktree(&self) -> PathBuf {
        let wt = self.ws().join(WT);
        std::fs::create_dir_all(&wt).unwrap();
        wt.join(".papote/qa/scenarios")
    }

    /// `_meta` of a call from the conversation `c_wt`, working in `folder`.
    pub(super) fn meta_in(&self, folder: &std::path::Path) -> Value {
        json!({
            "papote/workingFolder": folder.display().to_string(),
            "papote/workspaceFolder": self.ws().display().to_string(),
            "papote/conversation": { "id": "c_wt", "title": "QA" },
        })
    }

    /// A tool called in the worktree.
    pub(super) fn in_wt(&mut self, name: &str, arguments: Value) -> Result<Value, String> {
        let meta = self.meta_in(&self.ws().join(WT));
        self.call_with(name, arguments, meta)
    }
}

pub(super) fn ids(list: &Value) -> Vec<&str> {
    let all = list["scenarios"].as_array().unwrap();
    all.iter().map(|s| s["id"].as_str().unwrap()).collect()
}

#[test]
fn saving_from_a_worktree_writes_there_and_leaves_the_main_checkout_untouched() {
    let mut f = fixture();
    let scenarios = f.worktree();
    let saved = f.in_wt("save_scenario", input("New one")).unwrap();
    assert_eq!(saved["id"], "auth/new-one");
    assert_eq!(
        saved["file"],
        format!("{WT}/.papote/qa/scenarios/auth/new-one.md")
    );
    assert_eq!(saved["folder"], WT);
    let text = std::fs::read_to_string(scenarios.join("auth/new-one.md")).unwrap();
    assert!(text.contains("proposedBy: agent"), "{text}");
    assert!(
        !f.qa_dir().exists(),
        "nothing is written in the main checkout"
    );
    assert_eq!(f.events(), 1);
    // The tab, which reads the main checkout, does not list it.
    assert_eq!(f.result("scenarios", json!({}))["scenarios"], json!([]));
}

#[test]
fn what_a_worktree_saved_is_listed_read_and_run_from_there() {
    let mut f = fixture();
    f.ensure_scenario();
    f.worktree();
    f.in_wt("save_scenario", input("New one")).unwrap();
    let list = f.in_wt("list_scenarios", json!({})).unwrap();
    assert_eq!(
        ids(&list),
        ["sign-in", "auth/new-one"],
        "by folder, then name"
    );
    assert_eq!(list["dirs"], json!(["auth"]));
    let read = f
        .in_wt("read_scenario", json!({ "id": "auth/new-one" }))
        .unwrap();
    assert_eq!(read["steps"], json!(["One", "Two"]));
    let refused = f
        .call("read_scenario", json!({ "id": "auth/new-one" }))
        .unwrap_err();
    assert!(
        refused.contains("No scenario has the id auth/new-one"),
        "{refused}"
    );
    let begun = f
        .in_wt(
            "begin_run",
            json!({ "scenario": "auth/new-one", "branch": "papote/fix" }),
        )
        .unwrap();
    assert_eq!(begun["scenario"]["goal"], "A goal");
    let run = begun["runId"].as_str().unwrap();
    // The run is the main checkout's, and says where its scenario is.
    let stored = f.file(&format!("runs/{run}/run.json"));
    assert_eq!(
        (&stored["scenario"], &stored["state"]),
        (&json!("auth/new-one"), &json!("running"))
    );
    assert_eq!(stored["worktree"], WT);
    assert_eq!(stored["begunIn"]["id"], "c_wt");
    assert!(!f.ws().join(WT).join(".papote/qa/runs").exists());
}

#[test]
fn a_run_of_a_scenario_only_in_a_worktree_is_listed_by_the_tab() {
    let mut f = fixture();
    f.ensure_scenario();
    f.worktree();
    f.in_wt("save_scenario", input("New one")).unwrap();
    let run = f
        .in_wt(
            "begin_run",
            json!({ "scenario": "auth/new-one", "branch": "papote/fix" }),
        )
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_owned();
    f.shot(&run, "a.png");
    assert!(f.tool("add_finding", finding_args(&run, "It breaks"))["id"].is_string());
    f.tool("end_run", json!({ "runId": run, "state": "done" }));
    let list = f.result("scenarios", json!({}));
    assert_eq!(ids(&list), ["sign-in"], "the tab lists the main checkout's");
    assert_eq!(list["scenarios"][0]["last"], Value::Null);
    let runs = f.result("runs", json!({ "scenario": "auth/new-one" }))["runs"].clone();
    assert_eq!(runs.as_array().unwrap().len(), 1);
    assert_eq!(
        (&runs[0]["scenarioName"], &runs[0]["findingCount"]),
        (&json!("New one"), &json!(1))
    );
    assert_eq!(runs[0]["worktree"], WT);
    assert_eq!(f.result("runs", json!({}))["runs"][0]["id"], run.as_str());
    assert_eq!(titles(&f.result("findings", json!({}))), ["It breaks"]);
    assert_eq!(f.result("overview", json!({}))["counts"]["new"], 1);
    assert_eq!(
        f.tool("last_run", json!({ "scenario": "auth/new-one" }))["id"],
        run.as_str()
    );
    // Listed from the worktree, the scenario shows that run as its last.
    let mine = f.in_wt("list_scenarios", json!({})).unwrap();
    assert_eq!(ids(&mine), ["sign-in", "auth/new-one"]);
    assert_eq!(mine["scenarios"][1]["last"]["runId"], run.as_str());
}

#[test]
fn the_worktrees_copy_of_a_scenario_wins_over_the_main_checkouts() {
    let mut f = fixture();
    f.ensure_scenario();
    let scenarios = f.worktree();
    std::fs::create_dir_all(&scenarios).unwrap();
    let edited = "---\nname: Sign in again\nscript: dev\n---\n## Goal\nThe edited goal.\n## Steps\n1. Open\n## Expected\nHome.\n";
    std::fs::write(scenarios.join("sign-in.md"), edited).unwrap();
    let list = f.in_wt("list_scenarios", json!({})).unwrap();
    assert_eq!(ids(&list), ["sign-in"]);
    assert_eq!(list["scenarios"][0]["name"], "Sign in again");
    let read = f
        .in_wt("read_scenario", json!({ "id": "sign-in" }))
        .unwrap();
    assert_eq!(
        (&read["goal"], &read["folder"]),
        (&json!("The edited goal."), &json!(WT))
    );
    let main = f.tool("read_scenario", json!({ "id": "sign-in" }));
    assert_eq!(
        (&main["goal"], &main["folder"]),
        (&json!("A user signs in."), &json!("."))
    );
    // A run the agent begins itself plays the worktree's copy, and keeps it.
    let begun = f.in_wt("begin_run", run_args()).unwrap();
    assert_eq!(begun["scenario"]["goal"], "The edited goal.");
    let run = begun["runId"].as_str().unwrap().to_owned();
    assert_eq!(f.file(&format!("runs/{run}/run.json"))["worktree"], WT);
    let again = f
        .in_wt("read_scenario", json!({ "id": "sign-in", "runId": run }))
        .unwrap();
    assert_eq!(
        (&again["goal"], &again["folder"]),
        (&json!("The edited goal."), &json!(WT))
    );
    let elsewhere = f
        .call("read_scenario", json!({ "id": "sign-in", "runId": run }))
        .unwrap_err();
    assert!(
        elsewhere.contains("which this conversation does not work in"),
        "{elsewhere}"
    );
    // The id is taken, here or in the main checkout: never written over.
    let mut again = input("Sign in");
    again["dir"] = json!("");
    let refused = f.in_wt("save_scenario", again).unwrap_err();
    assert!(
        refused.contains("Another scenario already has the id sign-in"),
        "{refused}"
    );
    std::fs::remove_file(scenarios.join("sign-in.md")).unwrap();
    let mut again = input("Sign in");
    again["dir"] = json!("");
    assert!(
        f.in_wt("save_scenario", again).is_err(),
        "the main checkout's id is taken too"
    );
}

#[test]
fn moving_from_a_worktree_moves_its_copy_only() {
    let mut f = fixture();
    f.ensure_scenario();
    f.worktree();
    f.in_wt("save_scenario", input("New one")).unwrap();
    let run = f
        .in_wt(
            "begin_run",
            json!({ "scenario": "auth/new-one", "branch": "papote/fix" }),
        )
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_owned();
    let moved = f
        .in_wt("move_scenario", json!({ "id": "auth/new-one", "dir": "" }))
        .unwrap();
    assert_eq!(
        (&moved["id"], &moved["folder"]),
        (&json!("new-one"), &json!(WT))
    );
    assert_eq!(
        moved["file"],
        format!("{WT}/.papote/qa/scenarios/new-one.md")
    );
    let scenarios = f.ws().join(WT).join(".papote/qa/scenarios");
    assert!(scenarios.join("new-one.md").exists() && !scenarios.join("auth/new-one.md").exists());
    // Only in the worktree, its runs follow it.
    assert_eq!(
        f.file(&format!("runs/{run}/run.json"))["scenario"],
        "new-one"
    );
    let refused = f
        .in_wt("move_scenario", json!({ "id": "sign-in", "dir": "auth" }))
        .unwrap_err();
    assert!(refused.contains("only in the main checkout"), "{refused}");
    assert!(f.qa_dir().join("scenarios/sign-in.md").exists());
    assert!(!f.qa_dir().join("scenarios/auth").exists());
}

#[test]
fn with_no_worktree_the_tools_work_on_the_main_checkout() {
    let mut f = fixture();
    let meta = f.meta_in(&f.ws());
    let saved = f
        .call_with("save_scenario", input("New one"), meta.clone())
        .unwrap();
    assert_eq!(saved["file"], ".papote/qa/scenarios/auth/new-one.md");
    assert_eq!(saved["folder"], ".");
    assert!(f.qa_dir().join("scenarios/auth/new-one.md").exists());
    let plain = f.tool("save_scenario", input("Other"));
    assert_eq!(
        (&plain["file"], &plain["folder"]),
        (&json!(".papote/qa/scenarios/auth/other.md"), &json!("."))
    );
    let list = f.call_with("list_scenarios", json!({}), meta).unwrap();
    assert_eq!(ids(&list), ["auth/new-one", "auth/other"]);
    let moved = f.tool("move_scenario", json!({ "id": "auth/other", "dir": "" }));
    assert_eq!(moved["file"], ".papote/qa/scenarios/other.md");
    assert!(!f.ws().join(".papote/work").exists());
}

#[test]
fn a_worktree_that_cannot_be_reached_is_refused_and_nothing_is_written() {
    let mut f = fixture();
    f.ensure_scenario();
    // No folder at .papote/work/fix: removed, or not reachable.
    for (tool, args) in [
        ("save_scenario", input("New one")),
        ("list_scenarios", json!({})),
        ("read_scenario", json!({ "id": "sign-in" })),
        ("move_scenario", json!({ "id": "sign-in", "dir": "auth" })),
        ("begin_run", run_args()),
    ] {
        let refused = f.in_wt(tool, args).unwrap_err();
        assert!(refused.contains("cannot be reached"), "{tool}: {refused}");
        assert!(
            refused.contains("does not fall back to the main checkout"),
            "{tool}: {refused}"
        );
    }
    let outside = f.dir.path().join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    let meta = f.meta_in(&outside);
    let refused = f
        .call_with("save_scenario", input("New one"), meta)
        .unwrap_err();
    assert!(
        refused.contains("is not inside the workspace folder"),
        "{refused}"
    );
    let scenarios: Vec<_> = std::fs::read_dir(f.qa_dir().join("scenarios"))
        .unwrap()
        .collect();
    assert_eq!(scenarios.len(), 1, "only sign-in");
    assert!(!f.qa_dir().join("runs").exists());
    // The tools that touch no scenario still work.
    assert!(f.in_wt("list_findings", json!({})).is_ok());
}
