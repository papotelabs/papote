//! The person's queued messages while an outside agent's segment runs ([`super::queue`]): each
//! one queued meanwhile is handed to the segment's inbox at once, and recorded as read where
//! the agent reports reading it ([`SegmentEvent::UserMessageRead`]), after the step's answer
//! and results. One handed and never read stays queued when the segment ends: the next
//! segment's prompt, or the next turn's, reads it. An agent with no inbox gets them so too.

use super::drive::Run;
use super::outside::{Segment, SegmentEnd};
use super::outside_prompt::{not_a_command, text_of};
use super::signal::{Flag, Raced, race_pulse};
use super::{Engine, EngineError};
use crate::ids::MessageId;
use crate::message::Message;
use crate::outside::{SegmentEvent, SegmentImage, SegmentInbox};
use crate::provider::{Provider, ProviderError};
use std::collections::VecDeque;

/// What a segment's stream answered: an event, a failure, or its end.
pub(super) type Next = Option<Result<SegmentEvent, ProviderError>>;

impl Engine {
    /// The segment's next event, raced against Stop (`None`). Each time the person queues a
    /// message meanwhile, it is handed to the segment's inbox, and the same read goes on.
    pub(super) async fn next_or_hand(
        &self,
        run: &Run,
        seg: &mut Segment,
        stop: &Flag,
    ) -> Result<Option<Next>, EngineError> {
        let mut next = seg.stream.next_event();
        loop {
            match race_pulse(stop, &run.signals.queued, seg.seen, &mut next).await {
                Raced::Done(event) => return Ok(Some(event)),
                Raced::Raised => return Ok(None),
                Raced::Pulsed => {
                    seg.seen = run.signals.queued.count();
                    self.hand_queued(run, seg.inbox.as_deref(), &mut seg.handed)
                        .await?;
                }
            }
        }
    }

    /// Hands every queued message not yet handed to `inbox`, oldest first, and notes each in
    /// `handed`. Nothing without an inbox, nor in a nested run (the messages are its caller's).
    /// A message the inbox refuses (the segment is ending) stays queued for the next one.
    async fn hand_queued(
        &self,
        run: &Run,
        inbox: Option<&dyn SegmentInbox>,
        handed: &mut VecDeque<MessageId>,
    ) -> Result<(), EngineError> {
        let Some(inbox) = inbox else {
            return Ok(());
        };
        if run.turn.is_nested() {
            return Ok(());
        }
        for m in self.queued_messages(&run.conv.id).await? {
            if handed.contains(&m.id) || !self.queue.hand(&m.id) {
                continue;
            }
            let id = m.id.clone();
            let sent = match self.inbox_message(run, m).await {
                Ok((text, images)) => inbox.send(text, images),
                Err(e) => {
                    self.queue.unhand(&id);
                    return Err(e);
                }
            };
            if let Err(e) = sent {
                self.queue.unhand(&id);
                eprintln!(
                    "papote-core: turn {}: message {id} was not handed to the agent, it waits \
                     for the next segment: {}",
                    run.turn.id, e.message
                );
                return Ok(());
            }
            handed.push_back(id);
        }
        Ok(())
    }

    /// The text and images the agent is handed for the queued message `m`: its images for a
    /// model that reads them, named in its text otherwise.
    async fn inbox_message(
        &self,
        run: &Run,
        mut m: Message,
    ) -> Result<(String, Vec<SegmentImage>), EngineError> {
        // The agent may read it at once: its files in the working folder first.
        self.place_files(&run.conv, std::slice::from_ref(&m)).await;
        let images = self.segment_images(&run.choice, &mut m).await?;
        Ok((not_a_command(text_of(&m)), images))
    }

    /// The agent read the first message handed and not yet read: it is recorded read here,
    /// after the step's answer and its results, and the session holds it from now on.
    pub(super) async fn on_user_read(
        &self,
        run: &mut Run,
        seg: &mut Segment,
        provider: &dyn Provider,
        stop: &Flag,
    ) -> Result<Option<SegmentEnd>, EngineError> {
        // An open step is whole by now: the agent reads a message between two steps.
        if seg.msg.is_some()
            && let Some(end) = self.close_step(run, seg, provider, stop).await?
        {
            return Ok(Some(end));
        }
        // None handed: an echo of nothing Papote sent, ignored.
        let Some(id) = seg.handed.pop_front() else {
            return Ok(None);
        };
        let found = self
            .queued_messages(&run.conv.id)
            .await?
            .into_iter()
            .find(|m| m.id == id);
        let taken = self.queue.take(vec![id]);
        let Some(m) = found.filter(|_| !taken.is_empty()) else {
            return Ok(None);
        };
        if let Err(e) = self.read_into_run(run, std::slice::from_ref(&m)).await {
            self.queue.untake(&taken);
            return Err(e);
        }
        // The session holds it: the next segment's prompt does not repeat it.
        self.mark_synced(run);
        self.save_header(run).await?;
        Ok(None)
    }
}
