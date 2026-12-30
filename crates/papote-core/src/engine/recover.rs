//! On start: a turn still marked running was cut off mid-step by a restart. It becomes a
//! `turn-failed` card with reason `interrupted` (**Resume** / **Stop**). Turns waiting on a card
//! are left as they are: they survive a restart.
//!
//! Recovery raises no notification (decided 2026-11-20): the card stays, and the conversation
//! shows as `interrupted`, which counts as needing the person.

use super::{Engine, EngineError};
use crate::call_agent::AgentCallEnd;
use crate::card::{CardBody, TurnFailedData, TurnFailedReason};
use crate::conversation::{ConversationState, TurnStatus};
use crate::message::MessageStatus;
use crate::store::ChangeSet;

/// The `message` of the card.
pub const INTERRUPTED_MESSAGE: &str = "Papote restarted while this turn was running.";

impl Engine {
    /// Marks every running turn interrupted. Call once, before serving; [`Engine::shutdown`]
    /// calls it too, for the turns the stop let go of. Returns how many.
    pub async fn recover(&self) -> Result<usize, EngineError> {
        let turns = self
            .ports
            .store
            .turns_with_status(TurnStatus::Running)
            .await?;
        let count = turns.len();
        for mut turn in turns {
            // A plugin's own question died with its call: its card expires.
            let ids = [turn.id.clone()];
            let mut cards = self
                .expired_plugin_confirms(&turn.conversation_id, &ids)
                .await?;
            // A nested run cut off ends here: its top turn gets the card, and on Resume the
            // call that started it gets the cut-off result, as any call cut off mid-run.
            if turn.is_nested() {
                turn.status = TurnStatus::Stopped;
                turn.ended_at = Some(self.ports.clock.now());
                let card = self
                    .settle_call_card(&turn, AgentCallEnd::Interrupted)
                    .await?;
                cards.extend(card);
                self.commit_quiet(ChangeSet {
                    turns: vec![turn],
                    cards: cards.clone(),
                    ..Default::default()
                })
                .await?;
                for card in &cards {
                    self.publish_card(card);
                }
                continue;
            }
            let mut conv = self.conversation(&turn.conversation_id).await?;
            // An automation's run cut off is over: nobody is there to resume it, and its
            // scheduler has recorded it as failed.
            if turn.unattended {
                self.end_stopped(turn, conv).await?;
                continue;
            }
            let cut: Vec<_> = self
                .ports
                .store
                .messages(&conv.id)
                .await?
                .into_iter()
                .filter(|m| m.status == MessageStatus::Streaming)
                .map(|mut m| {
                    m.status = MessageStatus::Interrupted;
                    m
                })
                .collect();
            turn.status = TurnStatus::Waiting;
            turn.interrupted = true;
            let data = TurnFailedData {
                reason: TurnFailedReason::Interrupted,
                provider: conv.provider.clone(),
                model: conv.model.clone(),
                message: INTERRUPTED_MESSAGE.to_owned(),
                retry_after_seconds: None,
            };
            let fallback = format!("Turn failed: interrupted. {INTERRUPTED_MESSAGE}");
            let card = self.new_card(&turn, None, CardBody::TurnFailed(data), fallback);
            conv.state = ConversationState::Interrupted;
            conv.updated_at = self.ports.clock.now();
            cards.push(card);
            // Recovery raises no notification: the parent hears of nothing at startup.
            self.commit_quiet(ChangeSet {
                messages: cut.clone(),
                turns: vec![turn],
                cards: cards.clone(),
                conversations: vec![conv.clone()],
                ..Default::default()
            })
            .await?;
            for m in &cut {
                self.publish_message(m);
            }
            for card in &cards {
                self.publish_card(card);
            }
            self.publish_conversation(&conv);
        }
        Ok(count)
    }
}
