//! `papote.get_agent_defaults` and `papote.set_agent_defaults`: an agent reads and changes what
//! each agent of its workspace runs on by default (Settings › Agents): the provider, the model
//! and the effort of an [`AgentDefault`]. The approval mode a default also holds is the
//! person's: it is neither shown nor changed here, and a change keeps it.
//!
//! `set_agent_defaults` is judged by the approval level as the act [`CHANGE_ACT`] (medium, as
//! every `settings.change`): held on the confirmation gate (a `confirmation` card,
//! `source: "gate"`) where the level asks, applied at once where it allows. A change is
//! planned ([`crate::agent_defaults_plan`]) before anything is shown, with the checks of
//! Settings › Agents, so the person is never asked to confirm one that would be refused.

use crate::agent_default::{AgentDefault, AgentDefaultView};
use crate::choice::{ChoiceOptions, Effort, ProviderOption};
use serde::Deserialize;
use serde_json::{Map, Value, json};

/// Dotted name of the read tool.
pub const GET_AGENT_DEFAULTS: &str = "papote.get_agent_defaults";
/// Dotted name of the change tool.
pub const SET_AGENT_DEFAULTS: &str = "papote.set_agent_defaults";

/// The act the approval level judges a `papote.set_agent_defaults` call by.
pub const CHANGE_ACT: &str = "settings.change:agentDefaults";

/// Description of `papote.get_agent_defaults`.
pub const GET_AGENT_DEFAULTS_DESCRIPTION: &str = "What each agent of this workspace runs on by \
default (Settings › Agents). `agents`: per agent, named as papote__list_agents names it, the \
provider, model and effort a new conversation of it starts with, each `own` (set for this agent \
here) or `inherited` (from its file, the workspace's general default or Papote's own); an \
effort of null is the provider's default. `general`: the workspace's general default. What can \
be chosen: `providers`, each with its `models` (id and label) and `defaultModel`, and \
`efforts`. Call it before papote__set_agent_defaults, to find the id of a model the person \
names by its label.";

/// Description of `papote.set_agent_defaults`.
pub const SET_AGENT_DEFAULTS_DESCRIPTION: &str = "Changes what one agent runs on by default in \
this workspace: `agent`, and any of `provider`, `model` and `effort`. null sets a value back \
to inherited; absent fields keep their value. Providers and models are ids, as \
papote__get_agent_defaults lists them. A model needs its provider: given alone, it is taken \
at the provider the agent runs on now. New conversations start with the change; those already \
started, this one included, keep what they run on. The person confirms the change on a card \
unless the conversation's approval level lets it through; a decline is an error with their \
reason. Change a default only when the person asked for it.";

/// Every effort, in the order the page lists them.
const EFFORTS: [Effort; 4] = [Effort::Low, Effort::Medium, Effort::High, Effort::Max];

/// The `inputSchema` of `papote.get_agent_defaults`: no parameters.
pub fn get_agent_defaults_schema() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

/// The `inputSchema` of `papote.set_agent_defaults`.
pub fn set_agent_defaults_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "agent": {
                "type": "string", "minLength": 1,
                "description": "The agent's name, as papote.list_agents gives it."
            },
            "provider": {
                "type": ["string", "null"],
                "description": "A provider's id; null: inherited, and its model with it."
            },
            "model": {
                "type": ["string", "null"],
                "description": "The id of a model of that provider; null: inherited."
            },
            "effort": {
                "type": ["string", "null"],
                "enum": ["low", "medium", "high", "max", null],
                "description": "null: inherited."
            }
        },
        "required": ["agent"],
        "additionalProperties": false
    })
}

/// A `papote.set_agent_defaults` call, checked for its shape only. Each value: `None` keeps
/// it, `Some(None)` sets it back to inherited, `Some(Some(v))` sets it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DefaultsChange {
    /// The agent's name.
    pub agent: String,
    /// The provider's id.
    #[serde(default, deserialize_with = "crate::present::deserialize")]
    pub provider: Option<Option<String>>,
    /// The model's id.
    #[serde(default, deserialize_with = "crate::present::deserialize")]
    pub model: Option<Option<String>>,
    /// The effort.
    #[serde(default, deserialize_with = "crate::present::deserialize")]
    pub effort: Option<Option<Effort>>,
}

/// Checks a `papote.get_agent_defaults` call: it takes no parameters.
pub fn parse_get(input: &Value) -> Result<(), String> {
    crate::housekeeping::no_params(input, GET_AGENT_DEFAULTS)
}

/// Checks the shape of a `papote.set_agent_defaults` call: an agent, and at least one value
/// to change. Whether the names exist is [`crate::agent_defaults_plan::plan`]'s to say.
pub fn parse_set(input: &Value) -> Result<DefaultsChange, String> {
    let mut change: DefaultsChange =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    change.agent = change.agent.trim().to_owned();
    if change.agent.is_empty() {
        return Err("invalid params: agent is empty".into());
    }
    let blank = |v: &Option<Option<String>>| matches!(v, Some(Some(s)) if s.trim().is_empty());
    if blank(&change.provider) || blank(&change.model) {
        return Err(
            "invalid params: provider and model are ids, or null to go back to inherited".into(),
        );
    }
    if change.provider.is_none() && change.model.is_none() && change.effort.is_none() {
        return Err("invalid params: name at least one of provider, model and effort".into());
    }
    if change.provider == Some(None) && matches!(change.model, Some(Some(_))) {
        return Err(
            "invalid params: a model needs its provider: name the provider, or leave it out to \
             keep the one the agent runs on"
                .into(),
        );
    }
    Ok(change)
}

/// The result of `papote.get_agent_defaults`: `rows` as Settings › Agents lists them, the
/// workspace's `general` default as saved, and what `options` offers.
pub fn listed(
    rows: &[AgentDefaultView],
    general: Option<&AgentDefault>,
    options: &ChoiceOptions,
) -> String {
    let out = json!({
        "agents": rows.iter().map(agent_row).collect::<Vec<_>>(),
        "general": general_row(general, options),
        "providers": options.providers.iter().map(provider_row).collect::<Vec<_>>(),
        "efforts": EFFORTS.map(Effort::as_str),
    });
    serde_json::to_string_pretty(&out).unwrap_or_default()
}

fn agent_row(row: &AgentDefaultView) -> Value {
    // A default that is skipped sets nothing: every value is then inherited.
    let own = row.default.as_ref().filter(|_| !row.default_unavailable);
    let field = |value: Value, own: bool| json!({ "value": value, "from": if own { "own" } else { "inherited" } });
    let mut o = Map::new();
    o.insert("name".into(), row.name.clone().into());
    o.insert("label".into(), row.label.clone().into());
    o.insert(
        "provider".into(),
        field(
            row.resolved.provider.clone().into(),
            own.is_some_and(|d| d.provider.is_some()),
        ),
    );
    o.insert(
        "model".into(),
        field(
            row.resolved.model.clone().into(),
            own.is_some_and(|d| d.model.is_some()),
        ),
    );
    o.insert(
        "effort".into(),
        field(
            row.resolved.effort.map(Effort::as_str).into(),
            own.is_some_and(|d| d.effort.is_some()),
        ),
    );
    if let Some(saved) = row.default.as_ref().filter(|_| row.default_unavailable) {
        let mut skipped = saved_values(saved);
        skipped.insert(
            "why".into(),
            "names a provider or model no longer available".into(),
        );
        o.insert("skippedOwn".into(), Value::Object(skipped));
    }
    Value::Object(o)
}

/// The provider, model and effort a default sets, and nothing for those it leaves.
fn saved_values(default: &AgentDefault) -> Map<String, Value> {
    let mut o = Map::new();
    if let Some(provider) = &default.provider {
        o.insert("provider".into(), provider.clone().into());
    }
    if let Some(model) = &default.model {
        o.insert("model".into(), model.clone().into());
    }
    if let Some(effort) = default.effort {
        o.insert("effort".into(), effort.as_str().into());
    }
    o
}

/// The general default's values; `skipped` when it names something no longer available.
fn general_row(general: Option<&AgentDefault>, options: &ChoiceOptions) -> Value {
    let Some(general) = general else {
        return json!({});
    };
    let mut o = saved_values(general);
    if options.check_general_default(general).is_err() {
        o.insert("skipped".into(), true.into());
    }
    Value::Object(o)
}

fn provider_row(provider: &ProviderOption) -> Value {
    let models: Vec<Value> = provider
        .models
        .iter()
        .map(|m| json!({ "id": m.id, "label": m.label, "takesEffort": m.takes_effort }))
        .collect();
    json!({
        "id": provider.id,
        "label": provider.label,
        "defaultModel": provider.default_model,
        "models": models,
    })
}

#[cfg(test)]
#[path = "agent_defaults_tool_tests.rs"]
pub(crate) mod tests;
