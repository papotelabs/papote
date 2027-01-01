//! What the approval level judges a call of a tool by (wiki: Core tools and cards › The
//! confirmation gate, "Core tools through the gate"). A plugin's or a link's tool is judged as
//! `tool:<name>` at its size, and so are `papote.restart_plugin` and the core tools that change
//! conversations, workspaces or plugin sources ([`core_tool_size`]); the other core tools are
//! not: most are judged by an act of their own that the call's arguments name
//! (`papote.set_settings` is `settings.change:<setting>`), four show the person's own card on
//! every level but one that never asks, and the rest, which only read or act on the calling
//! conversation, are not judged at all. What the Tools list, the request card and adding
//! a tool say of a tool's calls follows this, so they describe the check that runs.

use crate::add_plugin_source::{ADD_PLUGIN_SOURCE, RELOAD_PLUGIN_SOURCE};
use crate::agent_defaults_tool::SET_AGENT_DEFAULTS;
use crate::call_agent::CALL_AGENT;
use crate::card::CORE_OWNER;
use crate::command::input::RUN_TRIMMED;
use crate::conversation_level_tool::SET_CONVERSATION_LEVEL;
use crate::create_workspace::CREATE_WORKSPACE;
use crate::delete_conversation::DELETE_CONVERSATION;
use crate::delete_workspace::DELETE_WORKSPACE;
use crate::edit_conversation::EDIT_CONVERSATION;
use crate::global_settings_tool::SET_GLOBAL_SETTINGS;
use crate::link_mcp::LINK_MCP;
use crate::permission_tools::REQUEST_PERMISSION;
use crate::prepared_tools::{DELETE_PREPARED, SET_PREPARED};
use crate::propose::PROPOSE_PLUGIN;
use crate::read_activity::READ_ACTIVITY;
use crate::request_tool::REQUEST_TOOL;
use crate::restart_plugin::RESTART_PLUGIN;
use crate::security_settings_tool::SET_SECURITY_SETTINGS;
use crate::send_message::SEND_MESSAGE;
use crate::set_conversation_state::SET_CONVERSATION_STATE;
use crate::settings_tool::SET_SETTINGS;
use crate::start_tools::{CLOSE_CONVERSATION, STOP_CONVERSATION, WAIT_CONVERSATION};

/// How a call of a tool is judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallGate {
    /// As `tool:<name>`, at the tool's size: a plugin's or a link's tool,
    /// `papote.restart_plugin`.
    Tool,
    /// As an act its arguments name, of the kind of this glob (`settings.change:*`): what the
    /// level answers depends on the call.
    Act(&'static str),
    /// As a large act its arguments name, of the kind of this glob, and never without the
    /// person but on a level that never asks: a level that denies it refuses the call, one that
    /// never asks lets it through, and any other answer, Allow included, asks on the gate's
    /// card (`papote.set_security_settings`).
    AskAct(&'static str),
    /// On the person's own card at every level but one that never asks, where it goes ahead
    /// unless a Deny of `tool:<name>` refuses it (`papote.propose_plugin`,
    /// `papote.send_message`, which a conversation the caller started on its level judges by
    /// `conversation.child:send` instead; `papote.link_mcp`, whose card the person fills in,
    /// always shows).
    Card,
    /// Not at all: the level is not asked (`papote.get_settings`, `papote.ask`).
    None,
}

impl CallGate {
    /// The act's kind as the card names it (`settings.change:…`); `None` but for
    /// [`CallGate::Act`] and [`CallGate::AskAct`].
    pub fn act_family(self) -> Option<String> {
        match self {
            CallGate::Act(glob) | CallGate::AskAct(glob) => {
                Some(format!("{}…", glob.trim_end_matches('*')))
            }
            _ => None,
        }
    }
}

/// Whether `name` is a core tool that changes conversations, workspaces or plugin sources, whose
/// every call is judged as the act `tool:<name>` at the size the Risk sizes table gives it
/// ([`crate::permission_items::RiskSizes::size_of`]: the person's row, else Papote's own size
/// for the tool), as a plugin's tool is. A reload of a source whose plugin has a native backend
/// is large whatever the table says ([`crate::engine`]'s core gate raises it).
pub fn is_judged_core_tool(name: &str) -> bool {
    matches!(
        name,
        DELETE_CONVERSATION
            | EDIT_CONVERSATION
            | SET_CONVERSATION_STATE
            | CREATE_WORKSPACE
            | RELOAD_PLUGIN_SOURCE
            | READ_ACTIVITY
            | DELETE_PREPARED
    )
}

/// The gate of a call of the dotted tool `name` (`git.push`, `papote.set_settings`), as the
/// engine applies it ([`crate::engine`]'s `core_tool`, `command_tool` and `plugin_call_step`).
pub fn call_gate(name: &str) -> CallGate {
    match name {
        RESTART_PLUGIN => CallGate::Tool,
        // The agents' defaults are settings too (`settings.change:agentDefaults`), and so are
        // Papote's own, by area (`settings.change:experimental`).
        SET_SETTINGS | SET_AGENT_DEFAULTS | SET_GLOBAL_SETTINGS => {
            CallGate::Act("settings.change:*")
        }
        // The workspace's presets (`settings.change:preparedConversations`); a prompt naming
        // `env.*` asks on every level that asks at all ([`crate::prepared_tools::must_ask`]).
        SET_PREPARED => CallGate::Act("settings.change:*"),
        // Which level the conversation runs on (`settings.change:approvalLevels`, always
        // large); a move to a level that lets more through asks whatever the answer.
        SET_CONVERSATION_LEVEL => CallGate::Act("settings.change:*"),
        // The security settings, by area (`settings.change:riskSizes`): always large, and the
        // person's to confirm on every level that asks at all.
        SET_SECURITY_SETTINGS => CallGate::AskAct("settings.change:*"),
        // Modes `nested`, `handoff` and `start` (`agent.call:<way>:<agent>`); a `new`
        // conversation is not judged.
        CALL_AGENT => CallGate::Act("agent.call:*"),
        RUN_TRIMMED => CallGate::Act("program:*"),
        REQUEST_PERMISSION => CallGate::Act("plugin.grant:*"),
        REQUEST_TOOL => CallGate::Act("tool.add:*"),
        // A locked row: it asks on every level that asks at all.
        DELETE_WORKSPACE => CallGate::Act("workspace.delete:*"),
        // Only a conversation the caller started: `conversation.child:wait|stop|close`.
        WAIT_CONVERSATION | STOP_CONVERSATION | CLOSE_CONVERSATION => {
            CallGate::Act("conversation.child:*")
        }
        ADD_PLUGIN_SOURCE | PROPOSE_PLUGIN | LINK_MCP | SEND_MESSAGE => CallGate::Card,
        _ if is_judged_core_tool(name) => CallGate::Tool,
        _ if name.split_once('.').is_some_and(|(o, _)| o == CORE_OWNER) => CallGate::None,
        _ => CallGate::Tool,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use crate::permission_items::Item;

    #[test]
    fn a_core_tool_is_judged_by_its_own_act_and_a_plugins_by_tool() {
        assert_eq!(call_gate("git.push"), CallGate::Tool);
        assert_eq!(call_gate(RESTART_PLUGIN), CallGate::Tool);
        for name in [
            DELETE_CONVERSATION,
            EDIT_CONVERSATION,
            SET_CONVERSATION_STATE,
            RELOAD_PLUGIN_SOURCE,
            CREATE_WORKSPACE,
            READ_ACTIVITY,
        ] {
            assert_eq!(call_gate(name), CallGate::Tool, "{name}");
        }
        assert!(is_judged_core_tool(DELETE_CONVERSATION));
        assert!(!is_judged_core_tool("git.push"));
        // Their size is the Risk sizes table's, Papote's own row when the person set none.
        let shipped = crate::permission_items::RiskSizes::shipped();
        let size = |name: &str| shipped.size_of(&Item::parse(&format!("tool:{name}")).unwrap());
        assert_eq!(
            size(DELETE_CONVERSATION),
            crate::permission_items::Size::Large
        );
        assert_eq!(
            size(EDIT_CONVERSATION),
            crate::permission_items::Size::Medium
        );
        assert_eq!(
            size(RELOAD_PLUGIN_SOURCE),
            crate::permission_items::Size::Small
        );
        // Reading the feed is a permission of its own, medium, like reading a conversation.
        assert_eq!(size(READ_ACTIVITY), crate::permission_items::Size::Medium);
        assert_eq!(call_gate(SET_SETTINGS), CallGate::Act("settings.change:*"));
        assert_eq!(
            call_gate(SET_AGENT_DEFAULTS),
            CallGate::Act("settings.change:*")
        );
        assert_eq!(call_gate(PROPOSE_PLUGIN), CallGate::Card);
        assert_eq!(call_gate(SEND_MESSAGE), CallGate::Card);
        assert_eq!(call_gate("papote.get_settings"), CallGate::None);
        assert_eq!(call_gate("papote.get_agent_defaults"), CallGate::None);
        assert_eq!(
            call_gate(SET_GLOBAL_SETTINGS),
            CallGate::Act("settings.change:*")
        );
        assert_eq!(call_gate("papote.get_global_settings"), CallGate::None);
        assert_eq!(
            call_gate(SET_SECURITY_SETTINGS),
            CallGate::AskAct("settings.change:*")
        );
        assert_eq!(call_gate("papote.get_security_settings"), CallGate::None);
        assert_eq!(
            call_gate(SET_CONVERSATION_LEVEL),
            CallGate::Act("settings.change:*")
        );
        assert_eq!(
            call_gate(SET_SECURITY_SETTINGS).act_family().as_deref(),
            Some("settings.change:…")
        );
        assert_eq!(
            call_gate(SET_SETTINGS).act_family().as_deref(),
            Some("settings.change:…")
        );
    }

    #[test]
    fn every_act_glob_is_a_glob_item() {
        for name in [
            SET_SETTINGS,
            SET_AGENT_DEFAULTS,
            SET_GLOBAL_SETTINGS,
            SET_SECURITY_SETTINGS,
            SET_CONVERSATION_LEVEL,
            CALL_AGENT,
            RUN_TRIMMED,
            REQUEST_PERMISSION,
            REQUEST_TOOL,
            DELETE_WORKSPACE,
            WAIT_CONVERSATION,
            STOP_CONVERSATION,
            CLOSE_CONVERSATION,
        ] {
            let (CallGate::Act(glob) | CallGate::AskAct(glob)) = call_gate(name) else {
                panic!("{name} has no act")
            };
            assert!(Item::parse(glob).is_ok_and(|i| i.is_glob()), "{glob}");
        }
    }
}
