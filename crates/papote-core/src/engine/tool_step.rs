//! What a tool call's step answers ([`ToolStep`]) and the helpers that build one.

use crate::card::{CORE_OWNER, Card};
use crate::conversation::Conversation;
use crate::message::{ToolFailure, ToolImage};
use crate::plugin::names::PluginId;

pub(super) enum ToolStep {
    /// The call's result.
    Done { content: String, is_error: bool },
    /// The call's result with images beside its text, tied to its message (an answer's).
    Pictured {
        content: String,
        images: Vec<ToolImage>,
    },
    /// The call's error result, of a kind the shell acts on (the secret store locked).
    FailedWith {
        content: String,
        failure: ToolFailure,
    },
    /// A plugin's tool: call it through the host.
    Plugin { plugin: PluginId, tool: String },
    /// An MCP link's tool: call its server ([`super::Engine::call_link`]).
    Link(Box<super::links::LinkCall>),
    /// A command the core checked: run it ([`super::Engine::run_command`]), raced against Stop.
    Command(Box<super::command::CommandPlan>),
    /// A `papote.call_agent` checked (and confirmed where asked): a nested run or a handoff
    /// ([`super::Engine::run_agent_call`]).
    Agent(Box<crate::call_agent::CallPlan>),
    /// The call's result and a card that waits for nobody, saved with it.
    Shown { content: String, card: Box<Card> },
    /// The call's result and a card that waits for nobody, with the attachments kept for it:
    /// all are tied to the result's message in its commit (`papote.show_file`).
    ShownKept {
        content: String,
        card: Box<Card>,
        kept: Vec<crate::ids::AttachmentId>,
    },
    /// The call's result and the conversation's header it changed, saved with it.
    Header {
        content: String,
        conv: Box<Conversation>,
    },
    /// Show this card and wait.
    Show(Box<Card>),
    /// A card is already pending for this call: keep waiting.
    StillWaiting,
}

/// The plugin and bare tool of a dotted plugin tool name (`demo.roll_dice`); `None` for the
/// core's own (`papote.*`) and for a name that is not a plugin's.
pub(super) fn plugin_tool(name: &str) -> Option<(PluginId, String)> {
    let (plugin, tool) = name.split_once('.')?;
    if plugin == CORE_OWNER {
        return None;
    }
    Some((PluginId::parse(plugin).ok()?, tool.to_owned()))
}

pub(super) fn unknown(name: &str) -> ToolStep {
    ToolStep::error(format!("unknown tool: {name}"))
}

impl ToolStep {
    /// The call's error result.
    pub(super) fn error(content: impl Into<String>) -> Self {
        ToolStep::Done {
            content: content.into(),
            is_error: true,
        }
    }

    /// The call's result, not an error.
    pub(super) fn ok(content: impl Into<String>) -> Self {
        ToolStep::Done {
            content: content.into(),
            is_error: false,
        }
    }
}
