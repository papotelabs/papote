//! The pending card the core raises, for a tool call or on its own.

use super::Engine;
use super::tools::ToolStep;
use crate::card::{CORE_OWNER, Card, CardBody, CardStatus};
use crate::confirm::{self, ConfirmationData};
use crate::conversation::Turn;
use crate::ids::{CardId, ToolCallId};

impl Engine {
    /// The step that holds the tool call `call` on a `confirmation` card of `data`, with the
    /// card's plain text made from `data`. Only the card: the caller has judged the call.
    pub(super) fn confirmation_step(
        &self,
        turn: &Turn,
        call: &ToolCallId,
        data: ConfirmationData,
    ) -> ToolStep {
        let text = confirm::fallback(&data);
        let card = self.new_card(turn, Some(call.clone()), CardBody::Confirmation(data), text);
        ToolStep::Show(Box::new(card))
    }

    /// A pending card the core raises (no tool call) or a tool's card. A `confirmation`'s
    /// action, details and plain text are made [`crate::card_text::visible`] here, whichever
    /// gate built them, so no hidden character reaches the card the person judges.
    pub(super) fn new_card(
        &self,
        turn: &Turn,
        call: Option<ToolCallId>,
        body: CardBody,
        fallback: String,
    ) -> Card {
        let (body, fallback) = match body {
            CardBody::Confirmation(data) => (
                CardBody::Confirmation(crate::card_text::shown(data)),
                crate::card_text::visible(&fallback),
            ),
            other => (other, fallback),
        };
        Card {
            id: CardId::generate(self.ports.ids.as_ref()),
            conversation_id: turn.conversation_id.clone(),
            owner: CORE_OWNER.to_owned(),
            tool_call_id: call,
            turn_id: turn.id.clone(),
            created_at: self.ports.clock.now(),
            settled_at: None,
            body,
            fallback,
            status: Some(CardStatus::Pending),
            outcome: None,
        }
    }
}
