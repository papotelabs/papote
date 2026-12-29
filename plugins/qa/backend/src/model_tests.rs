use super::*;

#[test]
fn a_fingerprint_is_the_kind_and_the_title_lowercased_with_white_space_collapsed() {
    assert_eq!(
        fingerprint("bug", "  Save \t CRASHES\nthe App "),
        "bug:save crashes the app"
    );
    assert_eq!(fingerprint("ui", "A"), fingerprint("ui", " a "));
    assert_ne!(fingerprint("ui", "a"), fingerprint("bug", "a"));
}

#[test]
fn only_a_run_id_shape_passes() {
    for good in ["r1766300000000ab12", "r1a", "r0"] {
        assert!(check_run_id(good).is_ok(), "{good}");
    }
    for bad in ["", "r", "ra", "1766", "r1.", "r1-a", "r1/a", "r1A"] {
        assert!(check_run_id(bad).is_err(), "{bad}");
    }
}

#[test]
fn an_evidence_path_is_relative_and_inside() {
    for good in ["runs/r1/a.png", "a.png", "runs/r1/dir.name/x.log"] {
        assert!(check_evidence_path(good).is_ok(), "{good}");
    }
    for bad in [
        "", "/a", "\\a", "C:\\a", "c:a", "a\\b", "a/../b", "..", "a/./b", "a/", "a//b", "a\0b",
    ] {
        assert!(check_evidence_path(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_pending_run_is_begun_with_what_the_agent_gave() {
    let mut run = pending_run("r1a", 1, "sign-in", "Sign in");
    assert_eq!(
        run,
        json!({ "id": "r1a", "scenario": "sign-in", "scenarioName": "Sign in", "startedAt": 1, "state": "pending", "findingIds": [] })
    );
    let args =
        json!({ "runId": "r1a", "branch": " dev ", "target": "http://x", "toCommit": "bbb" });
    let begin = Begin::from_args(&args).unwrap();
    assert_eq!(begin.run_id.as_deref(), Some("r1a"));
    assert_eq!(begin.scenario, None);
    begin.apply(&mut run);
    assert_eq!(
        run,
        json!({ "id": "r1a", "scenario": "sign-in", "scenarioName": "Sign in", "startedAt": 1, "state": "running", "branch": "dev", "toCommit": "bbb", "target": "http://x", "findingIds": [] })
    );
}

#[test]
fn a_begin_names_a_run_or_a_scenario_and_a_branch() {
    let ok = json!({ "scenario": "s", "branch": "dev" });
    assert!(Begin::from_args(&ok).is_ok());
    let both = json!({ "runId": "r1a", "scenario": "s", "branch": "dev" });
    assert!(Begin::from_args(&both).unwrap_err().contains("one of them"));
    let neither = json!({ "branch": "dev" });
    assert!(
        Begin::from_args(&neither)
            .unwrap_err()
            .contains("one of them")
    );
    let no_branch = json!({ "runId": "r1a" });
    assert!(
        Begin::from_args(&no_branch)
            .unwrap_err()
            .contains("branch is required")
    );
    let old = json!({ "runId": "r1a", "branch": "d", "instances": 2 });
    assert!(
        Begin::from_args(&old)
            .unwrap_err()
            .contains("unknown argument")
    );
}

#[test]
fn a_new_finding_trims_its_texts_and_gets_a_fingerprint() {
    let args = json!({
        "runId": "r1a", "kind": "spec", "severity": "low", "title": " Title  here ", "expected": " e ", "actual": "a",
        "steps": [" one "], "specPage": " Page ", "evidence": [{ "kind": "log", "text": "t", "caption": " c " }],
    });
    let f = new_finding("f1", "r1a", 7, &args).unwrap();
    assert_eq!(f["title"], "Title  here");
    assert_eq!(f["fingerprint"], "spec:title here");
    assert_eq!(f["expected"], "e");
    assert_eq!(f["steps"], json!(["one"]));
    assert_eq!(f["specPage"], "Page");
    assert_eq!(
        f["evidence"],
        json!([{ "kind": "log", "caption": "c", "text": "t" }])
    );
    assert_eq!(
        (f["state"].as_str(), f["createdAt"].as_u64()),
        (Some("new"), Some(7))
    );
    assert!(f.get("fixConversation").is_none());
}

#[test]
fn a_finding_needs_its_required_fields() {
    let full = json!({ "runId": "r1a", "kind": "ui", "severity": "low", "title": "t", "expected": "e", "actual": "a", "steps": [] });
    assert!(new_finding("f", "r1a", 1, &full).is_ok());
    for key in ["kind", "severity", "title", "expected", "actual", "steps"] {
        let mut args = full.clone();
        args.as_object_mut().unwrap().remove(key);
        let why = new_finding("f", "r1a", 1, &args).unwrap_err();
        assert!(
            why.contains(key) && why.contains("required"),
            "{key}: {why}"
        );
    }
    let mut many = full.clone();
    many["steps"] = json!(vec!["s"; 51]);
    assert!(
        new_finding("f", "r1a", 1, &many)
            .unwrap_err()
            .contains("more than 50")
    );
    let mut many = full;
    many["evidence"] = json!(vec![json!({ "kind": "log" }); 21]);
    assert!(
        new_finding("f", "r1a", 1, &many)
            .unwrap_err()
            .contains("more than 20")
    );
}
