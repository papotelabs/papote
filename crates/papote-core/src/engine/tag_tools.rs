//! `papote.tag` and `papote.list_conversations` in the loop: tagging the calling conversation
//! (its header changes with the call's result), or another conversation of the same workspace
//! by the id the list gives (saved and published as a plugin's tags are,
//! [`Engine::change_tags_of`]).

use super::Engine;
use super::core_tools::{done, failed};
use super::drive::Run;
use super::tools::ToolStep;
use crate::housekeeping::{apply_tags, tag_ops, tag_target};
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::list_conversations::{listed, parse_list};
use crate::plugin::conversation_tags::TagRefusal;
use serde_json::Value;

/// `papote.tag`'s error for a conversation id this workspace does not have: another
/// workspace's reads as none at all, as `papote.read_conversation` answers.
pub(super) fn unknown_conversation(id: &ConversationId) -> String {
    format!(
        "unknown conversation {id}: this workspace has none with that id (papote.list_conversations \
         lists its conversations)"
    )
}

/// `papote.tag`'s error for another conversation, called outside any workspace.
pub(super) const OUTSIDE_A_WORKSPACE: &str =
    "a conversation outside any workspace can tag only itself: leave out `conversation`";

/// `papote.tag`'s error for another conversation, called by the teacher, whose only write is
/// `papote.propose_lesson`.
pub(super) const TEACHER_TAGS_ITSELF: &str =
    "the teacher tags only its own conversation: leave out `conversation`";

impl Engine {
    /// `papote.tag`: the calling conversation's tags, or another's of its workspace when the
    /// call names one (`conversation`).
    pub(super) async fn tag_tool(&self, run: &Run, input: &Value) -> ToolStep {
        match tag_target(input) {
            Ok(Some(id)) if id != run.conv.id => self.tag_other(run, &id, input).await,
            Ok(_) => self.tag_own(run, input),
            Err(e) => failed(e),
        }
    }

    /// The calling conversation's header with its new tags; unchanged tags save nothing.
    fn tag_own(&self, run: &Run, input: &Value) -> ToolStep {
        match apply_tags(&run.conv.tags, input) {
            Ok((tags, text)) if tags == run.conv.tags => done(text),
            Ok((tags, text)) => {
                let mut conv = run.conv.clone();
                conv.tags = tags;
                conv.updated_at = self.ports.clock.now();
                ToolStep::Header {
                    content: text,
                    conv: Box::new(conv),
                }
            }
            Err(e) => failed(e),
        }
    }

    /// Conversation `id`'s tags, another of the caller's workspace: saved and published at
    /// once, or handed to the loop that runs a turn there ([`Engine::change_tags_of`]). Its
    /// result names the conversation, then its tags now. A conversation that is gone, of another
    /// workspace or an automation's hidden run (read only, in no list) is unknown.
    async fn tag_other(&self, run: &Run, id: &ConversationId, input: &Value) -> ToolStep {
        let Some(ws) = &run.conv.workspace else {
            return failed(OUTSIDE_A_WORKSPACE);
        };
        if run.choice.agent == crate::learn::TEACHER {
            return failed(TEACHER_TAGS_ITSELF);
        }
        let ops = match tag_ops(input) {
            Ok(ops) => ops,
            Err(e) => return failed(e),
        };
        match self.listed_conversation(ws, id).await {
            Ok(true) => {}
            Ok(false) => return failed(unknown_conversation(id)),
            Err(e) => return failed(e),
        }
        let judge = |now: &[String]| apply_tags(now, input).map_err(TagRefusal::Invalid);
        match self.change_tags_of(ws, id, &ops, judge).await {
            Ok(text) => done(format!("{id}: {text}")),
            Err(TagRefusal::NoCaller) => failed(unknown_conversation(id)),
            Err(e) => failed(e.to_string()),
        }
    }

    /// Whether conversation `id` is one of `ws`'s list: not gone, not another workspace's,
    /// not an automation's hidden run.
    async fn listed_conversation(
        &self,
        ws: &WorkspaceSlug,
        id: &ConversationId,
    ) -> Result<bool, String> {
        let conv = self
            .ports
            .store
            .conversation(id)
            .await
            .map_err(|e| e.to_string())?;
        Ok(conv.is_some_and(|c| c.workspace.as_ref() == Some(ws) && c.automation.is_none()))
    }

    /// `papote.list_conversations`: `ws`'s conversations as its list shows them, filtered and
    /// paged.
    pub(super) async fn list_conversations_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> ToolStep {
        let query = match parse_list(input) {
            Ok(q) => q,
            Err(e) => return failed(e),
        };
        match self.ports.store.conversations(ws).await {
            Ok(all) => done(listed(all, &query, &run.conv.id)),
            Err(e) => failed(e.to_string()),
        }
    }
}
