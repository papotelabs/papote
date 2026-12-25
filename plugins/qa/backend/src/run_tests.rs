// A run's life: created pending, begun, ended, listed. A child of plugin_tests.rs, which holds the
// fixture.
use super::*;

fn created(f: &mut Fixture) -> Value {
    f.ensure_scenario();
    f.clock.set(f.clock.get() + 1000);
    f.result("createRun", json!({ "scenario": "sign-in" }))
}

#[test]
fn a_run_is_created_pending_with_the_agents_task() {
    let mut f = fixture();
    f.ensure_scenario();
    f.clock.set(1_001_000);
    let made = f.result("createRun", json!({ "scenario": "sign-in" }));
    assert_eq!(made["runId"], "r1001000a1");
    assert_eq!(made["title"], "QA: Sign in");
    let task = made["task"].as_str().unwrap();
    assert!(task.contains("r1001000a1") && task.contains("Click Sign in"));
    assert_eq!(f.events(), 1);
    let run = f.file("runs/r1001000a1/run.json");
    assert_eq!(
        run,
        json!({ "id": "r1001000a1", "scenario": "sign-in", "scenarioName": "Sign in", "startedAt": 1_001_000, "state": "pending", "findingIds": [] })
    );
    assert!(
        f.error("createRun", json!({ "scenario": "nope" }))
            .contains("No scenario has the id nope")
    );
    assert!(!f.error("createRun", json!({})).is_empty());
}

#[test]
fn a_pending_run_is_begun_by_the_agent_and_only_once() {
    let mut f = fixture();
    let id = created(&mut f)["runId"].as_str().unwrap().to_owned();
    f.events();
    let begin = json!({ "runId": id, "branch": "dev", "toCommit": "bbb", "target": "http://x" });
    let begun = f.tool("begin_run", begin.clone());
    assert_eq!(begun["runId"], id);
    assert_eq!(begun["scenario"]["id"], "sign-in");
    assert!(begun["scenario"]["steps"].is_array());
    assert_eq!(f.events(), 1);
    let run = f.file(&format!("runs/{id}/run.json"));
    assert_eq!(run["state"], "running");
    assert_eq!(run["branch"], "dev");
    assert_eq!(run["toCommit"], "bbb");
    assert_eq!(run["target"], "http://x");
    assert_eq!(run["scenario"], "sign-in");
    let why = f.call("begin_run", begin).unwrap_err();
    assert!(why.contains("is running, not pending"), "{why}");
    let unknown = json!({ "runId": "r1nope0", "branch": "dev" });
    assert!(
        f.call("begin_run", unknown)
            .unwrap_err()
            .contains("does not exist")
    );
}

#[test]
fn several_runs_go_at_once_and_end_on_their_own() {
    let mut f = fixture();
    let (a, b) = (f.begin(), f.begin());
    assert_ne!(a, b);
    assert_eq!(f.result("overview", json!({}))["active"], 2);
    f.clock.set(1_900_000);
    let end =
        json!({ "runId": a, "state": "done", "costMicros": 1_500_000, "summary": " All good " });
    let ended = f.tool("end_run", end);
    assert_eq!(ended["state"], "done");
    assert_eq!(ended["endedAt"], 1_900_000);
    assert_eq!(ended["costMicros"], 1_500_000);
    assert_eq!(ended["summary"], "All good");
    assert_eq!(f.result("overview", json!({}))["active"], 1);
    assert_eq!(f.file(&format!("runs/{b}/run.json"))["state"], "running");
}

#[test]
fn a_run_is_begun_without_a_pending_one_from_a_scenario() {
    let mut f = fixture();
    let id = f.begin();
    let last = f.tool("last_run", json!({}));
    assert_eq!(last["id"], json!(id));
    assert_eq!(last["state"], "running");
    assert_eq!(last["scenarioName"], "Sign in");
    assert_eq!(last["findingIds"], json!([]));
    assert_eq!(
        f.tool("last_run", json!({ "scenario": "other" })),
        Value::Null
    );
    assert_eq!(
        f.tool("last_run", json!({ "scenario": "sign-in" }))["id"],
        json!(id)
    );
}

#[test]
fn last_run_skips_a_run_that_was_not_begun() {
    let mut f = fixture();
    assert_eq!(f.tool("last_run", json!({})), Value::Null);
    let begun = f.begin();
    created(&mut f);
    assert_eq!(f.tool("last_run", json!({}))["id"], json!(begun));
}

#[test]
fn a_begin_with_bad_arguments_is_refused_and_keeps_nothing() {
    let mut f = fixture();
    f.ensure_scenario();
    let with = |key: &str, value: Value| {
        let mut args = run_args();
        args[key] = value;
        args
    };
    let mut without_branch = run_args();
    without_branch.as_object_mut().unwrap().remove("branch");
    let mut without_scenario = run_args();
    without_scenario.as_object_mut().unwrap().remove("scenario");
    for bad in [
        with("runId", json!("r1a")),
        with("scenario", json!("nope")),
        with("colour", json!("red")),
        with("toCommit", json!("x".repeat(201))),
        without_branch,
        without_scenario,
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
    let long = json!({ "runId": id, "state": "done", "summary": "x".repeat(4001) });
    assert!(f.call("end_run", long).unwrap_err().contains("summary"));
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
fn a_pending_run_cannot_end_or_take_findings() {
    let mut f = fixture();
    let id = created(&mut f)["runId"].as_str().unwrap().to_owned();
    let why = f
        .call("end_run", json!({ "runId": id, "state": "done" }))
        .unwrap_err();
    assert!(why.contains("pending: call begin_run first"), "{why}");
    let why = f.call("add_finding", finding_args(&id, "T")).unwrap_err();
    assert!(why.contains("is pending, not running"), "{why}");
}

#[test]
fn a_conversation_is_attached_to_a_run() {
    let mut f = fixture();
    let id = created(&mut f)["runId"].as_str().unwrap().to_owned();
    f.events();
    let conversation = json!({ "id": "c_1", "title": "QA: Sign in" });
    let run = f.result(
        "attachConversation",
        json!({ "runId": id, "conversation": conversation }),
    );
    assert_eq!(run["conversation"], conversation);
    assert_eq!(f.events(), 1);
    assert_eq!(
        f.file(&format!("runs/{id}/run.json"))["conversation"],
        conversation
    );
    let bad = json!({ "runId": id, "conversation": { "title": "t" } });
    assert!(!f.error("attachConversation", bad).is_empty());
    let unknown = json!({ "runId": "r1nope0", "conversation": conversation });
    assert!(
        f.error("attachConversation", unknown)
            .contains("does not exist")
    );
}

#[test]
fn only_a_pending_run_is_dropped() {
    let mut f = fixture();
    let id = created(&mut f)["runId"].as_str().unwrap().to_owned();
    f.events();
    assert_eq!(f.result("dropRun", json!({ "runId": id })), json!({}));
    assert_eq!(f.events(), 1);
    assert!(!f.qa_dir().join("runs").join(&id).exists());
    let begun = f.begin();
    let why = f.error("dropRun", json!({ "runId": begun }));
    assert!(why.contains("is running, not pending"), "{why}");
    assert!(f.qa_dir().join("runs").join(&begun).exists());
}

#[test]
fn a_pending_run_older_than_an_hour_is_shown_and_saved_as_failed() {
    let mut f = fixture();
    let id = created(&mut f)["runId"].as_str().unwrap().to_owned();
    f.clock.set(f.clock.get() + 59 * 60_000);
    let runs = f.result("runs", json!({}))["runs"].clone();
    assert_eq!(runs[0]["state"], "pending");
    f.clock.set(f.clock.get() + 2 * 60_000);
    let runs = f.result("runs", json!({}))["runs"].clone();
    assert_eq!(runs[0]["state"], "failed");
    assert!(runs[0]["note"].as_str().unwrap().contains("never began"));
    assert_eq!(f.file(&format!("runs/{id}/run.json"))["state"], "failed");
    let begin = json!({ "runId": id, "branch": "dev" });
    assert!(
        f.call("begin_run", begin)
            .unwrap_err()
            .contains("is failed, not pending")
    );
    assert_eq!(f.result("overview", json!({}))["active"], 0);
}

#[test]
fn the_runs_are_listed_by_scenario_with_their_findings_counted() {
    let mut f = fixture();
    let first = f.begin();
    f.report(&first, "A");
    f.report(&first, "B");
    f.tool("end_run", json!({ "runId": first, "state": "done" }));
    let second = f.begin();
    let runs = f.result("runs", json!({}))["runs"].clone();
    assert_eq!(runs[0]["id"], json!(second));
    assert_eq!(runs[0]["findingCount"], 0);
    assert_eq!(runs[1]["findingCount"], 2);
    let one = f.result("runs", json!({ "limit": 1 }));
    assert_eq!(one["runs"].as_array().unwrap().len(), 1);
    let other = f.result("runs", json!({ "scenario": "other" }));
    assert_eq!(other["runs"], json!([]));
    let mine = f.result("runs", json!({ "scenario": "sign-in" }));
    assert_eq!(mine["runs"].as_array().unwrap().len(), 2);
    assert!(f.error("runs", json!({ "limit": 0 })).contains("limit"));
}

#[test]
fn pruning_never_removes_a_pending_or_a_running_run() {
    let mut f = fixture();
    f.settings(json!({ "keepRuns": 1 }));
    let running = f.begin();
    let pending = created(&mut f)["runId"].as_str().unwrap().to_owned();
    let third = created(&mut f)["runId"].as_str().unwrap().to_owned();
    for id in [&running, &pending, &third] {
        assert!(f.qa_dir().join("runs").join(id).exists(), "{id}");
    }
}
