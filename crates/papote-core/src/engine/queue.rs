//! The person's **queued messages**: a message sent while a turn runs or waits on a card is
//! saved `queued` in that turn ([`Engine::send_with`]) and read by the model as soon as its
//! provider allows: before the next step in Papote's own loop, mid-segment through an outside
//! agent's inbox ([`super::outside_queue`]), or at the start of the next segment or turn.
//!
//! Reading one removes its queued row and saves it again, `complete`, under a new id: the
//! record is ordered by id, so the message lands where the model read it, after the step's
//! tool results. The shell is sent `null` at `["messages", <queued id>]`, then the read
//! message at `["messages", <new id>]`. Until it is read the person may take it back
//! ([`Engine::unqueue`]); [`super::signal::QueueDesk`] keeps a reading, a hand-over and a
//! taking back from crossing.

use super::drive::Run;
use super::signal::Untakeable;
use super::{Engine, EngineError};
use crate::attachment::AttachmentTie;
use crate::conversation::{Conversation, ConversationState};
use crate::ids::{AttachmentId, ConversationId, MessageId, RunId};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::path;
use crate::store::ChangeSet;
use crate::view::{PatchOp, Topic};

/// What became of a message the person sent ([`Engine::send_with`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    /// It started this turn: drive it ([`Engine::drive`]).
    Turn(RunId),
    /// A turn is in progress: the message waits in it, `queued`, under this id.
    Queued(MessageId),
}

impl Sent {
    /// The turn it started; `None` when it was queued.
    pub fn into_turn(self) -> Option<RunId> {
        match self {
            Sent::Turn(run) => Some(run),
            Sent::Queued(_) => None,
        }
    }
}

impl Engine {
    /// The conversation's queued messages, oldest first.
    pub(super) async fn queued_messages(
        &self,
        id: &ConversationId,
    ) -> Result<Vec<Message>, EngineError> {
        let mut queued: Vec<Message> = self
            .ports
            .store
            .messages(id)
            .await?
            .into_iter()
            .filter(|m| m.status == MessageStatus::Queued)
            .collect();
        queued.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(queued)
    }

    /// A conversation's messages as its record is read (a turn's history, a compaction, a
    /// learning run's transcript), oldest first: without those still queued, which no agent
    /// has read.
    pub(super) async fn record_messages(
        &self,
        id: &ConversationId,
    ) -> Result<Vec<Message>, EngineError> {
        Ok(self
            .ports
            .store
            .messages(id)
            .await?
            .into_iter()
            .filter(|m| m.status != MessageStatus::Queued)
            .collect())
    }

    /// Saves the person's message `queued` in `turn`, its images tied to it, and publishes it.
    pub(super) async fn queue_message(
        &self,
        conv: &Conversation,
        turn: &RunId,
        text: &str,
        attachments: &[AttachmentId],
    ) -> Result<MessageId, EngineError> {
        self.queue_noted(conv, turn, text, attachments, false).await
    }

    /// [`Engine::queue_message`]; a `quiet` one is a child's notice that wakes nobody, noted
    /// so before it can be read ([`super::child_notes`]).
    pub(super) async fn queue_noted(
        &self,
        conv: &Conversation,
        turn: &RunId,
        text: &str,
        attachments: &[AttachmentId],
        quiet: bool,
    ) -> Result<MessageId, EngineError> {
        let mut blocks = self.attachment_blocks(&conv.id, attachments).await?;
        if !text.is_empty() {
            blocks.push(Block::Text {
                text: text.to_owned(),
            });
        }
        let msg = Message {
            id: MessageId::generate(self.ports.ids.as_ref()),
            conversation_id: conv.id.clone(),
            turn_id: turn.clone(),
            role: Role::User,
            status: MessageStatus::Queued,
            created_at: self.ports.clock.now(),
            blocks,
            prompt_sources: None,
            agent: None,
        };
        let ties = attachments
            .iter()
            .map(|a| AttachmentTie {
                attachment: a.clone(),
                conversation: conv.id.clone(),
                message: msg.id.clone(),
            })
            .collect();
        if quiet {
            self.child_notes.quiet(&conv.id, &msg.id, true);
        }
        let saved = self
            .commit(ChangeSet {
                messages: vec![msg.clone()],
                attachments: ties,
                ..Default::default()
            })
            .await;
        if saved.is_err() && quiet {
            self.child_notes.quiet(&conv.id, &msg.id, false);
        }
        saved?;
        self.publish_message(&msg);
        Ok(msg.id)
    }

    /// The read copy of the queued message `m`, in `turn`: `complete`, under a new id, now.
    /// Every reading of a queued message makes one, and saves it between
    /// [`super::send_message_wait::Waits::reading`] and its marks' `saved`: a
    /// `papote.send_message` wait learns which turn read its message once that save succeeded,
    /// and from the store holding this copy when the reading was dropped before it answered.
    pub(super) fn read_copy(&self, m: &Message, turn: &RunId) -> Message {
        Message {
            id: MessageId::generate(self.ports.ids.as_ref()),
            conversation_id: m.conversation_id.clone(),
            turn_id: turn.clone(),
            role: Role::User,
            status: MessageStatus::Complete,
            created_at: self.ports.clock.now(),
            blocks: m.blocks.clone(),
            prompt_sources: None,
            agent: None,
        }
    }

    /// Publishes that each of `queued` left the record: `null` at `["messages", id]`.
    pub(super) fn publish_unqueued(&self, queued: &[Message]) {
        for m in queued {
            self.ports.sink.publish(
                &Topic::Conversation(m.conversation_id.clone()),
                vec![PatchOp::set(
                    path!["messages", m.id.to_string()],
                    &serde_json::Value::Null,
                )],
            );
        }
    }

    /// Reads, at this point of `run`'s turn, every message queued in its conversation: each
    /// is saved read after the run's last message, with the turn and the header, and added to
    /// the run's history. A nested run reads none: they are its caller's, the person's agent.
    /// Returns whether any was read.
    pub(super) async fn read_queued(&self, run: &mut Run) -> Result<bool, EngineError> {
        if run.turn.is_nested() {
            return Ok(false);
        }
        let queued = self.queued_messages(&run.conv.id).await?;
        if queued.is_empty() {
            return Ok(false);
        }
        let taken = self
            .queue
            .take(queued.iter().map(|m| m.id.clone()).collect());
        let queued: Vec<Message> = queued
            .into_iter()
            .filter(|m| taken.contains(&m.id))
            .collect();
        if queued.is_empty() {
            return Ok(false);
        }
        let read = self.read_into_run(run, &queued).await;
        if read.is_err() {
            self.queue.untake(&taken);
        }
        read.map(|()| true)
    }

    /// [`Engine::read_queued`] as `run`'s last step ended: reads nothing, so the turn ends,
    /// when every message queued is a quiet notice ([`super::child_notice`]), which waits
    /// for the conversation's next message.
    pub(super) async fn read_queued_at_end(&self, run: &mut Run) -> Result<bool, EngineError> {
        let queued = self.queued_messages(&run.conv.id).await?;
        if queued.iter().all(|m| self.child_notes.is_quiet(&m.id)) {
            return Ok(false);
        }
        self.read_queued(run).await
    }

    /// Saves `queued`, already taken ([`super::signal::QueueDesk::take`]), as read at the end
    /// of `run`'s record, and adds them to its history.
    pub(super) async fn read_into_run(
        &self,
        run: &mut Run,
        queued: &[Message],
    ) -> Result<(), EngineError> {
        let read: Vec<Message> = queued
            .iter()
            .map(|m| self.read_copy(m, &run.turn.id))
            .collect();
        run.sync_choice();
        run.conv.updated_at = self.ports.clock.now();
        let mut changes = read_changes(queued, &read);
        changes.turns = vec![run.turn.clone()];
        changes.conversations = vec![run.conv.clone()];
        // Read by this turn once saved; until then a wait on one of them keeps waiting.
        let marks = self.waits.reading(queued, &read);
        marks.saved(self.commit(changes).await)?;
        // The store counted the rows; the loop's own count never saw the queued ones.
        run.conv.message_count = self.conversation(&run.conv.id).await?.message_count;
        self.publish_unqueued(queued);
        for m in &read {
            self.publish_message(m);
        }
        self.publish_conversation(&run.conv);
        // Before the model reads it: its files in the working folder.
        self.place_files(&run.conv, &read).await;
        run.history.extend(read);
        Ok(())
    }

    /// Takes back the queued message `message` of conversation `id`: it is removed and its
    /// images become unsent attachments of the conversation again, so the person can send
    /// them anew. Published as `null` at `["messages", id]`.
    ///
    /// `Conflict` when it is not queued there (read already, taken back, or unknown), or when
    /// an outside agent was already handed it (it reads it at its next step); `Busy` while
    /// another short action holds the conversation.
    pub async fn unqueue(
        &self,
        id: &ConversationId,
        message: &MessageId,
    ) -> Result<(), EngineError> {
        self.conversation(id).await?;
        // A loop may run meanwhile: the desk keeps it from reading what is being taken back.
        let _hold = match self.driving(id)? {
            Some(_) => None,
            None => Some(self.hold(id)?),
        };
        let found = self
            .ports
            .store
            .messages(id)
            .await?
            .into_iter()
            .find(|m| &m.id == message);
        let msg = match found {
            Some(m) if m.status == MessageStatus::Queued => m,
            Some(_) => return Err(already_read(message)),
            None => {
                return Err(EngineError::Conflict(format!(
                    "message {message} is not queued in this conversation: it was read or \
                     taken back"
                )));
            }
        };
        self.queue.withdraw(message).map_err(|e| match e {
            Untakeable::Read => already_read(message),
            Untakeable::Handed => EngineError::Conflict(format!(
                "message {message} was already sent to the agent, which reads it at its next \
                 step: it can no longer be taken back"
            )),
        })?;
        let removed = self
            .commit(ChangeSet {
                messages_removed: vec![(id.clone(), message.clone())],
                ..Default::default()
            })
            .await;
        if let Err(e) = removed {
            self.queue.unwithdraw(message);
            return Err(e);
        }
        self.publish_unqueued(std::slice::from_ref(&msg));
        Ok(())
    }

    /// After turn `after` ended (completed, or stopped by the person), starts the next turn
    /// from the messages queued during it, read in order: one sent as the turn completed, or
    /// the person's "stop and read this". Returns that turn, to drive. `Ok(None)` when there
    /// is nothing to start: no message was queued during `after` but quiet notices of started
    /// conversations ([`super::child_notice`], read with the next message), the conversation
    /// is not on the person's turn, or another action holds it (a send then reads them itself).
    pub async fn continue_with_queued(
        &self,
        id: &ConversationId,
        after: &RunId,
    ) -> Result<Option<RunId>, EngineError> {
        let queued = self.queued_messages(id).await?;
        if !queued
            .iter()
            .any(|m| &m.turn_id == after && !self.child_notes.is_quiet(&m.id))
        {
            return Ok(None);
        }
        let _hold = match self.hold(id) {
            Ok(hold) => hold,
            Err(EngineError::Busy | EngineError::Conflict(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        let conv = self.conversation(id).await?;
        if !matches!(
            conv.state,
            ConversationState::YourTurn | ConversationState::Done
        ) {
            return Ok(None);
        }
        // Messages agents sent to a started conversation stay on the pool they were sent on.
        let pool = self.queued_pool(&queued).await?;
        let by = crate::tool_bound::SentBy::Papote;
        match self.start_turn_in(conv, "", &[], pool.as_ref(), by).await {
            Ok(run) => Ok(Some(run)),
            // Read meanwhile by a send, or taken back.
            Err(EngineError::Conflict(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// The changes that make `queued` read as `read` (same order): each queued row deleted, its
/// read copy saved, and the copy's images tied to it.
pub(super) fn read_changes(queued: &[Message], read: &[Message]) -> ChangeSet {
    let attachments = read
        .iter()
        .flat_map(|m| {
            m.blocks.iter().filter_map(move |b| match b {
                Block::Image { attachment, .. } | Block::File { attachment, .. } => {
                    Some(AttachmentTie {
                        attachment: attachment.clone(),
                        conversation: m.conversation_id.clone(),
                        message: m.id.clone(),
                    })
                }
                _ => None,
            })
        })
        .collect();
    ChangeSet {
        messages_removed: queued
            .iter()
            .map(|m| (m.conversation_id.clone(), m.id.clone()))
            .collect(),
        messages: read.to_vec(),
        attachments,
        ..Default::default()
    }
}

fn already_read(message: &MessageId) -> EngineError {
    EngineError::Conflict(format!(
        "message {message} was already read by the agent: it can no longer be taken back"
    ))
}
