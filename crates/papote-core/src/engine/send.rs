//! Sending the person's message: its text and the images uploaded for it, saved with the turn
//! it starts in one commit, the images tied to the message in that same commit. While a turn
//! runs, the message is queued instead ([`super::queue`]); a turn started on the person's
//! turn reads the messages still queued first.
//!
//! Every path that starts a turn names its sender ([`SentBy`]): only the person's send of the
//! first message of a task an agent prepared lifts its bound ([`lift_on_send`]), in the commit
//! that saves that message.

use super::queue::Sent;
use super::start::PoolDraw;
use super::{Engine, EngineError};
use crate::attachment::file::FILES_PER_MESSAGE;
use crate::attachment::{AttachmentTie, describe};
use crate::conversation::{Conversation, ConversationState, Turn, TurnStatus, usd_to_micros};
use crate::ids::{AttachmentId, ConversationId, MessageId, RunId};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::tool_bound::{SentBy, lift_on_send};
use std::collections::HashSet;

/// The title of a conversation whose first message holds images and no text.
const IMAGE_TITLE: &str = "Image";

impl Engine {
    /// Saves the person's message and starts a turn. Returns the turn, to pass to [`Engine::drive`].
    /// On `your-turn` or `done` (a done conversation resumes like one on the person's turn);
    /// [`EngineError::Ended`] on `ended` (reopen it first); `Conflict` while a turn waits on a
    /// card or is saved but not driven yet, `Busy` while the loop drives one: this never
    /// queues ([`Engine::send_with`] does). Messages still queued are read first, in order.
    /// The person's, as [`Engine::send_with`] is: the first send of a prepared task lifts its
    /// bound.
    pub async fn send(&self, id: &ConversationId, text: &str) -> Result<RunId, EngineError> {
        self.send_now(id, text, SentBy::Person).await
    }

    /// [`Engine::send`] on behalf of `by`.
    pub(super) async fn send_now(
        &self,
        id: &ConversationId,
        text: &str,
        by: SentBy,
    ) -> Result<RunId, EngineError> {
        match self.send_or_queue(id, text, &[], false, None, by).await? {
            Sent::Turn(run) => Ok(run),
            Sent::Queued(_) => Err(EngineError::Conflict(
                "a turn is already running or waiting for a card".into(),
            )),
        }
    }

    /// The person's message, with images and files: each an unsent attachment of this
    /// conversation, a file wholly uploaded (`Invalid` otherwise, as for more than
    /// [`crate::attachment::ImageLimits::per_message`] images or
    /// [`FILES_PER_MESSAGE`] files, or one named twice). The text may then be empty. The
    /// message holds the images first, then the files, each in the order given, then the text.
    ///
    /// On `your-turn` or `done` it starts a turn ([`Sent::Turn`], to pass to
    /// [`Engine::drive`]), whose first messages are those still queued, in order, then this
    /// one. While a turn runs or waits on a card (`working`, `needs-you`) it is saved
    /// `queued` in that turn ([`Sent::Queued`]) and read by the model as soon as the provider
    /// allows. [`EngineError::Ended`] on `ended`; `Busy` while another short action holds the
    /// conversation.
    ///
    /// Only the person calls it: the first message of a task an agent prepared, sent here,
    /// lifts the conversation's bound ([`lift_on_send`]). Agents and Papote send with
    /// [`Engine::send_from`].
    pub async fn send_with(
        &self,
        id: &ConversationId,
        text: &str,
        attachments: &[AttachmentId],
    ) -> Result<Sent, EngineError> {
        self.send_or_queue(id, text, attachments, true, None, SentBy::Person)
            .await
    }

    /// [`Engine::send_with`] for a message that is not the person's: `by` an agent
    /// (`papote.send_message`) or Papote (a notice to a parent), so the conversation's bound
    /// stays. With `pool` (a conversation the sender started), the turn it starts there draws
    /// on the sender's budget pool, not on the normal per-turn cap. A message that only queues
    /// in a turn in progress changes nothing of that turn's budget.
    pub(super) async fn send_from(
        &self,
        id: &ConversationId,
        text: &str,
        by: SentBy,
        pool: Option<&PoolDraw>,
    ) -> Result<Sent, EngineError> {
        self.send_or_queue(id, text, &[], true, pool, by).await
    }

    /// Starts a turn from the queued messages alone, read in order, on the person's turn
    /// (`your-turn` or `done`): those left queued after a restart. `Conflict` when none is
    /// queued or a turn is in progress; [`EngineError::Ended`] on `ended`; `Busy` while
    /// another action holds the conversation.
    pub async fn send_queued(&self, id: &ConversationId) -> Result<RunId, EngineError> {
        self.refuse_hidden(id).await?;
        let _hold = self.hold(id)?;
        let conv = self.conversation(id).await?;
        match conv.state {
            ConversationState::Ended => Err(EngineError::Ended),
            ConversationState::Working
            | ConversationState::NeedsYou
            | ConversationState::Interrupted => Err(EngineError::Conflict(
                "a turn is in progress: it reads the queued messages itself".into(),
            )),
            ConversationState::YourTurn | ConversationState::Done => {
                let queued = self.queued_messages(id).await?;
                let pool = self.queued_pool(&queued).await?;
                // Messages sent earlier, by whoever sent them: none is a new one of the person's.
                self.start_turn_in(conv, "", &[], pool.as_ref(), SentBy::Papote)
                    .await
            }
        }
    }

    async fn send_or_queue(
        &self,
        id: &ConversationId,
        text: &str,
        attachments: &[AttachmentId],
        may_queue: bool,
        pool: Option<&PoolDraw>,
        by: SentBy,
    ) -> Result<Sent, EngineError> {
        let text = text.trim();
        if text.is_empty() && attachments.is_empty() {
            return Err(EngineError::Invalid("the message is empty".into()));
        }
        self.check_image_list(attachments)?;
        self.refuse_hidden(id).await?;
        // A loop drives a turn: the message waits in it, and the loop is told.
        if may_queue && let Some(signals) = self.driving(id)? {
            let conv = self.conversation(id).await?;
            let queued = self
                .queue_message(&conv, &signals.run, text, attachments)
                .await?;
            signals.queued.bump();
            return Ok(Sent::Queued(queued));
        }
        let _hold = self.hold(id)?;
        let conv = self.conversation(id).await?;
        match conv.state {
            ConversationState::Ended => Err(EngineError::Ended),
            ConversationState::Working
            | ConversationState::NeedsYou
            | ConversationState::Interrupted
                if may_queue =>
            {
                // A turn waits on a card, or is saved and not driven yet: its loop reads it.
                let Some(open) = self.ports.store.open_turn(id).await? else {
                    return Err(EngineError::Conflict(
                        "the conversation is working but has no open turn".into(),
                    ));
                };
                let turn = self.top_turn(open).await?.id;
                let queued = self.queue_message(&conv, &turn, text, attachments).await?;
                Ok(Sent::Queued(queued))
            }
            ConversationState::Working
            | ConversationState::NeedsYou
            | ConversationState::Interrupted => Err(EngineError::Conflict(
                "a turn is already running or waiting for a card".into(),
            )),
            ConversationState::YourTurn | ConversationState::Done => self
                .start_turn_in(conv, text, attachments, pool, by)
                .await
                .map(Sent::Turn),
        }
    }

    /// Starts a turn on the person's turn, the conversation held: the messages still queued
    /// are read first, in order, then the new one (`text` and `attachments`, none when both
    /// are empty), sent by `by`; the turn draws on budget pool `pool` when one is given.
    /// `Conflict` when that leaves no message at all.
    pub(super) async fn start_turn_in(
        &self,
        mut conv: Conversation,
        text: &str,
        attachments: &[AttachmentId],
        pool: Option<&PoolDraw>,
        by: SentBy,
    ) -> Result<RunId, EngineError> {
        let id = conv.id.clone();
        let mut blocks = self.attachment_blocks(&id, attachments).await?;
        if !text.is_empty() {
            blocks.push(Block::Text {
                text: text.to_owned(),
            });
        }
        let queued = self.queued_messages(&id).await?;
        let taken = self
            .queue
            .take(queued.iter().map(|m| m.id.clone()).collect());
        let queued: Vec<Message> = queued
            .into_iter()
            .filter(|m| taken.contains(&m.id))
            .collect();
        if queued.is_empty() && blocks.is_empty() {
            return Err(EngineError::Conflict("no message is queued".into()));
        }
        // The person's first send of a prepared task: its bound goes with the message's commit.
        lift_on_send(&mut conv, by);
        let started = self
            .save_turn_start(&mut conv, &queued, blocks, attachments, pool)
            .await;
        if started.is_err() {
            self.queue.untake(&taken);
        }
        started
    }

    /// Saves a new turn with its messages: `queued` read in order, then a new one of
    /// `blocks` (none when empty) tying `attachments`, and `conv` as it is. Publishes them.
    async fn save_turn_start(
        &self,
        conv: &mut Conversation,
        queued: &[Message],
        blocks: Vec<Block>,
        attachments: &[AttachmentId],
        pool: Option<&PoolDraw>,
    ) -> Result<RunId, EngineError> {
        let id = conv.id.clone();
        let settings = self.settings_of(conv).await?;
        let now = self.ports.clock.now();
        // A provider that reported the plan's five-hour window to this conversation bills it by
        // that plan: the turn counts its cost as the window's rise, from the reading the session
        // holds now to the ones the provider reports during the turn.
        let on_plan = conv
            .outside_session
            .as_deref()
            .filter(|s| s.provider == conv.provider)
            .is_some_and(|s| s.plan.as_ref().is_some_and(|p| p.five_hour.is_some()));
        let mut turn = Turn {
            id: RunId::generate(self.ports.ids.as_ref()),
            conversation_id: id.clone(),
            status: TurnStatus::Running,
            steps: 0,
            step_allowance: settings.max_steps_per_turn,
            cost_micros: 0,
            cost_allowance_micros: usd_to_micros(settings.max_cost_per_turn),
            plan_micros: on_plan.then_some(0),
            plan_mark: None,
            interrupted: false,
            started_at: now,
            ended_at: None,
            parent: None,
            handed_from: Vec::new(),
            // A hidden conversation's one turn: the automation's run.
            unattended: conv.automation.is_some(),
            pool: None,
        };
        if let Some(pool) = pool {
            pool.set_on(&mut turn);
        }
        let read: Vec<Message> = queued.iter().map(|m| self.read_copy(m, &turn.id)).collect();
        let mut changes = super::queue::read_changes(queued, &read);
        if !blocks.is_empty() {
            let msg = Message {
                id: MessageId::generate(self.ports.ids.as_ref()),
                conversation_id: id.clone(),
                turn_id: turn.id.clone(),
                role: Role::User,
                status: MessageStatus::Complete,
                created_at: now,
                blocks,
                prompt_sources: None,
                agent: None,
            };
            changes
                .attachments
                .extend(attachments.iter().map(|a| AttachmentTie {
                    attachment: a.clone(),
                    conversation: id.clone(),
                    message: msg.id.clone(),
                }));
            changes.messages.push(msg);
        }
        conv.state = ConversationState::Working;
        conv.next_message = None;
        conv.updated_at = now;
        // The first message gives the title; a model may write a better one from its text
        // ([`Engine::auto_title`]), never from images alone.
        let mut titled_from = None;
        if conv.title.is_empty() {
            // From what another conversation's agent wrote, never from its marker line.
            let text = first_text(&changes.messages).map(crate::send_message::title_source);
            conv.title = match text {
                Some(text) => title_from(text),
                None => {
                    first_file(&changes.messages).map_or_else(|| IMAGE_TITLE.to_owned(), cut_title)
                }
            };
            titled_from = text.map(str::to_owned);
        }
        changes.conversations = vec![conv.clone()];
        changes.turns = vec![turn.clone()];
        let messages = changes.messages.clone();
        // Read by this turn once saved; until then a wait on one of them keeps waiting, a failed
        // save leaves them to the turn that reads them later, and a dropped one to the store.
        let marks = self.waits.reading(queued, &read);
        marks.saved(self.commit(changes).await)?;
        // No model writes a secret conversation's title: the first message gives it.
        if let Some(text) = titled_from
            && !conv.secret
        {
            self.note_title_job(&turn.id, conv, &text);
        }
        self.publish_unqueued(queued);
        for msg in &messages {
            self.publish_message(msg);
        }
        let conv = self.conversation(&id).await?;
        self.publish_conversation(&conv);
        Ok(turn.id)
    }

    /// The count and the repeats of a send's attachments, before anything is read: at most the
    /// images and the files a message may hold together; each kind is counted once read
    /// ([`Engine::attachment_blocks`]).
    fn check_image_list(&self, attachments: &[AttachmentId]) -> Result<(), EngineError> {
        let max = self.image_limits.per_message + FILES_PER_MESSAGE;
        if attachments.len() > max {
            return Err(EngineError::Invalid(format!(
                "{} attachments in one message, over the limit of {max}",
                attachments.len()
            )));
        }
        let mut seen = HashSet::new();
        if let Some(twice) = attachments.iter().find(|a| !seen.insert(*a)) {
            return Err(EngineError::Invalid(format!(
                "attachment {twice} is named twice"
            )));
        }
        Ok(())
    }

    /// The block of each attachment, each checked to be an unsent one of `conv` (a file also
    /// whole): the `Image` blocks first, then the `File` blocks, each in the order given.
    pub(super) async fn attachment_blocks(
        &self,
        conv: &ConversationId,
        attachments: &[AttachmentId],
    ) -> Result<Vec<Block>, EngineError> {
        let mut images = Vec::with_capacity(attachments.len());
        let mut files = Vec::new();
        for id in attachments {
            match self.file_block(conv, id).await? {
                Some(file) => files.push(file),
                None => images.push(id.clone()),
            }
        }
        let max = self.image_limits.per_message;
        if images.len() > max {
            return Err(EngineError::Invalid(format!(
                "{} images in one message, over the limit of {max}",
                images.len()
            )));
        }
        if files.len() > FILES_PER_MESSAGE {
            return Err(EngineError::Invalid(format!(
                "{} files in one message, over the limit of {FILES_PER_MESSAGE}",
                files.len()
            )));
        }
        let mut blocks = self.image_blocks(conv, &images).await?;
        blocks.extend(files);
        Ok(blocks)
    }

    /// The `Image` block of each attachment, each checked to be an unsent one of `conv`.
    async fn image_blocks(
        &self,
        conv: &ConversationId,
        attachments: &[AttachmentId],
    ) -> Result<Vec<Block>, EngineError> {
        let mut blocks = Vec::with_capacity(attachments.len());
        for id in attachments {
            let found = self.ports.store.attachment(id).await?;
            let attachment = match found {
                Some(a) if &a.conversation == conv => a,
                _ => {
                    return Err(EngineError::Invalid(format!(
                        "attachment {id} is not one of this conversation"
                    )));
                }
            };
            if attachment.message.is_some() {
                let info = &attachment.info;
                return Err(EngineError::Invalid(format!(
                    "attachment {id} ({}) was already sent",
                    describe(info.mime, info.width, info.height)
                )));
            }
            blocks.push(Block::image(&attachment.info));
        }
        Ok(blocks)
    }
}

/// A title from the first message: its first line without its Markdown marks
/// ([`crate::title_marks`]; a line of marks alone keeps them), at most 60 characters, no final
/// full stop.
pub(super) fn title_from(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    let plain = crate::title_marks::without_marks(line);
    cut_title(if plain.is_empty() { line } else { &plain })
}

/// `line` as a title: at most 60 characters, no final full stop. A file's name is one as is,
/// with no marks taken off.
fn cut_title(line: &str) -> String {
    let mut title: String = line.chars().take(60).collect();
    while title.ends_with('.') {
        title.pop();
    }
    title
}

/// The name of the first file among a turn's first messages: the title of a conversation
/// begun with files and no text.
fn first_file(messages: &[Message]) -> Option<&str> {
    messages
        .iter()
        .flat_map(|m| &m.blocks)
        .find_map(|b| match b {
            Block::File { name, .. } => Some(name.as_str()),
            _ => None,
        })
}

/// The text a turn's first messages give an untitled conversation its title from
/// ([`title_from`]): the first among them; `None` for images alone ([`IMAGE_TITLE`]).
fn first_text(messages: &[Message]) -> Option<&str> {
    messages
        .iter()
        .flat_map(|m| &m.blocks)
        .find_map(|b| match b {
            Block::Text { text } if !text.trim().is_empty() => Some(text.trim()),
            _ => None,
        })
}
