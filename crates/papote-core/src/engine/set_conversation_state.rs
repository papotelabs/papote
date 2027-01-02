//! `papote.set_conversation_state` ([`crate::set_conversation_state`]) in the loop: another
//! conversation of the caller's workspace is reopened, marked done or ended by
//! [`Engine::set_state`], the person's own way, so its rules hold: refused while a turn runs or
//! a card waits there, an ended conversation is reopened and not marked done, and the state it
//! already has changes nothing. The calling conversation is refused before anything is read:
//! it is held by its own turn, and ends itself with `papote.close`.

use super::core_tools::{done, failed};
use super::drive::Run;
use super::tag_tools::unknown_conversation;
use super::tools::ToolStep;
use super::{Engine, EngineError};
use crate::ids::WorkspaceSlug;
use crate::set_conversation_state::{SELF_REFUSED, busy, parse_state_change, state_set};
use serde_json::Value;

/// The error for the teacher, whose only write is `papote.propose_lesson`.
const TEACHER_SETS_NONE: &str = "the teacher does not change the state of conversations";

impl Engine {
    /// `papote.set_conversation_state` in the workspace `ws`.
    pub(super) async fn set_conversation_state_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> ToolStep {
        let change = match parse_state_change(input) {
            Ok(change) => change,
            Err(e) => return failed(e),
        };
        let id = &change.conversation;
        if *id == run.conv.id {
            return failed(SELF_REFUSED);
        }
        if run.choice.agent == crate::learn::TEACHER {
            return failed(TEACHER_SETS_NONE);
        }
        if let Err(e) = self.listed_or_unknown(ws, id).await {
            return failed(e);
        }
        match self
            .set_state_by(id, change.state, Some(&run.conv.id))
            .await
        {
            Ok(conv) => {
                let title = crate::card_text::visible(&conv.title);
                done(state_set(&conv.id, &title, conv.state))
            }
            Err(EngineError::Busy) => failed(busy(id)),
            // Deleted between the check and the change.
            Err(EngineError::NotFound { .. }) => failed(unknown_conversation(id)),
            Err(EngineError::Conflict(why) | EngineError::Invalid(why)) => {
                failed(format!("refused: {why}"))
            }
            Err(e) => failed(e.to_string()),
        }
    }
}
