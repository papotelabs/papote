//! The records a conversation holds beside its header: its working folder, who prepared it, where
//! it is to work, and its compactions.

use crate::ids::{ConversationId, MessageId};
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A conversation's own working folder, as the filler of `conversation.workingFolder` made it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkingFolder {
    /// The plugin that made it (the filler then).
    pub plugin: String,
    /// Relative to the workspace folder, `/`-separated, never absolute, never leaving it.
    pub path: String,
    /// The header chip's text.
    pub label: String,
    /// Short Markdown for the chip's popover.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub details: Option<String>,
}

/// Who prepared a conversation with `papote.call_agent` in mode `new`. Its agent, provider,
/// model, effort and approval level are the conversation's own, and the task is its
/// `nextMessage`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PreparedBy {
    /// The conversation whose turn made the call.
    pub conversation: ConversationId,
    /// The agent that made the call: that conversation's, or the called agent of a nested run.
    pub agent: String,
    /// Whether it works in a folder made for another conversation, which that one may end (the
    /// call's `workingFolder: "caller"`, the caller owning its folder or sharing it itself): its
    /// `workingFolder` is then a copy of the caller's, which it does not own (`ownWorkingFolder`
    /// is absent), so it never makes one and cannot end it, and each of its turns first checks
    /// that a conversation still owns the folder. `false` when the caller had no folder, or one
    /// a plugin proposed it in (copied too, with no owner to check), and once this
    /// conversation left the folder for the workspace's.
    pub shared_folder: bool,
    /// Whether the call was mode `start`: the task was sent at once and a turn runs in the
    /// background, on the caller's budget pool ([`super::Turn::pool`]). `false` for a
    /// conversation only prepared (mode `new`), which the person sends. `conversation` is this
    /// one's parent in the spawn tree either way; only a started one is the caller's to control
    /// (`papote.wait_conversation`, `papote.stop_conversation`, `papote.close_conversation`,
    /// `papote.send_message` with no card).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub started: bool,
}

/// Where a conversation an agent prepared is to work, as the person picks it in its review
/// before the task is sent (`conversation.setWorkPlace`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum WorkPlace {
    /// The workspace folder.
    Workspace,
    /// A folder of its own, made by the filler of `conversation.workingFolder` before its first
    /// turn (the shell's `own-pending` until then).
    Own,
    /// The folder of the conversation that prepared it, which it does not own (as
    /// `papote.call_agent`'s `workingFolder: "caller"` gives it).
    Shared,
}

/// Who shrank the model's view in a compaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum CompactedBy {
    /// Papote summarised the messages up to `upTo`; the summary replaces them in what the
    /// model is sent (and an outside agent's session starts afresh from it).
    Papote,
    /// The provider compacted its own session (Claude Code's `/compact`); Papote's view of
    /// the history is unchanged.
    Provider,
}

/// One compaction of a conversation (wiki: Agent protocol › Compaction). The person keeps
/// seeing every message; the shell draws a "Compacted here" divider after `upTo`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Compaction {
    /// The last message it covers.
    pub up_to: MessageId,
    /// Who compacted.
    pub by: CompactedBy,
    /// The summary that stands for the messages up to `upTo`; `null` when the provider
    /// compacted its own session and gave none.
    #[serde(default)]
    pub summary: Option<String>,
    /// The model that did it, `provider/model`.
    pub model: String,
    /// The context's size before, in tokens, when known.
    #[serde(default)]
    #[ts(type = "number | null")]
    pub tokens_before: Option<u64>,
    /// Its cost, in millionths of a US dollar (an estimate on an outside agent).
    #[ts(type = "number")]
    pub cost_micros: u64,
    /// When it was made.
    pub at: Timestamp,
}
