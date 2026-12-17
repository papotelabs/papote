use super::*;
use crate::agent_file::Tier;
use crate::choice::{ModelOption, ProviderKind};
use crate::provider::ModelPrice;
use serde_json::json;
use std::collections::BTreeMap;

fn model(id: &str, label: &str) -> ModelOption {
    ModelOption {
        id: id.into(),
        label: label.into(),
        takes_effort: false,
        takes_images: false,
    }
}

fn row(state: ProviderState, problem: Option<ProviderProblem>) -> ProviderStatus {
    ProviderStatus {
        id: "mistral".into(),
        label: "Mistral".into(),
        kind: ProviderKind::Api,
        state,
        detail: "MISTRAL_API_KEY is set; 2 models listed".into(),
        models: Vec::new(),
        detected_models: Vec::new(),
        is_default: false,
        default_reason: None,
        problem,
    }
}

fn option(models: Vec<ModelOption>) -> ProviderOption {
    ProviderOption {
        id: "mistral".into(),
        label: "Mistral".into(),
        kind: ProviderKind::Api,
        reason: None,
        default_model: "mistral-medium-latest".into(),
        models,
        tier_defaults: BTreeMap::from([
            (Tier::Fast, "mistral-small-latest".to_owned()),
            (Tier::Best, "mistral-large-latest".to_owned()),
        ]),
    }
}

fn prices() -> PriceTable {
    let p = |input, output| ModelPrice {
        input,
        output,
        cache_read: input,
        cache_write: input,
    };
    PriceTable {
        models: vec![("mistral-large-latest".into(), p(2.0, 6.0))],
        fallback: p(9.0, 9.0),
    }
}

#[test]
fn the_answer_says_the_row_the_key_place_the_models_and_the_tiers() -> Result<(), String> {
    let listed = vec![
        model("mistral-large-latest", "Mistral Large"),
        model("mistral-small-latest", "Mistral Small"),
    ];
    let check = KeyedCheck {
        key: KeyFound::Env,
        listed: Some(listed.clone()),
        list_failed: None,
        key_refused: false,
    };
    let row = row(ProviderState::Available, None);
    let option = option(listed);
    let saved = [SavedTier {
        provider: "mistral".into(),
        tier: Tier::Fast,
        model: "mistral-large-latest".into(),
    }];
    let status = provider_status(&StatusParts {
        row: &row,
        check: &check,
        option: &option,
        saved: &saved,
        prices: &prices(),
        variable: "MISTRAL_API_KEY",
        secret: "apiKey",
        detected_at: Some(Timestamp(42)),
    });
    let wire = serde_json::to_value(&status).map_err(|e| e.to_string())?;
    assert_eq!(wire["provider"], "mistral");
    assert_eq!(wire["state"], "available");
    assert_eq!(wire["problem"], Value::Null);
    assert_eq!(
        wire["key"],
        json!({ "found": "env", "variable": "MISTRAL_API_KEY", "secret": "apiKey" })
    );
    assert_eq!(wire["modelsFrom"], "api");
    // A price only where the table names the model: the fallback is a cap, not a price.
    assert_eq!(
        wire["models"],
        json!([
            { "id": "mistral-large-latest", "label": "Mistral Large",
              "price": { "input": 2.0, "output": 6.0 } },
            { "id": "mistral-small-latest", "label": "Mistral Small", "price": null },
        ])
    );
    let tiers: Vec<(&str, Option<&str>)> = wire["tiers"]
        .as_array()
        .ok_or("no tiers")?
        .iter()
        .map(|t| (t["tier"].as_str().unwrap_or(""), t["model"].as_str()))
        .collect();
    // The person's choice first, then the provider's defaults; `balanced` unmapped here.
    assert_eq!(
        tiers,
        [
            ("fast", Some("mistral-large-latest")),
            ("balanced", None),
            ("best", Some("mistral-large-latest")),
        ]
    );
    assert_eq!(wire["detectedAt"], 42);
    Ok(())
}

#[test]
fn with_no_key_or_a_refused_one_the_built_in_list_is_said_with_the_problem() -> Result<(), String> {
    for found in [KeyFound::None, KeyFound::Locked, KeyFound::Secret] {
        let refused = found == KeyFound::Secret;
        let check = KeyedCheck {
            key: found,
            listed: None,
            list_failed: refused.then(|| "authentication failed: Unauthorized".to_owned()),
            key_refused: refused,
        };
        let problem = if refused {
            ProviderProblem::BadKey
        } else {
            ProviderProblem::NoKey
        };
        let row = row(ProviderState::NotConfigured, Some(problem));
        let option = option(vec![model("mistral-large-latest", "Mistral Large")]);
        let status = provider_status(&StatusParts {
            row: &row,
            check: &check,
            option: &option,
            saved: &[],
            prices: &prices(),
            variable: "MISTRAL_API_KEY",
            secret: "apiKey",
            detected_at: None,
        });
        assert_eq!(status.models_from, ModelsFrom::BuiltIn);
        assert_eq!(status.key.found, found);
        let wire = serde_json::to_value(&status).map_err(|e| e.to_string())?;
        let said = if refused { "bad-key" } else { "no-key" };
        assert_eq!(wire["problem"], said);
        assert_eq!(wire["modelsFrom"], "built-in");
        assert_eq!(wire["listFailed"], json!(check.list_failed));
    }
    let locked = serde_json::to_value(KeyFound::Locked).map_err(|e| e.to_string())?;
    assert_eq!(locked, "locked");
    Ok(())
}

#[test]
fn a_plugin_reads_its_own_provider_only() {
    assert_eq!(own_provider("mistral", None), Ok("mistral".into()));
    assert_eq!(
        own_provider("mistral", Some("mistral")),
        Ok("mistral".into())
    );
    for other in ["mammouth", "claude-code", "anthropic", "", "Mistral"] {
        let refused = own_provider("mistral", Some(other));
        assert!(
            matches!(&refused, Err(m) if m.contains("reads only")),
            "{other}: {refused:?}"
        );
    }
}

#[test]
fn params_are_an_object_of_an_optional_provider_and_refresh() {
    assert_eq!(params(&Value::Null), Ok((None, false)));
    assert_eq!(params(&json!({})), Ok((None, false)));
    assert_eq!(
        params(&json!({ "provider": "mistral", "refresh": true, "other": 1 })),
        Ok((Some("mistral".into()), true))
    );
    for bad in [
        json!([]),
        json!("mistral"),
        json!({ "provider": 3 }),
        json!({ "refresh": "yes" }),
    ] {
        assert!(params(&bad).is_err(), "{bad}");
    }
}
