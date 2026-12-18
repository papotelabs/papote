//! The rules of a PAME change, over options written out by hand.

use super::*;
use serde_json::json;

fn model(id: &str, takes_effort: bool) -> ModelOption {
    ModelOption::unnamed(id, takes_effort)
}

fn options() -> ChoiceOptions {
    ChoiceOptions {
        agents: vec![AgentOption {
            name: ASSISTANT.into(),
            label: "Assistant".into(),
        }],
        providers: vec![
            ProviderOption {
                id: "anthropic".into(),
                label: "Anthropic".into(),
                kind: ProviderKind::Api,
                reason: None,
                default_model: "sonnet".into(),
                models: vec![model("sonnet", true), model("opus", true)],
                tier_defaults: Default::default(),
            },
            ProviderOption {
                id: "demo".into(),
                label: "Demo".into(),
                kind: ProviderKind::Api,
                reason: None,
                default_model: "demo".into(),
                models: vec![model("demo", false)],
                tier_defaults: Default::default(),
            },
        ],
    }
}

fn current() -> Choice {
    options().default_choice().unwrap()
}

#[test]
fn a_new_conversation_gets_the_assistant_and_the_default_provider() {
    assert_eq!(
        current(),
        Choice {
            agent: "assistant".into(),
            provider: "anthropic".into(),
            model: "sonnet".into(),
            effort: None,
            approval_mode: ApprovalMode::ImportantOnly,
            model_chosen: false,
            effort_chosen: false,
        }
    );
    let none = ChoiceOptions {
        agents: vec![],
        providers: vec![],
    };
    assert_eq!(none.default_choice(), None);
}

#[test]
fn any_subset_changes_and_the_rest_is_kept() {
    let o = options();
    let next = o
        .apply(
            &current(),
            &ChoicePatch {
                model: Some("opus".into()),
                effort: Some(Some(Effort::High)),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        (next.model.as_str(), next.effort),
        ("opus", Some(Effort::High))
    );
    assert_eq!(next.provider, "anthropic");
    let back = o
        .apply(
            &next,
            &ChoicePatch {
                effort: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!((back.model.as_str(), back.effort), ("opus", None));
    assert_eq!(o.apply(&back, &ChoicePatch::default()).unwrap(), back);
}

#[test]
fn a_new_provider_alone_takes_its_default_model_and_keeps_the_effort() {
    let mut c = current();
    c.effort = Some(Effort::Low);
    let next = options()
        .apply(
            &c,
            &ChoicePatch {
                provider: Some("demo".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        (next.provider.as_str(), next.model.as_str()),
        ("demo", "demo")
    );
    assert_eq!(next.effort, Some(Effort::Low), "kept, ignored by the model");
    assert!(!options().takes_effort("demo", "demo"));
    assert!(options().takes_effort("anthropic", "opus"));
}

#[test]
fn unknown_values_are_refused_with_what_is_available() {
    let o = options();
    let err = |patch: ChoicePatch| o.apply(&current(), &patch).unwrap_err().to_string();
    assert_eq!(
        err(ChoicePatch {
            provider: Some("openai".into()),
            ..Default::default()
        }),
        "provider \"openai\" is not configured; configured: anthropic, demo"
    );
    assert_eq!(
        err(ChoicePatch {
            provider: Some("demo".into()),
            model: Some("opus".into()),
            ..Default::default()
        }),
        "provider \"demo\" has no model \"opus\"; its models: demo"
    );
    assert_eq!(
        err(ChoicePatch {
            agent: Some("git.engineer".into()),
            ..Default::default()
        }),
        "unknown agent \"git.engineer\"; available: assistant"
    );
}

#[test]
fn the_patch_tells_null_effort_from_absent_and_refuses_unknown_fields() {
    let parse = |v| serde_json::from_value::<ChoicePatch>(v);
    assert_eq!(parse(json!({})).unwrap().effort, None);
    assert_eq!(parse(json!({ "effort": null })).unwrap().effort, Some(None));
    assert_eq!(
        parse(json!({ "effort": "max" })).unwrap().effort,
        Some(Some(Effort::Max))
    );
    assert!(parse(json!({ "effort": "xhigh" })).is_err());
    assert!(parse(json!({ "tier": "fast" })).is_err());
}
