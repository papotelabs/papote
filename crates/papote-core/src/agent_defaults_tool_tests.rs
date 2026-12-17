//! The shape of the two calls, and what `papote.get_agent_defaults` answers.

use super::*;
use crate::agent_default::ResolvedChoice;
use crate::choice::{AgentOption, ModelOption, ProviderKind};

/// `claude` (Sonnet 5.5, Fable 5.2) and `other` (other-big), the agents `assistant` and
/// `rust.writer`.
pub(crate) fn options() -> ChoiceOptions {
    let model = |id: &str, label: &str| ModelOption {
        id: id.into(),
        label: label.into(),
        takes_effort: true,
        takes_images: false,
        default_effort: None,
    };
    let provider = |id: &str, label: &str, models: Vec<ModelOption>| ProviderOption {
        id: id.into(),
        label: label.into(),
        kind: ProviderKind::Api,
        reason: None,
        default_model: models[0].id.clone(),
        models,
        tier_defaults: Default::default(),
    };
    let agent = |name: &str, label: &str| AgentOption {
        name: name.into(),
        label: label.into(),
    };
    ChoiceOptions {
        agents: vec![
            agent("assistant", "Assistant"),
            agent("rust.writer", "rust.writer"),
        ],
        providers: vec![
            provider(
                "claude",
                "Claude",
                vec![
                    model("claude-sonnet-5-5", "Sonnet 5.5"),
                    model("claude-fable-5-2", "Fable 5.2"),
                ],
            ),
            provider("other", "Other", vec![model("other-big", "other-big")]),
        ],
    }
}

pub(crate) fn default(v: Value) -> AgentDefault {
    serde_json::from_value(v).unwrap()
}

/// A row of Settings › Agents: `name` with its own `default`, running on `runs_on`.
pub(crate) fn row(
    name: &str,
    default: Option<AgentDefault>,
    runs_on: (&str, &str, Option<Effort>),
) -> AgentDefaultView {
    AgentDefaultView {
        name: name.into(),
        label: if name == "assistant" {
            "Assistant".into()
        } else {
            name.into()
        },
        default,
        resolved: ResolvedChoice {
            provider: runs_on.0.into(),
            model: runs_on.1.into(),
            effort: runs_on.2,
        },
        default_unavailable: false,
        tier: None,
        file_tier: None,
    }
}

#[test]
fn get_takes_no_parameters() {
    assert!(parse_get(&json!({})).is_ok());
    assert!(parse_get(&Value::Null).is_ok());
    assert!(parse_get(&json!({ "agent": "assistant" })).is_err());
}

#[test]
fn set_needs_an_agent_and_a_value_and_tells_null_from_absent() {
    let c = parse_set(&json!({ "agent": " rust.writer ", "model": "m", "effort": null })).unwrap();
    assert_eq!(c.agent, "rust.writer");
    assert_eq!(c.provider, None, "absent: kept");
    assert_eq!(c.model, Some(Some("m".into())));
    assert_eq!(c.effort, Some(None), "null: back to inherited");

    for bad in [
        json!({}),
        json!({ "agent": "assistant" }),
        json!({ "agent": "  ", "effort": "low" }),
        json!({ "agent": "assistant", "effort": "huge" }),
        json!({ "agent": "assistant", "model": "" }),
        json!({ "agent": "assistant", "provider": null, "model": "m" }),
        json!({ "agent": "assistant", "approvalMode": "never" }),
    ] {
        let err = parse_set(&bad).unwrap_err();
        assert!(err.starts_with("invalid params: "), "{bad}: {err}");
    }
}

#[test]
fn the_schemas_name_what_the_parser_reads() {
    let schema = set_agent_defaults_schema();
    assert_eq!(schema["required"], json!(["agent"]));
    let properties = schema["properties"].as_object().unwrap();
    let mut names: Vec<&str> = properties.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        ["agent", "approvalLevel", "effort", "model", "provider"]
    );
    for effort in EFFORTS {
        assert!(
            schema["properties"]["effort"]["enum"]
                .as_array()
                .unwrap()
                .contains(&effort.as_str().into()),
            "{effort:?}"
        );
        let input = json!({ "agent": "assistant", "effort": effort.as_str() });
        assert_eq!(parse_set(&input).unwrap().effort, Some(Some(effort)));
    }
    for text in [
        GET_AGENT_DEFAULTS_DESCRIPTION,
        SET_AGENT_DEFAULTS_DESCRIPTION,
    ] {
        assert!(text.contains("papote__"), "tools are named as on the wire");
    }
    assert!(SET_AGENT_DEFAULTS_DESCRIPTION.contains("only when the person asked"));
    assert!(crate::permission_items::Act::parse(CHANGE_ACT).is_ok());
}

/// Papote's four levels, as the engine lists them.
fn levels() -> Vec<(String, String)> {
    crate::permission_items::Preset::ALL
        .iter()
        .map(|p| (p.id().to_owned(), p.name().to_owned()))
        .collect()
}

#[test]
fn the_list_says_what_is_own_and_what_is_inherited_and_what_can_be_chosen() {
    let own = default(json!({
        "provider": "claude", "model": "claude-fable-5-2", "approvalMode": "ask-every"
    }));
    let rows = [
        row("assistant", None, ("claude", "claude-sonnet-5-5", None)),
        row(
            "rust.writer",
            Some(own),
            ("claude", "claude-fable-5-2", Some(Effort::High)),
        ),
    ];
    let general = default(json!({ "effort": "high", "approvalMode": "never" }));
    let out: Value =
        serde_json::from_str(&listed(&rows, Some(&general), &options(), &levels())).unwrap();

    let assistant = &out["agents"][0];
    assert_eq!(assistant["name"], "assistant");
    assert_eq!(assistant["label"], "Assistant");
    assert_eq!(
        assistant["provider"],
        json!({ "value": "claude", "from": "inherited" })
    );
    assert_eq!(
        assistant["effort"],
        json!({ "value": null, "from": "inherited" })
    );
    assert_eq!(
        assistant["approvalLevel"],
        json!({ "value": "never", "name": "Never ask", "from": "inherited" }),
        "the general default's"
    );
    let writer = &out["agents"][1];
    assert_eq!(
        writer["model"],
        json!({ "value": "claude-fable-5-2", "from": "own" })
    );
    assert_eq!(
        writer["effort"],
        json!({ "value": "high", "from": "inherited" })
    );
    assert_eq!(
        writer["approvalLevel"],
        json!({ "value": "ask-every", "name": "Ask every", "from": "own" })
    );
    assert!(writer.get("skippedOwn").is_none());

    assert_eq!(
        out["general"],
        json!({
            "effort": "high",
            "approvalLevel": { "value": "never", "name": "Never ask", "from": "own" }
        })
    );
    assert_eq!(out["efforts"], json!(["low", "medium", "high", "max"]));
    assert_eq!(
        out["levels"][3],
        json!({ "id": "never", "name": "Never ask" })
    );
    assert_eq!(out["providers"][0]["id"], "claude");
    assert_eq!(out["providers"][0]["defaultModel"], "claude-sonnet-5-5");
    assert_eq!(
        out["providers"][0]["models"][1],
        json!({ "id": "claude-fable-5-2", "label": "Fable 5.2", "takesEffort": true }),
        "\"Fable\" resolves to its id"
    );
    assert_eq!(out["providers"][1]["models"][0]["id"], "other-big");
}

#[test]
fn a_default_gone_stale_is_listed_as_skipped_and_its_values_as_inherited() {
    let gone = default(json!({ "provider": "openai", "model": "gpt-9", "effort": "low" }));
    let mut stale = row(
        "assistant",
        Some(gone.clone()),
        ("claude", "claude-sonnet-5-5", None),
    );
    stale.default_unavailable = true;
    let out: Value =
        serde_json::from_str(&listed(&[stale], Some(&gone), &options(), &levels())).unwrap();
    let assistant = &out["agents"][0];
    for field in ["provider", "model", "effort"] {
        assert_eq!(assistant[field]["from"], "inherited", "{field}");
    }
    assert_eq!(assistant["skippedOwn"]["provider"], "openai");
    assert_eq!(assistant["skippedOwn"]["model"], "gpt-9");
    assert_eq!(out["general"]["skipped"], true);

    let none: Value = serde_json::from_str(&listed(&[], None, &options(), &levels())).unwrap();
    assert_eq!(
        none["general"],
        json!({
            "approvalLevel": {
                "value": "important-only", "name": "Only most important", "from": "inherited"
            }
        })
    );
    assert_eq!(none["agents"], json!([]));
}

#[test]
fn set_takes_an_approval_level_alone_and_the_general_default_takes_only_that() {
    let c = parse_set(&json!({ "agent": "assistant", "approvalLevel": "never" })).unwrap();
    assert_eq!(c.approval_level, Some(Some(ApprovalMode::Never)));
    assert!(!c.is_general());
    let c = parse_set(&json!({ "agent": "*", "approvalLevel": null })).unwrap();
    assert!(c.is_general());
    assert_eq!(c.approval_level, Some(None), "null: back to inherited");

    for bad in [
        json!({ "agent": "*", "effort": "low" }),
        json!({ "agent": "*", "approvalLevel": "never", "provider": "claude" }),
        json!({ "agent": "assistant", "approvalLevel": "Never ask" }),
        json!({ "agent": "*" }),
    ] {
        let err = parse_set(&bad).unwrap_err();
        assert!(err.starts_with("invalid params: "), "{bad}: {err}");
    }
    let schema = set_agent_defaults_schema();
    assert!(schema["properties"]["approvalLevel"].is_object());
    assert!(SET_AGENT_DEFAULTS_DESCRIPTION.contains("`agent: \"*\"`"));
    assert!(GET_AGENT_DEFAULTS_DESCRIPTION.contains("approvalLevel"));
}
