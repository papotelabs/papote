//! A plugin's access that its permissions do not list, held while the agent's approval level
//! answers (wiki: Permissions and approval levels › 5, step ③).
//!
//! While a plugin tool call runs, the engine polls a [`Pump`] beside it. A question from the
//! plugin's runner (a host, a program or a secret it reached that its Granted list does not
//! cover) is judged as the act `plugin.grant:<plugin>:<item>` by the level of the turn's
//! approval mode ([`Preset`]):
//! - **Allow**: the item is added to Granted, the runner is sent its widened grant and the
//!   access goes on, with no card;
//! - **Ask**: one card (the `permission-refused` card, which is the wire form of the page's
//!   *Add this permission?* card) and the access waits. **Add and continue** is *Always
//!   allow*, **Only this time** is *Allow once*, **Decline** is *Keep refused* and **Never**
//!   adds the item to Blocked ([`Engine::answer_refused`]);
//! - **Deny**: refused, with no card.
//!
//! The answer to the card settles the held question, so the tool never sees a refusal that was
//! not the person's. A question still held when its call ends (the call returned, or the turn
//! was stopped) is dropped with it: the runner reads it as abandoned, and the card, if answered
//! later, settles nothing.

use super::Engine;
use super::drive::Run;
use crate::card::CardBody;
use crate::ids::{CardId, ToolCallId};
use crate::permission_items::{Act, Size, State};
use crate::plugin::grant_desk::{GrantAnswer, Pump, Question};
use crate::plugin::grant_items::GrantOrigin;
use crate::plugin::names::{GrantOwner, PluginId};
use crate::plugin::refused::{PermissionRefusedData, Refusal};
use std::convert::Infallible;

impl Engine {
    /// Judges every question the plugin's runner asks during the call of `tool`, for as long as
    /// the caller polls it (beside the call itself: it never ends by itself). The questions it
    /// holds on a card are dropped when the caller drops it, once the call is over.
    pub(super) async fn serve_grants(
        &self,
        run: &Run,
        call: &ToolCallId,
        plugin: &PluginId,
        tool: &str,
        pump: &Pump<'_>,
    ) -> Infallible {
        let mut held = HeldCards {
            engine: self,
            cards: Vec::new(),
        };
        loop {
            let question = pump.next().await;
            let card = self.judge_grant(run, call, plugin, tool, question).await;
            held.cards.extend(card);
        }
    }

    /// Answers `question` as the level says; the card it raised, when it holds the question on
    /// one.
    async fn judge_grant(
        &self,
        run: &Run,
        call: &ToolCallId,
        plugin: &PluginId,
        tool: &str,
        question: Question,
    ) -> Option<CardId> {
        if question.ask.act.item().kind() == crate::permission_items::Kind::Account {
            return self.judge_account(run, call, plugin, tool, question).await;
        }
        let workspace = question.ask.workspace.clone();
        let act = question.ask.act.clone();
        let grant = match crate::permission_items::Act::grant(plugin.as_str(), &act) {
            Ok(grant) => grant,
            Err(e) => {
                question.answer(GrantAnswer::Refused(format!("cannot ask for {act}: {e}")));
                return None;
            }
        };
        let here = run.level_here();
        // A program, and a host or secret the manifest never declared, are large whatever the
        // table says: a level that adds small and medium items at once still asks for them.
        let size = self.grant_size(plugin, &act, run);
        let verdict = here
            .level
            .decide_item(grant.item(), &here.always_deny, size);
        match verdict.state {
            State::Deny => {
                question.answer(GrantAnswer::Refused(format!(
                    "refused by the agent's approval level: {grant}. Only the person can add \
                     {act} to {plugin}, in {}.",
                    crate::permission_outcome::settings_place(plugin.as_str())
                )));
                None
            }
            State::Allow => {
                let origin = GrantOrigin::Level {
                    level: run.approval_mode().to_string(),
                    conversation: Some(run.conv.id.to_string()),
                };
                let added = self
                    .gateway
                    .allow_item(&workspace, plugin.as_str(), act.item(), origin)
                    .await;
                question.answer(match added {
                    Ok(_) => GrantAnswer::Granted,
                    Err(e) => GrantAnswer::Refused(format!("cannot add {act} to {plugin}: {e}")),
                });
                None
            }
            // Nobody answers an unattended run's card: refused, with none raised.
            State::Ask if run.turn.unattended => {
                let refused = self.refuse_unattended(run, &format!("{plugin}.{tool}"));
                question.answer(GrantAnswer::Refused(refused));
                None
            }
            State::Ask => self.hold_on_card(run, call, plugin, tool, question).await,
        }
    }

    /// The size of what the plugin's runner reached, as a request to add it to its grant
    /// ([`crate::permission_items::RiskSizes::size_of_grant_request`]).
    fn grant_size(&self, plugin: &PluginId, act: &Act, run: &Run) -> Size {
        let declared = self.declares(plugin.as_str(), act.item());
        run.sizes.size_of_grant_request(act.item(), declared)
    }

    /// Raises the card for `question` and keeps the question until the card is answered
    /// ([`Engine::settle_held`]) or its call ends; the card, when the question is kept.
    async fn hold_on_card(
        &self,
        run: &Run,
        call: &ToolCallId,
        plugin: &PluginId,
        tool: &str,
        question: Question,
    ) -> Option<CardId> {
        let owner = GrantOwner::from(plugin);
        let Some(refusal) = Refusal::of_act(&owner, question.ask.act.item()) else {
            let why = format!(
                "{} cannot be asked for while the plugin runs",
                question.ask.act
            );
            question.answer(GrantAnswer::Refused(why));
            return None;
        };
        let fallback = refusal.fallback();
        let size = self.grant_size(plugin, &question.ask.act, run);
        let data = PermissionRefusedData::new(refusal, Some(format!("{plugin}.{tool}")))
            .while_waiting()
            .sized(size);
        let card = self.new_card(
            &run.turn,
            Some(call.clone()),
            CardBody::PermissionRefused(data),
            fallback,
        );
        let id = card.id.clone();
        self.permits().waiting.insert(id.clone(), question);
        // Like a plugin's own question: the conversation needs the person while it is held.
        if let Err(e) = self.show_needing_you(&run.conv.id, &card).await {
            let held = self.permits().waiting.remove(&id);
            if let Some(question) = held {
                question.answer(GrantAnswer::Refused(format!(
                    "the question to the person could not be saved: {e}"
                )));
            }
            return None;
        }
        Some(id)
    }

    /// The person answered the card `id`: the question it held, if any, gets its answer.
    pub(super) fn settle_held(&self, id: &CardId, answer: GrantAnswer) {
        let held = self.permits().waiting.remove(id);
        if let Some(question) = held {
            question.answer(answer);
        }
    }
}

/// The cards one call's questions were held on; dropped with the call's [`Engine::serve_grants`],
/// it drops the questions still held, which the runner then reads as abandoned.
struct HeldCards<'a> {
    engine: &'a Engine,
    cards: Vec<CardId>,
}

impl Drop for HeldCards<'_> {
    fn drop(&mut self) {
        let dropped: Vec<Question> = {
            let mut permits = self.engine.permits();
            self.cards
                .iter()
                .filter_map(|id| permits.waiting.remove(id))
                .collect()
        };
        // Dropped once the lock is released: a dropped question wakes the runner.
        drop(dropped);
    }
}
