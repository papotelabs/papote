// The rule on a finding's screenshot and video: a child of plugin_tests.rs, which holds the
// fixture.
use super::*;

fn with(run: &str, kind: &str, title: &str, evidence: Value) -> Value {
    let mut args = finding_args(run, title);
    args["kind"] = json!(kind);
    args["evidence"] = evidence;
    args
}

#[test]
fn a_ui_finding_with_no_screenshot_or_video_is_refused_and_told_what_to_do() {
    let mut f = fixture();
    let run = f.begin();
    for evidence in [json!([]), json!([{ "kind": "log", "text": "boom" }])] {
        let why = f
            .call("add_finding", with(&run, "ui", "Cut off", evidence))
            .unwrap_err();
        assert!(why.contains("browser.screenshot with saveTo"), "{why}");
        assert!(why.contains(&format!("runs/{run}/<name>.png")), "{why}");
    }
    assert_eq!(f.tool("list_findings", json!({}))["findings"], json!([]));
}

#[test]
fn a_ui_finding_with_a_screenshot_or_a_video_is_accepted_without_warning() {
    let mut f = fixture();
    let run = f.begin();
    let shot = f.shot(&run, "a.png");
    let added = f.tool(
        "add_finding",
        with(
            &run,
            "ui",
            "Cut off",
            json!([{ "kind": "screenshot", "path": shot }]),
        ),
    );
    assert_eq!(added, json!({ "id": "f_1" }));
    let clip = f.shot(&run, "a.webm");
    let added = f.tool(
        "add_finding",
        with(
            &run,
            "ui",
            "Flickers",
            json!([{ "kind": "video", "path": clip }]),
        ),
    );
    assert_eq!(added, json!({ "id": "f_2" }));
}

#[test]
fn a_bug_or_spec_finding_with_no_screenshot_is_added_with_a_warning() {
    let mut f = fixture();
    let run = f.begin();
    for (kind, title) in [("bug", "Crash"), ("spec", "Differs")] {
        let log = json!([{ "kind": "log", "text": "boom" }]);
        let added = f.tool("add_finding", with(&run, kind, title, log));
        assert!(added["id"].is_string(), "{added}");
        let warning = added["warning"].as_str().expect("a warning");
        assert!(warning.contains("no screenshot"), "{warning}");
    }
    let shot = f.shot(&run, "a.png");
    let with_shot = json!([{ "kind": "screenshot", "path": shot }]);
    let added = f.tool("add_finding", with(&run, "bug", "Other", with_shot));
    assert!(added.get("warning").is_none(), "{added}");
}

#[test]
fn a_path_outside_the_run_folder_is_refused() {
    let mut f = fixture();
    let run = f.begin();
    let other = f.begin();
    let theirs = f.shot(&other, "a.png");
    for path in [
        theirs,
        "scenarios/x.png".to_owned(),
        "runs/x/a.png".to_owned(),
    ] {
        let evidence = json!([{ "kind": "screenshot", "path": path }]);
        let why = f
            .call("add_finding", with(&run, "ui", "T", evidence))
            .unwrap_err();
        assert!(why.contains("not in this run's folder"), "{path}: {why}");
    }
}

#[test]
fn a_path_to_a_missing_file_or_no_path_is_refused() {
    let mut f = fixture();
    let run = f.begin();
    let path = format!("runs/{run}/never-saved.png");
    let evidence = json!([{ "kind": "screenshot", "path": path }]);
    let why = f
        .call("add_finding", with(&run, "bug", "T", evidence))
        .unwrap_err();
    assert!(
        why.contains("does not exist") && why.contains("invent"),
        "{why}"
    );
    let why = f
        .call(
            "add_finding",
            with(&run, "ui", "T", json!([{ "kind": "video" }])),
        )
        .unwrap_err();
    assert!(why.contains("needs a path"), "{why}");
}

#[test]
fn a_log_saying_no_screenshot_could_be_saved_stands_for_it() {
    let mut f = fixture();
    let run = f.begin();
    let log =
        json!([{ "kind": "log", "text": "layout", "caption": "No screenshot could be saved" }]);
    let added = f.tool("add_finding", with(&run, "ui", "Cut off", log.clone()));
    assert_eq!(added, json!({ "id": "f_1" }));
    let added = f.tool("add_finding", with(&run, "bug", "Crash", log));
    assert_eq!(added, json!({ "id": "f_2" }));
}
