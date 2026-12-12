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
    let confirmed = ConfirmationOutcome {
        decision: ConfirmDecision::Confirmed,
        reason: None,
    };
    let wire = serde_json::to_value(ConfirmAskAnswer::of(&confirmed)).unwrap_or_default();
    assert_eq!(wire, json!({ "decision": "confirmed" }));
    let declined = ConfirmationOutcome {
        decision: ConfirmDecision::Declined,
        reason: Some("Not today".into()),
    };
    let wire = serde_json::to_value(ConfirmAskAnswer::of(&declined)).unwrap_or_default();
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
