// `createBatch`: one pending run per scenario, one batch id, one task. A child of plugin_tests.rs,
// which holds the fixture.
use super::*;

const SETTINGS: &str = "---\nname: Settings\nscript: dev\n---\n## Goal\nA user opens the settings.\n## Steps\n1. Open the settings\n## Expected\nThe settings open.\n";

fn two_scenarios(f: &Fixture) {
    f.ensure_scenario();
    std::fs::write(f.qa_dir().join("scenarios/settings.md"), SETTINGS).unwrap();
}

#[test]
fn a_batch_makes_one_pending_run_per_scenario_with_one_batch_id() {
    let mut f = fixture();
    two_scenarios(&f);
    f.clock.set(2_000_000);
    let made = f.result(
        "createBatch",
        json!({ "scenarios": ["settings", "sign-in"] }),
    );
    assert_eq!(made["runIds"], json!(["r2000000a2", "r2000000a3"]));
    assert_eq!(made["title"], "QA: 2 scenarios");
    let task = made["task"].as_str().unwrap();
    assert!(task.contains("r2000000a2") && task.contains("r2000000a3"));
    assert!(task.find("Settings").unwrap() < task.find("Sign in").unwrap());
    assert_eq!(f.events(), 1);
    let first = f.file("runs/r2000000a2/run.json");
    let second = f.file("runs/r2000000a3/run.json");
    assert_eq!(first["batch"], "b2000000a1");
    assert_eq!(second["batch"], "b2000000a1");
    assert_eq!(first["scenario"], "settings");
    assert_eq!(second["scenario"], "sign-in");
    assert_eq!(first["state"], "pending");
}

#[test]
fn a_run_of_createrun_has_no_batch() {
    let mut f = fixture();
    f.ensure_scenario();
    let made = f.result("createRun", json!({ "scenario": "sign-in" }));
    let id = made["runId"].as_str().unwrap();
    assert!(
        f.file(&format!("runs/{id}/run.json"))
            .get("batch")
            .is_none()
    );
}

#[test]
fn a_batch_is_refused_whole_for_an_unknown_id_a_short_or_odd_list() {
    let mut f = fixture();
    two_scenarios(&f);
    let why = f.error("createBatch", json!({ "scenarios": ["sign-in", "nope"] }));
    assert!(why.contains("No scenario has the id nope"), "{why}");
    assert!(!f.qa_dir().join("runs").exists() || f.result("runs", json!({}))["runs"] == json!([]));
    let why = f.error("createBatch", json!({ "scenarios": [] }));
    assert!(why.contains("at least 2"), "{why}");
    let why = f.error("createBatch", json!({ "scenarios": ["sign-in"] }));
    assert!(why.contains("at least 2"), "{why}");
    // No upper bound: a long list gets as far as checking its ids.
    let many: Vec<String> = (0..50).map(|i| format!("s{i}")).collect();
    let why = f.error("createBatch", json!({ "scenarios": many }));
    assert!(why.contains("No scenario has the id s0"), "{why}");
    let why = f.error(
        "createBatch",
        json!({ "scenarios": ["sign-in", "sign-in"] }),
    );
    assert!(why.contains("listed twice"), "{why}");
    assert!(!f.error("createBatch", json!({})).is_empty());
    assert!(
        !f.error("createBatch", json!({ "scenarios": "sign-in" }))
            .is_empty()
    );
    assert!(
        !f.error("createBatch", json!({ "scenarios": ["sign-in", 3] }))
            .is_empty()
    );
    assert!(
        !f.error("createBatch", json!({ "scenarios": ["a", "b"], "x": 1 }))
            .is_empty()
    );
    assert_eq!(f.result("runs", json!({}))["runs"], json!([]));
}

#[test]
fn ten_scenarios_make_a_batch_and_each_run_is_attached_and_dropped_as_usual() {
    let mut f = fixture();
    f.ensure_scenario();
    for i in 0..9 {
        let text = SETTINGS.replace("Settings", &format!("Page {i}"));
        std::fs::write(f.qa_dir().join(format!("scenarios/page-{i}.md")), text).unwrap();
    }
    let mut ids: Vec<String> = (0..9).map(|i| format!("page-{i}")).collect();
    ids.push("sign-in".into());
    let made = f.result("createBatch", json!({ "scenarios": ids }));
    let runs = made["runIds"].as_array().unwrap();
    assert_eq!(runs.len(), 10);
    let conversation = json!({ "id": "c1", "title": "QA: 10 scenarios" });
    for run in runs {
        let attached = f.result(
            "attachConversation",
            json!({ "runId": run, "conversation": conversation }),
        );
        assert_eq!(attached["conversation"]["id"], "c1");
        assert_eq!(
            attached["batch"],
            f.file(&format!("runs/{}/run.json", run.as_str().unwrap()))["batch"]
        );
    }
    f.result("dropRun", json!({ "runId": runs[0] }));
    assert_eq!(
        f.result("runs", json!({}))["runs"]
            .as_array()
            .unwrap()
            .len(),
        9
    );
}
