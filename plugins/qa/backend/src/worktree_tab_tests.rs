// A run the QA tab made (createRun, createBatch), played from the tester's worktree: it plays the
// main checkout's copy of its scenario, what the tab shows, and needs neither the worktree nor its
// grant. A child of plugin_tests.rs; the helpers are worktree_call_tests.rs's.
use super::worktree_calls::{WT, ids};
use super::*;

const OLD: &str = "---\nname: Old name\nscript: dev\n---\n## Goal\nAn old goal.\n## Steps\n1. Old\n## Expected\nOld.\n";

impl Fixture {
    /// The scenarios Sign in and Sign out in the main checkout, and an older copy of each in the
    /// worktree, as a worktree made from HEAD holds them before the person's edits are committed.
    fn edited_in_main(&mut self) {
        self.ensure_scenario();
        self.result("saveScenario", json!({ "name": "Sign out", "script": "dev", "goal": "G", "steps": ["S"], "expected": "E" }));
        let scenarios = self.worktree();
        std::fs::create_dir_all(&scenarios).unwrap();
        for id in ["sign-in", "sign-out"] {
            std::fs::write(scenarios.join(format!("{id}.md")), OLD).unwrap();
        }
    }

    fn run_of(&mut self, scenario: &str) -> (String, String) {
        let created = self.result("createRun", json!({ "scenario": scenario }));
        let run = created["runId"].as_str().unwrap().to_owned();
        (run, created["task"].as_str().unwrap().to_owned())
    }

    fn batch_of(&mut self) -> (String, Vec<String>) {
        let created = self.result(
            "createBatch",
            json!({ "scenarios": ["sign-in", "sign-out"] }),
        );
        let runs: Vec<String> = created["runIds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap().to_owned())
            .collect();
        let batch = self.file(&format!("runs/{}/run.json", runs[0]))["batch"]
            .as_str()
            .unwrap()
            .to_owned();
        (batch, runs)
    }
}

fn begin(run: &str) -> Value {
    json!({ "runId": run, "branch": "papote/fix" })
}

#[test]
fn a_tab_run_plays_the_main_checkouts_edited_copy_not_the_worktrees() {
    let mut f = fixture();
    f.edited_in_main();
    let (run, task) = f.run_of("sign-in");
    assert!(
        task.contains("qa.read_scenario, give this run's runId"),
        "{task}"
    );
    let begun = f.in_wt("begin_run", begin(&run)).unwrap();
    assert_eq!(begun["scenario"]["goal"], "A user signs in.");
    let read = f
        .in_wt("read_scenario", json!({ "id": "sign-in", "runId": run }))
        .unwrap();
    assert_eq!(
        (&read["goal"], &read["folder"]),
        (&json!("A user signs in."), &json!("."))
    );
    assert!(
        f.file(&format!("runs/{run}/run.json"))
            .get("worktree")
            .is_none()
    );
    // Without the run, the worktree's copy still wins.
    let mine = f
        .in_wt("read_scenario", json!({ "id": "sign-in" }))
        .unwrap();
    assert_eq!(
        (&mine["goal"], &mine["folder"]),
        (&json!("An old goal."), &json!(WT))
    );
}

#[test]
fn a_tab_batch_plays_the_main_checkouts_edited_copies_not_the_worktrees() {
    let mut f = fixture();
    f.edited_in_main();
    let (batch, runs) = f.batch_of();
    let page = f.in_wt("read_batch", json!({ "batch": batch })).unwrap();
    let names: Vec<&str> = page["scenarios"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Sign in", "Sign out"]);
    let begun = f.in_wt("begin_run", begin(&runs[1])).unwrap();
    assert_eq!(begun["scenario"]["goal"], "G");
    let read = f
        .in_wt(
            "read_scenario",
            json!({ "id": "sign-out", "runId": runs[1] }),
        )
        .unwrap();
    assert_eq!((&read["goal"], &read["folder"]), (&json!("G"), &json!(".")));
    // A child of the batch shares the folder: the same answer.
    let child = f.meta_in(&f.ws().join(WT));
    let again = f
        .call_with(
            "read_scenario",
            json!({ "id": "sign-out", "runId": runs[1] }),
            child,
        )
        .unwrap();
    assert_eq!(again["goal"], "G");
}

#[test]
fn a_tab_run_needs_no_worktree_nor_its_grant() {
    let mut f = fixture();
    f.ensure_scenario();
    f.result("saveScenario", json!({ "name": "Sign out", "script": "dev", "goal": "G", "steps": ["S"], "expected": "E" }));
    // No folder at .papote/work/fix: what the worktree's tools meet without the grant.
    let refused = f
        .in_wt("read_scenario", json!({ "id": "sign-in" }))
        .unwrap_err();
    assert!(refused.contains("cannot be reached"), "{refused}");
    let (run, _) = f.run_of("sign-in");
    let (batch, runs) = f.batch_of();
    assert_eq!(
        f.in_wt("begin_run", begin(&run)).unwrap()["scenario"]["goal"],
        "A user signs in."
    );
    let read = f
        .in_wt("read_scenario", json!({ "id": "sign-in", "runId": run }))
        .unwrap();
    assert_eq!(read["folder"], ".");
    let page = f.in_wt("read_batch", json!({ "batch": batch })).unwrap();
    assert_eq!(
        ids(
            &json!({ "scenarios": page["scenarios"].as_array().unwrap().iter().map(|e| json!({ "id": e["scenario"] })).collect::<Vec<_>>() })
        ),
        ["sign-in", "sign-out"]
    );
    assert_eq!(
        f.in_wt("begin_run", begin(&runs[1])).unwrap()["scenario"]["goal"],
        "G"
    );
    f.shot(&run, "a.png");
    let finding = f
        .in_wt("add_finding", finding_args(&run, "It breaks"))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        titles(&f.in_wt("list_findings", json!({})).unwrap()),
        ["It breaks"]
    );
    f.result(
        "markFixing",
        json!({ "id": finding, "conversation": { "id": "c_fix", "title": "Fix" } }),
    );
    let fixed = f
        .in_wt("mark_fixed", json!({ "id": finding, "runId": runs[1] }))
        .unwrap();
    assert_eq!(fixed["state"], "fixed");
    for r in [&run, &runs[1]] {
        assert_eq!(
            f.in_wt("end_run", json!({ "runId": r, "state": "done" }))
                .unwrap()["state"],
            "done"
        );
    }
    assert_eq!(
        f.in_wt("last_run", json!({ "scenario": "sign-in" }))
            .unwrap()["id"],
        run.as_str()
    );
    assert!(!f.ws().join(".papote/work").exists());
}

#[test]
fn a_run_id_of_another_scenario_or_no_run_is_refused() {
    let mut f = fixture();
    f.edited_in_main();
    let (run, _) = f.run_of("sign-in");
    let refused = f
        .in_wt("read_scenario", json!({ "id": "sign-out", "runId": run }))
        .unwrap_err();
    assert!(
        refused.contains(&format!(
            "Run {run} is a run of the scenario sign-in, not sign-out"
        )),
        "{refused}"
    );
    let unknown = f
        .in_wt("read_scenario", json!({ "id": "sign-in", "runId": "r1a" }))
        .unwrap_err();
    assert!(unknown.contains("no run has the id r1a"), "{unknown}");
    assert!(
        f.in_wt("read_scenario", json!({ "id": "sign-in", "runId": "../x" }))
            .is_err()
    );
}
