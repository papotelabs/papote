//! `papote.get_security_settings` and `papote.set_security_settings`: an agent reads and
//! changes the settings that say what agents and plugins may do without the person. One pair
//! of tools, four sections, each an area the approval level judges apart ([`Area`]):
//! `approvalLevels` (Settings › Security › Approval levels: the conversation's workspace's
//! levels and its Always deny list, or with `target: "template"` those new workspaces are
//! given), `riskSizes` (Settings › Security › Risk sizes), `papotePermissions` (Settings › This
//! workspace: the programs and hosts `papote.run_trimmed` may reach) and `secrets` (Settings ›
//! Secrets: names and state, never a value).
//!
//! Not offered: making, renaming or deleting a level, the master password and the vault,
//! locking or unlocking the store, and setting a secret's value, which the person types in
//! Settings. `papote.list_permissions` already reads Papote's own permissions and the
//! conversation's level with its rules: the read here does not repeat the first.
//!
//! `set_security_settings` never applies without the person: each area it changes is the act
//! `settings.change:<area>`, always large ([`crate::permission_items::ALWAYS_LARGE_SETTINGS`]);
//! a level that denies one refuses the call at once, and anything else, Allow included, holds
//! it on the confirmation gate (a `confirmation` card, `source: "gate"`) that says what widens
//! and what narrows. A change is planned ([`crate::security_settings_plan`]) before anything
//! is shown, with the checks of the Settings pages, so the person is never asked to confirm
//! one that would be refused.

use crate::command::grant::CoreGrantChange;
use crate::permission_items::{Item, Rule, Size, SizeCondition, State};
use serde_json::{Value, json};

/// Dotted name of the read tool.
pub const GET_SECURITY_SETTINGS: &str = "papote.get_security_settings";
/// Dotted name of the change tool.
pub const SET_SECURITY_SETTINGS: &str = "papote.set_security_settings";

/// Description of `papote.get_security_settings`.
pub const GET_SECURITY_SETTINGS_DESCRIPTION: &str = "The security settings: what agents and \
plugins may do without asking the person. `sections` narrows the answer (absent: all). \
`approvalLevels` (Settings › Security › Approval levels), this workspace's own, or with \
`target: \"template\"` the template new workspaces are given: `conversationLevel`, the id of \
the level this conversation runs on; `lockedRulesFirst`, the rows no level changes; \
`alwaysDeny`, items refused with no card, answered right after the locked rows, before any \
level; `levels`, each with its `rules` (the first that matches an act answers it: allow, ask on \
a card, deny) and `everythingElse`. `riskSizes` (Settings › Security › Risk sizes, the same in \
every workspace): `rows`, the size of each item the table names (`papotes` where Papote ships \
another), `removed` (rows of Papote's taken out), `kindDefaults` for an item no row covers, \
`declaredByPlugins` for the plugins' tools. `secrets` (Settings › Secrets): the store's state \
and, by plugin, the secrets it declares and whether each is set; never a value, which no tool \
reads. Papote's own permissions (the programs and hosts papote__run_trimmed may reach here) are \
read with papote__list_permissions, `plugin: \"papote\"`. Call it before \
papote__set_security_settings.";

/// Description of `papote.set_security_settings`.
pub const SET_SECURITY_SETTINGS_DESCRIPTION: &str = "Changes the security settings; absent \
fields keep their value. Every call asks the person on a card that says what widens (agents do \
more without asking) and what narrows, at every approval level; a level that denies the change \
refuses it at once. `approvalLevels` changes this workspace's levels, or with `target: \
\"template\"` the template new workspaces are given (no workspace made before changes): \
`levels`, for a level `id`, its `rules` (the whole list, in order) and `everythingElse`, or \
`reset: true` to take one of Papote's four back to Papote's own rows; `alwaysDeny`, the whole \
list of items refused with no card whatever the level says. A rule is `item` (`kind:target`, a \
value or a glob), `state` (allow, ask, deny), an optional `size` (any, medium-or-large, large) \
and `onceATurn`. `riskSizes`: `rows`, each an `item` and its `size` (small, medium, large; null \
removes the row), or `reset: true` for Papote's table. `papotePermissions`: the programs and \
hosts papote__run_trimmed may reach in this workspace: `addPrograms`, `removePrograms`, \
`addHosts`, `removeHosts`, and `block`, `unblock` (items). `secrets.remove`: the secrets \
(`plugin`, `id`) whose value is removed, which cannot be undone; a value is never set here: \
the person types it in Settings. Names are as papote__get_security_settings and \
papote__list_permissions list them; an unknown one is refused with the valid ones. Levels are \
not made, renamed or deleted here. Change a security setting only when the person asked for \
it.";

/// Whose approval levels and Always deny list a call reads or changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LevelsTarget {
    /// The conversation's workspace's own.
    #[default]
    Workspace,
    /// The template new workspaces are given.
    Template,
}

impl LevelsTarget {
    /// Both, in the order the tools list them.
    pub const ALL: [LevelsTarget; 2] = [LevelsTarget::Workspace, LevelsTarget::Template];

    /// As the tools write it.
    pub fn as_str(self) -> &'static str {
        match self {
            LevelsTarget::Workspace => "workspace",
            LevelsTarget::Template => "template",
        }
    }

    /// Where a change of it counts, as a card's title ends.
    pub fn counts(self) -> &'static str {
        match self {
            LevelsTarget::Workspace => "in this workspace only",
            LevelsTarget::Template => {
                "in the template for new workspaces (no workspace made before changes)"
            }
        }
    }
}

/// A section of the two tools: what the approval level judges a change by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Area {
    /// Settings › Agents › Approval levels, and a workspace's changes of a level.
    ApprovalLevels,
    /// Settings › Agents › Risk sizes.
    RiskSizes,
    /// Settings › This workspace: Papote's own permissions.
    PapotePermissions,
    /// Settings › Secrets.
    Secrets,
}

impl Area {
    /// Every area, in the order the tools list them.
    pub const ALL: [Area; 4] = [
        Area::ApprovalLevels,
        Area::RiskSizes,
        Area::PapotePermissions,
        Area::Secrets,
    ];

    /// The section's name in the tools (`riskSizes`): one of
    /// [`crate::permission_items::ALWAYS_LARGE_SETTINGS`].
    pub fn as_str(self) -> &'static str {
        match self {
            Area::ApprovalLevels => "approvalLevels",
            Area::RiskSizes => "riskSizes",
            Area::PapotePermissions => "papotePermissions",
            Area::Secrets => "secrets",
        }
    }

    /// The area named `name`, or `None`.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.as_str() == name)
    }

    /// The act the approval level judges a change of this area by
    /// (`settings.change:riskSizes`), always large.
    pub fn act(self) -> String {
        format!("settings.change:{}", self.as_str())
    }
}

/// The words of `all`, in order: what a schema's `enum` and an "unknown name" refusal list.
pub(crate) fn names<T: Copy>(all: &[T], word: impl Fn(T) -> &'static str) -> Vec<&'static str> {
    all.iter().map(|v| word(*v)).collect()
}

/// Every state a rule may have.
pub(crate) const STATES: [State; 3] = [State::Allow, State::Ask, State::Deny];
/// Every size condition a rule may have.
pub(crate) const CONDITIONS: [SizeCondition; 3] = [
    SizeCondition::Any,
    SizeCondition::MediumOrLarge,
    SizeCondition::Large,
];
/// Every size a row may give.
pub(crate) const SIZES: [Size; 3] = [Size::Small, Size::Medium, Size::Large];

/// A state as the tools write it (`ask`).
pub fn state_word(state: State) -> &'static str {
    match state {
        State::Allow => "allow",
        State::Ask => "ask",
        State::Deny => "deny",
    }
}

/// A size condition as the tools write it (`medium-or-large`).
pub fn condition_word(condition: SizeCondition) -> &'static str {
    match condition {
        SizeCondition::Any => "any",
        SizeCondition::MediumOrLarge => "medium-or-large",
        SizeCondition::Large => "large",
    }
}

/// A size as the tools write it (`medium`).
pub(crate) fn size_word(size: Size) -> &'static str {
    match size {
        Size::Small => "small",
        Size::Medium => "medium",
        Size::Large => "large",
    }
}

/// The `target` property of both tools: whose approval levels.
fn target_schema() -> Value {
    json!({
        "type": "string",
        "enum": names(&LevelsTarget::ALL, LevelsTarget::as_str),
        "description": "Whose approval levels and Always deny list: this workspace's (default), or the template new workspaces are given."
    })
}

/// The `inputSchema` of `papote.get_security_settings`.
pub fn get_security_settings_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "sections": {
                "type": "array",
                "description": "The sections to read; absent: all.",
                "items": { "type": "string", "enum": names(&Area::ALL, Area::as_str) }
            },
            "target": target_schema()
        },
        "additionalProperties": false
    })
}

/// The `inputSchema` of `papote.set_security_settings`.
pub fn set_security_settings_schema() -> Value {
    let state = json!({ "type": "string", "enum": names(&STATES, state_word) });
    let condition = json!({
        "type": "string",
        "enum": names(&CONDITIONS, condition_word),
        "description": "The sizes the row applies to; absent: any."
    });
    let item = json!({
        "type": "string",
        "minLength": 1,
        "description": "`kind:target`, a value or a glob (`program:bash`, `tool:git.*`)."
    });
    let rule = json!({
        "type": "object",
        "properties": {
            "item": item,
            "size": condition,
            "state": state,
            "onceATurn": {
                "type": "boolean",
                "description": "With ask: a confirmed card covers later runs of the same program in that turn."
            }
        },
        "required": ["item", "state"],
        "additionalProperties": false
    });
    let rules =
        |description: &str| json!({ "type": "array", "description": description, "items": rule });
    let strings = |description: &str| {
        json!({ "type": "array", "description": description,
            "items": { "type": "string", "minLength": 1 } })
    };
    json!({
        "type": "object",
        "properties": {
            "approvalLevels": {
                "type": "object",
                "properties": {
                    "target": target_schema(),
                    "levels": {
                        "type": "array",
                        "minItems": 1,
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string", "minLength": 1 },
                                "rules": rules("The level's rules, the whole list in order: the first that matches an act answers it."),
                                "everythingElse": state,
                                "reset": { "type": "boolean", "description": "true: one of Papote's four levels back to Papote's own rows; alone." }
                            },
                            "required": ["id"],
                            "additionalProperties": false
                        }
                    },
                    "alwaysDeny": strings("The whole Always deny list: items (`program:docker`, `network:https://*.example.com`) refused with no card, whatever the level says.")
                },
                "additionalProperties": false
            },
            "riskSizes": {
                "type": "object",
                "properties": {
                    "rows": {
                        "type": "array",
                        "minItems": 1,
                        "items": {
                            "type": "object",
                            "properties": {
                                "item": item,
                                "size": {
                                    "type": ["string", "null"],
                                    "enum": ["small", "medium", "large", null],
                                    "description": "The item's size; null removes its row."
                                }
                            },
                            "required": ["item", "size"],
                            "additionalProperties": false
                        }
                    },
                    "reset": { "type": "boolean", "description": "true: Papote's table again; alone." }
                },
                "additionalProperties": false
            },
            "papotePermissions": {
                "type": "object",
                "properties": {
                    "addPrograms": strings("Program names to grant (`cargo`): a name, never a path."),
                    "removePrograms": strings("Granted program names to take back."),
                    "addHosts": strings("Hosts to allow: `https://host[:port]`, `http://host[:port]`, `tcp://host:port`."),
                    "removeHosts": strings("Allowed hosts to take back."),
                    "block": strings("Items to refuse at once, with no card (`program:docker`)."),
                    "unblock": strings("Blocked items to lift.")
                },
                "additionalProperties": false
            },
            "secrets": {
                "type": "object",
                "properties": {
                    "remove": {
                        "type": "array",
                        "minItems": 1,
                        "description": "Secrets whose value is removed. A value is never set here.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "plugin": { "type": "string", "minLength": 1 },
                                "id": { "type": "string", "minLength": 1 }
                            },
                            "required": ["plugin", "id"],
                            "additionalProperties": false
                        }
                    }
                },
                "additionalProperties": false
            }
        },
        "additionalProperties": false
    })
}

/// What a call changes in one level of the target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LevelEdit {
    /// One of Papote's four, back to Papote's own rows.
    Reset,
    /// Its rules (the whole list) and what Everything else does; `None` keeps.
    Rules {
        /// The rules, in order.
        rules: Option<Vec<Rule>>,
        /// What Everything else does.
        everything_else: Option<State>,
    },
}

/// One level to change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelChange {
    /// The level's id.
    pub id: String,
    /// What changes in it.
    pub what: LevelEdit,
}

/// One row of the Risk sizes table to set, or to remove (`None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SizeChange {
    /// The row's item.
    pub item: Item,
    /// Its size; `None`: the row is removed.
    pub size: Option<Size>,
}

/// One declared secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretRef {
    /// The plugin that declares it.
    pub plugin: String,
    /// Its id.
    pub id: String,
}

/// A `papote.set_security_settings` call, checked for its shape and for the names that never
/// change (the states, the sizes, the kinds of an item).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SecurityChange {
    /// Whose levels and Always deny list `levels` and `always_deny` change.
    pub target: LevelsTarget,
    /// The levels to change, each once.
    pub levels: Vec<LevelChange>,
    /// The whole Always deny list, each item once; `None` keeps it.
    pub always_deny: Option<Vec<Item>>,
    /// The rows of the Risk sizes table to set or remove, each item once.
    pub sizes: Vec<SizeChange>,
    /// Papote's table again; never with `sizes`.
    pub reset_sizes: bool,
    /// Papote's own permissions in the workspace: what to add, take back, block and unblock.
    pub permissions: CoreGrantChange,
    /// The secrets whose value is removed, each once.
    pub remove_secrets: Vec<SecretRef>,
}

pub use crate::security_settings_parse::{parse_get, parse_set};

#[cfg(test)]
#[path = "security_settings_tool_tests.rs"]
mod tests;
