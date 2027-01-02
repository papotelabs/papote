//! A conversation's tools while it runs (wiki: Agent protocol › Tools of a conversation): the
//! agent's file sets the tools it starts with, and the record of changes on the conversation
//! ([`ToolChange`], `Conversation.toolChanges`) is a live layer on top, read at every step.
//!
//! An agent adds a tool with `papote.request_tool`; the person adds or removes one from the
//! conversation's tools. Only the person removes. A change is for the conversation, or, made by
//! an agent another one called (`papote.call_agent` mode `nested`), for that call's turn only.

use crate::ids::{RunId, ToolCallId};
use crate::permission_items::{Size, State};
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Added or removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ToolAction {
    /// The tool is offered from the next step.
    Add,
    /// The tool is no longer offered nor callable from the next call.
    Remove,
}

/// Who made a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ToolChanger {
    /// An agent, through `papote.request_tool`.
    Agent,
    /// The person, from the conversation's tools.
    Person,
}

/// How far a change reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ToolScope {
    /// The conversation, every turn after it, a handoff included.
    Conversation,
    /// One called agent's turn ([`ToolChange::turn`]): gone when that call ends.
    Turn,
}

/// One change of a conversation's tools, kept in order on the conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ToolChange {
    /// The tool, dotted (`papote.read_conversation`); never a glob.
    pub tool: String,
    /// Added or removed.
    pub action: ToolAction,
    /// Who made it.
    pub by: ToolChanger,
    /// The agent that asked, for a change by an agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent: Option<String>,
    /// Its `papote.request_tool` call, for a change by an agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tool_call: Option<ToolCallId>,
    /// The turn it was made in; for [`ToolScope::Turn`], the turn it holds for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub turn: Option<RunId>,
    /// The agent's reason, as it wrote it (untrusted text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
    /// Whether the person also wrote it into the agent's file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub in_file: bool,
    /// How far it reaches.
    pub scope: ToolScope,
    /// When it was made.
    pub at: Timestamp,
}

impl ToolChange {
    /// What this change does to a run of turn `turn` (`nested`: a called agent's run): `None`
    /// when it does not bear on it. A removal (the person's, always for the conversation)
    /// bears on every run; an addition for the conversation adds to the conversation's own
    /// agent, and to an agent it calls only lifts an earlier removal; one for a turn bears on
    /// that turn only.
    fn effect_on(&self, turn: Option<&RunId>, nested: bool) -> Option<Effect> {
        match (self.scope, self.action) {
            (ToolScope::Conversation, ToolAction::Remove) => Some(Effect::Removed),
            (ToolScope::Conversation, ToolAction::Add) if nested => Some(Effect::Lifted),
            (ToolScope::Conversation, ToolAction::Add) => Some(Effect::Added),
            (ToolScope::Turn, _) if turn.is_some() && self.turn.as_ref() == turn => {
                Some(match self.action {
                    ToolAction::Add => Effect::Added,
                    ToolAction::Remove => Effect::Removed,
                })
            }
            (ToolScope::Turn, _) => None,
        }
    }
}

/// What the latest change of a tool leaves for a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Effect {
    Added,
    Removed,
    /// Neither: a removal lifted, the tool as the agent's file has it.
    Lifted,
}

/// The live layer a run's tool filter takes: the tools added and the tools removed, each by
/// its latest change that bears on the run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveTools {
    /// Added, exact dotted names.
    pub added: Vec<String>,
    /// Removed, exact dotted names.
    pub removed: Vec<String>,
}

impl LiveTools {
    /// The live layer of a run of turn `turn` (`nested`: a called agent's; `None`: the
    /// conversation's own agent outside any turn) from `changes`, in the order made: the
    /// latest change of each tool that bears on the run stands.
    pub fn of<'a>(
        changes: impl IntoIterator<Item = &'a ToolChange>,
        turn: Option<&RunId>,
        nested: bool,
    ) -> Self {
        let mut latest: Vec<(&str, Effect)> = Vec::new();
        for change in changes {
            let Some(effect) = change.effect_on(turn, nested) else {
                continue;
            };
            match latest.iter_mut().find(|(t, _)| *t == change.tool) {
                Some(at) => at.1 = effect,
                None => latest.push((&change.tool, effect)),
            }
        }
        let pick = |effect| {
            latest
                .iter()
                .filter(|(_, e)| *e == effect)
                .map(|(t, _)| (*t).to_owned())
                .collect()
        };
        Self {
            added: pick(Effect::Added),
            removed: pick(Effect::Removed),
        }
    }
}

/// The person's removal that stands for `tool` in `changes`: the latest change of it for the
/// conversation, when that is a removal. An agent cannot undo it.
pub fn standing_removal<'a>(changes: &'a [ToolChange], tool: &str) -> Option<&'a ToolChange> {
    changes
        .iter()
        .rev()
        .find(|c| c.tool == tool && c.scope == ToolScope::Conversation)
        .filter(|c| c.action == ToolAction::Remove)
}

/// Why a tool is in a conversation's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ToolOrigin {
    /// `ask`, `confirm`, `notify`: every agent has them; they cannot be removed.
    Always,
    /// The agent's file gives it.
    File,
    /// Added to this conversation ([`ToolEntry::change`] says by whom and when).
    Added,
}

/// One tool in `conversation.tools`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ToolEntry {
    /// Dotted name (`git.push`); its first part groups it (`papote`, a plugin, a link).
    pub name: String,
    /// What it does, as its owner describes it.
    pub description: String,
    /// Its size, as the approval level judges a call of it.
    pub size: Size,
    /// What the conversation's level does with each call of it, judged by the act the call is
    /// judged by (`tool:<name>` for a plugin's or a link's tool, a core tool's own act such as
    /// `settings.change:*`); `ask` for a core tool that always shows the person its card,
    /// `allow` for one the level does not judge. `deny` only where every call is refused: the
    /// person cannot add it either ("Denied by <level>").
    pub call: State,
    /// For a tool in the conversation, why; absent for one not in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub origin: Option<ToolOrigin>,
    /// Whether the agent's file denies it (`disallowedTools`) or leaves it out: the start list
    /// would not have it.
    pub in_file: bool,
    /// The latest change of it for the whole conversation (scope `conversation`), if any: what
    /// `origin` "added" names. A called agent's add for its turn is in `changes` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub change: Option<ToolChange>,
}

/// When a change of the tools reaches the agent, by the conversation's provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ToolsApply {
    /// Papote's own loop: from the next step, even in a turn running now.
    NextStep,
    /// An outside agent (Claude Code): from the next message.
    NextMessage,
}

/// The answer of `conversation.tools` and `conversation.setTools`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConversationTools {
    /// The conversation's agent, whose file is the start list.
    pub agent: String,
    /// Whether **Also in the agent's file** is offered: a workspace's own agent file, or the
    /// Assistant's override; never a plugin's lent agent.
    pub file_writable: bool,
    /// When a change applies.
    pub applies: ToolsApply,
    /// In this conversation, sorted by name.
    pub offered: Vec<ToolEntry>,
    /// The workspace's tools the conversation lacks and could be given, sorted by name.
    pub not_offered: Vec<ToolEntry>,
    /// Every change made here, oldest first.
    pub changes: Vec<ToolChange>,
    /// The agents whose tools bound this conversation's, first first
    /// ([`crate::conversation::Conversation::tool_bound`]): the one that prepared or started it,
    /// each one a handoff left. A tool one of them lacked is in `notOffered`, whatever the
    /// agent's file says. Absent: unbound, as is a task prepared with `new` that the person has
    /// not sent yet: the list then shows what it will have once they send it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub bound_by: Vec<String>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;

    fn change(tool: &str, action: ToolAction, scope: ToolScope, turn: Option<&str>) -> ToolChange {
        ToolChange {
            tool: tool.into(),
            action,
            by: ToolChanger::Person,
            agent: None,
            tool_call: None,
            turn: turn.map(|t| RunId::parse(&format!("r_{t:0>26}")).unwrap()),
            reason: None,
            in_file: false,
            scope,
            at: Timestamp(0),
        }
    }

    #[test]
    fn the_latest_change_that_bears_on_a_run_stands() {
        use ToolAction::{Add, Remove};
        use ToolScope::{Conversation, Turn};
        let changes = [
            change("a.x", Add, Conversation, None),
            change("a.y", Remove, Conversation, None),
            change("a.y", Add, Conversation, None),
            change("a.z", Add, Turn, Some("2")),
            change("a.x", Remove, Conversation, None),
        ];
        let own = LiveTools::of(
            &changes,
            Some(&RunId::parse(&format!("r_{:0>26}", 1)).unwrap()),
            false,
        );
        assert_eq!(own.added, ["a.y"]);
        assert_eq!(own.removed, ["a.x"]);
        let called = LiveTools::of(
            &changes,
            Some(&RunId::parse(&format!("r_{:0>26}", 2)).unwrap()),
            true,
        );
        assert_eq!(called.added, ["a.z"], "not the conversation's additions");
        assert_eq!(called.removed, ["a.x"]);
        assert!(standing_removal(&changes, "a.x").is_some());
        assert!(standing_removal(&changes, "a.y").is_none());
    }
}
