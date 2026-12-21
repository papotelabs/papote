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
fn a_new_run_keeps_what_was_given_and_starts_running() {
    let args = json!({ "branch": " dev ", "target": "http://x", "instances": 3, "commits": [{ "sha": "a" }, "b"], "toCommit": "bbb" });
    let run = new_run("r1a", 1, &args).unwrap();
    assert_eq!(
        run,
        json!({ "id": "r1a", "startedAt": 1, "state": "running", "branch": "dev", "toCommit": "bbb", "commits": [{ "sha": "a" }, "b"], "target": "http://x", "instances": 3, "findingIds": [] })
    );
    let many = json!({ "branch": "d", "target": "t", "instances": 1, "commits": vec![1; 501] });
    assert!(
        new_run("r1a", 1, &many)
            .unwrap_err()
            .contains("more than 500")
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
