//! The person's review of a conversation an agent prepared (`papote.call_agent` in mode `new`),
//! before its task is sent: rejecting it, and choosing where it works. Its tags, title and
//! choice (agent, provider, model, effort, approval level) are set as any conversation's are
//! ([`Engine::set_tags`], [`Engine::rename_conversation`], [`Engine::choose`]).
//!
//! **Unsent** means it holds no message yet ([`Conversation::message_count`] is 0): the first
//! send saves one with the turn it starts, so once sent both actions are refused.
//!
//! **Rejecting** deletes it as [`Engine::delete`] does, restorable in the same window, then
//! tells the conversation that prepared it through a note at its next step (the notes queue of
//! [`super::refused`], as a rating's): no turn is started for it. The note is in memory, so one
//! not yet sent is lost when the server restarts. An unsent conversation has no folder of its
//! own yet (the filler makes it before the first turn), and a folder it shares is its
//! preparer's, which a deletion leaves alone: nothing is removed.
//!
//! The preparer's `notification` card for the call (the result card of `papote.call_agent` in
//! mode `new`, found by its button's link, [`prepared_link`]) is marked: status `declined`,
//! kept once the conversation is purged, so the shell can say it was rejected. **Restoring** it
//! ([`Engine::restore`], the Undo) clears the mark (status `null` again) and tells the preparer
//! it is back; the rejection's note, when not sent yet, is taken back rather than sent too.

use super::call_new::{callers_folder, has_an_owner};
use super::feedback::one_line;
use super::{Engine, EngineError};
use crate::call_agent::prepared_link;
use crate::card::{CORE_OWNER, Card, CardBody, CardStatus};
use crate::conversation::{Conversation, ConversationState, PreparedBy, WorkPlace};
use crate::feedback::clean_comment;
use crate::housekeeping::person_tags;
use crate::ids::ConversationId;
use crate::notify::{NotificationData, NotifyAction};
use crate::store::ChangeSet;

impl Engine {
    /// Rejects conversation `id`, prepared by an agent and its task unsent: deleted, undoable
    /// for [`Engine::undo_window_ms`] like [`Engine::delete`], its preparer's card for the call
    /// marked `declined`, and the conversation that prepared it told at its next step, with
    /// the person's `reason` (trimmed; blank is none). Errors: `NotFound` for an unknown
    /// conversation; `Invalid` for one no agent prepared, or a reason over
    /// [`crate::feedback::MAX_FEEDBACK_COMMENT`] characters; `Conflict` once its task was sent;
    /// `Busy` while another action holds it.
    pub async fn reject_prepared(
        &self,
        id: &ConversationId,
        reason: Option<&str>,
    ) -> Result<(), EngineError> {
        let reason =
            clean_comment(reason).map_err(|e| EngineError::Invalid(format!("reason: {e}")))?;
        let (conv, by) = {
            let _hold = self.hold(id)?;
            let conv = self.conversation(id).await?;
            let by = unsent_task(&conv)?.clone();
            self.delete_held(&conv).await?;
            (conv, by)
        };
        // Gone meanwhile (deleted too): nobody to tell, and a note would outlive its purge.
        if self
            .ports
            .store
            .conversation(&by.conversation)
            .await?
            .is_some()
        {
            if let Some(card) = self.prepared_card(&conv, &by).await? {
                self.mark_prepared_card(card, Some(CardStatus::Declined))
                    .await?;
            }
            self.push_note(
                &by.conversation,
                rejected_note(&conv, &by, reason.as_deref()),
            );
        }
        Ok(())
    }

    /// Undoes the person's rejection of `conv`, just restored: its preparer's card is no
    /// longer `declined`, the rejection's note is taken back while not sent (nor being sent),
    /// and the preparer is told at its next step that it is back. Nothing for a conversation
    /// no agent prepared, one deleted without a rejection (its card not `declined`), or one
    /// whose card is gone with its preparer.
    pub(super) async fn undo_rejection(&self, conv: &Conversation) -> Result<(), EngineError> {
        let Some(by) = &conv.prepared_by else {
            return Ok(());
        };
        let Some(card) = self.prepared_card(conv, by).await? else {
            return Ok(());
        };
        if card.status != Some(CardStatus::Declined) {
            return Ok(());
        }
        self.mark_prepared_card(card, None).await?;
        let head = rejected_head(conv, by);
        self.withdraw_note(&by.conversation, |note| note.starts_with(&head));
        self.push_note(&by.conversation, undone_note(conv, by));
        Ok(())
    }

    /// The preparer's `notification` card for the call that prepared `conv`: the oldest core
    /// card of the preparer whose button opens `conv` (a later `papote.notify` may reuse the
    /// link, never before the call made it). `None` outside a workspace or once it is gone.
    async fn prepared_card(
        &self,
        conv: &Conversation,
        by: &PreparedBy,
    ) -> Result<Option<Card>, EngineError> {
        let Some(slug) = &conv.workspace else {
            return Ok(None);
        };
        let link = prepared_link(slug, &conv.id);
        let cards = self.ports.store.cards(&by.conversation).await?;
        Ok(cards.into_iter().find(|card| {
            card.owner == CORE_OWNER
                && matches!(
                    &card.body,
                    CardBody::Notification(NotificationData {
                        action: Some(NotifyAction::Link { link: to, .. }),
                        ..
                    }) if *to == link
                )
        }))
    }

    /// Sets the prepared card's `status` (`declined` when rejected, `null` again when
    /// restored), saved and published as any card change. The same status changes nothing.
    async fn mark_prepared_card(
        &self,
        mut card: Card,
        status: Option<CardStatus>,
    ) -> Result<(), EngineError> {
        if card.status == status {
            return Ok(());
        }
        card.status = status;
        card.settled_at = status.map(|_| self.ports.clock.now());
        self.commit(ChangeSet {
            cards: vec![card.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_card(&card);
        Ok(())
    }

    /// Sets where conversation `id`, prepared by an agent and its task unsent, is to work:
    /// `place` ([`WorkPlace`]). Its own folder is made before its first turn, as for a
    /// conversation created with one; the shared one is a copy of its preparer's saved folder,
    /// as `workingFolder: "caller"` gives it. The same place changes nothing. Published like
    /// any other change. Errors: `NotFound` for an unknown conversation; `Invalid` for one no
    /// agent prepared, `own` in a workspace with no plugin filling `conversation.workingFolder`,
    /// `shared` when the preparer is gone or has no folder of its own; `Conflict` once its task
    /// was sent; `Busy` while another action holds it.
    pub async fn set_work_place(
        &self,
        id: &ConversationId,
        place: WorkPlace,
    ) -> Result<Conversation, EngineError> {
        let _hold = self.hold(id)?;
        let before = self.conversation(id).await?;
        let by = unsent_task(&before)?.clone();
        let slug = before.workspace.clone().ok_or_else(|| {
            EngineError::Invalid("a conversation outside any workspace has no folder".into())
        })?;
        let mut conv = before.clone();
        match place {
            WorkPlace::Workspace => {
                conv.own_working_folder = false;
                conv.leave_working_folder();
            }
            WorkPlace::Own => {
                if !self.has_working_folder_filler(&slug).await? {
                    return Err(EngineError::Invalid(
                        "no plugin added to this workspace makes working folders \
                         (`conversation.workingFolder`)"
                            .into(),
                    ));
                }
                conv.own_working_folder = true;
                conv.leave_working_folder();
            }
            WorkPlace::Shared => {
                let caller = self
                    .ports
                    .store
                    .conversation(&by.conversation)
                    .await?
                    .ok_or_else(|| {
                        EngineError::Invalid(
                            "the conversation that prepared it is gone: there is no folder to \
                             share"
                                .into(),
                        )
                    })?;
                let folder = callers_folder(&caller).ok_or_else(|| {
                    EngineError::Invalid(
                        "the conversation that prepared it has no working folder of its own \
                         to share"
                            .into(),
                    )
                })?;
                conv.own_working_folder = false;
                conv.working_folder = Some(folder);
                if let Some(by) = &mut conv.prepared_by {
                    by.shared_folder = has_an_owner(&caller);
                }
            }
        }
        if conv == before {
            return Ok(conv);
        }
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.forget_folder(id);
        self.publish_conversation(&conv);
        Ok(conv)
    }

    /// Replaces conversation `id`'s tags with the person's `tags`, normalized as `papote.tag`
    /// does ([`person_tags`]). Any conversation, in a workspace or outside any; the same tags
    /// change nothing. Published like any other change. Holds the conversation as a rename
    /// does. Errors: `Invalid` for a refused tag or more than
    /// [`crate::housekeeping::TAGS_MAX`]; `NotFound` for an unknown conversation; `Conflict`
    /// while a turn runs or waits on a card (its run would write the old tags back), and for
    /// an automation's hidden run, which is read only.
    pub async fn set_tags(
        &self,
        id: &ConversationId,
        tags: &[String],
    ) -> Result<Conversation, EngineError> {
        let tags = person_tags(tags)
            .map_err(|e| EngineError::Invalid(e.trim_start_matches("invalid params: ").into()))?;
        self.refuse_hidden(id).await?;
        let conflict = || {
            EngineError::Conflict(
                "a turn is running or waiting on a card; stop it before changing the tags".into(),
            )
        };
        let Some(_hold) = self.hold_for_rename(id).await? else {
            return Err(conflict());
        };
        let mut conv = self.conversation(id).await?;
        if matches!(
            conv.state,
            ConversationState::Working
                | ConversationState::NeedsYou
                | ConversationState::Interrupted
        ) {
            return Err(conflict());
        }
        if conv.tags == tags {
            return Ok(conv);
        }
        conv.tags = tags;
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        Ok(conv)
    }
}

/// Who prepared `conv`, while its task is unsent; `Invalid` when no agent prepared it,
/// `Conflict` once the task was sent.
fn unsent_task(conv: &Conversation) -> Result<&PreparedBy, EngineError> {
    let by = conv.prepared_by.as_ref().ok_or_else(|| {
        EngineError::Invalid(format!(
            "conversation {} was not prepared by an agent: only a prepared task is reviewed",
            conv.id
        ))
    })?;
    if conv.message_count > 0 {
        return Err(EngineError::Conflict(
            "its task was already sent: the review is over".into(),
        ));
    }
    Ok(by)
}

/// `conv`'s title as a note quotes it: one line, its double quotes made single.
fn quoted_title(conv: &Conversation) -> String {
    one_line(&conv.title).replace('"', "'")
}

/// How the note of `conv`'s rejection starts: unique to it (its id), and the same when it is
/// restored (a deleted conversation is never renamed), so the Undo finds the note to take back.
fn rejected_head(conv: &Conversation, by: &PreparedBy) -> String {
    format!(
        "[Papote: the person rejected the conversation \"{}\" ({}) that the agent {} \
         prepared for the agent {} with papote.call_agent:",
        quoted_title(conv),
        conv.id,
        by.agent,
        conv.agent
    )
}

/// The note the preparer's next step gets when the person rejects `conv`.
fn rejected_note(conv: &Conversation, by: &PreparedBy, reason: Option<&str>) -> String {
    let mut note = format!(
        "{} it was deleted and its task was never sent.",
        rejected_head(conv, by)
    );
    match reason {
        Some(reason) => note.push_str(&format!(" Their reason: {}", one_line(reason))),
        None => note.push_str(" They gave no reason."),
    }
    note.push(']');
    note
}

/// The note the preparer's next step gets when the person undoes the rejection of `conv`.
/// Whole on its own: the rejection's note may have been taken back unsent.
fn undone_note(conv: &Conversation, by: &PreparedBy) -> String {
    format!(
        "[Papote: the person undid their rejection of the conversation \"{}\" ({}) that the \
         agent {} prepared for the agent {} with papote.call_agent: it is back, its task \
         still unsent, waiting for the person to read and send it.]",
        quoted_title(conv),
        conv.id,
        by.agent,
        conv.agent
    )
}
