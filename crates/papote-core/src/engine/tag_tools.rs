//! `papote.tag` and `papote.list_conversations` in the loop: tagging the calling conversation
//! (its header changes with the call's result), or a conversation it started, by id (saved and
//! published as a plugin's tags are, [`Engine::change_tags_of`]). Any other conversation is
//! `papote.edit_conversation`'s.

use super::Engine;
use super::core_tools::{done, failed};
use super::drive::Run;
use super::tools::ToolStep;
use crate::conversation::Conversation;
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
    /// `papote.tag`: the calling conversation's tags, or those of a conversation it started
    /// when the call names one (`conversation`).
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

    /// Conversation `id`'s tags, one the caller started: saved and published at once, or handed
    /// to the loop that runs a turn there ([`Engine::change_tags_of`]). Its result names the
    /// conversation, then its tags now. A conversation that is gone, of another workspace or an
    /// automation's hidden run (read only, in no list) is unknown; one the caller did not start
    /// is refused ([`Engine::started_by_caller`]).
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
        if let Err(e) = self.started_by_caller(run, ws, id, "papote.tag").await {
            return failed(e);
        }
        let judge = |now: &[String]| apply_tags(now, input).map_err(TagRefusal::Invalid);
        match self.change_tags_of(ws, id, &ops, judge).await {
            Ok(text) => done(format!("{id}: {text}")),
            Err(TagRefusal::NoCaller) => failed(unknown_conversation(id)),
            Err(e) => failed(e.to_string()),
        }
    }

    /// Whether conversation `id`, which `tool` (`papote.tag`, `papote.rename`) is to change, is
    /// one the calling conversation started: one of `ws`'s list whose `prepared_by` is the
    /// caller (`papote.call_agent` in mode `new`, also from a called agent's run in it). The
    /// error is the result text: unknown for a conversation that is gone, another workspace's
    /// or an automation's hidden run, else a pointer to `papote.edit_conversation` for one the
    /// caller did not start.
    pub(super) async fn started_by_caller(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        id: &ConversationId,
        tool: &str,
    ) -> Result<(), String> {
        let conv = self
            .ports
            .store
            .conversation(id)
            .await
            .map_err(|e| e.to_string())?
            .filter(|c| c.workspace.as_ref() == Some(ws) && c.automation.is_none())
            .ok_or_else(|| unknown_conversation(id))?;
        if conv
            .prepared_by
            .as_ref()
            .is_some_and(|p| p.conversation == run.conv.id)
        {
            return Ok(());
        }
        Err(format!(
            "{tool} changes only this conversation and the ones it started, and {id} is neither: \
             papote.edit_conversation changes the title and tags of any other conversation of \
             this workspace, when your tools have it (papote.request_tool adds it)"
        ))
    }

    /// Whether conversation `id` is one of `ws`'s list: not gone, not another workspace's,
    /// not an automation's hidden run.
    pub(super) async fn listed_conversation(
        &self,
        ws: &WorkspaceSlug,
        id: &ConversationId,
    ) -> Result<bool, String> {
        Ok(self.listed(ws, id).await?.is_some())
    }

    /// Conversation `id` when it is one of `ws`'s list ([`Engine::listed_conversation`]), for a
    /// tool that changes another conversation by id; else its error for the caller, the same
    /// for a conversation that is gone, another workspace's and an automation's hidden run.
    pub(super) async fn listed_or_unknown(
        &self,
        ws: &WorkspaceSlug,
        id: &ConversationId,
    ) -> Result<Conversation, String> {
        self.listed(ws, id)
            .await?
            .ok_or_else(|| unknown_conversation(id))
    }

    async fn listed(
        &self,
        ws: &WorkspaceSlug,
        id: &ConversationId,
    ) -> Result<Option<Conversation>, String> {
        let conv = self
            .ports
            .store
            .conversation(id)
            .await
            .map_err(|e| e.to_string())?;
        Ok(conv.filter(|c| c.workspace.as_ref() == Some(ws) && c.automation.is_none()))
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
