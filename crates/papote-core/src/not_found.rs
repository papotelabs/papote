//! What a "not found" error did not find, so the shell can tell the cases apart without
//! reading the message: `data.reason` of the `-32001` error (wiki: Backend design, As built:
//! the methods).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Why a record or a plugin was not found. One closed list for every method, so the shell's
/// `switch` over it is exhaustive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum NotFoundReason {
    /// No workspace with that slug.
    UnknownWorkspace,
    /// No conversation with that id.
    UnknownConversation,
    /// No turn with that id (a conversation's record points at a turn the store lacks).
    UnknownTurn,
    /// No card with that id.
    UnknownCard,
    /// No plugin with that id (or key) among the plugins found, nor added to the workspace.
    UnknownPlugin,
    /// The plugin is found but not added to the workspace (or was removed from it while the
    /// call ran): it runs nothing and takes no calls there.
    NotAdded,
    /// The plugin is there, but what was named in it is not: a tool it does not offer, a
    /// status item, view or image its manifest does not declare.
    Undeclared,
    /// No saved command output with that id in the conversation (`conversation.output`).
    UnknownOutput,
    /// The saved command output existed, but retention removed it (`conversation.output`).
    OutputRemoved,
    /// No attachment with that id in the conversation (`attachment.get`, `attachment.remove`).
    UnknownAttachment,
    /// No approval level with that id: neither one of Papote's four nor one of the person's.
    UnknownLevel,
    /// No MCP link with that id (the `mcp.*` methods).
    UnknownMcpLink,
    /// No connected account with that id (the `accounts.*` methods): signed out, or never
    /// connected.
    UnknownAccount,
}
