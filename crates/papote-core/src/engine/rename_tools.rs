//! `papote.rename` in the loop: titling the calling conversation (its header changes with the
//! call's result), or a conversation it started, by id (any other is
//! `papote.edit_conversation`'s). That one's title is saved and published at once, or,
//! while a loop drives a turn there, handed to that loop as an auto title is
//! ([`Engine::offer_title_to`]), so its next save does not write the old title back.

use super::Engine;
use super::core_tools::{done, failed};
use super::drive::Run;
use super::signal::TitleOffer;
use super::tag_tools::unknown_conversation;
use super::tools::ToolStep;
use crate::housekeeping::{parse_title, rename_target, renamed};
use crate::ids::ConversationId;
use crate::title_marks::plain_title;
use serde_json::Value;

/// `papote.rename`'s error for another conversation, called outside any workspace.
const OUTSIDE_RENAMES_ITSELF: &str =
    "a conversation outside any workspace can rename only itself: leave out `conversation`";

/// `papote.rename`'s error for another conversation, called by the teacher.
const TEACHER_RENAMES_ITSELF: &str =
    "the teacher renames only its own conversation: leave out `conversation`";

impl Engine {
    /// `papote.rename`: the calling conversation's header with its new title, or a
    /// conversation it started when the call names one (`conversation`).
    pub(super) async fn rename_tool(&self, run: &Run, input: &Value) -> ToolStep {
        let target = match rename_target(input) {
            Ok(target) => target,
            Err(e) => return failed(e),
        };
        // An agent's title is shown as plain text: its Markdown marks go.
        let title = match parse_title(input).and_then(|t| plain_title(&t)) {
            Ok(title) => title,
            Err(e) => return failed(e),
        };
        match target {
            Some(id) if id != run.conv.id => self.rename_other(run, &id, title).await,
            _ => {
                let mut conv = run.conv.clone();
                conv.title = title;
                conv.updated_at = self.ports.clock.now();
                ToolStep::Header {
                    content: renamed(&conv.title),
                    conv: Box::new(conv),
                }
            }
        }
    }

    /// Conversation `id`'s title, one the caller started. Its result names the conversation,
    /// then the title. A conversation that is gone, of another workspace or an automation's
    /// hidden run (read only, in no list) is unknown; one the caller did not start is refused.
    async fn rename_other(&self, run: &Run, id: &ConversationId, title: String) -> ToolStep {
        let Some(ws) = &run.conv.workspace else {
            return failed(OUTSIDE_RENAMES_ITSELF);
        };
        if run.choice.agent == crate::learn::TEACHER {
            return failed(TEACHER_RENAMES_ITSELF);
        }
        if let Err(e) = self.started_by_caller(run, ws, id, "papote.rename").await {
            return failed(e);
        }
        match self.offer_title_to(id, title.clone()).await {
            Ok(true) => done(format!("{id}: {}", renamed(&title))),
            Ok(false) => failed(unknown_conversation(id)),
            Err(e) => failed(e.to_string()),
        }
    }

    /// Gives conversation `id` `title`: handed to the loop that drives a turn there, as the
    /// title it has as saved (that loop puts it in its record while the conversation still has
    /// that title), else saved and published here, the conversation held. `false` for a
    /// conversation that is gone.
    pub(super) async fn offer_title_to(
        &self,
        id: &ConversationId,
        title: String,
    ) -> Result<bool, super::EngineError> {
        loop {
            let signals = match self.hold_when_free(id, None).await {
                Ok(_hold) => {
                    let Some(conv) = self.ports.store.conversation(id).await? else {
                        return Ok(false);
                    };
                    if conv.title == title {
                        return Ok(true);
                    }
                    let offer = TitleOffer {
                        placeholder: conv.title,
                        title,
                    };
                    return self.save_title(id, Some(&offer), 0).await.map(|_| true);
                }
                Err(Some(signals)) => signals,
                Err(None) => {
                    return Err(super::EngineError::Conflict(
                        super::shutdown::STOPPING.into(),
                    ));
                }
            };
            let Some(conv) = self.ports.store.conversation(id).await? else {
                return Ok(false);
            };
            if conv.title == title {
                return Ok(true);
            }
            let offer = TitleOffer {
                placeholder: conv.title.clone(),
                title: title.clone(),
            };
            if signals.offer_title(Some(offer), 0) {
                self.publish_title(&conv, &title);
                return Ok(true);
            }
            // The loop is done saving: once it let go, the conversation is held here.
            signals.ended.wait().await;
        }
    }
}
