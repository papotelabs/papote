// A finding's source files, and the tool mark_fixed: a child of plugin_tests.rs, which holds the
// fixture.
use super::*;

#[test]
fn a_finding_keeps_the_source_files_it_points_at() {
    let mut f = fixture();
    let run = f.begin();
    f.report(&run, "No files");
    let mut args = finding_args(&run, "With files");
    args["files"] = json!([" src/save.rs ", "ui\\tab.ts"]);
    assert_eq!(f.tool("add_finding", args), json!({ "id": "f_2" }));
    let listed = f.tool("list_findings", json!({}));
    let by_title = |t: &str| {
        let all = listed["findings"].as_array().unwrap();
        all.iter().find(|x| x["title"] == t).cloned().unwrap()
    };
    assert_eq!(
        by_title("With files")["files"],
        json!(["src/save.rs", "ui\\tab.ts"])
    );
    assert!(by_title("No files").get("files").is_none());
    let mut empty = finding_args(&run, "Empty list");
    empty["files"] = json!([]);
    f.tool("add_finding", empty);
}

#[test]
fn the_files_of_a_finding_are_checked() {
    let mut f = fixture();
    let run = f.begin();
    let cases = [
        (json!("src/a.rs"), "files must be a list"),
        (json!([1]), "files must be a list"),
        (json!(vec!["a"; 21]), "more than 20"),
        (json!([""]), "1 to 300"),
        (json!(["  "]), "1 to 300"),
        (json!(["x".repeat(301)]), "1 to 300"),
        (json!(["/etc/passwd"]), "absolute"),
        (json!(["\\share\\x"]), "absolute"),
        (json!(["C:/x.rs"]), "absolute"),
        (json!(["../x.rs"]), "`..`"),
        (json!(["a/../../x.rs"]), "`..`"),
        (json!(["a\\..\\x.rs"]), "`..`"),
    ];
    for (files, expected) in cases {
        let mut args = finding_args(&run, "T");
        args["files"] = files.clone();
        let why = f.call("add_finding", args).unwrap_err();
        assert!(why.contains(expected), "{files}: {why}");
    }
    assert_eq!(f.tool("list_findings", json!({}))["findings"], json!([]));
    f.shot(&run, "a.png");
    let mut at_most = finding_args(&run, "T");
    at_most["files"] = json!(vec!["a"; 20]);
    f.tool("add_finding", at_most);
}

/// Finding `f_1` reported by a first run, ended; the second run, running, and its id.
fn rechecking(f: &mut Fixture) -> String {
    let first = f.begin();
    f.report(&first, "Save crashes");
    f.tool("end_run", json!({ "runId": first, "state": "done" }));
    f.begin()
}

#[test]
fn a_finding_that_no_longer_happens_is_marked_fixed_by_the_run_that_rechecked_it() {
    let mut f = fixture();
    let run = rechecking(&mut f);
    f.events();
    f.clock.set(1_555_000);
    let fixed = f.tool("mark_fixed", json!({ "id": "f_1", "runId": run }));
    assert_eq!(fixed["state"], "fixed");
    assert_eq!(fixed["fixedAt"], 1_555_000);
    assert_eq!(fixed["fixedInRun"], json!(run));
    assert_eq!(f.events(), 1);
    let listed = f.tool("list_findings", json!({ "state": "fixed" }));
    assert_eq!(listed["findings"][0]["fixedInRun"], json!(run));
}

#[test]
fn a_finding_being_fixed_is_marked_fixed_too() {
    let mut f = fixture();
    let run = rechecking(&mut f);
    let conversation = json!({ "id": "c_1", "title": "Fix it" });
    f.result(
        "markFixing",
        json!({ "id": "f_1", "conversation": conversation }),
    );
    let fixed = f.tool("mark_fixed", json!({ "id": "f_1", "runId": run }));
    assert_eq!(fixed["state"], "fixed");
    assert_eq!(fixed["fixConversation"]["id"], "c_1");
}

#[test]
fn an_ignored_or_fixed_finding_is_refused_and_stays() {
    let mut f = fixture();
    let run = rechecking(&mut f);
    f.result("ignore", json!({ "id": "f_1", "reason": "Known" }));
    let why = f
        .call("mark_fixed", json!({ "id": "f_1", "runId": run }))
        .unwrap_err();
    assert!(
        why.contains("is ignored") && why.contains("not marked fixed"),
        "{why}"
    );
    f.result("restore", json!({ "id": "f_1" }));
    f.tool("mark_fixed", json!({ "id": "f_1", "runId": run }));
    let why = f
        .call("mark_fixed", json!({ "id": "f_1", "runId": run }))
        .unwrap_err();
    assert!(why.contains("already fixed"), "{why}");
    let kept = f.tool("list_findings", json!({ "state": "fixed" }));
    assert_eq!(kept["findings"].as_array().unwrap().len(), 1);
}

#[test]
fn only_a_running_run_marks_a_finding_fixed() {
    let mut f = fixture();
    let run = rechecking(&mut f);
    f.tool("end_run", json!({ "runId": run, "state": "done" }));
    let why = f
        .call("mark_fixed", json!({ "id": "f_1", "runId": run }))
        .unwrap_err();
    assert!(why.contains("is done, not running"), "{why}");
    let why = f
        .call("mark_fixed", json!({ "id": "f_1", "runId": "r1nope0" }))
        .unwrap_err();
    assert!(why.contains("does not exist"), "{why}");
    let again = f.begin();
    let why = f
        .call("mark_fixed", json!({ "id": "f_9", "runId": again }))
        .unwrap_err();
    assert!(why.contains("No finding has the id f_9"), "{why}");
    let why = f.call("mark_fixed", json!({ "id": "f_1" })).unwrap_err();
    assert!(why.contains("runId"), "{why}");
    let extra = json!({ "id": "f_1", "runId": again, "colour": 1 });
    assert!(
        f.call("mark_fixed", extra)
            .unwrap_err()
            .contains("unknown argument")
    );
    let open = f.tool("list_findings", json!({ "state": "new" }));
    assert_eq!(open["findings"].as_array().unwrap().len(), 1);
}
