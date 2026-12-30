// A known open problem a run meets again: not stored twice, but recorded on the run
// (`knownFindingIds`, counted as `knownCount`), so the run does not read as passed. A child of
// plugin_tests.rs, which holds the fixture.
use super::*;

fn end(f: &mut Fixture, run: &str) {
    f.tool("end_run", json!({ "runId": run, "state": "done" }));
}

/// The `runs` row of `run`: (findingCount, knownCount).
fn counts(f: &mut Fixture, run: &str) -> (Value, Value) {
    let runs = f.result("runs", json!({}))["runs"].clone();
    let row = runs
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == json!(run))
        .cloned()
        .unwrap();
    (row["findingCount"].clone(), row["knownCount"].clone())
}

/// The scenario `sign-in`'s `last`: (runId, findingCount, knownCount).
fn last(f: &mut Fixture) -> (Value, Value, Value) {
    let list = f.result("scenarios", json!({}));
    let last = list["scenarios"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "sign-in")
        .unwrap()["last"]
        .clone();
    (
        last["runId"].clone(),
        last["findingCount"].clone(),
        last["knownCount"].clone(),
    )
}

fn known_ids(f: &Fixture, run: &str) -> Value {
    f.file(&format!("runs/{run}/run.json"))
        .get("knownFindingIds")
        .cloned()
        .unwrap_or(Value::Null)
}

/// A first run that found "Save crashes" (f_1) and ended, and a second one begun.
fn rerun(f: &mut Fixture) -> (String, String) {
    let first = f.begin();
    f.report(&first, "Save crashes");
    end(f, &first);
    let second = f.begin();
    (first, second)
}

#[test]
fn a_rerun_that_meets_a_known_problem_is_marked_failing_with_it() {
    let mut f = fixture();
    let (first, second) = rerun(&mut f);
    f.events();
    let again = f.report(&second, "  save CRASHES ");
    assert_eq!(
        again,
        json!({ "skipped": "duplicate", "id": "f_1", "known": true })
    );
    assert_eq!(f.events(), 1);
    assert_eq!(known_ids(&f, &second), json!(["f_1"]));
    assert_eq!(counts(&mut f, &second), (json!(0), json!(1)));
    assert_eq!(counts(&mut f, &first), (json!(1), json!(0)));
    assert_eq!(last(&mut f), (json!(second), json!(0), json!(1)));
    let read = f.tool("read_scenario", json!({ "id": "sign-in" }));
    assert_eq!(read["last"]["knownCount"], 1);
    let all = f.result("findings", json!({}))["findings"].clone();
    assert_eq!(all.as_array().unwrap().len(), 1, "stored once");
}

#[test]
fn a_known_problem_met_twice_in_one_run_is_recorded_once() {
    let mut f = fixture();
    let (_, second) = rerun(&mut f);
    f.report(&second, "Save crashes");
    let again = f.report(&second, "Save crashes");
    assert_eq!(again["known"], true);
    assert_eq!(known_ids(&f, &second), json!(["f_1"]));
    assert_eq!(counts(&mut f, &second), (json!(0), json!(1)));
}

#[test]
fn a_runs_own_finding_met_again_is_not_a_known_one() {
    let mut f = fixture();
    let run = f.begin();
    f.report(&run, "Save crashes");
    let again = f.report(&run, "Save crashes");
    assert_eq!(again, json!({ "skipped": "duplicate", "id": "f_1" }));
    assert_eq!(known_ids(&f, &run), Value::Null);
    assert_eq!(counts(&mut f, &run), (json!(1), json!(0)));
}

#[test]
fn a_clean_run_counts_nothing() {
    let mut f = fixture();
    let run = f.begin();
    end(&mut f, &run);
    assert_eq!(counts(&mut f, &run), (json!(0), json!(0)));
    assert_eq!(last(&mut f), (json!(run), json!(0), json!(0)));
}

#[test]
fn an_ignored_problem_met_again_counts_nothing() {
    let mut f = fixture();
    let (_, second) = rerun(&mut f);
    f.result("ignore", json!({ "id": "f_1", "reason": "Known" }));
    let skipped = f.report(&second, "Save crashes");
    assert_eq!(skipped, json!({ "skipped": "ignored" }));
    assert_eq!(known_ids(&f, &second), Value::Null);
    assert_eq!(counts(&mut f, &second), (json!(0), json!(0)));
}

#[test]
fn a_problem_being_fixed_that_still_happens_is_known() {
    let mut f = fixture();
    let (_, second) = rerun(&mut f);
    let conversation = json!({ "id": "c_1", "title": "Fix it" });
    f.result(
        "markFixing",
        json!({ "id": "f_1", "conversation": conversation }),
    );
    assert_eq!(f.report(&second, "Save crashes")["known"], true);
    assert_eq!(counts(&mut f, &second), (json!(0), json!(1)));
}

#[test]
fn an_old_run_without_the_key_reads_zero_and_the_count_is_of_the_ids_stored() {
    let mut f = fixture();
    f.ensure_scenario();
    let old = json!({ "id": "r5000a1", "scenario": "sign-in", "scenarioName": "Sign in",
        "startedAt": 5000, "state": "done", "branch": "dev", "findingIds": [] });
    let gone = json!({ "id": "r6000a1", "scenario": "other", "scenarioName": "Other",
        "startedAt": 6000, "state": "done", "branch": "dev", "findingIds": [],
        "knownFindingIds": ["f_gone"] });
    for run in [&old, &gone] {
        let dir = f.qa_dir().join("runs").join(run["id"].as_str().unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("run.json"), run.to_string()).unwrap();
    }
    assert_eq!(counts(&mut f, "r5000a1"), (json!(0), json!(0)));
    assert_eq!(last(&mut f), (json!("r5000a1"), json!(0), json!(0)));
    assert_eq!(counts(&mut f, "r6000a1"), (json!(0), json!(1)));
}

#[test]
fn the_first_run_of_a_known_finding_is_kept_while_a_kept_run_met_it() {
    let mut f = fixture();
    f.settings(json!({ "keepRuns": 2 }));
    let (first, second) = rerun(&mut f);
    f.report(&second, "Save crashes");
    end(&mut f, &second);
    let third = f.begin();
    assert!(f.qa_dir().join("runs").join(&first).join("a.png").exists());
    assert_eq!(titles(&f.result("findings", json!({}))), ["Save crashes"]);
    end(&mut f, &third);
    // Once fixed, the finding no longer holds its run either.
    f.result("markFixed", json!({ "id": "f_1" }));
    f.begin();
    for run in [&first, &second] {
        assert!(!f.qa_dir().join("runs").join(run).exists(), "{run}");
    }
    assert_eq!(f.result("findings", json!({}))["findings"], json!([]));
}
