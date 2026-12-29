//! The display name the person reads for an agent ([`AgentOption::label`]). Its name stays
//! what a conversation stores and `papote.call_agent` takes. The rule, which the shell mirrors:
//! - Papote's own agents: their label below; another, its name less `papote.`, [`readable`].
//! - A plugin's `<plugin>.<name>`: the plugin's display name, then `<name>` in words, its first
//!   letter lowered unless the second is upper case (`SQL`): `typescript.debugger` is
//!   "TypeScript debugger". Without the plugin's name, the whole name made [`readable`].
//! - Any other agent: its name made [`readable`].
//!
//! Two agents of one list never share a label ([`unique_labels`]). Labels equal once trimmed
//! and lower-cased collide; an agent that collides with nothing keeps its label, and so does
//! the first of Papote's own in a colliding group. Every other colliding agent gets its source
//! after its label: "Rust debugger (workspace)", "Rust debugger (Rust plugin)". One still
//! colliding then (two workspace agents `ts-engineer` and `ts_engineer`) gets its name
//! instead: "Ts engineer (ts_engineer)". Should even that collide (names that differ by case
//! alone), a number follows: "Ts engineer (ts_engineer) 2". The order is kept.

use crate::agent_file::{AgentEntry, AgentOrigin};
use crate::agents::{AGENT_WRITER, SETTINGS_AGENT, WORKSPACE_CONFIGURATOR};
use crate::choice::{ASSISTANT, AgentOption, ChoiceOptions};
use crate::learn::{TEACHER, TEACHER_LABEL};
use std::collections::{HashMap, HashSet};

const PAPOTE_PREFIX: &str = "papote.";

/// The source hint of one of Papote's own agents that is not the one keeping its label.
const PAPOTE_HINT: &str = "Papote";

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

/// Where `entry` comes from, as its label's hint when another agent shares the label: `None`
/// for Papote's own, "workspace", or "<plugin's display name> plugin" (its id without one).
pub(super) fn source_hint(entry: &AgentEntry, plugin_name: Option<&str>) -> Option<String> {
    match &entry.origin {
        AgentOrigin::Papote => None,
        AgentOrigin::Workspace => Some("workspace".to_owned()),
        AgentOrigin::Plugin { plugin } => {
            let name = plugin_name
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or(plugin);
            Some(format!("{name} plugin"))
        }
    }
}

/// `options` with no two labels equal (module doc), in the same order. Each comes with its
/// [`source_hint`].
pub(super) fn unique_labels(options: Vec<(AgentOption, Option<String>)>) -> Vec<AgentOption> {
    let mut count: HashMap<String, usize> = HashMap::new();
    for (option, _) in &options {
        *count.entry(key(&option.label)).or_default() += 1;
    }
    // Kept as it is: a label no other shares, or the first of Papote's own in its group. Those
    // are unique among themselves, so they are taken first.
    let mut keepers = HashSet::new();
    let kept: Vec<bool> = options
        .iter()
        .map(|(option, hint)| {
            let k = key(&option.label);
            count.get(&k) == Some(&1) || (hint.is_none() && keepers.insert(k))
        })
        .collect();
    let mut taken: HashSet<String> = options
        .iter()
        .zip(&kept)
        .filter(|(_, kept)| **kept)
        .map(|((option, _), _)| key(&option.label))
        .collect();
    let hinted: Vec<Option<String>> = options
        .iter()
        .zip(&kept)
        .map(|((option, hint), kept)| {
            (!kept).then(|| {
                let hint = hint.as_deref().unwrap_or(PAPOTE_HINT);
                format!("{} ({hint})", option.label.trim())
            })
        })
        .collect();
    let mut hinted_count: HashMap<String, usize> = HashMap::new();
    for label in hinted.iter().flatten() {
        *hinted_count.entry(key(label)).or_default() += 1;
    }
    options
        .into_iter()
        .zip(hinted)
        .map(|((mut option, _), hinted)| {
            let Some(hinted) = hinted else {
                return option;
            };
            let k = key(&hinted);
            let label = if hinted_count.get(&k) == Some(&1) && !taken.contains(&k) {
                hinted
            } else {
                format!("{} ({})", option.label.trim(), option.name)
            };
            let label = free(label, &taken);
            taken.insert(key(&label));
            option.label = label;
            option
        })
        .collect()
}

/// What makes two labels collide: equal once trimmed and lower-cased.
fn key(label: &str) -> String {
    label.trim().to_lowercase()
}

/// `label`, or it with the first number from 2 that no label of `taken` already has.
fn free(label: String, taken: &HashSet<String>) -> String {
    if !taken.contains(&key(&label)) {
        return label;
    }
    let mut n = 2_usize;
    loop {
        let numbered = format!("{label} {n}");
        if !taken.contains(&key(&numbered)) {
            return numbered;
        }
        n += 1;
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
