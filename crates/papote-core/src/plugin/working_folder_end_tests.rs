use super::*;

fn plan() -> Value {
    json!({
        "summary": "Squash **3 commits** into `develop`.",
        "warnings": ["2 files are not committed"],
        "blockers": [],
        "options": [
            { "id": "how", "title": "How", "kind": "choice", "value": "squash",
              "choices": [{ "id": "squash", "title": "Squash" }, { "id": "rebase", "title": "Rebase" }] },
            { "id": "message", "title": "Commit message", "kind": "multiline", "value": "Fix it",
              "required": true },
            { "id": "understand", "title": "I understand", "kind": "check", "value": false,
              "required": true },
        ],
    })
}

#[test]
fn a_plan_is_read_with_its_fields() {
    let p = plan_of(&plan()).unwrap();
    assert_eq!(p.summary, "Squash **3 commits** into `develop`.");
    assert_eq!(p.warnings, ["2 files are not committed"]);
    assert!(p.blockers.is_empty());
    assert_eq!(p.options.len(), 3);
    assert_eq!(p.options[0].kind, EndOptionKind::Choice);
    assert_eq!(p.options[0].choices.len(), 2);
    assert!(p.options[1].required);
    assert_eq!(p.options[2].value, json!(false));
    let wire = serde_json::to_value(&p).unwrap();
    assert_eq!(wire["options"][1]["kind"], "multiline");
    assert!(wire["options"][1].get("choices").is_none());

    // Only `summary` is needed.
    let bare = plan_of(&json!({ "summary": "Removes the folder." })).unwrap();
    assert!(bare.warnings.is_empty() && bare.blockers.is_empty() && bare.options.is_empty());
    assert_eq!(bare.loses, None);
    assert!(serde_json::to_value(&bare).unwrap().get("loses").is_none());
}

#[test]
fn a_plan_says_whether_it_loses_work() {
    for (given, read) in [
        (json!(false), Some(false)),
        (json!(true), Some(true)),
        (Value::Null, None),
    ] {
        let p = plan_of(&json!({ "summary": "s", "loses": given })).unwrap();
        assert_eq!(p.loses, read, "{given}");
    }
    let wire = serde_json::to_value(plan_of(&json!({ "summary": "s", "loses": false })).unwrap());
    assert_eq!(wire.unwrap()["loses"], json!(false));
    let e = plan_of(&json!({ "summary": "s", "loses": "no" })).unwrap_err();
    assert!(e.contains("loses"), "{e}");
}

#[test]
fn a_plan_s_texts_are_cut_and_its_lists_bounded() {
    let mut long = plan();
    long["summary"] = json!("s".repeat(5_000));
    long["warnings"] = json!(["w".repeat(400)]);
    let p = plan_of(&long).unwrap();
    assert_eq!(p.summary.chars().count(), MAX_SUMMARY);
    assert_eq!(p.warnings[0].chars().count(), MAX_WARNING);

    let over = |key: &str, n: usize, item: Value| {
        let mut v = plan();
        v[key] = Value::Array(vec![item; n]);
        plan_of(&v).unwrap_err()
    };
    assert!(over("warnings", 6, json!("w")).contains("at most 5"));
    let blocker = json!({ "reason": "conflicts", "message": "a.rs" });
    assert!(over("blockers", 21, blocker).contains("at most 20"));
    let check = json!({ "id": "x", "title": "X", "kind": "check", "value": true });
    assert!(over("options", 7, check).contains("at most 6"));
}

#[test]
fn a_plan_out_of_shape_is_refused() {
    let with = |edit: &dyn Fn(&mut Value)| {
        let mut v = plan();
        edit(&mut v);
        plan_of(&v)
    };
    type Edit<'a> = &'a dyn Fn(&mut Value);
    let cases: [(&str, Edit); 9] = [
        ("no summary", &|v| v["summary"] = Value::Null),
        ("bad reason", &|v| {
            v["blockers"] = json!([{ "reason": "Not Ok", "message": "x" }]);
        }),
        ("unknown kind", &|v| {
            v["options"][0]["kind"] = json!("slider")
        }),
        ("choice not listed", &|v| {
            v["options"][0]["value"] = json!("merge")
        }),
        ("choice without choices", &|v| {
            v["options"][0]["choices"] = json!([])
        }),
        ("check with text", &|v| {
            v["options"][2]["value"] = json!("yes")
        }),
        ("text with a bool", &|v| {
            v["options"][1]["value"] = json!(true)
        }),
        ("bad id", &|v| v["options"][1]["id"] = json!("1st")),
        ("id twice", &|v| v["options"][1]["id"] = json!("how")),
    ];
    for (what, edit) in cases {
        assert!(with(edit).is_err(), "{what}");
    }
}

#[test]
fn an_end_answer_is_done_or_refused_and_checked() {
    let done = done_of(
        &json!({ "ok": true, "removed": true, "message": "Merged into develop",
        "warnings": ["the branch could not be deleted"] }),
    )
    .unwrap()
    .unwrap();
    assert!(done.removed);
    assert_eq!(done.message.as_deref(), Some("Merged into develop"));
    assert_eq!(done.warnings.len(), 1);
    assert_eq!(done.link, None);

    let pr = json!({ "title": "Pull request #42", "url": "https://github.com/o/r/pull/42" });
    let with_link = done_of(&json!({ "ok": true, "removed": true, "link": pr }))
        .unwrap()
        .unwrap();
    assert_eq!(
        with_link.link.map(|l| (l.title, l.url)),
        Some((
            "Pull request #42".into(),
            "https://github.com/o/r/pull/42".into()
        ))
    );
    let bad_link = json!({ "title": "PR", "url": "javascript:alert(1)" });
    let dropped =
        done_of(&json!({ "ok": true, "removed": false, "message": "Pushed", "link": bad_link }))
            .unwrap()
            .expect("a bad link does not fail an end that happened");
    assert_eq!(dropped.link, None);
    assert_eq!(dropped.message.as_deref(), Some("Pushed"));

    let refused = done_of(&json!({ "ok": false, "reason": "conflicts", "message": "a.rs" }))
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.reason, "conflicts");
    let long = done_of(&json!({ "ok": false, "reason": "failed", "message": "m".repeat(900) }))
        .unwrap()
        .unwrap_err();
    assert_eq!(long.message.chars().count(), MAX_MESSAGE);

    for bad in [
        json!({ "ok": true }),
        json!({ "ok": "yes", "removed": true }),
        json!({ "ok": false, "reason": "Bad Reason", "message": "x" }),
        json!({ "ok": false, "reason": "x".repeat(33), "message": "x" }),
        json!({ "ok": false, "reason": "x" }),
        json!({ "ok": true, "removed": true, "warnings": ["a", "b", "c", "d", "e", "f"] }),
    ] {
        assert!(done_of(&bad).is_err(), "{bad}");
    }
}

#[test]
fn the_person_s_options_are_checked() {
    assert!(check_options(None).unwrap().is_empty());
    assert!(check_options(Some(&Value::Null)).unwrap().is_empty());
    let ok = json!({ "how": "squash", "understand": true, "message": "m".repeat(20_000) });
    assert_eq!(check_options(Some(&ok)).unwrap().len(), 3);
    for bad in [
        json!("squash"),
        json!({ "how": 3 }),
        json!({ "how": null }),
        json!({ "1st": "x" }),
        json!({ "message": "m".repeat(20_001) }),
        json!({ "a": 1, "b": 1, "c": 1, "d": 1, "e": 1, "f": 1, "g": 1 }),
    ] {
        assert!(check_options(Some(&bad)).is_err(), "{bad}");
    }
}

#[test]
fn a_timeout_says_the_outcome_is_unknown_without_claiming_the_plugin_acted() {
    let r = failure_of(&PluginError::Timeout("end".into()));
    assert_eq!(r.reason, "timeout");
    assert!(r.message.contains("unknown"), "{}", r.message);
    assert!(r.message.contains("Check"), "{}", r.message);
    assert!(!r.message.contains("part of it"), "{}", r.message);
    let r = failure_of(&PluginError::Remote {
        code: -32000,
        message: "disk full".into(),
        data: None,
    });
    assert_eq!(
        (r.reason.as_str(), r.message.as_str()),
        ("failed", "disk full")
    );
}
