//! The display name the person reads for an agent ([`AgentOption::label`]). Its name stays
//! what a conversation stores and `papote.call_agent` takes. The rule, which the shell mirrors:
//! - Papote's own agents: their label below; another, its name less `papote.`, [`readable`].
//! - A plugin's `<plugin>.<name>`: the plugin's display name, then `<name>` in words, its first
//!   letter lowered unless the second is upper case (`SQL`): `typescript.debugger` is
//!   "TypeScript debugger". Without the plugin's name, the whole name made [`readable`].
//! - Any other agent: its name made [`readable`].

use crate::agent_file::{AgentEntry, AgentOrigin};
use crate::agents::{AGENT_WRITER, SETTINGS_AGENT, WORKSPACE_CONFIGURATOR};
use crate::choice::{ASSISTANT, AgentOption, ChoiceOptions};
use crate::learn::{TEACHER, TEACHER_LABEL};

const PAPOTE_PREFIX: &str = "papote.";

/// The chip's entry for `entry`; `plugin_name` is the display name of the plugin that lends
/// it, when its manifest is found.
pub(super) fn option_of(entry: &AgentEntry, plugin_name: Option<&str>) -> AgentOption {
    let name = entry.name.as_str();
    let label = match &entry.origin {
        AgentOrigin::Papote => papote_label(name),
        AgentOrigin::Plugin { plugin } => plugin_label(name, plugin, plugin_name),
        AgentOrigin::Workspace => readable(name),
    };
    AgentOption {
        name: entry.name.clone(),
        label,
    }
}

/// The label of agent `name` in text Papote writes: the one `options` lists, else the rule
/// without its entry, so an agent not listed (the Teacher) still reads as a name.
pub(super) fn label_in(options: &ChoiceOptions, name: &str) -> String {
    match options.agents.iter().find(|a| a.name == name) {
        Some(option) => option.label.clone(),
        None if name == ASSISTANT || name.starts_with(PAPOTE_PREFIX) => papote_label(name),
        None => readable(name),
    }
}

fn papote_label(name: &str) -> String {
    let label = match name {
        ASSISTANT => "Assistant",
        AGENT_WRITER => "Agent writer",
        SETTINGS_AGENT => "Settings",
        WORKSPACE_CONFIGURATOR => "Workspace configurator",
        TEACHER => TEACHER_LABEL,
        _ => return readable(name.strip_prefix(PAPOTE_PREFIX).unwrap_or(name)),
    };
    label.to_owned()
}

fn plugin_label(name: &str, plugin: &str, plugin_name: Option<&str>) -> String {
    let Some(display) = plugin_name.map(str::trim).filter(|n| !n.is_empty()) else {
        return readable(name);
    };
    let rest = match name.strip_prefix(plugin) {
        Some("") => "",
        Some(r) => r.strip_prefix('.').unwrap_or(name),
        None => name,
    };
    let words = words(rest);
    let mut chars = words.chars();
    let Some(first) = chars.next() else {
        return display.to_owned();
    };
    if chars.clone().next().is_some_and(char::is_uppercase) {
        return format!("{display} {words}");
    }
    let lowered: String = first.to_lowercase().chain(chars).collect();
    format!("{display} {lowered}")
}

/// `id` in words, its first letter raised: `ts-engineer` is "Ts engineer". An id of separators
/// alone stays as it is, so only an empty id gives a blank label.
fn readable(id: &str) -> String {
    let words = words(id);
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => id.to_owned(),
    }
}

/// `id`'s words, split at `-`, `_` and `.`, joined by single spaces.
fn words(id: &str) -> String {
    id.split(['-', '_', '.'])
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
#[path = "agent_label_tests.rs"]
mod tests;
