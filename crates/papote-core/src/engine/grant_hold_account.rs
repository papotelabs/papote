//! A plugin's runner asks for an account its grant lacks, during an agent's tool call (design:
//! Connected accounts › 5.3, 5.4): a request header that refers to it, or `account.ensure`.
//!
//! It is judged as `papote.request_permission` judges one, at the size of the scopes the
//! plugin's manifest declares for the provider (all or nothing), widened by the account's own
//! for a provider that cannot narrow a token ([`Engine::scopes_to_grant`]): granted already,
//! blocked, added
//! at once when the level allows, refused when it denies, else a card. The card is the account
//! card of § 5.3 with the plugin's own `why`, raised by the plugin (`source: "plugin"`), so it is
//! answered apart from the turn ([`Engine::answer_account_hold`]) and expires with the call. The
//! question waits on it in [`super::lending::Permits::waiting`], dropped with the call as any
//! held question; [`super::lending::Permits::account_holds`] keeps what a **Confirm** grants.
//!
//! A plugin is offered only the providers its manifest requests: an account of another is
//! refused without a card.

use super::Engine;
use super::drive::Run;
use super::permission_accounts::account_outcome;
use super::plugin_confirm::NO_LONGER_WAITS;
use crate::card::{CardAnswer, CardBody, CardOutcome, CardStatus};
use crate::confirm::{ConfirmChoice, ConfirmDecision, outcome_of};
use crate::engine::EngineError;
use crate::ids::{CardId, ToolCallId, WorkspaceSlug};
use crate::permission_items::Item;
use crate::permission_outcome::{Outcome, settings_place};
use crate::permission_tools::{PermissionRequest, plugin_account_confirmation};
use crate::plugin::accounts::declared_request;
use crate::plugin::grant_desk::{GrantAnswer, Question};
use crate::plugin::grant_items::GrantOrigin;
use crate::plugin::names::PluginId;

/// What a **Confirm** of an account card grants.
pub(super) struct AccountHold {
    workspace: WorkspaceSlug,
    plugin: PluginId,
    item: Item,
    scopes: Vec<String>,
}

/// The reason a card shows when the manifest gives none.
const NO_WHY: &str = "(the plugin's manifest gives no reason)";

impl Engine {
    /// Answers `question`, an account `plugin` reached during the call `call` of `tool`; the
    /// card it raised, when it holds the question on one.
    pub(super) async fn judge_account(
        &self,
        run: &Run,
        call: &ToolCallId,
        plugin: &PluginId,
        tool: &str,
        question: Question,
    ) -> Option<CardId> {
        let workspace = question.ask.workspace.clone();
        let item = question.ask.act.item().clone();
        let provider = item.account_parts().map(|(p, _)| p).unwrap_or_default();
        let declared = self
            .ports
            .plugins
            .found()
            .get(plugin.as_str())
            .and_then(|m| {
                let request = declared_request(&m.requests, provider)?;
                Some((request.scopes.clone(), request.why.clone(), m.name.clone()))
            });
        let Some((declared, why, name)) = declared else {
            question.answer(GrantAnswer::Refused(format!(
                "{plugin} does not request account:{provider} in its manifest: a plugin is \
                 offered only the accounts of the providers it requests"
            )));
            return None;
        };
        let scopes = self.scopes_to_grant(&item, declared).await;
        let outcome = match self.lists_of(&workspace, plugin.as_str()).await {
            Ok((granted, blocked)) => {
                account_outcome(run, plugin.as_str(), &item, &scopes, &granted, &blocked)
            }
            Err(e) => Err(e),
        };
        let refuse = question_refused;
        let answer = match outcome {
            Err(e) => refuse(format!("cannot ask for {item}: {e}")),
            Ok(Outcome::Granted) => GrantAnswer::Granted,
            Ok(Outcome::Blocked) => refuse(format!("blocked by the person: {item}")),
            Ok(Outcome::Refused) => refuse(format!(
                "refused by the agent's approval level. Only the person can grant {item} to \
                 {plugin}, in {}.",
                settings_place(plugin.as_str())
            )),
            Ok(Outcome::AtOnce) => {
                let origin = GrantOrigin::Level {
                    level: run.choice.approval_mode.to_string(),
                    conversation: Some(run.conv.id.to_string()),
                };
                match self
                    .gateway
                    .allow_account(&workspace, plugin.as_str(), &item, &scopes, origin)
                    .await
                {
                    Ok(_) => GrantAnswer::Granted,
                    Err(e) => refuse(format!("cannot grant {item} to {plugin}: {e}")),
                }
            }
            Ok(Outcome::Card) if run.turn.unattended => {
                refuse(self.refuse_unattended(run, &format!("{plugin}.{tool}")))
            }
            Ok(Outcome::Card) => {
                let hold = AccountHold {
                    workspace,
                    plugin: plugin.clone(),
                    item,
                    scopes,
                };
                let why = why.unwrap_or_else(|| NO_WHY.to_owned());
                return self
                    .hold_account(run, call, hold, &why, &name, question)
                    .await;
            }
        };
        question.answer(answer);
        None
    }

    /// Raises the account card of `hold` and keeps `question` on it; the card, once saved.
    async fn hold_account(
        &self,
        run: &Run,
        call: &ToolCallId,
        hold: AccountHold,
        why: &str,
        plugin_name: &str,
        question: Question,
    ) -> Option<CardId> {
        let request = PermissionRequest {
            plugin: hold.plugin.to_string(),
            item: hold.item.clone(),
            scopes: hold.scopes.clone(),
            reason: why.to_owned(),
        };
        let size = run.sizes.size_of_account(&hold.item, &hold.scopes);
        let data = plugin_account_confirmation(&request, size, plugin_name);
        let text = format!("{} asks to use {}", hold.plugin, hold.item);
        let card = self.new_card(
            &run.turn,
            Some(call.clone()),
            CardBody::Confirmation(data),
            text,
        );
        let id = card.id.clone();
        {
            let mut permits = self.permits();
            // Holds whose question went with its call are forgotten here.
            let waiting: Vec<CardId> = permits.waiting.keys().cloned().collect();
            permits.account_holds.retain(|k, _| waiting.contains(k));
            permits.waiting.insert(id.clone(), question);
            permits.account_holds.insert(id.clone(), hold);
        }
        if let Err(e) = self.show_needing_you(&run.conv.id, &card).await {
            let held = {
                let mut permits = self.permits();
                permits.account_holds.remove(&id);
                permits.waiting.remove(&id)
            };
            if let Some(question) = held {
                question.answer(question_refused(format!(
                    "the question to the person could not be saved: {e}"
                )));
            }
            return None;
        }
        Some(id)
    }

    /// Whether `card` is an account card a runner's question waits on.
    pub(super) fn is_account_hold(&self, card: &CardId) -> bool {
        self.permits().account_holds.contains_key(card)
    }

    /// The person answered the account card `id`: **Confirm** grants the account with its
    /// scopes and lets the plugin's request go on; **Decline** refuses it. The card is saved
    /// settled; the turn is not held, its call is still open.
    pub(super) async fn answer_account_hold(
        &self,
        id: &CardId,
        answer: &CardAnswer,
    ) -> Result<(), EngineError> {
        let CardAnswer::Confirmation {
            choice,
            reason,
            pick,
            options,
            ..
        } = answer
        else {
            return Err(EngineError::Invalid(
                "this answer does not fit a confirmation card".into(),
            ));
        };
        if *choice == ConfirmChoice::AlwaysAllow || pick.is_some() || options.is_some() {
            return Err(EngineError::Invalid(
                "an account card takes Confirm or Decline".into(),
            ));
        }
        let _answering = self.answering(id)?;
        let mut card = self.card(id).await?;
        if card.status != Some(CardStatus::Pending) {
            return Err(EngineError::Conflict(
                "this card was already answered".into(),
            ));
        }
        let outcome = outcome_of(*choice, reason.as_deref()).map_err(EngineError::Invalid)?;
        let (hold, waits) = {
            let mut permits = self.permits();
            (
                permits.account_holds.remove(id),
                permits.waiting.contains_key(id),
            )
        };
        let conversation = card.conversation_id.clone();
        let Some(hold) = hold.filter(|_| waits) else {
            self.settle_plugin_cards(&conversation, vec![card]).await?;
            return Err(EngineError::Conflict(NO_LONGER_WAITS.into()));
        };
        let answer = match outcome.decision {
            ConfirmDecision::Declined => {
                question_refused(format!("the person declined: {}", hold.item))
            }
            ConfirmDecision::Confirmed | ConfirmDecision::AlwaysAllowed => {
                match self
                    .gateway
                    .allow_account(
                        &hold.workspace,
                        hold.plugin.as_str(),
                        &hold.item,
                        &hold.scopes,
                        GrantOrigin::Person,
                    )
                    .await
                {
                    Ok(_) => GrantAnswer::Granted,
                    Err(e) => question_refused(format!(
                        "cannot grant {} to {}: {e}",
                        hold.item, hold.plugin
                    )),
                }
            }
        };
        card.status = Some(match outcome.decision {
            ConfirmDecision::Declined => CardStatus::Declined,
            _ => CardStatus::Answered,
        });
        card.settled_at = Some(self.ports.clock.now());
        card.outcome = Some(CardOutcome::Confirmation(outcome));
        self.settle_held(id, answer);
        self.settle_plugin_cards(&conversation, vec![card]).await
    }
}

fn question_refused(why: String) -> GrantAnswer {
    GrantAnswer::Refused(why)
}
