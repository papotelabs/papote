use super::*;
use crate::choice::{ModelOption, ProviderKind};
use crate::provider_list::{KeyCheck, ProviderKeyStatus, ProviderProblem, ProviderState};
use serde_json::json;

fn row(id: &str, key: Option<KeyCheck>) -> ProviderStatus {
    ProviderStatus {
        id: id.to_owned(),
        label: id.to_uppercase(),
        kind: ProviderKind::Api,
        state: ProviderState::NotConfigured,
        detail: "OPENAI_API_KEY is not set and no key is saved".into(),
        models: vec![ModelOption {
            id: "gpt-5".into(),
            label: "GPT-5".into(),
            takes_effort: true,
            takes_images: true,
        }],
        detected_models: Vec::new(),
        is_default: false,
        default_reason: None,
        problem: Some(ProviderProblem::NoKey),
        key: key.map(|check| ProviderKeyStatus {
            variable: "OPENAI_API_KEY".into(),
            check,
        }),
    }
}

fn view(rows: Vec<ProviderStatus>) -> ProvidersView {
    ProvidersView {
        providers: rows,
        detected_at: None,
        forced_by: None,
        saved_default: None,
    }
}

#[test]
fn params_need_an_id_and_take_an_optional_boolean_refresh() {
    let parsed = ProvidersStatusParams::parse(&json!({ "id": "openai" }));
    assert_eq!(
        parsed,
        Ok(ProvidersStatusParams {
            id: "openai".into(),
            refresh: false
        })
    );
    let parsed = ProvidersStatusParams::parse(&json!({ "id": "ollama", "refresh": true, "x": 1 }));
    assert_eq!(
        parsed,
        Ok(ProvidersStatusParams {
            id: "ollama".into(),
            refresh: true
        })
    );
    for bad in [
        Value::Null,
        json!([]),
        json!({}),
        json!({ "id": "" }),
        json!({ "id": 3 }),
        json!({ "id": "openai", "refresh": "yes" }),
    ] {
        let err = ProvidersStatusParams::parse(&bad);
        assert!(
            matches!(&err, Err(m) if m.starts_with(PROVIDERS_STATUS)),
            "{bad}: {err:?}"
        );
    }
}

#[test]
fn the_answer_is_the_row_of_that_id_only_or_null() {
    let rows = vec![
        row("claude-code", None),
        row("openai", Some(KeyCheck::NONE)),
    ];
    let answer = ProvidersStatusAnswer::of(view(rows.clone()), "openai");
    assert_eq!(answer.provider.as_ref(), Some(&rows[1]));
    let text = serde_json::to_value(&answer).unwrap_or_default();
    assert_eq!(text["provider"]["id"], "openai");
    assert_eq!(text["provider"]["problem"], "no-key");
    assert_eq!(text.as_object().map(|o| o.len()), Some(1), "{text}");
    let none = ProvidersStatusAnswer::of(view(rows), "mistral");
    assert_eq!(
        serde_json::to_value(&none).unwrap_or_default(),
        json!({ "provider": null })
    );
}

#[test]
fn a_rows_key_says_where_it_comes_from_never_a_value() {
    // A field added to the key's shape must be looked at here: it reaches every plugin.
    for check in [
        KeyCheck::NONE,
        KeyCheck::VARIABLE,
        KeyCheck::SAVED,
        KeyCheck::LOCKED,
    ] {
        let answer = ProvidersStatusAnswer::of(view(vec![row("openai", Some(check))]), "openai");
        let text = serde_json::to_value(&answer).unwrap_or_default();
        let key = text["provider"]["key"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        let mut fields: Vec<&str> = key.keys().map(String::as_str).collect();
        fields.sort_unstable();
        assert_eq!(fields, ["saved", "variable", "variableSet"], "{text}");
        assert!(key["variableSet"].is_boolean(), "{text}");
        assert!(
            key["saved"].is_boolean() || key["saved"].is_null(),
            "{text}"
        );
    }
}

#[test]
fn without_a_server_every_status_is_refused() {
    let refused = crate::fakes::block_on(NoProvidersStatus.list(true));
    assert!(matches!(refused, Err(ProvidersStatusUnavailable(m)) if m.contains("providers")));
}
