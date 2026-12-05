//! The person answers a `turn-failed` card: **Resume**, **Retry**, **Switch model** or **Stop**.
//!
//! Which buttons a reason takes (wiki: Core tools and cards › `turn-failed`):
//! - `interrupted`: **Resume** and **Stop**.
//! - `context-full`: **Switch model** and **Stop**. A plain **Retry** would send the same request
//!   to the same window and fail again. **Compact and retry** is the eventual answer there, but
//!   compaction is not built; the core does not know context windows either, so **Switch
//!   model** takes any model the provider offers.
//! - `no-tier-mapped`: **Switch model** and **Stop**; a Retry would find no tier mapped again.
//! - every other reason: **Retry**, **Switch model** and **Stop**.

use super::answer::choice_outcome;
use super::{Engine, EngineError};
use crate::card::{
    CardOutcome, CardStatus, Choice, ChoiceOutcome, TurnFailedChoice, TurnFailedReason,
};
use crate::choice::ChoicePatch;
use crate::conversation::Conversation;

/// The model **Switch model** names, as `card.answer` sent it: both only for that button.
pub(super) struct SwitchTo<'a> {
    /// A configured provider; `None`: the conversation's.
    pub provider: Option<&'a str>,
    /// A model of that provider; required for **Switch model**.
    pub model: Option<&'a str>,
}

impl Engine {
    /// The status and outcome of a `turn-failed` card answered with `choice`. **Switch model**
    /// sets `conv`'s provider and model, checked as [`Engine::choose`] checks them; the caller
    /// saves `conv` with the card, so the retried call, which reads the conversation's choice
    /// when it is driven again, runs on the new model.
    pub(super) fn answer_turn_failed(
        &self,
        conv: &mut Conversation,
        reason: TurnFailedReason,
        choice: TurnFailedChoice,
        switch: SwitchTo<'_>,
    ) -> Result<(CardStatus, Option<CardOutcome>), EngineError> {
        if choice != TurnFailedChoice::SwitchModel
            && (switch.provider.is_some() || switch.model.is_some())
        {
            return Err(EngineError::Invalid(
                "provider and model go with switch-model only".into(),
            ));
        }
        let interrupted = reason == TurnFailedReason::Interrupted;
        let answered = |choice| Ok((CardStatus::Answered, Some(choice_outcome(choice))));
        match choice {
            TurnFailedChoice::Resume if interrupted => answered(Choice::Resumed),
            TurnFailedChoice::Retry if reason == TurnFailedReason::ContextFull => {
                Err(EngineError::Invalid(
                    "the conversation no longer fits this model's context: retrying would fail \
                     again; switch to a model with a larger context, or stop the turn"
                        .into(),
                ))
            }
            TurnFailedChoice::Retry if reason == TurnFailedReason::NoTierMapped => {
                Err(EngineError::Invalid(
                    "no tier is mapped on this provider: retrying would find the same; map one \
                     in Settings › Providers & models and switch model, or stop the turn"
                        .into(),
                ))
            }
            TurnFailedChoice::Retry if !interrupted => answered(Choice::Retried),
            TurnFailedChoice::SwitchModel if !interrupted => {
                let model = self.switch_model(conv, switch)?;
                let outcome = CardOutcome::Choice(ChoiceOutcome {
                    choice: Choice::Switched,
                    model: Some(model),
                });
                Ok((CardStatus::Answered, Some(outcome)))
            }
            TurnFailedChoice::Stop => {
                Ok((CardStatus::Expired, Some(choice_outcome(Choice::Stopped))))
            }
            _ => Err(EngineError::Invalid(format!(
                "a turn-failed card with reason {} takes no {}",
                wire_name(&reason),
                wire_name(&choice)
            ))),
        }
    }

    /// Sets `conv`'s provider and model to the ones named; returns the model.
    fn switch_model(
        &self,
        conv: &mut Conversation,
        switch: SwitchTo<'_>,
    ) -> Result<String, EngineError> {
        let Some(model) = switch.model else {
            return Err(EngineError::Invalid(
                "switch-model needs the model to switch to".into(),
            ));
        };
        let patch = ChoicePatch {
            provider: switch.provider.map(str::to_owned),
            model: Some(model.to_owned()),
            ..Default::default()
        };
        let mut next = self.choice_options().apply(&conv.choice(), &patch)?;
        // The person picked it on the card: a choice, which a later switch of agent keeps.
        next.mark_chosen(&patch);
        conv.set_choice(next);
        Ok(model.to_owned())
    }
}

/// A unit variant as on the wire (`context-full`, `retry`); its debug form if it has no serde
/// name (never, for the enums named here).
fn wire_name<T: serde::Serialize + std::fmt::Debug>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name,
        _ => format!("{value:?}"),
    }
}
