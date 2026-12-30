// More of a run's life: ids, begin with a run id or a scenario, ending, stale pending runs,
// pruning and last_run. A child of plugin_tests.rs, which holds the fixture.
use super::*;
use crate::model::check_run_id;

fn create(f: &mut Fixture) -> String {
    f.ensure_scenario();
    f.clock.set(f.clock.get() + 1000);
    let made = f.result("createRun", json!({ "scenario": "sign-in" }));
    made["runId"].as_str().unwrap().to_owned()
}

fn run_file(f: &Fixture, id: &str) -> Value {
    f.file(&format!("runs/{id}/run.json"))
}

fn exists(f: &Fixture, id: &str) -> bool {
    f.qa_dir().join("runs").join(id).exists()
}

#[test]
fn run_ids_are_valid_and_distinct_for_runs_created_in_the_same_millisecond() {
    let mut f = fixture();
    f.ensure_scenario();
    let ids: Vec<String> = (0..3)
        .map(|_| {
            f.result("createRun", json!({ "scenario": "sign-in" }))["runId"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    for id in &ids {
        assert!(check_run_id(id).is_ok(), "{id}");
        assert!(id.starts_with("r1000000"), "{id}");
    }
    assert_eq!(ids, ["r1000000a1", "r1000000a2", "r1000000a3"]);
    assert_eq!(f.result("overview", json!({}))["active"], 3);
}

#[test]
fn a_created_run_has_its_scenarios_name_at_that_time_and_no_branch() {
    let mut f = fixture();
    let id = create(&mut f);
    let run = run_file(&f, &id);
    assert_eq!(run["scenarioName"], "Sign in");
    assert!(run.get("branch").is_none() && run.get("conversation").is_none());
    assert!(run.get("endedAt").is_none());
}

#[test]
fn the_task_of_a_created_run_follows_the_scenario_and_the_settings() {
    let mut f = fixture();
    f.settings(json!({ "video": "always", "costCapUsd": 0.5, "timeCapMinutes": 7 }));
    f.ensure_scenario();
    let made = f.result("createRun", json!({ "scenario": "sign-in" }));
    let id = made["runId"].as_str().unwrap();
    let task = made["task"].as_str().unwrap();
    for part in [
        format!("Run id: {id}"),
        "Runner script: dev".to_owned(),
        "1. Open the app\n2. Click Sign in\n".to_owned(),
        "record a video of the whole scenario".to_owned(),
        "more than $0.50".to_owned(),
        "more than 7 minutes".to_owned(),
    ] {
        assert!(task.contains(&part), "{part}\n{task}");
    }
    assert!(task.chars().count() <= 20_000);
}

#[test]
fn a_conversation_may_be_attached_again_and_is_checked() {
    let mut f = fixture();
    let id = create(&mut f);
    for c in [
        json!({ "id": "c_1", "title": "One" }),
        json!({ "id": "c_2", "title": "Two" }),
    ] {
        f.result(
            "attachConversation",
            json!({ "runId": id, "conversation": c }),
        );
        assert_eq!(run_file(&f, &id)["conversation"], c);
    }
    let bad = [
        json!({ "id": "", "title": "t" }),
        json!({ "id": "x".repeat(201), "title": "t" }),
        json!({ "id": "c", "title": "x".repeat(301) }),
        json!({ "id": "c", "title": "t", "extra": 1 }),
        json!("c_1"),
    ];
    for c in bad {
        assert!(
            !f.error(
                "attachConversation",
                json!({ "runId": id, "conversation": c })
            )
            .is_empty(),
            "{c}"
        );
    }
    assert_eq!(run_file(&f, &id)["conversation"]["id"], "c_2");
    let why = f.error(
        "attachConversation",
        json!({ "runId": "../x", "conversation": { "id": "c", "title": "t" } }),
    );
    assert!(why.contains("not a run id"), "{why}");
    assert!(
        !f.error("attachConversation", json!({ "runId": id }))
            .is_empty()
    );
}

#[test]
fn dropping_a_run_removes_its_folder_with_its_evidence_and_only_when_pending() {
    let mut f = fixture();
    let id = create(&mut f);
    std::fs::write(f.qa_dir().join("runs").join(&id).join("shot.png"), b"x").unwrap();
    f.result("dropRun", json!({ "runId": id }));
    assert!(!exists(&f, &id));
    assert!(
        f.error("dropRun", json!({ "runId": id }))
            .contains("does not exist")
    );
    let ended = f.begin();
    f.tool("end_run", json!({ "runId": ended, "state": "done" }));
    let why = f.error("dropRun", json!({ "runId": ended }));
    assert!(why.contains("is done, not pending"), "{why}");
    assert!(exists(&f, &ended));
    let why = f.error("dropRun", json!({ "runId": "../x" }));
    assert!(why.contains("not a run id"), "{why}");
    assert!(
        f.error("dropRun", json!({ "runId": ended, "x": 1 }))
            .contains("unknown argument")
    );
}

#[test]
fn begin_with_a_run_id_turns_that_run_running_and_makes_no_other() {
    let mut f = fixture();
    let id = create(&mut f);
    let other = create(&mut f);
    f.clock.set(f.clock.get() + 5000);
    let answer = f.tool("begin_run", json!({ "runId": id, "branch": " feat/x " }));
    assert_eq!(answer["runId"], id);
    assert!(answer["scenario"]["steps"].is_array());
    let run = run_file(&f, &id);
    assert_eq!(run["state"], "running");
    assert_eq!(run["branch"], "feat/x");
    assert_eq!(run["startedAt"], 1_001_000);
    assert!(run.get("toCommit").is_none() && run.get("target").is_none());
    assert_eq!(run_file(&f, &other)["state"], "pending");
    assert_eq!(
        f.result("runs", json!({}))["runs"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn begin_with_a_run_id_refuses_what_is_not_a_pending_run() {
    let mut f = fixture();
    let ended = f.begin();
    f.tool("end_run", json!({ "runId": ended, "state": "stopped" }));
    let running = f.begin();
    let pending = create(&mut f);
    let cases = [
        (
            json!({ "runId": ended, "branch": "b" }),
            "is stopped, not pending",
        ),
        (
            json!({ "runId": running, "branch": "b" }),
            "is running, not pending",
        ),
        (
            json!({ "runId": "r999zz", "branch": "b" }),
            "does not exist",
        ),
        (json!({ "runId": "../x", "branch": "b" }), "not a run id"),
        (json!({ "runId": "R1", "branch": "b" }), "not a run id"),
        (json!({ "runId": pending }), "branch is required"),
        (
            json!({ "runId": pending, "branch": "  " }),
            "branch is required",
        ),
        (
            json!({ "runId": pending, "branch": "b", "scenario": "sign-in" }),
            "one of them",
        ),
        (json!({ "branch": "b" }), "one of them"),
        (
            json!({ "runId": pending, "branch": "b", "target": "x".repeat(501) }),
            "target is longer",
        ),
    ];
    for (args, why) in cases {
        let error = f.call("begin_run", args.clone()).unwrap_err();
        assert!(error.contains(why), "{args}: {error}");
    }
    assert_eq!(run_file(&f, &pending)["state"], "pending");
    assert_eq!(run_file(&f, &ended)["state"], "stopped");
}

#[test]
fn begin_with_a_scenario_creates_and_begins_one_run() {
    let mut f = fixture();
    f.ensure_scenario();
    f.clock.set(1_234_567);
    let id = f.tool(
        "begin_run",
        json!({ "scenario": "sign-in", "branch": "dev" }),
    )["runId"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(check_run_id(&id).is_ok(), "{id}");
    let run = run_file(&f, &id);
    assert_eq!(run["state"], "running");
    assert_eq!(run["scenario"], "sign-in");
    assert_eq!(run["scenarioName"], "Sign in");
    assert_eq!(run["startedAt"], 1_234_567);
    assert_eq!(run["findingIds"], json!([]));
    let why = f
        .call("begin_run", json!({ "scenario": "nope", "branch": "dev" }))
        .unwrap_err();
    assert!(why.contains("No scenario has the id nope"), "{why}");
    let why = f
        .call("begin_run", json!({ "scenario": "../x", "branch": "dev" }))
        .unwrap_err();
    assert!(why.contains("not a scenario id"), "{why}");
    assert_eq!(
        f.result("runs", json!({}))["runs"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn two_runs_run_at_once_and_each_keeps_its_own_findings() {
    let mut f = fixture();
    let (a, b) = (f.begin(), f.begin());
    f.report(&a, "In A");
    f.report(&b, "In B");
    f.report(&b, "Also in B");
    assert_eq!(run_file(&f, &a)["findingIds"], json!(["f_1"]));
    assert_eq!(run_file(&f, &b)["findingIds"], json!(["f_2", "f_3"]));
    f.tool("end_run", json!({ "runId": a, "state": "done" }));
    f.report(&b, "Still open");
    let why = f.call("add_finding", finding_args(&a, "Late")).unwrap_err();
    assert!(why.contains("not running"), "{why}");
    let runs = f.result("runs", json!({}))["runs"].clone();
    assert_eq!(
        (runs[0]["id"].as_str(), runs[0]["findingCount"].as_u64()),
        (Some(b.as_str()), Some(3))
    );
    assert_eq!(runs[1]["findingCount"], 1);
}

#[test]
fn ending_a_run_keeps_what_is_given_and_nothing_else() {
    let mut f = fixture();
    let id = f.begin();
    f.clock.set(1_777_000);
    let ended = f.tool(
        "end_run",
        json!({ "runId": id, "state": "stopped", "summary": "  \n " }),
    );
    assert_eq!(ended["state"], "stopped");
    assert_eq!(ended["endedAt"], 1_777_000);
    assert!(ended.get("summary").is_none() && ended.get("costMicros").is_none());
    assert_eq!(run_file(&f, &id), ended);
    let id = f.begin();
    let summary = "é".repeat(4000);
    let ended = f.tool(
        "end_run",
        json!({ "runId": id, "state": "done", "summary": summary, "costMicros": 0 }),
    );
    assert_eq!(ended["summary"].as_str().unwrap().chars().count(), 4000);
    assert_eq!(ended["costMicros"], 0);
}

#[test]
fn an_end_with_bad_arguments_is_refused_and_leaves_the_run_running() {
    let mut f = fixture();
    let id = f.begin();
    let cases = [
        (
            json!({ "runId": id, "state": "pending" }),
            "one of done, stopped, failed",
        ),
        (json!({ "runId": id, "state": "" }), "one of done"),
        (json!({ "runId": id }), "state"),
        (json!({ "state": "done" }), "runId"),
        (
            json!({ "runId": id, "state": "done", "costMicros": -1 }),
            "costMicros",
        ),
        (
            json!({ "runId": id, "state": "done", "costMicros": "1" }),
            "costMicros",
        ),
        (
            json!({ "runId": id, "state": "done", "colour": 1 }),
            "unknown argument",
        ),
        (
            json!({ "runId": id, "state": "done", "summary": 5 }),
            "summary",
        ),
    ];
    for (args, why) in cases {
        let error = f.call("end_run", args.clone()).unwrap_err();
        assert!(error.contains(why), "{args}: {error}");
    }
    assert_eq!(run_file(&f, &id)["state"], "running");
}

#[test]
fn a_pending_run_goes_stale_after_more_than_an_hour_and_not_before() {
    let mut f = fixture();
    let id = create(&mut f);
    let started = 1_001_000u64;
    f.clock.set(started + 60 * 60_000);
    assert_eq!(f.result("runs", json!({}))["runs"][0]["state"], "pending");
    f.clock.set(started + 60 * 60_000 + 1);
    let run = f.result("runs", json!({}))["runs"][0].clone();
    assert_eq!(run["state"], "failed");
    assert_eq!(run["endedAt"], started + 60 * 60_000);
    assert!(run["note"].as_str().unwrap().contains("never began"));
    assert_eq!(run_file(&f, &id)["state"], "failed");
    let why = f
        .call("end_run", json!({ "runId": id, "state": "done" }))
        .unwrap_err();
    assert!(why.contains("already failed"), "{why}");
    let why = f.call("add_finding", finding_args(&id, "T")).unwrap_err();
    assert!(why.contains("not running"), "{why}");
}

#[test]
fn a_stale_pending_run_shows_failed_in_the_scenario_list_too() {
    let mut f = fixture();
    f.result(
        "saveScenario",
        json!({ "name": "Sign in", "script": "dev", "goal": "", "steps": [], "expected": "" }),
    );
    create(&mut f);
    f.clock.set(f.clock.get() + 61 * 60_000);
    let list = f.result("scenarios", json!({}));
    assert_eq!(list["scenarios"][0]["last"]["state"], "failed");
    assert!(list["scenarios"][0]["last"]["endedAt"].is_u64());
}

#[test]
fn a_running_run_no_conversation_tells_of_goes_stale_only_after_a_day() {
    let mut f = fixture();
    let id = f.begin();
    f.clock.set(f.clock.get() + 24 * 60 * 60_000);
    assert_eq!(f.result("runs", json!({}))["runs"][0]["state"], "running");
    assert_eq!(f.result("overview", json!({}))["active"], 1);
    f.clock.set(f.clock.get() + 1);
    assert_eq!(f.result("runs", json!({}))["runs"][0]["state"], "stopped");
    assert_eq!(f.result("overview", json!({}))["active"], 0);
    // Its agent may still end it.
    f.tool("end_run", json!({ "runId": id, "state": "done" }));
}

#[test]
fn pruning_keeps_the_newest_and_every_active_run_and_drops_the_findings_of_the_rest() {
    let mut f = fixture();
    f.settings(json!({ "keepRuns": 1 }));
    let oldest_running = f.begin();
    let oldest_pending = create(&mut f);
    f.report(&oldest_running, "Kept finding");
    let mut ended = Vec::new();
    for title in ["B finding", "C finding"] {
        let id = f.begin();
        let finding = f.report(&id, title)["id"].clone();
        f.tool("end_run", json!({ "runId": id, "state": "done" }));
        // An open finding would keep its run: these are fixed.
        f.result("markFixed", json!({ "id": finding }));
        ended.push(id);
    }
    let newest = f.begin();
    f.report(&newest, "D finding");
    assert!(exists(&f, &oldest_running) && exists(&f, &oldest_pending) && exists(&f, &newest));
    assert!(!exists(&f, &ended[0]) && !exists(&f, &ended[1]));
    let findings = f.tool("list_findings", json!({}));
    assert_eq!(titles(&findings), ["D finding", "Kept finding"]);
    assert_eq!(f.result("overview", json!({}))["active"], 3);
}

#[test]
fn creating_a_run_prunes_nothing_beginning_it_does() {
    let mut f = fixture();
    f.settings(json!({ "keepRuns": 2 }));
    let mut done = Vec::new();
    for _ in 0..2 {
        let id = f.begin();
        f.tool("end_run", json!({ "runId": id, "state": "done" }));
        done.push(id);
    }
    let pending = create(&mut f);
    assert!(exists(&f, &done[0]) && exists(&f, &done[1]));
    f.tool("begin_run", json!({ "runId": pending, "branch": "dev" }));
    assert!(!exists(&f, &done[0]));
    assert!(exists(&f, &done[1]));
}

#[test]
fn last_run_skips_pending_runs_of_the_scenario_and_a_bad_argument_is_refused() {
    let mut f = fixture();
    let begun = f.begin();
    f.tool("end_run", json!({ "runId": begun, "state": "failed" }));
    create(&mut f);
    create(&mut f);
    let last = f.tool("last_run", json!({ "scenario": "sign-in" }));
    assert_eq!(
        (last["id"].as_str(), last["state"].as_str()),
        (Some(begun.as_str()), Some("failed"))
    );
    assert_eq!(
        f.tool("last_run", json!({ "scenario": "other" })),
        Value::Null
    );
    assert!(
        f.call("last_run", json!({ "colour": 1 }))
            .unwrap_err()
            .contains("unknown argument")
    );
    assert!(f.call("last_run", json!({ "scenario": 1 })).is_err());
    let newer = f.begin();
    assert_eq!(
        f.tool("last_run", json!({ "scenario": "sign-in" }))["id"],
        json!(newer)
    );
}

#[test]
fn the_runs_are_newest_first_with_a_limit_in_range() {
    let mut f = fixture();
    let ids: Vec<String> = (0..3).map(|_| f.begin()).collect();
    let listed = f.result("runs", json!({}))["runs"].clone();
    let order: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(order, [ids[2].as_str(), ids[1].as_str(), ids[0].as_str()]);
    assert_eq!(
        f.result("runs", json!({ "limit": 2 }))["runs"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(f.error("runs", json!({ "limit": 1001 })).contains("limit"));
    assert_eq!(
        f.result("runs", json!({ "limit": 1000 }))["runs"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}
