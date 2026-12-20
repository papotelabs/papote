//! `papote.edit_conversation` ([`crate::edit_conversation`]) in the loop: the title and the tags
//! of a conversation of the caller's workspace, whoever started it. The title and the tags go
//! the way `papote.rename` and `papote.tag` take for another conversation
//! ([`Engine::offer_title_to`], [`Engine::change_tags_of`]); the caller's own id changes the
//! calling conversation's header with the call's result, as those two do. Every check is made
//! before anything is changed, so a refused call changes neither.

use super::Engine;
use super::core_tools::{done, failed};
use super::drive::Run;
use super::tag_tools::unknown_conversation;
use super::tools::ToolStep;
use crate::edit_conversation::{Edit, edited, parse_edit};
use crate::housekeeping::{apply_tags, tag_ops};
use crate::ids::WorkspaceSlug;
use crate::plugin::conversation_tags::TagRefusal;
use serde_json::Value;

/// The error for the teacher, whose only write is `papote.propose_lesson`.
const TEACHER_EDITS_NONE: &str = "the teacher does not edit conversations";

impl Engine {
    /// `papote.edit_conversation` in the workspace `ws`.
    pub(super) async fn edit_conversation_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> ToolStep {
        let edit = match parse_edit(input) {
            Ok(edit) => edit,
            Err(e) => return failed(e),
        };
        if run.choice.agent == crate::learn::TEACHER {
            return failed(TEACHER_EDITS_NONE);
        }
        if edit.conversation == run.conv.id {
            return self.edit_own(run, &edit);
        }
        match self.listed_conversation(ws, &edit.conversation).await {
            Ok(true) => {}
            Ok(false) => return failed(unknown_conversation(&edit.conversation)),
            Err(e) => return failed(e),
        }
        self.edit_other(ws, edit).await
    }

    /// The calling conversation's header with the new title and tags.
    fn edit_own(&self, run: &Run, edit: &Edit) -> ToolStep {
        let mut conv = run.conv.clone();
        if let Some(params) = &edit.tags {
            match apply_tags(&conv.tags, params) {
                Ok((tags, _)) => conv.tags = tags,
                Err(e) => return failed(e),
            }
        }
        if let Some(title) = &edit.title {
            conv.title = title.clone();
        }
        conv.updated_at = self.ports.clock.now();
        ToolStep::Header {
            content: edited(&conv.id, &conv.title, &conv.tags),
            conv: Box::new(conv),
        }
    }

    /// Another conversation of `ws`: the tags, then the title. The answer is built from what
    /// the changes gave, not from the saved row: a conversation that runs a turn saves them
    /// from its loop, later.
    async fn edit_other(&self, ws: &WorkspaceSlug, edit: Edit) -> ToolStep {
        let id = &edit.conversation;
        let mut tags_now = None;
        let mut left_out = String::new();
        if let Some(params) = &edit.tags {
            let ops = match tag_ops(params) {
                Ok(ops) => ops,
                Err(e) => return failed(e),
            };
            let judge = |now: &[String]| {
                apply_tags(now, params)
                    .map(|(tags, text)| (tags.clone(), (tags, text)))
                    .map_err(TagRefusal::Invalid)
            };
            match self.change_tags_of(ws, id, &ops, judge).await {
                Ok((tags, text)) => {
                    if let Some((_, rest)) = text.split_once('\n') {
                        left_out = format!("\n{rest}");
                    }
                    tags_now = Some(tags);
                }
                Err(TagRefusal::NoCaller) => return failed(unknown_conversation(id)),
                Err(e) => return failed(e.to_string()),
            }
        }
        if let Some(title) = &edit.title {
            match self.offer_title_to(id, title.clone()).await {
                Ok(true) => {}
                Ok(false) => return failed(unknown_conversation(id)),
                Err(e) => return failed(e.to_string()),
            }
        }
        let conv = match self.ports.store.conversation(id).await {
            Ok(Some(conv)) => conv,
            Ok(None) => return failed(unknown_conversation(id)),
            Err(e) => return failed(e.to_string()),
        };
        let title = edit.title.unwrap_or(conv.title);
        let tags = tags_now.unwrap_or(conv.tags);
        done(format!("{}{left_out}", edited(id, &title, &tags)))
    }
}
