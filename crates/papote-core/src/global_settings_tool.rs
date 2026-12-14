//! `papote.get_global_settings` and `papote.set_global_settings`: an agent reads and changes
//! Papote's own settings, those of this computer that belong to no workspace. One pair of
//! tools, three sections, each an area the approval level judges apart ([`Area`]):
//! `experimental` (Settings › Experimental: the features behind a switch), `providers`
//! (Settings › Providers & models: the default provider and the model each tier maps to) and
//! `general` (Settings › General: where new workspaces go and the auto title).
//!
//! Not offered: Appearance, Notifications and the logs' caps live in the window's own storage,
//! and how Papote updates itself is kept by the app, not the server; the core reaches neither.
//! Nor Detect, which runs programs.
//!
//! `set_global_settings` is judged by the approval level as one act per area it changes
//! (`settings.change:experimental`, medium as every `settings.change`): refused when one is
//! denied, held on the confirmation gate (a `confirmation` card, `source: "gate"`) when one
//! asks, applied at once when all are allowed. A change is planned
//! ([`crate::global_settings_plan`]) before anything is shown, with the checks of the Settings
//! pages, so the person is never asked to confirm one that would be refused.

use crate::agent_file::{AgentModel, Tier};
use crate::choice::ProviderOption;
use crate::experimental::ExperimentalFlag;
use crate::global_settings::GlobalSettingsNow;
use crate::provider_list::ProviderState;
use crate::tiers::TierRow;
use serde::Deserialize;
use serde_json::{Map, Value, json};

/// Dotted name of the read tool.
pub const GET_GLOBAL_SETTINGS: &str = "papote.get_global_settings";
/// Dotted name of the change tool.
pub const SET_GLOBAL_SETTINGS: &str = "papote.set_global_settings";

/// Description of `papote.get_global_settings`.
pub const GET_GLOBAL_SETTINGS_DESCRIPTION: &str = "Papote's own settings, the same in every \
workspace of this computer. `experimental` (Settings › Experimental): each experimental feature, \
on or off. `providers` (Settings › Providers & models): `default`, the provider new \
conversations start on; `savedDefault`, the person's choice (null: automatic); `forcedBy` when \
an environment variable or a flag sets it; `list`, each provider with its state, its `models` \
(id and label) and its `tiers`, the model each tier maps to there, `own` (the person's choice), \
`default` (Papote's) or `unmapped`. `general` (Settings › General): where new workspaces go \
and the auto title. Appearance, notifications, the logs' caps and Papote's own update settings \
are kept by the window or the app: neither read nor changed here. Call it before \
papote__set_global_settings, to find the id of a provider or of a model the person names by \
its label.";

/// Description of `papote.set_global_settings`.
pub const SET_GLOBAL_SETTINGS_DESCRIPTION: &str = "Changes Papote's own settings, for every \
workspace of this computer; absent fields keep their value. `experimental`: the features to \
turn on (true) or off (false). `providers`: `default`, the provider new conversations start on \
(null: automatic), and `tiers`, each mapping a tier to a model of a provider (null: Papote's \
default). `general`: `newWorkspacesFolder` (null: the default folder), `autoTitle` and \
`autoTitleModel` (a tier, or `provider/model`; null: the fast tier). Ids are as \
papote__get_global_settings lists them. The model one agent starts on is that agent's default \
in a workspace, not set here. New conversations start with the change; those already started \
keep what they run on. The person confirms the change on a card unless the conversation's \
approval level lets it through; a decline is an error with their reason. Change a setting only \
when the person asked for it.";

/// A section of the two tools: what the approval level judges a change by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Area {
    /// Settings › Experimental.
    Experimental,
    /// Settings › Providers & models.
    Providers,
    /// Settings › General.
    General,
}

impl Area {
    /// The section's name in the tools (`providers`).
    pub fn as_str(self) -> &'static str {
        match self {
            Area::Experimental => "experimental",
            Area::Providers => "providers",
            Area::General => "general",
        }
    }

    /// The act the approval level judges a change of this area by
    /// (`settings.change:providers`).
    pub fn act(self) -> String {
        format!("settings.change:{}", self.as_str())
    }
}

/// The `inputSchema` of `papote.get_global_settings`: no parameters.
pub fn get_global_settings_schema() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

/// The `inputSchema` of `papote.set_global_settings`.
pub fn set_global_settings_schema() -> Value {
    let flags: Map<String, Value> = ExperimentalFlag::ALL
        .iter()
        .map(|f| (f.as_str().to_owned(), json!({ "type": "boolean" })))
        .collect();
    let tiers: Vec<&str> = Tier::ALL.iter().map(|t| t.as_str()).collect();
    json!({
        "type": "object",
        "properties": {
            "experimental": {
                "type": "object",
                "description": "Experimental features: true turns one on, false off.",
                "properties": flags,
                "additionalProperties": false
            },
            "providers": {
                "type": "object",
                "properties": {
                    "default": {
                        "type": ["string", "null"],
                        "description": "The id of the provider new conversations start on; null: automatic."
                    },
                    "tiers": {
                        "type": "array",
                        "minItems": 1,
                        "items": {
                            "type": "object",
                            "properties": {
                                "provider": { "type": "string", "minLength": 1 },
                                "tier": { "type": "string", "enum": tiers },
                                "model": {
                                    "type": ["string", "null"],
                                    "description": "The id of a model of that provider; null: Papote's default."
                                }
                            },
                            "required": ["provider", "tier", "model"],
                            "additionalProperties": false
                        }
                    }
                },
                "additionalProperties": false
            },
            "general": {
                "type": "object",
                "properties": {
                    "newWorkspacesFolder": {
                        "type": ["string", "null"],
                        "description": "The absolute folder new workspaces are made in; null: the default."
                    },
                    "autoTitle": {
                        "type": "boolean",
                        "description": "Whether a model titles a new conversation."
                    },
                    "autoTitleModel": {
                        "type": ["string", "null"],
                        "description": "The model that writes titles: a tier (fast, balanced, best) or provider/model; null: the fast tier."
                    }
                },
                "additionalProperties": false
            }
        },
        "additionalProperties": false
    })
}

/// One tier of one provider to map: `model`, or `None` for Papote's default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TierChange {
    /// The provider's id.
    pub provider: String,
    /// The tier.
    pub tier: Tier,
    /// The model's id; `None`: the person's choice removed.
    pub model: Option<String>,
}

/// A `papote.set_global_settings` call, checked for its shape and for the names that never
/// change (the features, the tiers). For a value that can go back to its default: `None`
/// keeps it, `Some(None)` puts the default back, `Some(Some(v))` sets it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlobalChange {
    /// The features to switch, in the order Settings lists them.
    pub flags: Vec<(ExperimentalFlag, bool)>,
    /// The default provider's id.
    pub default_provider: Option<Option<String>>,
    /// The tiers to map, as given.
    pub tiers: Vec<TierChange>,
    /// "New workspaces go in".
    pub new_workspaces_folder: Option<Option<String>>,
    /// Whether a model titles a new conversation.
    pub auto_title: Option<bool>,
    /// The model that writes titles.
    pub auto_title_model: Option<Option<AgentModel>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetInput {
    experimental: Option<Map<String, Value>>,
    providers: Option<ProvidersInput>,
    general: Option<GeneralInput>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProvidersInput {
    #[serde(
        default,
        rename = "default",
        deserialize_with = "crate::present::deserialize"
    )]
    default_provider: Option<Option<String>>,
    #[serde(default)]
    tiers: Vec<TierInput>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TierInput {
    provider: String,
    tier: String,
    // Required: a tier named without a model says nothing.
    #[serde(deserialize_with = "crate::present::deserialize")]
    model: Option<Option<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GeneralInput {
    #[serde(default, deserialize_with = "crate::present::deserialize")]
    new_workspaces_folder: Option<Option<String>>,
    auto_title: Option<bool>,
    #[serde(default, deserialize_with = "crate::present::deserialize")]
    auto_title_model: Option<Option<String>>,
}

/// Checks a `papote.get_global_settings` call: it takes no parameters.
pub fn parse_get(input: &Value) -> Result<(), String> {
    crate::housekeeping::no_params(input, GET_GLOBAL_SETTINGS)
}

/// Checks the shape of a `papote.set_global_settings` call: at least one setting, features and
/// tiers that exist (an unknown one is refused with the valid ones). Whether the providers and
/// the models exist is [`crate::global_settings_plan::plan`]'s to say.
pub fn parse_set(input: &Value) -> Result<GlobalChange, String> {
    let input: SetInput =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let mut change = GlobalChange {
        flags: flags(input.experimental.unwrap_or_default())?,
        ..Default::default()
    };
    if let Some(providers) = input.providers {
        if matches!(&providers.default_provider, Some(Some(id)) if id.trim().is_empty()) {
            return Err("invalid params: providers.default is an id, or null for automatic".into());
        }
        change.default_provider = providers
            .default_provider
            .map(|id| id.map(|id| id.trim().to_owned()));
        for tier in providers.tiers {
            let tier = tier_change(tier)?;
            let same = |t: &TierChange| t.provider == tier.provider && t.tier == tier.tier;
            if change.tiers.iter().any(same) {
                return Err(format!(
                    "invalid params: providers.tiers names the tier {} of {} twice",
                    tier.tier.as_str(),
                    tier.provider
                ));
            }
            change.tiers.push(tier);
        }
    }
    if let Some(general) = input.general {
        change.new_workspaces_folder = general.new_workspaces_folder;
        change.auto_title = general.auto_title;
        change.auto_title_model = match general.auto_title_model {
            Some(Some(text)) => Some(Some(title_model(&text)?)),
            Some(None) => Some(None),
            None => None,
        };
    }
    if change == GlobalChange::default() {
        return Err("invalid params: name at least one setting to change".into());
    }
    Ok(change)
}

/// The features of a call's `experimental`, in the order Settings lists them.
fn flags(named: Map<String, Value>) -> Result<Vec<(ExperimentalFlag, bool)>, String> {
    let mut out = Vec::new();
    for (name, value) in &named {
        let flag = ExperimentalFlag::parse(name).ok_or_else(|| {
            let all: Vec<&str> = ExperimentalFlag::ALL.iter().map(|f| f.as_str()).collect();
            format!(
                "unknown experimental feature {name:?}; the features: {}",
                all.join(", ")
            )
        })?;
        let Some(enabled) = value.as_bool() else {
            return Err(format!(
                "invalid params: experimental.{name} is true (on) or false (off)"
            ));
        };
        out.push((flag, enabled));
    }
    out.sort_by_key(|(flag, _)| ExperimentalFlag::ALL.iter().position(|f| f == flag));
    Ok(out)
}

fn tier_change(input: TierInput) -> Result<TierChange, String> {
    let tier = Tier::parse(input.tier.trim()).ok_or_else(|| {
        format!(
            "unknown tier {:?}; the tiers: {}",
            input.tier,
            tier_names().join(", ")
        )
    })?;
    let provider = input.provider.trim().to_owned();
    let model = input.model.flatten().map(|m| m.trim().to_owned());
    if provider.is_empty() || model.as_deref() == Some("") {
        return Err(
            "invalid params: a tier's provider and model are ids; a model of null is Papote's \
             default"
                .into(),
        );
    }
    Ok(TierChange {
        provider,
        tier,
        model,
    })
}

fn tier_names() -> Vec<&'static str> {
    Tier::ALL.iter().map(|t| t.as_str()).collect()
}

/// The model `text` names: a tier, or an exact `provider/model`.
fn title_model(text: &str) -> Result<AgentModel, String> {
    let text = text.trim();
    if let Some(tier) = Tier::parse(text) {
        return Ok(AgentModel::Tier { tier });
    }
    match text.split_once('/') {
        Some((provider, model)) if !provider.trim().is_empty() && !model.trim().is_empty() => {
            Ok(AgentModel::Exact {
                provider: provider.trim().to_owned(),
                model: model.trim().to_owned(),
            })
        }
        _ => Err(format!(
            "invalid params: autoTitleModel is a tier ({}) or provider/model, not {text:?}",
            tier_names().join(", ")
        )),
    }
}

/// A title model as the tools write it: `fast`, or `anthropic/claude-haiku-4-5`.
pub fn title_model_text(model: &AgentModel) -> String {
    match model {
        AgentModel::Tier { tier } => tier.as_str().to_owned(),
        AgentModel::Exact { provider, model } => format!("{provider}/{model}"),
    }
}

/// The result of `papote.get_global_settings`: `now` as the Settings pages show it, the
/// models of each provider taken from what the engine offers (`options`).
pub fn listed(now: &GlobalSettingsNow, options: &[ProviderOption]) -> String {
    let experimental: Map<String, Value> = ExperimentalFlag::ALL
        .iter()
        .map(|f| (f.as_str().to_owned(), now.flags.get(*f).into()))
        .collect();
    let rows = &now.providers.providers;
    let mut providers = Map::new();
    providers.insert(
        "default".into(),
        rows.iter()
            .find(|r| r.is_default)
            .map(|r| r.id.clone())
            .into(),
    );
    providers.insert(
        "savedDefault".into(),
        now.providers.saved_default.clone().into(),
    );
    if let Some(by) = now.providers.forced_by {
        providers.insert(
            "forcedBy".into(),
            serde_json::to_value(by).unwrap_or_default(),
        );
    }
    // One provider: its models as the engine offers them, its tiers when it is offered.
    let entry = |id: &str, label: &str, state: Value, detail: &str| {
        let offered = options.iter().find(|o| o.id == id);
        let models: Vec<Value> = offered
            .map(|o| o.models.as_slice())
            .unwrap_or_default()
            .iter()
            .map(|m| json!({ "id": m.id, "label": m.label }))
            .collect();
        let mut o = Map::new();
        o.insert("id".into(), id.into());
        o.insert("label".into(), label.into());
        o.insert("state".into(), state);
        o.insert("detail".into(), detail.into());
        o.insert("models".into(), models.into());
        if let Some(tiers) = now.tiers.providers.iter().find(|t| t.provider == id) {
            let tiers: Map<String, Value> = tiers
                .tiers
                .iter()
                .map(|t| (t.tier.as_str().to_owned(), tier_row(t)))
                .collect();
            o.insert("tiers".into(), tiers.into());
        }
        Value::Object(o)
    };
    let state = |state: ProviderState| serde_json::to_value(state).unwrap_or_default();
    let mut list: Vec<Value> = rows
        .iter()
        .map(|row| entry(&row.id, &row.label, state(row.state), &row.detail))
        .collect();
    // A provider the engine offers that the page has no row for (an embedder's own set) is
    // listed too: conversations run on it, and its tiers can be mapped.
    let unlisted = options.iter().filter(|o| rows.iter().all(|r| r.id != o.id));
    list.extend(unlisted.map(|o| {
        let offered = state(ProviderState::Available);
        entry(&o.id, &o.label, offered, "offered")
    }));
    providers.insert("list".into(), list.into());
    let general = &now.general;
    let out = json!({
        "experimental": experimental,
        "providers": providers,
        "general": {
            "newWorkspacesFolder": general.new_workspaces_folder,
            "defaultNewWorkspacesFolder": general.default_new_workspaces_folder,
            "autoTitle": general.auto_title,
            "autoTitleModel": title_model_text(&general.auto_title_model),
        },
    });
    serde_json::to_string_pretty(&out).unwrap_or_default()
}

/// One tier of one provider: the model it runs and whose choice that is. A choice of the
/// person the provider no longer offers is `savedUnavailable`.
fn tier_row(row: &TierRow) -> Value {
    let own = row.saved.is_some() && row.saved == row.model;
    let from = match (&row.model, own) {
        (Some(_), true) => "own",
        (Some(_), false) => "default",
        (None, _) => "unmapped",
    };
    let mut o = Map::new();
    o.insert("model".into(), row.model.clone().into());
    o.insert("from".into(), from.into());
    if let Some(saved) = row.saved.as_ref().filter(|_| !own) {
        o.insert("savedUnavailable".into(), saved.clone().into());
    }
    Value::Object(o)
}

#[cfg(test)]
#[path = "global_settings_tool_tests.rs"]
pub(crate) mod tests;
