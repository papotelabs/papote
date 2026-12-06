//! The `permission-refused` card in the turn (wiki: Core tools and cards › `permission-refused`).
//!
//! - **Raised** by the loop when a plugin tool call returns and the [`RefusalDesk`] kept
//!   refusals for it: the call's result becomes the `isError` text, and one card is shown per
//!   plugin, resource and target in the turn (a repeat raises none; Activity has the line).
//!   The turn does not wait.
//! - **Answered** apart from the loop, which may still be running: the card alone is saved.
//!   **Allow once** lends the target for the rest of the card's turn (withdrawn when the turn
//!   ends, [`Engine::turn_over`]); **Always allow** writes the grant through the gateway;
//!   **Keep refused** changes nothing; a file card's **Reload** restarts the plugin.
//! - The model's **next step gets a note** of each answer ([`Engine::add_notes`]).
//!
//! What is lent and the notes waiting live in memory: a restart of Papote ends every turn, and
//! drops the notes not yet sent.

use super::drive::Run;
use super::{Engine, EngineError};
use crate::card::{Card, CardAnswer, CardBody, CardOutcome, CardStatus};
use crate::conversation::TurnStatus;
use crate::ids::{CardId, ConversationId, RunId, ToolCallId, WorkspaceSlug};
use crate::message::{Block, Message, Role};
use crate::plugin::PluginError;
use crate::plugin::gateway::GatewayError;
use crate::plugin::live_grant::Allowances;
use crate::plugin::names::{GrantOwner, PluginId};
use crate::plugin::refused::{
    Addition, PermissionChoice, PermissionRefusedData, PermissionRefusedOutcome, Refusal,
    RefusedChoice, RefusedResource, ReloadState, note, reloaded_note,
};
use crate::plugin::refused_desk::RefusalDesk;
use crate::store::ChangeSet;
use crate::view::EventSink;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, MutexGuard};

/// What **Allow once** lent, per turn, and the notes waiting for each conversation's next step.
#[derive(Default)]
pub(super) struct Permits {
    lent: HashMap<RunId, Vec<Lent>>,
    /// Programs lent to a whole conversation set to never ask (the same lend as **Allow once**,
    /// kept for the conversation instead of the turn); read only while it still never asks.
    conversation_lent: HashMap<ConversationId, Vec<Lent>>,
    notes: HashMap<ConversationId, Vec<String>>,
    answering: HashSet<CardId>,
}

struct Lent {
    workspace: WorkspaceSlug,
    plugin: GrantOwner,
    addition: Addition,
    path: Option<PathBuf>,
}

impl Permits {
    /// Everything the running turns lend `plugin` in `workspace`.
    fn lent_to(&self, workspace: &WorkspaceSlug, plugin: &GrantOwner) -> Allowances {
        let mut out = Allowances::default();
        for lent in self.lent.values().flatten() {
            if &lent.workspace == workspace && &lent.plugin == plugin {
                out.lend(&lent.addition, lent.path.clone());
            }
        }
        out
    }

    /// What the turns still running lend `plugin` in `workspace`, and what never-ask lent it
    /// to `conversation`.
    fn lent_for_call(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &GrantOwner,
        conversation: &ConversationId,
    ) -> Option<Allowances> {
        let mut out = self.lent_to(workspace, plugin);
        let mut any = false;
        let kept = self
            .conversation_lent
            .get(conversation)
            .into_iter()
            .flatten();
        for lent in kept {
            if &lent.workspace == workspace && &lent.plugin == plugin {
                out.lend(&lent.addition, lent.path.clone());
                any = true;
            }
        }
        any.then_some(out)
    }

    /// The programs never-ask lent the core's command tool to `conversation`, with where each
    /// was found.
    pub(super) fn core_conversation_programs(
        &self,
        conversation: &ConversationId,
    ) -> Vec<(String, Option<PathBuf>)> {
        self.conversation_lent
            .get(conversation)
            .into_iter()
            .flatten()
            .filter(|l| l.plugin.is_core())
            .filter_map(|l| match &l.addition {
                Addition::Program(name) => Some((name.clone(), l.path.clone())),
                _ => None,
            })
            .collect()
    }

    /// What **Allow once** lent the core's command tool in `turn`, with where each program
    /// was found when lent. Only that turn's: a lend never reaches another conversation.
    pub(super) fn core_lent(&self, turn: &RunId) -> Vec<(Addition, Option<PathBuf>)> {
        self.lent
            .get(turn)
            .into_iter()
            .flatten()
            .filter(|l| l.plugin.is_core())
            .map(|l| (l.addition.clone(), l.path.clone()))
            .collect()
    }
}

/// Holds a card while it is answered, so two answers to it cannot cross; released on drop.
struct Answering<'a> {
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

    /// The refusals the call of `tool` in `run` hit, as cards to show with its result and the
    /// result's text; cards already shown in this turn for the same plugin, resource and
    /// target are not shown again. `None` when nothing was refused.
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
        let text: Vec<String> = refused.iter().map(Refusal::tool_result).collect();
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
                let data = PermissionRefusedData::new(r, Some(tool.to_owned()));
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
    pub(super) fn take_notes(&self, conv: &ConversationId) -> Option<String> {
        self.permits().notes.remove(conv).map(|n| n.join("\n"))
    }

    /// The turn ended (completed or stopped): what it lent is withdrawn from the runners.
    pub(super) fn turn_over(&self, turn: &RunId) {
        let lent: Vec<(WorkspaceSlug, PluginId, Allowances)> = {
            let mut permits = self.permits();
            let Some(ended) = permits.lent.remove(turn) else {
                return;
            };
            // The core's lends need no withdrawal: it reads them per turn.
            let mut plugins: Vec<(WorkspaceSlug, PluginId)> = Vec::new();
            for l in ended {
                let Some(plugin) = l.plugin.plugin() else {
                    continue;
                };
                let key = (l.workspace, plugin);
                if !plugins.contains(&key) {
                    plugins.push(key);
                }
            }
            plugins
                .into_iter()
                .map(|(w, p)| {
                    let now = permits.lent_to(&w, &GrantOwner::from(&p));
                    (w, p, now)
                })
                .collect()
        };
        for (workspace, plugin, now) in lent {
            self.gateway.set_allowed_once(&workspace, &plugin, now);
        }
    }

    /// Never ask: finds `program` on the machine (as **Allow once** does) and lends it to the
    /// run's conversation for `owner` in `workspace`, never writing a grant. `None` when it is
    /// not found.
    pub(super) async fn never_ask_lend(
        &self,
        run: &Run,
        workspace: &WorkspaceSlug,
        owner: &GrantOwner,
        program: &str,
    ) -> Option<PathBuf> {
        let path = self.gateway.locate_program(program).await?;
        let mut permits = self.permits();
        let kept = permits
            .conversation_lent
            .entry(run.conv.id.clone())
            .or_default();
        kept.retain(|l| {
            !(&l.plugin == owner && matches!(&l.addition, Addition::Program(n) if n == program))
        });
        kept.push(Lent {
            workspace: workspace.clone(),
            plugin: owner.clone(),
            addition: Addition::Program(program.to_owned()),
            path: Some(path.clone()),
        });
        Some(path)
    }

    /// Before a call of `plugin` in a never-ask conversation: the runner is told what the
    /// conversation lent it on top of the turn's. Nothing is sent when it lent nothing.
    pub(super) fn lend_for_call(&self, run: &Run, workspace: &WorkspaceSlug, plugin: &PluginId) {
        let now = self
            .permits()
            .lent_for_call(workspace, &GrantOwner::from(plugin), &run.conv.id);
        if let Some(now) = now {
            self.gateway.set_allowed_once(workspace, plugin, now);
        }
    }

    /// After that call: the runner has the turns' lends only again.
    pub(super) fn withdraw_for_call(
        &self,
        run: &Run,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
    ) {
        let owner = GrantOwner::from(plugin);
        let permits = self.permits();
        if permits
            .lent_for_call(workspace, &owner, &run.conv.id)
            .is_some()
        {
            let now = permits.lent_to(workspace, &owner);
            drop(permits);
            self.gateway.set_allowed_once(workspace, plugin, now);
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
            PermissionChoice::AlwaysAllow if refusal.plugin.is_core() => {
                self.allow_core_always(&workspace, &addition).await?;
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
        self.save_card(&card).await?;
        self.permits()
            .notes
            .entry(card.conversation_id.clone())
            .or_default()
            .push(note(chosen, refusal.resource, &refusal.target));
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
        let now = {
            let mut permits = self.permits();
            permits.lent.entry(turn.id).or_default().push(Lent {
                workspace: workspace.clone(),
                plugin: plugin.clone(),
                addition,
                path,
            });
            permits.lent_to(workspace, &plugin)
        };
        // The core reads its lends per turn; a plugin's runner is told.
        if let Some(plugin) = plugin.plugin() {
            self.gateway.set_allowed_once(workspace, &plugin, now);
        }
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

    async fn card(&self, id: &CardId) -> Result<Card, EngineError> {
        self.ports.store.card(id).await?.ok_or_else(|| {
            EngineError::not_found(
                crate::not_found::NotFoundReason::UnknownCard,
                format!("card {id}"),
            )
        })
    }

    async fn save_card(&self, card: &Card) -> Result<(), EngineError> {
        self.commit(ChangeSet {
            cards: vec![card.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_card(card);
        Ok(())
    }

    fn answering(&self, id: &CardId) -> Result<Answering<'_>, EngineError> {
        if !self.permits().answering.insert(id.clone()) {
            return Err(EngineError::Busy);
        }
        Ok(Answering {
            engine: self,
            card: id.clone(),
        })
    }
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
