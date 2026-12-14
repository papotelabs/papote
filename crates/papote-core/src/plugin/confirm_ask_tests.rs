use super::*;
use crate::confirm::DETAILS_MAX;
use serde_json::json;

fn parse(params: Value) -> Result<ConfirmAskParams, ConfirmRefusal> {
    ConfirmAskParams::parse(&params)
}

fn ask(params: Value) -> PluginConfirmAsk {
    PluginConfirmAsk {
        workspace: WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}")),
        plugin: PluginId::parse("deployer").unwrap_or_else(|e| panic!("{e}")),
        plugin_name: "Deployer".into(),
        conversation: ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV")
            .unwrap_or_else(|e| panic!("{e}")),
        params: parse(params).unwrap_or_else(|e| panic!("{e}")),
    }
}

#[test]
fn a_full_ask_is_read_and_becomes_a_plugin_card() {
    let asked = ask(json!({
        "action": "  Deploy main to production ",
        "target": "acme/site · production",
        "details": "Runs the `deploy.yml` workflow on `main`.",
        "warnings": ["Customers see it at once."],
        "typeToConfirm": "production",
    }));
    let data = card_data(&asked);
    assert_eq!(data.source, ConfirmSource::Plugin);
    assert_eq!(data.action, "Deploy main to production");
    assert_eq!(data.why, ConfirmWhy::HardToUndo);
    assert_eq!(
        data.plugin,
        Some(ConfirmPlugin {
            id: "deployer".into(),
            name: "Deployer".into()
        })
    );
    assert_eq!(data.target.as_deref(), Some("acme/site · production"));
    assert_eq!(data.warnings, ["Customers see it at once."]);
    assert_eq!(data.type_to_confirm.as_deref(), Some("production"));
    assert_eq!(
        fallback(&asked),
        "Confirmation asked by Deployer: Deploy main to production (acme/site · production)"
    );
    let wire = serde_json::to_value(&data).unwrap_or_default();
    assert_eq!(wire["source"], "plugin");
    assert_eq!(
        wire["plugin"],
        json!({ "id": "deployer", "name": "Deployer" })
    );
    assert_eq!(wire["typeToConfirm"], "production");
    assert!(wire.get("tool").is_none() && wire.get("firstUse").is_none());
}

#[test]
fn bad_params_are_refused_as_invalid() {
    let base = || json!({ "action": "Deploy", "details": "d" });
    assert!(parse(base()).is_ok());
    let with = |key: &str, value: Value| {
        let mut p = base();
        p[key] = value;
        parse(p)
    };
    let bad = [
        with("action", json!("")),
        with("action", json!("x".repeat(ACTION_MAX + 1))),
        with("action", json!("two\nlines")),
        with("action", json!("rm \u{202E}gnp.exe")),
        with("target", json!("")),
        with("target", json!("t".repeat(TARGET_MAX + 1))),
        with("details", json!("  ")),
        with("details", json!("x".repeat(DETAILS_MAX + 1))),
        with("warnings", json!(["a", "b", "c", "d", "e", "f"])),
        with("warnings", json!(["w".repeat(WARNING_MAX + 1)])),
        with("warnings", json!([""])),
        with("typeToConfirm", json!(" production")),
        with("typeToConfirm", json!("")),
        with("typeToConfirm", json!("a\u{200B}b")),
        with("typeToConfirm", json!("y".repeat(TYPE_TO_CONFIRM_MAX + 1))),
        with("serving", json!(7)),
        with("why", json!("hard-to-undo")),
        parse(json!({ "action": "Deploy" })),
    ];
    for (i, refused) in bad.into_iter().enumerate() {
        assert!(
            matches!(&refused, Err(e) if e.is_invalid()),
            "{i}: {refused:?}"
        );
    }
}

#[test]
fn the_answer_says_what_the_person_chose_or_that_nobody_did() {
    let confirmed = ConfirmationOutcome::of(ConfirmDecision::Confirmed, None);
    let wire = serde_json::to_value(ConfirmAskAnswer::of(&confirmed, None)).unwrap_or_default();
    assert_eq!(wire, json!({ "decision": "confirmed" }));
    let declined = ConfirmationOutcome::of(ConfirmDecision::Declined, Some("Not today".into()));
    let wire = serde_json::to_value(ConfirmAskAnswer::of(&declined, None)).unwrap_or_default();
    assert_eq!(
        wire,
        json!({ "decision": "declined", "reason": "Not today" })
    );
    assert_eq!(
        ConfirmAskAnswer::abandoned(),
        ConfirmAskAnswer::declined(STOPPED)
    );
}

#[test]
fn typed_text_must_match_exactly() {
    assert!(typed_matches(None, None));
    assert!(typed_matches(Some("production"), Some("production")));
    assert!(!typed_matches(Some("production"), Some("Production")));
    assert!(!typed_matches(Some("production"), Some("production ")));
    assert!(!typed_matches(Some("production"), None));
}

fn with_choices(choices: Value) -> Result<ConfirmAskParams, ConfirmRefusal> {
    parse(json!({ "action": "Finish the worktree", "details": "d", "choices": choices }))
}

#[test]
fn choices_are_read_and_drawn_on_the_card() {
    let asked = PluginConfirmAsk {
        params: with_choices(json!([
            { "id": "push", "title": "  End and push to a branch ", "icon": "upload" },
            { "id": "merge", "title": "End and merge" },
            { "id": "discard", "title": "End and discard", "danger": true },
        ]))
        .unwrap_or_else(|e| panic!("{e}")),
        ..ask(json!({ "action": "a", "details": "d" }))
    };
    assert_eq!(
        asked.params.choice_ids().collect::<Vec<_>>(),
        ["push", "merge", "discard"]
    );
    let data = card_data(&asked);
    assert_eq!(data.choices.len(), 3);
    assert_eq!(data.choices[0].title, "End and push to a branch");
    let wire = serde_json::to_value(&data).unwrap_or_default();
    assert_eq!(
        wire["choices"],
        json!([
            { "id": "push", "title": "End and push to a branch", "icon": "upload" },
            { "id": "merge", "title": "End and merge" },
            { "id": "discard", "title": "End and discard", "danger": true },
        ])
    );
    // Without choices the card has none on the wire.
    let plain = card_data(&ask(json!({ "action": "a", "details": "d" })));
    let wire = serde_json::to_value(&plain).unwrap_or_default();
    assert!(wire.get("choices").is_none());
}

#[test]
fn bad_choices_are_refused_as_invalid() {
    let two = |a: Value| json!([a, { "id": "b", "title": "B" }]);
    let choice = |id: &str| json!({ "id": id, "title": "T" });
    let bad = [
        with_choices(json!([])),
        with_choices(json!([choice("a")])),
        with_choices(json!(["a", "b", "c", "d", "e"].map(choice))),
        with_choices(json!([choice("a"), choice("a")])),
        with_choices(two(choice("Push"))),
        with_choices(two(choice("-a"))),
        with_choices(two(choice("1a"))),
        with_choices(two(choice(&format!("a{}", "b".repeat(32))))),
        with_choices(two(json!({ "id": "a", "title": " " }))),
        with_choices(two(
            json!({ "id": "a", "title": "t".repeat(CHOICE_TITLE_MAX + 1) }),
        )),
        with_choices(two(json!({ "id": "a", "title": "two\nlines" }))),
        with_choices(two(
            json!({ "id": "a", "title": "T", "icon": "icons/a.svg" }),
        )),
        with_choices(two(json!({ "id": "a", "title": "T", "icon": "" }))),
        with_choices(two(json!({ "id": "a", "title": "T", "color": "red" }))),
        with_choices(json!("push")),
        parse(
            json!({ "action": "a", "details": "d", "typeToConfirm": "yes",
            "choices": [choice("a"), choice("b")] }),
        ),
    ];
    for (i, refused) in bad.into_iter().enumerate() {
        assert!(
            matches!(&refused, Err(e) if e.is_invalid()),
            "{i}: {refused:?}"
        );
    }
    let longest = format!("a{}", "b".repeat(CHOICE_ID_MAX - 1));
    assert!(with_choices(json!([choice(&longest), choice("b-2")])).is_ok());
}

#[test]
fn a_pick_reaches_the_plugin_with_the_dialogs_options() {
    let mut picked = ConfirmationOutcome::of(ConfirmDecision::Confirmed, None);
    picked.pick = Some("push".into());
    let options = serde_json::Map::from_iter([("remote".to_owned(), json!("origin"))]);
    let wire =
        serde_json::to_value(ConfirmAskAnswer::of(&picked, Some(options))).unwrap_or_default();
    assert_eq!(
        wire,
        json!({ "decision": "confirmed", "choice": "push", "options": { "remote": "origin" } })
    );
    let wire = serde_json::to_value(ConfirmAskAnswer::declined(CANCELLED)).unwrap_or_default();
    assert_eq!(
        wire,
        json!({ "decision": "declined", "reason": "cancelled" })
    );
}

fn plan() -> Value {
    json!({ "summary": "Merges.", "options": [] })
}

#[test]
fn plans_are_checked_like_an_end_plan_and_kept_on_the_card() {
    let choices = json!([{ "id": "merge", "title": "Merge" }, { "id": "keep", "title": "Keep" }]);
    let long = "x".repeat(5_000);
    let params = parse(json!({ "action": "a", "details": "d", "choices": choices,
        "plans": { "merge": { "summary": long, "warnings": ["w"] } } }))
    .unwrap();
    let plans = params.plans.as_ref().unwrap();
    assert_eq!(plans["merge"].summary.chars().count(), 4_000, "cut");
    let asked = PluginConfirmAsk {
        params,
        ..ask(json!({ "action": "a", "details": "d" }))
    };
    let data = card_data(&asked);
    assert_eq!(data.plans.as_ref().map(|p| p.len()), Some(1));
    let wire = serde_json::to_value(&data).unwrap_or_default();
    assert_eq!(wire["plans"]["merge"]["warnings"], json!(["w"]));
    assert!(
        serde_json::to_value(card_data(&ask(json!({ "action": "a", "details": "d" }))))
            .unwrap_or_default()
            .get("plans")
            .is_none()
    );
}

#[test]
fn plans_need_choices_and_name_only_them() {
    let ask = |extra: Value| {
        let mut p = json!({ "action": "a", "details": "d" });
        p.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        parse(p)
    };
    let choices = json!([{ "id": "merge", "title": "Merge" }, { "id": "keep", "title": "Keep" }]);
    for bad in [
        json!({ "plans": { "merge": plan() } }),
        json!({ "choices": choices, "plans": { "other": plan() } }),
        json!({ "choices": choices, "plans": { "merge": { "summary": 1 } } }),
        json!({ "choices": choices, "plans": { "merge": { "options": [] } } }),
    ] {
        assert!(
            matches!(ask(bad.clone()), Err(ConfirmRefusal::Invalid(_))),
            "{bad}"
        );
    }
    assert!(ask(json!({ "choices": choices, "plans": { "merge": plan() } })).is_ok());
}
