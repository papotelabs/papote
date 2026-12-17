//! The shape of the two calls, and what `papote.get_global_settings` answers.

use super::*;
use crate::choice::{ModelOption, ProviderKind};
use crate::experimental::ExperimentalFlags;
use crate::general::GeneralSettings;
use crate::provider_list::{ProviderState, ProviderStatus, ProvidersView};
use crate::tiers::{SavedTier, tiers_view};

/// `claude` (Haiku 4.5, Sonnet 5.5, Opus 4.6) and `other` (other-big).
pub(crate) fn options() -> Vec<ProviderOption> {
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
    vec![
        provider(
            "claude",
            "Claude",
            vec![
                model("claude-haiku-4-5", "Haiku 4.5"),
                model("claude-sonnet-5-5", "Sonnet 5.5"),
                model("claude-opus-4-6", "Opus 4.6"),
            ],
        ),
        provider("other", "Other", vec![model("other-big", "other-big")]),
    ]
}

/// Papote as installed over [`options`]: the default flags (updates alone on); `claude` the
/// automatic default, `other` available, `ollama` found but not supported; the person's
/// tier choices, `best` on `claude` is Sonnet 5.5 and `best` on `openai` (not offered) is
/// gpt-9; Settings › General at its defaults, nothing saved.
pub(crate) fn now() -> GlobalSettingsNow {
    let options = options();
    let row = |id: &str, label: &str, state, is_default| ProviderStatus {
        id: id.into(),
        label: label.into(),
        kind: ProviderKind::Api,
        state,
        detail: format!("{id} was looked for"),
        models: Vec::new(),
        detected_models: Vec::new(),
        is_default,
        default_reason: None,
        problem: None,
    };
    let saved = [
        SavedTier {
            provider: "claude".into(),
            tier: Tier::Best,
            model: "claude-sonnet-5-5".into(),
        },
        // A choice left on a provider not offered now: kept, not shown.
        SavedTier {
            provider: "openai".into(),
            tier: Tier::Best,
            model: "gpt-9".into(),
        },
    ];
    GlobalSettingsNow {
        flags: ExperimentalFlags::default(),
        providers: ProvidersView {
            providers: vec![
                row("claude", "Claude", ProviderState::Available, true),
                row("other", "Other", ProviderState::Available, false),
                row("ollama", "Ollama", ProviderState::NotSupportedYet, false),
            ],
            detected_at: None,
            forced_by: None,
            saved_default: None,
        },
        tiers: tiers_view(&options, &saved),
        saved_tiers: saved.to_vec(),
        general: GeneralSettings::default().view(Some("/home/me/Papote".into())),
        saved_title_model: None,
    }
}

#[test]
fn get_takes_no_parameters() {
    assert!(parse_get(&json!({})).is_ok());
    assert!(parse_get(&Value::Null).is_ok());
    assert!(parse_get(&json!({ "experimental": {} })).is_err());
}

#[test]
fn set_reads_each_section_and_tells_null_from_absent() {
    let c = parse_set(&json!({
        "experimental": { "mcpServers": true, "updates": false },
        "providers": {
            "default": null,
            "tiers": [ { "provider": " claude ", "tier": "best", "model": null },
                       { "provider": "claude", "tier": "fast", "model": "claude-haiku-4-5" } ]
        },
        "general": { "newWorkspacesFolder": null, "autoTitle": false,
            "autoTitleModel": "claude/claude-haiku-4-5" }
    }))
    .unwrap();
    assert_eq!(
        c.flags,
        [
            (ExperimentalFlag::Updates, false),
            (ExperimentalFlag::McpServers, true)
        ],
        "in the page's order"
    );
    assert_eq!(c.default_provider, Some(None), "null: automatic");
    assert_eq!(c.tiers.len(), 2);
    assert_eq!(c.tiers[0].provider, "claude");
    assert_eq!((c.tiers[0].tier, &c.tiers[0].model), (Tier::Best, &None));
    assert_eq!(c.new_workspaces_folder, Some(None));
    assert_eq!(c.auto_title, Some(false));
    assert_eq!(
        c.auto_title_model,
        Some(Some(AgentModel::Exact {
            provider: "claude".into(),
            model: "claude-haiku-4-5".into()
        }))
    );

    let c = parse_set(&json!({ "general": { "autoTitleModel": "balanced" } })).unwrap();
    assert_eq!(
        c.auto_title_model,
        Some(Some(AgentModel::Tier {
            tier: Tier::Balanced
        }))
    );
    assert_eq!(c.default_provider, None, "absent: kept");
    assert_eq!(c.new_workspaces_folder, None);
    let c = parse_set(&json!({ "general": { "autoTitleModel": null } })).unwrap();
    assert_eq!(c.auto_title_model, Some(None), "null: the default");
}

#[test]
fn set_refuses_a_call_that_names_nothing_or_is_misshapen() {
    for bad in [
        json!({}),
        json!({ "experimental": {} }),
        json!({ "providers": {} }),
        json!({ "general": {} }),
        json!({ "appearance": { "theme": "dark" } }),
        json!({ "experimental": { "mcpServers": "on" } }),
        json!({ "providers": { "default": "  " } }),
        json!({ "providers": { "tiers": [ { "provider": "claude", "tier": "best" } ] } }),
        json!({ "providers": { "tiers": [ { "provider": "", "tier": "best", "model": null } ] } }),
        json!({ "providers": { "tiers": [
            { "provider": "claude", "tier": "best", "model": null },
            { "provider": "claude", "tier": "best", "model": "claude-opus-4-6" } ] } }),
        json!({ "general": { "autoTitle": null } }),
        json!({ "general": { "autoTitleModel": "haiku" } }),
        json!({ "general": { "logMaxLines": 100 } }),
    ] {
        let err = parse_set(&bad).unwrap_err();
        assert!(err.starts_with("invalid params: "), "{bad}: {err}");
    }
}

#[test]
fn an_unknown_feature_or_tier_is_refused_with_the_valid_ones() {
    assert_eq!(
        parse_set(&json!({ "experimental": { "teleport": true } })).unwrap_err(),
        "unknown experimental feature \"teleport\"; the features: remoteMarketplace, updates, \
         experimentalPlugins, mcpServers"
    );
    let tiers = json!({ "providers": { "tiers": [
        { "provider": "claude", "tier": "smartest", "model": null } ] } });
    assert_eq!(
        parse_set(&tiers).unwrap_err(),
        "unknown tier \"smartest\"; the tiers: fast, balanced, best"
    );
}

#[test]
fn the_schemas_name_what_the_parser_reads() {
    let schema = set_global_settings_schema();
    let names = |v: &Value| -> Vec<String> {
        let mut names: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        names.sort_unstable();
        names
    };
    let properties = &schema["properties"];
    assert_eq!(names(properties), ["experimental", "general", "providers"]);
    assert_eq!(schema["additionalProperties"], false);
    for flag in ExperimentalFlag::ALL {
        let property = &properties["experimental"]["properties"][flag.as_str()];
        assert_eq!(property["type"], "boolean", "{flag:?}");
        let input = json!({ "experimental": { (flag.as_str()): true } });
        assert_eq!(parse_set(&input).unwrap().flags, [(flag, true)]);
    }
    assert_eq!(
        names(&properties["providers"]["properties"]),
        ["default", "tiers"]
    );
    let tier = &properties["providers"]["properties"]["tiers"]["items"];
    assert_eq!(tier["required"], json!(["provider", "tier", "model"]));
    assert_eq!(
        tier["properties"]["tier"]["enum"],
        json!(["fast", "balanced", "best"])
    );
    assert_eq!(
        names(&properties["general"]["properties"]),
        ["autoTitle", "autoTitleModel", "newWorkspacesFolder"]
    );
    for text in [
        GET_GLOBAL_SETTINGS_DESCRIPTION,
        SET_GLOBAL_SETTINGS_DESCRIPTION,
    ] {
        assert!(text.contains("papote__"), "tools are named as on the wire");
    }
    assert!(SET_GLOBAL_SETTINGS_DESCRIPTION.contains("only when the person asked"));
    // What the window or the app keeps is said not to be here.
    assert!(GET_GLOBAL_SETTINGS_DESCRIPTION.contains("neither read nor changed here"));
    for area in [Area::Experimental, Area::Providers, Area::General] {
        assert!(crate::permission_items::Act::parse(&area.act()).is_ok());
    }
    assert_eq!(Area::Providers.act(), "settings.change:providers");
}

#[test]
fn the_list_shows_each_area_as_its_settings_page_does() {
    let out: Value = serde_json::from_str(&listed(&now(), &options())).unwrap();

    assert_eq!(
        out["experimental"],
        json!({ "remoteMarketplace": false, "updates": true, "experimentalPlugins": false,
            "mcpServers": false })
    );

    let providers = &out["providers"];
    assert_eq!(providers["default"], "claude");
    assert_eq!(providers["savedDefault"], Value::Null, "automatic");
    assert!(providers.get("forcedBy").is_none());
    let claude = &providers["list"][0];
    assert_eq!(claude["id"], "claude");
    assert_eq!(claude["state"], "available");
    assert_eq!(
        claude["models"][1],
        json!({ "id": "claude-sonnet-5-5", "label": "Sonnet 5.5" }),
        "\"Sonnet\" resolves to its id"
    );
    assert_eq!(
        claude["tiers"]["fast"],
        json!({ "model": "claude-haiku-4-5", "from": "default" })
    );
    assert_eq!(
        claude["tiers"]["best"],
        json!({ "model": "claude-sonnet-5-5", "from": "own" })
    );
    assert_eq!(
        providers["list"][1]["tiers"]["balanced"],
        json!({ "model": null, "from": "unmapped" })
    );
    let ollama = &providers["list"][2];
    assert_eq!(ollama["state"], "not-supported-yet");
    assert_eq!(ollama["models"], json!([]));
    assert!(ollama.get("tiers").is_none(), "not offered: no tiers");

    assert_eq!(
        out["general"],
        json!({ "newWorkspacesFolder": null, "defaultNewWorkspacesFolder": "/home/me/Papote",
            "autoTitle": true, "autoTitleModel": "fast" })
    );
}

#[test]
fn the_list_says_what_forces_the_default_and_a_choice_no_longer_offered() {
    let mut now = now();
    now.providers.forced_by = Some(crate::provider_list::ForcedBy::PapoteProvider);
    now.providers.saved_default = Some("other".into());
    let gone = [SavedTier {
        provider: "claude".into(),
        tier: Tier::Best,
        model: "claude-opus-3".into(),
    }];
    now.tiers = tiers_view(&options(), &gone);
    let out: Value = serde_json::from_str(&listed(&now, &options())).unwrap();
    assert_eq!(out["providers"]["forcedBy"], "PAPOTE_PROVIDER");
    assert_eq!(out["providers"]["savedDefault"], "other");
    assert_eq!(
        out["providers"]["list"][0]["tiers"]["best"],
        json!({ "model": "claude-opus-4-6", "from": "default",
            "savedUnavailable": "claude-opus-3" })
    );
}

#[test]
fn a_provider_the_engine_offers_without_a_row_of_the_page_is_listed_after_the_rows() {
    let mut offered = options();
    offered.push(ProviderOption {
        id: "lab".into(),
        label: "Lab".into(),
        kind: ProviderKind::Api,
        reason: None,
        default_model: "lab-1".into(),
        models: vec![ModelOption {
            id: "lab-1".into(),
            label: "Lab One".into(),
            takes_effort: false,
            takes_images: false,
            default_effort: None,
        }],
        tier_defaults: Default::default(),
    });
    let mut now = now();
    now.tiers = tiers_view(&offered, &[]);
    let out: Value = serde_json::from_str(&listed(&now, &offered)).unwrap();
    let list = out["providers"]["list"].as_array().unwrap();
    assert_eq!(list.len(), 4, "the three rows, then it");
    assert_eq!(list[3]["id"], "lab");
    assert_eq!(list[3]["state"], "available");
    assert_eq!(
        list[3]["models"],
        json!([{ "id": "lab-1", "label": "Lab One" }])
    );
    assert_eq!(
        list[3]["tiers"]["fast"],
        json!({ "model": null, "from": "unmapped" })
    );
}
