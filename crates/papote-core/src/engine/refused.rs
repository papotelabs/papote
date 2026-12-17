//! The `permission-refused` card in the turn (wiki: Core tools and cards › `permission-refused`).
//!
//! - **Raised** by the loop when a plugin tool call returns and the [`RefusalDesk`] kept
//!   refusals for it: one card is shown per plugin, resource and target in the turn (a repeat
//!   raises none; Activity has the line). A call that failed has the refusals as its `isError`
//!   text; one that succeeded dealt with them itself and keeps its result, with their text on
//!   the lines after it. The turn does not wait.
//! - **Answered** apart from the loop, which may still be running: the card alone is saved.
//!   **Allow once** lends the target for the rest of the card's turn, to that turn's calls only
//!   ([`super::lending`]); **Always allow** writes the grant through the gateway;
//!   **Keep refused** changes nothing; a file card's **Reload** restarts the plugin. A host
//!   refused to Papote's command tool (owner `papote`, which keeps no grant) is answered on the
//!   workspace's levels instead: **Always allow** adds an allow row to the conversation's level,
//!   **Never** adds the item to Always deny ([`super::level_answer`]).
//! - The model's **next step gets a note** of each answer ([`Engine::add_notes`]).
//!
//! What is lent and the notes waiting live in memory: a restart of Papote ends every turn, and
//! drops the notes not yet sent.

use super::drive::Run;
use super::lending::{Lent, Permits};
use super::{Engine, EngineError};
use crate::card::{Card, CardAnswer, CardBody, CardOutcome, CardStatus};
use crate::conversation::TurnStatus;
use crate::ids::{CardId, ConversationId, ToolCallId, WorkspaceSlug};
use crate::message::{Block, Message, Role};
use crate::permission_items::Item;
use crate::plugin::PluginError;
use crate::plugin::gateway::GatewayError;
use crate::plugin::grant_desk::GrantAnswer;
use crate::plugin::names::GrantOwner;
use crate::plugin::refused::{
    Addition, PermissionChoice, PermissionRefusedData, PermissionRefusedOutcome, Refusal,
    RefusedChoice, RefusedResource, ReloadState, note, reloaded_note,
};
use crate::plugin::refused_desk::RefusalDesk;
use crate::store::ChangeSet;
use crate::view::EventSink;
use std::sync::{Arc, MutexGuard};

/// Holds a card while it is answered, so two answers to it cannot cross; released on drop.
pub(super) struct Answering<'a> {
    engine: &'a Engine,
    card: CardId,
}

impl Drop for Answering<'_> {
    fn drop(&mut self) {
        self.engine.permits().answering.remove(&self.card);
    }
}

impl Engine {
    /// Uses `desk` for the refusals of plugin tool calls: the server hands it the plugin host's
    /// activities ([`crate::plugin::activity_log::ActivitySink::with_refusals`]). Without it the
    /// engine has a desk nobody reports to, and raises no card.
    pub fn with_refusal_desk(mut self, desk: Arc<RefusalDesk>) -> Self {
        self.refusals = desk;
        self
    }

    /// Writes the grant changes (**Always allow**, `plugin.revoke`) to Activity through
    /// `sink`, the one that records into the log (the server's host sink). Without it they
    /// are not logged.
    pub fn with_activity_sink(mut self, sink: Arc<dyn EventSink>) -> Self {
        self.gateway = self.gateway.with_activity(sink);
        self
    }

    pub(super) fn permits(&self) -> MutexGuard<'_, Permits> {
        self.permits.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The refusals the call of `tool` in `run` hit, as the text that tells the model of them
    /// (a line each: the result of a call that failed, lines after the result of a plugin's
    /// call that succeeded) and the cards to show with the result; cards already shown in this
    /// turn for the same plugin, resource and target are not shown again. `None` when nothing
    /// was refused.
    pub(super) async fn refused_cards(
        &self,
        run: &Run,
        call: &ToolCallId,
        tool: &str,
        refused: Vec<Refusal>,
    ) -> Result<Option<(String, Vec<Card>)>, EngineError> {
        if refused.is_empty() {
            return Ok(None);
        }
        let mut text: Vec<String> = Vec::with_capacity(refused.len());
        for refusal in &refused {
            text.push(self.refusal_line(run, refusal).await);
        }
        let shown: Vec<Refusal> = self
            .ports
            .store
            .cards(&run.conv.id)
            .await?
            .into_iter()
            .filter(|k| k.turn_id == run.turn.id)
            .filter_map(|k| match k.body {
                CardBody::PermissionRefused(d) => Some(d.refusal),
                _ => None,
            })
            .collect();
        let cards = refused
            .into_iter()
            .filter(|r| !shown.contains(r))
            .map(|r| {
                let fallback = r.fallback();
                let size = r.item().map(|item| run.sizes.size_of(&item));
                let mut data = PermissionRefusedData::new(r, Some(tool.to_owned()));
                data.size = size;
                let body = CardBody::PermissionRefused(data);
                self.new_card(&run.turn, Some(call.clone()), body, fallback)
            })
            .collect();
        Ok(Some((text.join("\n"), cards)))
    }

    /// Adds the notes waiting for the conversation to the request of its next step, as text
    /// after the last tool results (or the person's message); they are sent once.
    pub(super) fn add_notes(&self, conv: &ConversationId, messages: &mut Vec<Message>) {
        let Some(text) = self.take_notes(conv) else {
            return;
        };
        let block = Block::Text { text };
        match messages.last_mut() {
            Some(last) if last.role != Role::Assistant => last.blocks.push(block),
            Some(last) => {
                let mut note = last.clone();
                note.role = Role::User;
                note.blocks = vec![block];
                messages.push(note);
            }
            None => {}
        }
    }

    /// The notes waiting for the conversation's next step, as one text; taken, so sent once.
    fn take_notes(&self, conv: &ConversationId) -> Option<String> {
        let mut permits = self.permits();
        permits.notes_in_flight.remove(conv);
        permits.notes.remove(conv).map(|n| n.join("\n"))
    }

    /// The notes waiting for the conversation's next step, as one text, and how many they
    /// are; left waiting until [`Engine::drop_notes`] says they were sent, and counted in
    /// flight until then.
    pub(super) fn peek_notes(&self, conv: &ConversationId) -> Option<(String, usize)> {
        let mut permits = self.permits();
        let notes = permits.notes.get(conv).filter(|n| !n.is_empty())?;
        let peeked = (notes.join("\n"), notes.len());
        permits.notes_in_flight.insert(conv.clone(), peeked.1);
        Some(peeked)
    }

    /// Takes back the first note of the conversation that `is_it` matches, while it waits
    /// for the next step and is not in flight (handed to a start that may be sending it).
    /// Whether one was taken back: when not, it was sent, or may have been.
    pub(super) fn withdraw_note(
        &self,
        conv: &ConversationId,
        is_it: impl Fn(&str) -> bool,
    ) -> bool {
        let mut permits = self.permits();
        let in_flight = permits.notes_in_flight.get(conv).copied().unwrap_or(0);
        let Some(notes) = permits.notes.get_mut(conv) else {
            return false;
        };
        // Past the notes in flight only: removing one of them would shift what `drop_notes`
        // drains onto a note never sent.
        let Some(at) = notes.iter().skip(in_flight).position(|n| is_it(n)) else {
            return false;
        };
        notes.remove(in_flight + at);
        if notes.is_empty() {
            permits.notes.remove(conv);
        }
        true
    }

    /// The first `sent` notes of the conversation were sent: they go. Notes added since stay
    /// for the next step.
    pub(super) fn drop_notes(&self, conv: &ConversationId, sent: usize) {
        let mut permits = self.permits();
        permits.notes_in_flight.remove(conv);
        if let Some(notes) = permits.notes.get_mut(conv) {
            notes.drain(..sent.min(notes.len()));
            if notes.is_empty() {
                permits.notes.remove(conv);
            }
        }
    }

    /// Answers a `permission-refused` card. Does not hold the conversation: the turn may still
    /// be running, and only the card is saved.
    pub(super) async fn answer_refused(
        &self,
        id: &CardId,
        answer: &CardAnswer,
    ) -> Result<(), EngineError> {
        let CardAnswer::PermissionRefused { choice } = answer else {
            return Err(EngineError::Invalid(
                "this answer does not fit a permission-refused card".into(),
            ));
        };
        let _answering = self.answering(id)?;
        let mut card = self.card(id).await?;
        let CardBody::PermissionRefused(data) = card.body.clone() else {
            return Err(EngineError::Invalid("not a permission-refused card".into()));
        };
        let refusal = &data.refusal;
        let conv = self.conversation(&card.conversation_id).await?;
        let workspace = conv.workspace.clone().ok_or_else(|| {
            EngineError::Conflict("the card's conversation is in no workspace".into())
        })?;
        if *choice == PermissionChoice::Reload {
            return self.reload(card, &workspace, refusal).await;
        }
        if card.status != Some(CardStatus::Pending) {
            return Err(EngineError::Conflict(
                "this card was already answered".into(),
            ));
        }
        let addition = refusal.addition().map_err(EngineError::Invalid)?;
        let (chosen, reload) = match choice {
            PermissionChoice::AllowOnce => {
                self.allow_once(&card, &data, &workspace, addition).await?;
                (RefusedChoice::AllowedOnce, None)
            }
            // Papote keeps no grant: its host card writes the conversation's level instead.
            PermissionChoice::AlwaysAllow if refusal.plugin.is_core() => {
                self.allow_in_level(&conv, core_item(refusal, &addition)?)
                    .await?;
                let owner = GrantOwner::core();
                let entry = crate::plugin::grant_log::allowed(&workspace, &owner, &addition);
                self.gateway.log_grant(&[entry]);
                (RefusedChoice::AllowedAlways, None)
            }
            PermissionChoice::AlwaysAllow => {
                self.gateway
                    .allow_always(&workspace, refusal.plugin.as_str(), &addition)
                    .await
                    .map_err(from_gateway)?;
                let file = refusal.resource == RefusedResource::File;
                (
                    RefusedChoice::AllowedAlways,
                    file.then_some(ReloadState::Pending),
                )
            }
            PermissionChoice::Never => {
                let item = refusal.item().ok_or_else(|| {
                    EngineError::Invalid(format!(
                        "{} cannot be blocked from a card",
                        refusal.target
                    ))
                })?;
                if refusal.plugin.is_core() {
                    self.deny_always(&workspace, item.clone()).await?;
                    let entry = crate::plugin::grant_log::item_blocked(
                        &workspace,
                        &GrantOwner::core(),
                        &item,
                    );
                    self.gateway.log_grant(&[entry]);
                } else {
                    self.gateway
                        .block_item(&workspace, refusal.plugin.as_str(), &item)
                        .await
                        .map_err(from_gateway)?;
                }
                (RefusedChoice::Blocked, None)
            }
            PermissionChoice::KeepRefused | PermissionChoice::Reload => {
                (RefusedChoice::Refused, None)
            }
        };
        card.status = Some(CardStatus::Answered);
        card.outcome = Some(CardOutcome::PermissionRefused(PermissionRefusedOutcome {
            choice: chosen,
            reload,
        }));
        card.settled_at = Some(self.ports.clock.now());
        // A card a runner is held on put the conversation to "needs you": settling it puts
        // the conversation back to working and settles its bell entry.
        let held = self.permits().waiting.contains_key(&card.id);
        if held {
            self.settle_plugin_cards(&card.conversation_id, vec![card.clone()])
                .await?;
        } else {
            self.save_card(&card).await?;
        }
        self.permits()
            .notes
            .entry(card.conversation_id.clone())
            .or_default()
            .push(note(chosen, refusal.resource, &refusal.target));
        // A runner held on this card goes on, or is refused: its grant was widened above.
        self.settle_held(
            &card.id,
            match chosen {
                RefusedChoice::AllowedOnce | RefusedChoice::AllowedAlways => GrantAnswer::Granted,
                RefusedChoice::Refused => {
                    GrantAnswer::Refused(format!("the person declined: {}", refusal.target))
                }
                RefusedChoice::Blocked => {
                    GrantAnswer::Refused(format!("blocked by the person: {}", refusal.target))
                }
            },
        );
        Ok(())
    }

    async fn allow_once(
        &self,
        card: &Card,
        data: &PermissionRefusedData,
        workspace: &WorkspaceSlug,
        addition: Addition,
    ) -> Result<(), EngineError> {
        if !data.allow_once {
            return Err(EngineError::Invalid(
                "Allow once is not offered for a file: its grant applies only when the plugin \
                 next starts; choose Always allow or Keep refused"
                    .into(),
            ));
        }
        let turn = self.turn(&card.turn_id).await?;
        if !matches!(turn.status, TurnStatus::Running | TurnStatus::Waiting) {
            return Err(EngineError::Conflict(
                "the turn of this card has ended, so Allow once no longer applies; choose \
                 Always allow or Keep refused"
                    .into(),
            ));
        }
        let path = match &addition {
            Addition::Program(name) => self.gateway.locate_program(name).await,
            _ => None,
        };
        let plugin = data.refusal.plugin.clone();
        self.lend_to_turn(
            turn.id,
            Lent::new(workspace.clone(), plugin, addition, path),
        );
        Ok(())
    }

    /// **Reload**, after **Always allow** on a file card: restarts the plugin in the workspace.
    async fn reload(
        &self,
        mut card: Card,
        workspace: &WorkspaceSlug,
        refusal: &Refusal,
    ) -> Result<(), EngineError> {
        let Some(CardOutcome::PermissionRefused(outcome)) = &card.outcome else {
            return Err(EngineError::Conflict("there is nothing to reload".into()));
        };
        if outcome.reload != Some(ReloadState::Pending) {
            return Err(EngineError::Conflict("there is nothing to reload".into()));
        }
        let mut outcome = outcome.clone();
        self.gateway
            .restart(workspace, refusal.plugin.as_str())
            .await
            .map_err(from_gateway)?;
        outcome.reload = Some(ReloadState::Done);
        card.outcome = Some(CardOutcome::PermissionRefused(outcome));
        self.save_card(&card).await?;
        self.permits()
            .notes
            .entry(card.conversation_id.clone())
            .or_default()
            .push(reloaded_note(&refusal.plugin, &refusal.target));
        Ok(())
    }

    pub(super) async fn card(&self, id: &CardId) -> Result<Card, EngineError> {
        self.ports.store.card(id).await?.ok_or_else(|| {
            EngineError::not_found(
                crate::not_found::NotFoundReason::UnknownCard,
                format!("card {id}"),
            )
        })
    }

    pub(super) async fn save_card(&self, card: &Card) -> Result<(), EngineError> {
        self.commit(ChangeSet {
            cards: vec![card.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_card(card);
        Ok(())
    }

    pub(super) fn answering(&self, id: &CardId) -> Result<Answering<'_>, EngineError> {
        if !self.permits().answering.insert(id.clone()) {
            return Err(EngineError::Busy);
        }
        Ok(Answering {
            engine: self,
            card: id.clone(),
        })
    }
}

/// The item **Always allow** puts in the level for a refusal of Papote's command tool: what the
/// card adds (`https://127.0.0.1:*` for a local port, which changes at every run), else the
/// refusal's own item.
fn core_item(refusal: &Refusal, addition: &Addition) -> Result<Item, EngineError> {
    let added = match addition {
        Addition::Network(entry) => Item::parse(&format!("network:{entry}")).ok(),
        Addition::Program(name) => Item::parse(&format!("program:{name}")).ok(),
        _ => None,
    };
    added.or_else(|| refusal.item()).ok_or_else(|| {
        EngineError::Invalid(format!("{} cannot be allowed from a card", refusal.target))
    })
}

/// A gateway refusal as the engine says it: the plugin's own message as a conflict.
fn from_gateway(e: GatewayError) -> EngineError {
    match e {
        GatewayError::Busy => EngineError::Busy,
        GatewayError::Store(e) => e.into(),
        GatewayError::Plugin(PluginError::NotFound { reason, what }) => {
            EngineError::NotFound { reason, what }
        }
        other => EngineError::Conflict(other.to_string()),
    }
}
