//! The `agent-call` card of a nested `papote.call_agent` run: raised with the run, its
//! `outcome` set when the run ends, saved with the conversation like any card.
//!
//! The card belongs to the **caller's** turn and carries the call's id, so a view finds it from
//! the call; it waits for nobody (`status: null`). No review step is built, so the call runs
//! (after the gate's card, where the approval mode asks) and the card only reports it.

use super::drive::Run;
use super::{Engine, EngineError};
use crate::call_agent::{self, AgentCallEnd, AgentCallOutcome, CallPlan};
use crate::card::{Card, CardBody, CardOutcome};
use crate::conversation::Turn;
use crate::ids::ToolCallId;
use crate::store::ChangeSet;

impl Engine {
    /// The card for `nested`, the run `caller`'s call `id` starts for `plan`; `label` is the
    /// called agent's display label, which its plain text names it by.
    pub(super) fn agent_call_card(
        &self,
        caller: &Turn,
        id: &ToolCallId,
        plan: &CallPlan,
        label: &str,
        nested: &Turn,
    ) -> Card {
        let data = call_agent::agent_call_data(plan, nested.id.clone());
        let text = call_agent::agent_call_fallback(&data, label);
        let mut card = self.new_card(caller, Some(id.clone()), CardBody::AgentCall(data), text);
        card.status = None;
        card
    }

    /// Saves a nested run that completed (its `run.turn` already says so), with its card's
    /// outcome; its caller tells the conversation's state.
    pub(super) async fn complete_nested(&self, run: &Run) -> Result<(), EngineError> {
        let card = self
            .settle_call_card(&run.turn, AgentCallEnd::Completed)
            .await?;
        self.commit(ChangeSet {
            turns: vec![run.turn.clone()],
            cards: card.iter().cloned().collect(),
            conversations: vec![run.conv.clone()],
            ..Default::default()
        })
        .await?;
        if let Some(card) = &card {
            self.publish_card(card);
        }
        self.publish_conversation(&run.conv);
        // Its own turn ended: what **Allow once** lent it goes, as at any turn's end.
        self.turn_over(&run.turn.id);
        Ok(())
    }

    /// The card of the nested run `nested` with its outcome set, to save and publish with the
    /// run's end. `None` when `nested` is no nested run, has no card, or the card has its
    /// outcome already.
    pub(super) async fn settle_call_card(
        &self,
        nested: &Turn,
        end: AgentCallEnd,
    ) -> Result<Option<Card>, EngineError> {
        if !nested.is_nested() {
            return Ok(None);
        }
        let found = self
            .ports
            .store
            .cards(&nested.conversation_id)
            .await?
            .into_iter()
            .find(|k| matches!(&k.body, CardBody::AgentCall(d) if d.run == nested.id));
        Ok(found.filter(|k| k.outcome.is_none()).map(|mut card| {
            card.outcome = Some(CardOutcome::AgentCall(AgentCallOutcome { outcome: end }));
            card.settled_at = Some(self.ports.clock.now());
            card
        }))
    }
}
