//! The person answers a card: the outcome is saved and the turn resumes or ends.

use super::hold::Hold;
use super::turn_failed::SwitchTo;
use super::{Engine, EngineError};
use crate::ask::{all_dismissed, check_answers};
use crate::call_agent::AgentCallEnd;
use crate::card::{
    BudgetChoice, BudgetPausedData, Card, CardAnswer, CardBody, CardOutcome, CardStatus, Choice,
    ChoiceOutcome, QuestionAnswer, QuestionData, QuestionOutcome, TurnCap,
};
use crate::confirm::{ConfirmDecision, ConfirmSource, outcome_of};
use crate::conversation::{Conversation, ConversationState, Turn, TurnStatus, usd_to_micros};
use crate::ids::{CardId, RunId};
use crate::not_found::NotFoundReason;
use crate::store::ChangeSet;
use crate::time::Timestamp;

impl Engine {
    /// Saves the person's answer to a pending card. Returns the turn to [`Engine::drive`] when
    /// the answer resumes it (an answer, **Continue once**, **Resume**, **Retry**, **Switch
    /// model**); `None` when it ends it (**Stop**: the card expires).
    ///
    /// What an answer does happens before the card and its turn are saved, because the
    /// outcome the card keeps says what it did (the plugins added, each lesson written or why
    /// not). So when that save fails, the card stays pending with its effects done, and the
    /// person may answer again. Each effect bears a second answer: **Always allow** writes the
    /// same grant and lends the same origin again, **Add** reads a plugin it already added as
    /// added (`AlreadyAdded`), and a lesson already written no longer applies to its file and
    /// is reported failed, never written twice.
    ///
    /// An answer sent as the card shows waits for the loop that raised it to let go of the
    /// conversation, and for a short action that holds it; [`EngineError::Busy`] only while a
    /// loop drives a turn there.
    pub async fn answer_card(
        &self,
        id: &CardId,
        answer: &CardAnswer,
    ) -> Result<Option<RunId>, EngineError> {
        let resumed = self.answer_card_saved(id, answer).await?;
        self.log_answer(id).await;
        Ok(resumed)
    }

    /// One Activity entry for the answer just saved to card `id`: its kind and whether the
    /// person said yes or no (`declined`), never what they typed or chose. A card read back
    /// that is not settled, or outside a workspace, logs nothing.
    async fn log_answer(&self, id: &CardId) {
        let Ok(Some(card)) = self.ports.store.card(id).await else {
            return;
        };
        let (outcome, decision) = match card.status {
            Some(CardStatus::Declined) => (
                crate::plugin::activity::ActivityOutcome::Refused,
                "declined",
            ),
            Some(CardStatus::Answered) => (
                crate::plugin::activity::ActivityOutcome::Allowed,
                "answered",
            ),
            _ => return,
        };
        let Ok(conv) = self.conversation(&card.conversation_id).await else {
            return;
        };
        let data = serde_json::json!({ "card": card.kind(), "decision": decision });
        self.log_user(
            &conv,
            crate::plugin::activity_kinds::USER_ANSWER,
            outcome,
            data,
        );
    }

    async fn answer_card_saved(
        &self,
        id: &CardId,
        answer: &CardAnswer,
    ) -> Result<Option<RunId>, EngineError> {
        let not_found =
            || EngineError::not_found(NotFoundReason::UnknownCard, format!("card {id}"));
        let first = self.ports.store.card(id).await?.ok_or_else(not_found)?;
        // Not waited on by its turn: answered apart, without holding the conversation.
        if matches!(first.body, CardBody::PermissionRefused(_)) {
            self.answer_refused(id, answer).await?;
            return Ok(None);
        }
        if matches!(first.body, CardBody::Notification(_)) {
            self.press_notification(first, answer).await?;
            return Ok(None);
        }
        // A runner's question for an account, on the plugin's card: its call is still open.
        if self.is_account_hold(id) {
            self.answer_account_hold(id, answer).await?;
            return Ok(None);
        }
        // A plugin's own question: its call is still open in a running turn.
        if super::plugin_confirm::is_plugin_confirm(&first) {
            self.answer_plugin_confirm(id, answer).await?;
            return Ok(None);
        }
        let _hold = self.hold_for_answer(&first).await?;
        let conv_id = first.conversation_id;
        let mut card = self.ports.store.card(id).await?.ok_or_else(not_found)?;
        let mut turn = self.waiting_turn(&card).await?;
        let mut conv = self.conversation(&conv_id).await?;
        let (status, outcome) = self
            .outcome_of_answer(&card, answer, &mut turn, &mut conv)
            .await?;
        let now = self.ports.clock.now();
        card.status = Some(status);
        card.outcome = outcome;
        card.settled_at = Some(now);
        self.settle_answered(card, turn, conv, now).await
    }

    /// Holds the conversation for the answer to `card`. The loop publishes `needs-you` once it
    /// saved the card with its turn `waiting`, then still holds the conversation a moment (the
    /// bell, what was handed to it): the person may answer as soon as the card shows, so the
    /// answer waits for that loop to let go rather than fail `Busy`, as it waits for a short
    /// action and as a rename does ([`Engine::hold_for_rename`]). A turn saved `waiting` is
    /// one its loop is done with, so the wait is short. [`EngineError::Busy`] while a loop
    /// drives a turn there that does not wait (this card's, resumed by an earlier answer).
    async fn hold_for_answer(&self, card: &Card) -> Result<Hold<'_>, EngineError> {
        loop {
            let signals = match self.hold_when_free(&card.conversation_id, None).await {
                Ok(hold) => return Ok(hold),
                Err(Some(signals)) => signals,
                Err(None) => {
                    return Err(EngineError::Conflict(super::shutdown::STOPPING.into()));
                }
            };
            if self.turn(&card.turn_id).await?.status != TurnStatus::Waiting {
                return Err(EngineError::Busy);
            }
            signals.ended.wait().await;
        }
    }

    /// The turn `card` waits on, when the card is pending and its turn waits.
    async fn waiting_turn(&self, card: &Card) -> Result<Turn, EngineError> {
        match card.status {
            None => return Err(EngineError::Conflict("this card takes no answer".into())),
            Some(CardStatus::Pending) => {}
            Some(_) => {
                return Err(EngineError::Conflict(
                    "this card was already answered".into(),
                ));
            }
        }
        let turn = self.turn(&card.turn_id).await?;
        if turn.status != TurnStatus::Waiting {
            return Err(EngineError::Conflict(
                "this card's turn is not waiting".into(),
            ));
        }
        Ok(turn)
    }

    /// The status and outcome `answer` gives `card`, with what it changes of the turn (a
    /// cap raised) and the conversation (a model switched). `Invalid` when it does not fit.
    async fn outcome_of_answer(
        &self,
        card: &Card,
        answer: &CardAnswer,
        turn: &mut Turn,
        conv: &mut Conversation,
    ) -> Result<(CardStatus, Option<CardOutcome>), EngineError> {
        match (&card.body, answer) {
            (CardBody::Question(data), CardAnswer::Question { answers }) => {
                let outcome = question_outcome(data, answers)?;
                self.check_answer_images(&card.conversation_id, answers)
                    .await?;
                Ok(outcome)
            }
            (
                CardBody::Confirmation(data),
                CardAnswer::Confirmation {
                    choice,
                    reason,
                    pick,
                    options,
                    ..
                },
            ) => {
                if options.is_some() {
                    return Err(EngineError::Invalid(
                        "this card lists no choices to pick from".into(),
                    ));
                }
                // A command's gate card lists its three answers as choices.
                let outcome = if data.source == ConfirmSource::Gate && !data.choices.is_empty() {
                    self.answer_command_gate(
                        conv,
                        data,
                        *choice,
                        reason.as_deref(),
                        pick.as_deref(),
                    )
                    .await?
                } else if pick.is_some() {
                    return Err(EngineError::Invalid(
                        "this card lists no choices to pick from".into(),
                    ));
                } else {
                    let outcome =
                        outcome_of(*choice, reason.as_deref()).map_err(EngineError::Invalid)?;
                    self.answer_origin(conv, data, outcome.decision).await?;
                    outcome
                };
                let status = match outcome.decision {
                    ConfirmDecision::Confirmed | ConfirmDecision::AlwaysAllowed => {
                        CardStatus::Answered
                    }
                    ConfirmDecision::Declined => CardStatus::Declined,
                };
                Ok((status, Some(CardOutcome::Confirmation(outcome))))
            }
            (
                CardBody::AddPlugin(data),
                CardAnswer::AddPlugin {
                    choice,
                    reason,
                    plan,
                    declined,
                },
            ) => {
                self.answer_add_plugin(
                    conv,
                    data,
                    *choice,
                    reason.as_deref(),
                    plan.as_ref(),
                    declined,
                )
                .await
            }
            (
                CardBody::LinkMcp(data),
                CardAnswer::LinkMcp {
                    choice,
                    reason,
                    draft,
                    tools,
                    local_confirmed,
                },
            ) => {
                let answer = super::link_mcp::LinkMcpAnswer {
                    choice: *choice,
                    reason: reason.as_deref(),
                    draft: draft.as_ref(),
                    tools: tools.as_deref(),
                    local_confirmed: *local_confirmed,
                };
                self.answer_link_mcp(conv, &card.turn_id, data, answer)
                    .await
            }
            (CardBody::Lessons(data), CardAnswer::Lessons { lessons }) => {
                self.answer_lessons(conv, data, lessons).await
            }
            (CardBody::BudgetPaused(data), CardAnswer::BudgetPaused { choice }) => {
                self.answer_budget(conv, data, *choice, turn).await
            }
            (
                CardBody::TurnFailed(data),
                CardAnswer::TurnFailed {
                    choice,
                    provider,
                    model,
                },
            ) => {
                let switch = SwitchTo {
                    provider: provider.as_deref(),
                    model: model.as_deref(),
                };
                self.answer_turn_failed(conv, data.reason, *choice, switch)
            }
            (CardBody::WorkingFolderFailed(data), CardAnswer::WorkingFolderFailed { choice }) => {
                Ok(self.answer_working_folder(conv, data, *choice))
            }
            _ => Err(EngineError::Invalid(format!(
                "this answer does not fit a {} card",
                card.kind()
            ))),
        }
    }

    /// A `budget-paused` card's button: **Continue once** allows one more cap's worth of the
    /// cap reached (the cost, else the steps); **Stop** expires the card.
    async fn answer_budget(
        &self,
        conv: &Conversation,
        data: &BudgetPausedData,
        choice: BudgetChoice,
        turn: &mut Turn,
    ) -> Result<(CardStatus, Option<CardOutcome>), EngineError> {
        if choice == BudgetChoice::Stop {
            return Ok((CardStatus::Expired, None));
        }
        let settings = self.settings_of(conv).await?;
        // One more cap's worth on top of what has been spent: by the pool the turn leads or
        // draws on ([`Engine::pool_spend_of`]), else by the turn alone. A cap set to 0 (no cap)
        // since the pause lifts the turn's allowance: 0 is no cap too.
        let spent = self.pool_spend_of(turn).await?;
        match data.cap {
            Some(TurnCap::Cost) => {
                let cap = usd_to_micros(settings.max_cost_per_turn);
                turn.cost_allowance_micros = if cap == 0 {
                    0
                } else {
                    spent.cost_micros.saturating_add(cap)
                };
            }
            _ => {
                let cap = settings.max_steps_per_turn;
                turn.step_allowance = if cap == 0 {
                    0
                } else {
                    spent.steps.saturating_add(cap)
                };
            }
        }
        Ok((
            CardStatus::Answered,
            Some(choice_outcome(Choice::ContinuedOnce)),
        ))
    }

    /// Saves the settled card with its turn, the conversation and any callers of a nested run,
    /// publishes them, and returns the turn to drive: the top caller's when there are callers,
    /// else this one's when the answer resumes it.
    async fn settle_answered(
        &self,
        card: Card,
        mut turn: Turn,
        mut conv: Conversation,
        now: Timestamp,
    ) -> Result<Option<RunId>, EngineError> {
        let resumes = card.status != Some(CardStatus::Expired);
        // A nested run's card: its callers waited with it and go on either way, the top one
        // driven (its pending call takes the nested run up again, or reads that it stopped).
        let mut callers: Vec<_> = self
            .callers_of(&turn)
            .await?
            .into_iter()
            .map(|mut t| {
                t.status = TurnStatus::Running;
                t
            })
            .collect();
        if resumes {
            // Paused by the pool its top turn shares: Continue once raises that turn's ceiling.
            self.raise_pool_ceiling(&card, &turn, &conv, &mut callers)
                .await?;
        }
        // A top-level turn ends here (a failed turn dismissed, a budget stop): a folder the
        // call `conversation.end` answered removed is cleared, as in `end_stopped`.
        let ends_top = !resumes && !turn.is_nested();
        let mut cleared = false;
        if resumes {
            turn.status = TurnStatus::Running;
            conv.state = ConversationState::Working;
        } else {
            turn.status = TurnStatus::Stopped;
            turn.ended_at = Some(now);
            if ends_top {
                let saved = self.ports.store.messages(&conv.id).await?;
                cleared = self.end_mark_clears(&mut conv, &turn.id, &saved);
            }
            conv.state = if callers.is_empty() {
                ConversationState::YourTurn
            } else {
                ConversationState::Working
            };
        }
        conv.updated_at = now;
        let mut turns = vec![turn.clone()];
        turns.extend(callers.iter().cloned());
        let mut cards = vec![card.clone()];
        if !resumes {
            // Stop on a card inside a nested run ends that run: its `agent-call` card says so.
            cards.extend(self.settle_call_card(&turn, AgentCallEnd::Stopped).await?);
        }
        self.commit(ChangeSet {
            cards: cards.clone(),
            turns,
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        if ends_top {
            self.end_mark_saved(&conv.id, cleared);
        }
        for k in &cards {
            self.publish_card(k);
        }
        self.publish_conversation(&conv);
        self.tell_settled(&card).await;
        if !resumes {
            self.turn_over(&turn.id);
            // What **Allow once** gave, a tab shared while the card waited included, ends with
            // the top-level turn; a nested run's caller keeps it.
            if ends_top {
                self.origins.end_turn(&conv.id);
            }
            self.tell_turn_ended(&conv, &turn);
        }
        Ok(match callers.last() {
            Some(top) => Some(top.id.clone()),
            None => resumes.then_some(turn.id),
        })
    }
}

/// A `question` card's answers, checked: declined when every question was dismissed.
fn question_outcome(
    data: &QuestionData,
    answers: &[QuestionAnswer],
) -> Result<(CardStatus, Option<CardOutcome>), EngineError> {
    check_answers(data, answers).map_err(EngineError::Invalid)?;
    let status = if all_dismissed(answers) {
        CardStatus::Declined
    } else {
        CardStatus::Answered
    };
    let outcome = CardOutcome::Question(QuestionOutcome {
        answers: answers.to_vec(),
    });
    Ok((status, Some(outcome)))
}

/// A button's outcome, naming no model.
pub(super) fn choice_outcome(choice: Choice) -> CardOutcome {
    CardOutcome::Choice(ChoiceOutcome {
        choice,
        model: None,
    })
}
