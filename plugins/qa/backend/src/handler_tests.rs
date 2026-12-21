// The views' handlers, and the runs kept: a child of plugin_tests.rs, which holds the fixture.
use super::*;

#[test]
fn the_overview_and_the_runs_count_what_there_is() {
    let mut f = fixture();
    let empty = f.result("overview", json!({}));
    assert_eq!(empty["lastRun"], Value::Null);
    assert_eq!(empty["running"], Value::Null);
    let zero = json!({ "new": 0, "fixing": 0, "fixed": 0, "ignored": 0 });
    assert_eq!(empty["counts"], zero);
    let first = f.begin();
    f.report(&first, "A");
    f.report(&first, "B");
    f.tool("end_run", json!({ "runId": first, "state": "done" }));
    let second = f.begin();
    f.result("ignore", json!({ "id": "f_2", "reason": "No" }));
    let conversation = json!({ "id": "c", "title": "t" });
    f.result(
        "markFixing",
        json!({ "id": "f_1", "conversation": conversation }),
    );
    let o = f.result("overview", json!({}));
    assert_eq!(o["lastRun"]["id"], json!(first));
    assert_eq!(o["running"]["id"], json!(second));
    let counts = json!({ "new": 0, "fixing": 1, "fixed": 0, "ignored": 1 });
    assert_eq!(o["counts"], counts);
    let runs = f.result("runs", json!({}))["runs"].clone();
    assert_eq!(runs[0]["id"], json!(second));
    assert_eq!(runs[0]["findingCount"], 0);
    assert_eq!(runs[1]["findingCount"], 2);
    let one = f.result("runs", json!({ "limit": 1 }));
    assert_eq!(one["runs"].as_array().unwrap().len(), 1);
    assert!(f.error("runs", json!({ "limit": 0 })).contains("limit"));
}

#[test]
fn ignoring_needs_a_reason_and_is_written_to_ignored_json() {
    let mut f = fixture();
    let run = f.begin();
    f.report(&run, "Save crashes");
    for reason in [json!(""), json!("  "), json!("x".repeat(501)), json!(3)] {
        let why = f.error("ignore", json!({ "id": "f_1", "reason": reason }));
        assert!(why.contains("reason"), "{why}");
    }
    assert!(
        f.error("ignore", json!({ "id": "f_1" }))
            .contains("reason is required")
    );
    f.events();
    let ignored = f.result("ignore", json!({ "id": "f_1", "reason": " Known bug " }));
    assert_eq!(ignored["state"], "ignored");
    assert_eq!(f.events(), 1);
    let file = f.file("ignored.json");
    let entry = &file["ignored"][0];
    assert_eq!(file["version"], 1);
    assert_eq!(entry["fingerprint"], "bug:save crashes");
    assert_eq!(entry["title"], "Save crashes");
    assert_eq!(entry["kind"], "bug");
    assert_eq!(entry["reason"], "Known bug");
    assert_eq!(entry["ignoredAt"], 1_001_000);
    let restored = f.result("restore", json!({ "id": "f_1" }));
    assert_eq!(restored["state"], "new");
    assert_eq!(f.file("ignored.json")["ignored"], json!([]));
    assert!(
        f.error("restore", json!({ "id": "f_1" }))
            .contains("is not ignored")
    );
}

#[test]
fn a_fix_is_marked_with_its_conversation() {
    let mut f = fixture();
    let run = f.begin();
    f.report(&run, "Save crashes");
    let conversation = json!({ "id": "c_9", "title": "Fix save" });
    let fixing = f.result(
        "markFixing",
        json!({ "id": "f_1", "conversation": conversation }),
    );
    assert_eq!(fixing["state"], "fixing");
    assert_eq!(fixing["fixConversation"], conversation);
    assert_eq!(
        f.result("markFixed", json!({ "id": "f_1" }))["state"],
        "fixed"
    );
    for bad in [
        json!({ "id": "f_1" }),
        json!({ "id": "f_1", "conversation": { "title": "t" } }),
        json!({ "id": "f_1", "conversation": "c" }),
    ] {
        assert!(!f.error("markFixing", bad).is_empty());
    }
    let why = f.error("markFixed", json!({ "id": "nope" }));
    assert!(why.contains("No finding has the id nope"), "{why}");
    f.result("ignore", json!({ "id": "f_1", "reason": "r" }));
    assert!(
        f.error("markFixed", json!({ "id": "f_1" }))
            .contains("restore it first")
    );
}

#[test]
fn only_the_newest_keep_runs_are_kept_with_their_findings() {
    let mut f = fixture();
    f.settings(json!({ "keepRuns": 2 }));
    let first = f.begin();
    f.report(&first, "Old problem");
    f.tool("end_run", json!({ "runId": first, "state": "done" }));
    let second = f.begin();
    f.report(&second, "Middle problem");
    f.tool("end_run", json!({ "runId": second, "state": "done" }));
    let third = f.begin();
    f.report(&third, "New problem");
    let runs = f.result("runs", json!({}))["runs"].clone();
    let ids: Vec<&str> = runs
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [third.as_str(), second.as_str()]);
    assert!(!f.qa_dir().join("runs").join(&first).exists());
    assert!(
        f.qa_dir()
            .join("runs")
            .join(&second)
            .join("run.json")
            .exists()
    );
    let kept = f.tool("list_findings", json!({}));
    assert_eq!(titles(&kept), ["New problem", "Middle problem"]);
}

#[test]
fn keep_runs_is_at_least_one() {
    let mut f = fixture();
    f.settings(json!({ "keepRuns": 0 }));
    let a = f.begin();
    f.tool("end_run", json!({ "runId": a, "state": "done" }));
    let b = f.begin();
    let runs = f.result("runs", json!({}))["runs"].clone();
    assert_eq!(runs.as_array().unwrap().len(), 1);
    assert_eq!(runs[0]["id"], json!(b));
}

#[test]
fn a_file_it_cannot_read_is_never_written_over() {
    let mut f = fixture();
    let run = f.begin();
    let path = f.qa_dir().join("findings.json");
    std::fs::write(&path, "{ not json").unwrap();
    let why = f.call("add_finding", finding_args(&run, "T")).unwrap_err();
    assert!(
        why.contains(".papote/qa/findings.json is not valid JSON"),
        "{why}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
    assert!(f.error("findings", json!({})).contains("findings.json"));
    std::fs::write(&path, r#"{ "version": 2, "findings": [] }"#).unwrap();
    assert!(f.error("overview", json!({})).contains("newer QA plugin"));
    std::fs::write(&path, r#"{ "version": 1, "findings": [ { "id": "f" } ] }"#).unwrap();
    assert!(
        f.error("overview", json!({}))
            .contains("entry 1 has no runId")
    );
}
