//! The `conversation.rename` method: the person gives a conversation a title, by the rules of
//! the core tool `papote.rename` (trimmed, one line of 1 to 60 characters, not quoted, no final
//! full stop). Works in a workspace or outside any.
//!
//! The header is published as for a title set by `papote.rename`: on `conversation/<id>`
//! (`set ["conversation"]`), on `conversations` and on the workspace's topic
//! (`set ["conversations", id]`). The patches precede the result; none when the title is the
//! one it already has.
//!
//! Codes: `-32602` for a refused title (empty, too long, several lines, quoted, ends with a full
//! stop) or unknown params; `-32001` for an unknown conversation; `-32002` while a turn runs or
//! waits on a card.

use crate::methods::App;
use crate::rpc::{RpcError, parse_params, to_json};
use papote_core::conversation::Conversation;
use papote_core::ids::ConversationId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `conversation.rename` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ConversationRenameParams {
    /// The conversation, neither `working` nor `needs-you`.
    pub conversation: ConversationId,
    /// Its new title: trimmed, then 1 to 60 characters on one line.
    pub title: String,
}

/// `conversation.rename` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConversationRenameResult {
    /// The conversation, with its new (trimmed) title.
    pub conversation: Conversation,
}

impl App {
    pub(crate) async fn conversation_rename(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationRenameParams = parse_params(params)?;
        let conversation = self
            .engine
            .rename_conversation(&p.conversation, &p.title)
            .await?;
        to_json(ConversationRenameResult { conversation })
    }
}
