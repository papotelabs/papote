//! Why adding or removing a plugin was refused, as the rules say it ([`ChangeRefusal`]) and as
//! the shell reads it ([`ChangeRefusalData`], `data` of the `-32002` error of `plugin.addPlan`,
//! `plugin.add` and `plugin.remove`). Each plugin is named by id and, when it is found, by
//! name, so the shell can say what is wrong without a second call. The plugin a refusal names
//! is not always the one asked for: it can be one of its requirements, or an added plugin.

use super::added::Found;
use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// A plugin a refusal names: its id, and its display name when a valid manifest of it is found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginRef {
    /// Its id.
    pub id: String,
    /// Its display name; absent when no valid manifest of it is found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
}

impl PluginRef {
    /// `id`, named from the plugins found.
    pub fn of(found: &Found, id: &str) -> Self {
        Self {
            id: id.to_owned(),
            name: found.get(id).map(|m| m.name.clone()),
        }
    }
}

impl fmt::Display for PluginRef {
    /// The id: messages name plugins as the logs do.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.id)
    }
}

/// Why a requirement cannot be met.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum RequirementFault {
    /// No valid plugin with that id was found.
    #[error("it is not found")]
    Missing,
    /// The plugin found has a version outside the range.
    #[error("version {found} is found, outside {wanted}")]
    WrongVersion {
        /// The version found.
        found: String,
        /// The range the requirement asks for, as written.
        wanted: String,
    },
    /// The range cannot be read, so it cannot be checked.
    #[error("the range is not understood")]
    UnreadableRange,
}

/// A requirement of a plugin to add that cannot be met.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{plugin} requires {requires} {range}, but {fault}")]
pub struct UnmetRequirement {
    /// The plugin with the `requires`.
    pub plugin: PluginRef,
    /// The required plugin.
    pub requires: PluginRef,
    /// The range, as written.
    pub range: String,
    /// Why it cannot be met.
    pub fault: RequirementFault,
}

/// A rule refused adding or removing a plugin.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChangeRefusal {
    /// The plugin is already added to the workspace.
    #[error("{0} is already added to this workspace")]
    AlreadyAdded(PluginRef),
    /// A plugin to add requires one that cannot be added. Boxed: the largest refusal, kept
    /// off the `Result`s of every rule.
    #[error(transparent)]
    Requirement(Box<UnmetRequirement>),
    /// A contribution of one plugin declares `conflicts` with the other.
    #[error("{plugin} conflicts with {with}")]
    Conflict {
        /// The plugin whose contribution declares it.
        plugin: PluginRef,
        /// The plugin it names.
        with: PluginRef,
    },
    /// What adding the plugin would add or grant is no longer what the person was shown.
    #[error("what adding {0} asks for changed since it was shown; ask again")]
    Changed(PluginRef),
    /// An entry to revoke is no longer in the plugin's grant (`plugin.revoke`). The same
    /// `changed` for the shell: read the grant again and ask again.
    #[error("what {0} was granted changed since it was shown; read it again")]
    GrantChanged(PluginRef),
    /// Other added plugins require the one to remove.
    #[error("{plugin} is required by {}", ids(by))]
    RequiredBy {
        /// The plugin to remove.
        plugin: PluginRef,
        /// The added plugins whose `requires` names it.
        by: Vec<PluginRef>,
    },
}

fn ids(plugins: &[PluginRef]) -> String {
    let ids: Vec<&str> = plugins.iter().map(|p| p.id.as_str()).collect();
    ids.join(", ")
}

impl ChangeRefusal {
    /// A short name of the rule, as `data.reason` of the error says it.
    pub fn reason(&self) -> &'static str {
        match self {
            ChangeRefusal::AlreadyAdded(_) => "already-added",
            ChangeRefusal::Requirement(_) => "requirement",
            ChangeRefusal::Conflict { .. } => "conflict",
            ChangeRefusal::Changed(_) | ChangeRefusal::GrantChanged(_) => "changed",
            ChangeRefusal::RequiredBy { .. } => "required-by",
        }
    }

    /// The ids `data.plugins` lists: for a requirement the one required, for a conflict both
    /// plugins, for a removal the plugins that require it; empty otherwise.
    pub fn plugins(&self) -> Vec<String> {
        match self {
            ChangeRefusal::AlreadyAdded(_)
            | ChangeRefusal::Changed(_)
            | ChangeRefusal::GrantChanged(_) => Vec::new(),
            ChangeRefusal::Requirement(unmet) => vec![unmet.requires.id.clone()],
            ChangeRefusal::Conflict { plugin, with } => vec![plugin.id.clone(), with.id.clone()],
            ChangeRefusal::RequiredBy { by, .. } => by.iter().map(|p| p.id.clone()).collect(),
        }
    }

    /// What the shell reads of it.
    pub fn data(&self) -> ChangeRefusalData {
        let plugins = self.plugins();
        match self.clone() {
            ChangeRefusal::AlreadyAdded(plugin) => {
                ChangeRefusalData::AlreadyAdded { plugin, plugins }
            }
            ChangeRefusal::Requirement(unmet) => {
                let UnmetRequirement {
                    plugin,
                    requires,
                    range,
                    fault,
                } = *unmet;
                ChangeRefusalData::Requirement {
                    plugin,
                    requires,
                    range,
                    cause: fault,
                    plugins,
                }
            }
            ChangeRefusal::Conflict { plugin, with } => ChangeRefusalData::Conflict {
                plugin,
                with,
                plugins,
            },
            ChangeRefusal::Changed(plugin) | ChangeRefusal::GrantChanged(plugin) => {
                ChangeRefusalData::Changed { plugin, plugins }
            }
            ChangeRefusal::RequiredBy { plugin, by } => ChangeRefusalData::RequiredBy {
                plugin,
                by,
                plugins,
            },
        }
    }
}

/// `data` of the `-32002` error of `plugin.addPlan`, `plugin.add` and `plugin.remove`: which
/// rule refused, the plugins concerned by id and name, and for a requirement why it cannot be
/// met. `plugin.addPlan` can be refused `already-added`, `requirement` or `conflict`;
/// `changed` is `plugin.add`'s, `plugin.grantNew`'s and `plugin.revoke`'s, and `required-by`
/// `plugin.remove`'s. The `plugin` of a
/// `requirement` or `conflict` can be a requirement of the plugin asked for, or an added
/// plugin, rather than the plugin asked for. `plugins` (ids only) is kept from the first
/// version of the error for older readers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "reason",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ChangeRefusalData {
    /// The plugin is already added to the workspace.
    AlreadyAdded {
        /// The plugin asked for.
        plugin: PluginRef,
        /// Empty.
        plugins: Vec<String>,
    },
    /// A plugin to add (the one asked for or one of its requirements) requires one that
    /// cannot be added.
    Requirement {
        /// The plugin with the `requires`.
        plugin: PluginRef,
        /// The plugin it requires (named when found, even in the wrong version).
        requires: PluginRef,
        /// The range, as written in the manifest.
        range: String,
        /// Why it cannot be met.
        cause: RequirementFault,
        /// `[requires.id]`.
        plugins: Vec<String>,
    },
    /// One plugin's contribution declares `conflicts` with the other.
    Conflict {
        /// The plugin whose contribution declares it: the one asked for, one of its
        /// requirements, or an added plugin.
        plugin: PluginRef,
        /// The plugin it names.
        with: PluginRef,
        /// `[plugin.id, with.id]`.
        plugins: Vec<String>,
    },
    /// What adding the plugin would add or grant is no longer the plan the caller was shown:
    /// a manifest changed. Ask for the plan again and have the person confirm it. Also
    /// `plugin.grantNew`'s when what is new is no longer what was shown, and `plugin.revoke`'s
    /// when an entry to revoke is no longer in the grant: read the grant again.
    Changed {
        /// The plugin asked for.
        plugin: PluginRef,
        /// Empty.
        plugins: Vec<String>,
    },
    /// Other added plugins require the one to remove.
    RequiredBy {
        /// The plugin to remove.
        plugin: PluginRef,
        /// The added plugins whose `requires` names it, in the order added.
        by: Vec<PluginRef>,
        /// Their ids.
        plugins: Vec<String>,
    },
}
