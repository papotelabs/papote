//! The `conversation.setTags` method: the person replaces a conversation's whole tag list, by
//! the rules of the core tool `papote.tag` (lower case, each run of white space one `-`, 1 to 32
//! characters each, duplicates dropped) and at most 12, or refused whole. Works in a workspace
//! or outside any.
//!
//! The header is published as for tags set by `papote.tag`: on `conversation/<id>`
//! (`set ["conversation"]`), on `conversations` and on the workspace's topic
//! (`set ["conversations", id]`). The patches precede the result; none when the list is the one
//! it already has. While a turn runs the list is handed to it and published at its next save.
//!
//! Codes: `-32602` for a refused list (a tag empty or too long once normalised, more than 12)
//! or unknown params; `-32001` for an unknown conversation; `-32002` for an automation's hidden
//! run, which is read only.

use crate::methods::App;
use crate::rpc::{RpcError, parse_params, to_json};
use papote_core::ids::ConversationId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `conversation.setTags` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ConversationSetTagsParams {
    /// The conversation.
    pub conversation: ConversationId,
    /// Its whole new tag list, replacing the old one; `[]` removes every tag.
    pub tags: Vec<String>,
}

/// `conversation.setTags` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConversationSetTagsResult {
    /// The tags as kept: normalised, deduplicated, in the order given.
    pub tags: Vec<String>,
}

impl App {
    pub(crate) async fn conversation_set_tags(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationSetTagsParams = parse_params(params)?;
        let tags = self
            .engine
            .set_conversation_tags(&p.conversation, &p.tags)
            .await?;
        to_json(ConversationSetTagsResult { tags })
    }
}
