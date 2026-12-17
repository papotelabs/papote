//! A plugin's own `confirm.ask` during its tool call (wiki: Plugin runtime › Protocol,
//! `confirm.ask`; [`crate::plugin::confirm_ask`]).
//!
//! While a plugin tool call runs, the engine polls a pump of the [`ConfirmDesk`] beside it. A
//! question from the plugin raises a `confirmation` card of `source: "plugin"` in the call's
//! turn, **always**: no approval level, rule or agent answers it, and the conversation shows
//! *needs you* while it waits (the turn itself stays running: the call is still open).
//!
//! - **Answered** apart from the loop ([`Engine::answer_plugin_confirm`]): the card is saved
//!   answered or declined and the plugin is told; a **Confirm** of a card with `typeToConfirm`
//!   must carry that text typed, else `-32602` and the card stays pending; a **Confirm** of a
//!   card with `choices` must `pick` one it lists, optionally with a dialog's `options`, both
//!   handed to the plugin. A choice that is an end action of the conversation's folder filler,
//!   on a card that filler's plugin raised, is confirmed only through `conversation.end` with
//!   the card (`engine/end.rs`), which checks it (against a stored plan, if any) and marks the
//!   end; the card's other choices and its Decline still come here.
//! - **The call ends first** (the plugin answered its call, or its process died): the card
//!   expires and the plugin, if it still waits, is answered `declined` / [`STOPPED`]
//!   ([`Engine::close_plugin_confirms`]).
//! - **Stop** drops the call: the held question is dropped with it (the plugin reads
//!   `declined` / [`STOPPED`]) and the stop expires the card with the turn's other cards.
//! - **A restart** ends every call: [`Engine::recover`] expires these cards.

use super::drive::Run;
use super::{Engine, EngineError};
use crate::card::{Card, CardAnswer, CardBody, CardOutcome, CardStatus};
use crate::confirm::{
    ConfirmChoice, ConfirmDecision, ConfirmSource, ConfirmationOutcome, PluginChoice, outcome_of,
};
use crate::conversation::ConversationState;
use crate::ids::{CardId, ConversationId, RunId, ToolCallId};
use crate::plugin::call_desk::{CallPump, Taken};
use crate::plugin::confirm_ask::{
    ConfirmAskAnswer, ConfirmDesk, PluginConfirmAsk, STOPPED, card_data, fallback, typed_matches,
};
use crate::plugin::working_folder_end::check_options;
use crate::store::ChangeSet;
use serde_json::{Map, Value};
use std::convert::Infallible;
use std::sync::Arc;

/// A plugin's question held on its card until the person answers.
pub(super) type HeldAsk = Taken<PluginConfirmAsk, ConfirmAskAnswer>;

/// Whether `card` is a pending `confirmation` a plugin's `confirm.ask` raised.
pub(super) fn is_plugin_confirm(card: &Card) -> bool {
    matches!(&card.body, CardBody::Confirmation(d) if d.source == ConfirmSource::Plugin)
}

/// Whether `card` is a plugin's card that lives only as long as its call: a plugin's
/// `confirm.ask`, or the permission card a runner's question was held on.
pub(super) fn ends_with_call(card: &Card) -> bool {
    is_plugin_confirm(card) || matches!(&card.body, CardBody::PermissionRefused(d) if d.waiting)
}

impl Engine {
    /// Uses `desk` for the plugins' own `confirm.ask`: the plugin host
    /// (`papote_plugin_host::Host::set_confirm_desk`) asks it, this engine's turns raise the
    /// cards. Without it nothing is asked and a plugin's `confirm.ask` is refused.
    pub fn with_confirm_desk(mut self, desk: Arc<ConfirmDesk>) -> Self {
        self.confirms = desk;
        self
    }

    /// The desk of [`Engine::with_confirm_desk`].
    pub fn confirm_desk(&self) -> Arc<ConfirmDesk> {
        self.confirms.clone()
    }

    /// Raises a card for every question the plugin asks during the call `call` of `run`, for as
    /// long as the caller polls it (beside the call: it never ends by itself).
    pub(super) async fn serve_confirms(
        &self,
        run: &Run,
        call: &ToolCallId,
        pump: &CallPump<'_, PluginConfirmAsk, ConfirmAskAnswer>,
    ) -> Infallible {
        let mut held = HeldCards {
            engine: self,
            cards: Vec::new(),
        };
        loop {
            let taken = pump.next().await;
            held.cards
                .extend(self.raise_plugin_confirm(run, call, taken).await);
        }
    }

    /// Shows the card of `taken` and holds the question on it; the card, once saved.
    async fn raise_plugin_confirm(
        &self,
        run: &Run,
        call: &ToolCallId,
        taken: HeldAsk,
    ) -> Option<CardId> {
        // An unattended run has nobody to ask: the host refuses the plugin's request.
        if run.turn.unattended {
            taken.answer(ConfirmAskAnswer::unattended());
            return None;
        }
        let data = card_data(&taken.question);
        let text = fallback(&taken.question);
        let card = self.new_card(
            &run.turn,
            Some(call.clone()),
            CardBody::Confirmation(data),
            text,
        );
        let id = card.id.clone();
        self.permits().confirms.insert(id.clone(), taken);
        if let Err(e) = self.show_needing_you(&run.conv.id, &card).await {
            if let Some(taken) = self.permits().confirms.remove(&id) {
                let why = format!("the question to the person could not be saved: {e}");
                taken.answer(ConfirmAskAnswer::declined(&why));
            }
            return None;
        }
        Some(id)
    }

    /// Saves `card` with its conversation needing the person, publishes both and rings the
    /// bell, as a turn suspended on a card does.
    pub(super) async fn show_needing_you(
        &self,
        conv: &ConversationId,
        card: &Card,
    ) -> Result<(), EngineError> {
        let mut conv = self.conversation(conv).await?;
        conv.state = ConversationState::NeedsYou;
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            cards: vec![card.clone()],
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_card(card);
        self.publish_conversation(&conv);
        self.tell_needs_you(&conv, card).await;
        Ok(())
    }

    /// The person answered the plugin's card `card`. Does not hold the conversation: the turn
    /// is still running its call, and only the card (and the conversation's state) is saved.
    pub(super) async fn answer_plugin_confirm(
        &self,
        card: &CardId,
        answer: &CardAnswer,
    ) -> Result<(), EngineError> {
        let CardAnswer::Confirmation {
            choice,
            reason,
            typed,
            pick,
            options,
        } = answer
        else {
            return Err(EngineError::Invalid(
                "this answer does not fit a confirmation card".into(),
            ));
        };
        let _answering = self.answering(card)?;
        let card = self.card(card).await?;
        let (wanted, choices) = match &card.body {
            CardBody::Confirmation(data) => (data.type_to_confirm.clone(), data.choices.clone()),
            _ => return Err(EngineError::Invalid("not a confirmation card".into())),
        };
        if card.status != Some(CardStatus::Pending) {
            return Err(EngineError::Conflict(
                "this card was already answered".into(),
            ));
        }
        // A choice that is an end action of the folder's filler ends the conversation: only
        // `conversation.end` with the card checks it (against a stored plan, if any) and marks
        // the end. Other choices, and Decline, still come here.
        if *choice == ConfirmChoice::Confirm
            && let Some(pick) = pick.as_deref()
            && self.picks_end_action(&card, pick).await?
        {
            return Err(EngineError::Invalid(
                "this choice ends the conversation: confirm it with conversation.end".into(),
            ));
        }
        if *choice == ConfirmChoice::AlwaysAllow {
            return Err(EngineError::Invalid(
                "a plugin's confirmation takes Confirm or Decline".into(),
            ));
        }
        let wanted = wanted.as_deref();
        if *choice == ConfirmChoice::Confirm && !typed_matches(wanted, typed.as_deref()) {
            return Err(EngineError::Invalid(format!(
                "type {:?} exactly to confirm",
                wanted.unwrap_or_default()
            )));
        }
        let mut outcome = outcome_of(*choice, reason.as_deref()).map_err(EngineError::Invalid)?;
        outcome.pick = picked(&choices, *choice, pick.as_deref())?;
        let options = picked_options(outcome.pick.as_deref(), options.as_ref())?;
        let Some(taken) = self.permits().confirms.remove(&card.id) else {
            // Nobody waits any more (its call ended, Papote restarted): the card closes.
            let conv = card.conversation_id.clone();
            self.settle_plugin_cards(&conv, vec![card]).await?;
            return Err(EngineError::Conflict(NO_LONGER_WAITS.into()));
        };
        self.settle_plugin_confirm(card, outcome, options, taken)
            .await
    }

    /// Saves `card` settled with `outcome` (answered, or declined) and tells the plugin waiting
    /// on `taken`, with the dialog's `options` on a confirm. When the save fails the question is held on the card again, still pending,
    /// so the person may answer again.
    pub(super) async fn settle_plugin_confirm(
        &self,
        mut card: Card,
        outcome: ConfirmationOutcome,
        options: Option<Map<String, Value>>,
        taken: HeldAsk,
    ) -> Result<(), EngineError> {
        card.status = Some(match outcome.decision {
            ConfirmDecision::Declined => CardStatus::Declined,
            ConfirmDecision::Confirmed | ConfirmDecision::AlwaysAllowed => CardStatus::Answered,
        });
        card.settled_at = Some(self.ports.clock.now());
        card.outcome = Some(CardOutcome::Confirmation(outcome.clone()));
        if let Err(e) = self
            .settle_plugin_cards(&card.conversation_id, vec![card.clone()])
            .await
        {
            self.permits().confirms.insert(card.id.clone(), taken);
            return Err(e);
        }
        taken.answer(ConfirmAskAnswer::of(&outcome, options));
        Ok(())
    }

    /// The call `call` of `run` returned: the plugins' cards still pending for it expire, and
    /// a plugin still waiting on one is answered `declined` / [`STOPPED`].
    pub(super) async fn close_plugin_confirms(&self, run: &Run, call: &ToolCallId) {
        let Ok(cards) = self.ports.store.cards(&run.conv.id).await else {
            return;
        };
        let open: Vec<Card> = cards
            .into_iter()
            .filter(|k| k.turn_id == run.turn.id && k.tool_call_id.as_ref() == Some(call))
            .filter(|k| k.status == Some(CardStatus::Pending) && ends_with_call(k))
            .collect();
        if open.is_empty() {
            return;
        }
        let left: Vec<HeldAsk> = {
            let mut permits = self.permits();
            open.iter()
                .filter_map(|k| permits.confirms.remove(&k.id))
                .collect()
        };
        for taken in left {
            taken.answer(ConfirmAskAnswer::declined(STOPPED));
        }
        // A courtesy: what cannot be saved now is expired by the next start's recovery.
        let _ = self.settle_plugin_cards(&run.conv.id, open).await;
    }

    /// Saves `cards` settled (those still pending expire), and the conversation back to
    /// working when they were what it needed the person for; publishes them and settles their
    /// bell entries.
    pub(super) async fn settle_plugin_cards(
        &self,
        conv: &ConversationId,
        mut cards: Vec<Card>,
    ) -> Result<(), EngineError> {
        let now = self.ports.clock.now();
        for card in &mut cards {
            if card.status == Some(CardStatus::Pending) {
                card.status = Some(CardStatus::Expired);
                card.settled_at = Some(now);
            }
        }
        let mut conv = self.conversation(conv).await?;
        // Another card still pending keeps the conversation waiting on the person.
        let another_pending =
            self.ports.store.cards(&conv.id).await?.iter().any(|k| {
                k.status == Some(CardStatus::Pending) && !cards.iter().any(|c| c.id == k.id)
            });
        let back = conv.state == ConversationState::NeedsYou && !another_pending;
        if back {
            conv.state = ConversationState::Working;
            conv.updated_at = now;
        }
        self.commit(ChangeSet {
            cards: cards.clone(),
            conversations: if back { vec![conv.clone()] } else { Vec::new() },
            ..Default::default()
        })
        .await?;
        for card in &cards {
            self.publish_card(card);
        }
        if back {
            self.publish_conversation(&conv);
        }
        for card in &cards {
            self.tell_settled(card).await;
        }
        Ok(())
    }

    /// The plugins' cards still pending in the turns `turns`, expired: for a restart, which
    /// ended every call that could answer them.
    pub(super) async fn expired_plugin_confirms(
        &self,
        conv: &ConversationId,
        turns: &[RunId],
    ) -> Result<Vec<Card>, EngineError> {
        let now = self.ports.clock.now();
        Ok(self
            .ports
            .store
            .cards(conv)
            .await?
            .into_iter()
            .filter(|k| turns.contains(&k.turn_id) && k.status == Some(CardStatus::Pending))
            .filter(ends_with_call)
            .map(|mut k| {
                k.status = Some(CardStatus::Expired);
                k.settled_at = Some(now);
                k
            })
            .collect())
    }
}

/// The cards one call's questions were held on; dropped with the call (a Stop), it drops the
/// questions still held, which the plugin then reads as `declined` / [`STOPPED`].
struct HeldCards<'a> {
    engine: &'a Engine,
    cards: Vec<CardId>,
}

impl Drop for HeldCards<'_> {
    fn drop(&mut self) {
        let dropped: Vec<HeldAsk> = {
            let mut permits = self.engine.permits();
            self.cards
                .iter()
                .filter_map(|id| permits.confirms.remove(id))
                .collect()
        };
        // Dropped once the lock is released: a dropped question wakes the host.
        drop(dropped);
    }
}

/// Why an answer to a plugin's card finds nobody to tell.
pub(super) const NO_LONGER_WAITS: &str =
    "the plugin no longer waits for this answer: its tool call has ended";

/// The choice a `card.answer` picked on a card listing `choices`: required on **Confirm** of
/// such a card and one it lists; refused on a card without; ignored on **Decline**.
fn picked(
    choices: &[PluginChoice],
    button: ConfirmChoice,
    pick: Option<&str>,
) -> Result<Option<String>, EngineError> {
    match (choices.is_empty(), button, pick) {
        (true, _, None) | (false, ConfirmChoice::Decline, _) => Ok(None),
        (true, _, Some(_)) => Err(EngineError::Invalid(
            "this card lists no choices to pick from".into(),
        )),
        (false, _, None) => Err(EngineError::Invalid(
            "pick one of the card's choices".into(),
        )),
        (false, _, Some(id)) if choices.iter().any(|c| c.id == id) => Ok(Some(id.to_owned())),
        (false, _, Some(id)) => Err(EngineError::Invalid(format!(
            "{id:?} is not one of the card's choices"
        ))),
    }
}

/// The dialog's `options` sent with a `card.answer`: only with a pick, checked as
/// `conversation.end` checks them.
fn picked_options(
    pick: Option<&str>,
    options: Option<&Value>,
) -> Result<Option<Map<String, Value>>, EngineError> {
    match (pick, options) {
        (_, None) => Ok(None),
        (None, Some(_)) => Err(EngineError::Invalid(
            "options go only with a pick of one of the card's choices".into(),
        )),
        (Some(_), Some(options)) => check_options(Some(options))
            .map(Some)
            .map_err(EngineError::Invalid),
    }
}
