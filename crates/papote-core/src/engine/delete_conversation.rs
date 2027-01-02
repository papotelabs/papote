//! `papote.delete_conversation` ([`crate::delete_conversation`]) in the loop: another
//! conversation of the caller's workspace is deleted by [`Engine::delete`], the person's own
//! way: hidden at once, refused while a turn runs there, and purged once the undo window has
//! passed, which the engine's [`super::PurgeTimer`] is told of as for any deletion. The calling
//! conversation is refused before anything is read: an agent never deletes the conversation it
//! runs in.

use super::core_tools::{done, failed};
use super::drive::Run;
use super::tag_tools::unknown_conversation;
use super::tools::ToolStep;
use super::{Engine, EngineError};
use crate::delete_conversation::{SELF_REFUSED, busy, deleted, parse_delete};
use crate::ids::WorkspaceSlug;
use serde_json::Value;

/// The error for the teacher, whose only write is `papote.propose_lesson`.
const TEACHER_DELETES_NONE: &str = "the teacher does not delete conversations";

impl Engine {
    /// `papote.delete_conversation` in the workspace `ws`.
    pub(super) async fn delete_conversation_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> ToolStep {
        let id = match parse_delete(input) {
            Ok(id) => id,
            Err(e) => return failed(e),
        };
        if id == run.conv.id {
            return failed(SELF_REFUSED);
        }
        if run.choice.agent == crate::learn::TEACHER {
            return failed(TEACHER_DELETES_NONE);
        }
        let conv = match self.listed_or_unknown(ws, &id).await {
            Ok(conv) => conv,
            Err(e) => return failed(e),
        };
        match self.delete_by(&id, Some(&run.conv.id)).await {
            Ok(()) => done(deleted(&id, &crate::card_text::visible(&conv.title))),
            Err(EngineError::Busy) => failed(busy(&id)),
            // Deleted by someone else between the check and the deletion.
            Err(EngineError::NotFound { .. }) => failed(unknown_conversation(&id)),
            Err(EngineError::Conflict(why)) => failed(format!("refused: {why}")),
            Err(e) => failed(e.to_string()),
        }
    }
}
