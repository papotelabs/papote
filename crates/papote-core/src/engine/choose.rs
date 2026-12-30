//! A conversation's agent, provider, model and effort (PAME) and its approval level: set when
//! it is created, changed at any time with [`Engine::choose`].
//!
//! A change while no loop drives the conversation is saved at once. While the loop drives a
//! turn, the change is handed to it ([`super::live_choice`]): every save of the loop carries
//! it, and the loop's last act before letting go is to save one made after its last save. The
//! running turn takes what it can at once ([`crate::choice_switch`]): the level from its next
//! gate decision, the model and effort from its next model call on Papote's own loop; the rest
//! applies from the next turn, as [`Chosen::next_turn`] says.

use super::agents::file_choice_in;
use super::drive::Run;
use super::signal::RunSignals;
use super::{Engine, EngineError};
use crate::agent_file::Agent;
use crate::choice::{ASSISTANT, AgentOption, Choice, ChoiceOptions, ChoicePatch, Effort};
use crate::choice_switch::{ChoiceField, waits_for_next_turn};
use crate::conversation::{Conversation, ConversationState};
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::path;
use crate::store::ChangeSet;
use crate::view::{PatchOp, Topic};
use std::sync::Arc;

/// What [`Engine::choose_live`] did.
#[derive(Debug, Clone, PartialEq)]
pub struct Chosen {
    /// The conversation with its new values.
    pub conversation: Conversation,
    /// The fields of the change that the turn running now keeps until the conversation's next
    /// turn (a change of agent or provider, a model or an effort on an outside agent); empty
    /// when no turn runs or it takes them all. The approval level is never in it: a running
    /// turn always takes it.
    pub next_turn: Vec<ChoiceField>,
}

impl From<crate::choice::ChoiceError> for EngineError {
    fn from(e: crate::choice::ChoiceError) -> Self {
        EngineError::Invalid(e.to_string())
    }
}

impl Engine {
    /// What the header chip offers, the Assistant alone among the agents: the providers and
    /// their models. A workspace's agents are [`Engine::choice_options_in`]'s.
    pub fn choice_options(&self) -> ChoiceOptions {
        ChoiceOptions {
            agents: vec![AgentOption {
                name: ASSISTANT.to_owned(),
                label: "Assistant".to_owned(),
            }],
            providers: self.ports.providers.options(),
        }
    }

    /// The effort to send for `choice`: its own, unless its model takes none (then ignored).
    pub(super) fn effort_sent(&self, choice: &Choice) -> Option<Effort> {
        let takes = self
            .choice_options()
            .takes_effort(&choice.provider, &choice.model);
        choice.effort.filter(|_| takes)
    }

    /// Whether `conv` has an effort its model ignores: the chip says "This model takes no
    /// effort" and the effort is not sent.
    pub fn effort_ignored(&self, conv: &Conversation) -> bool {
        conv.effort.is_some() && self.effort_sent(&conv.choice()).is_none()
    }

    /// Starts an empty conversation in workspace `slug`, or outside any workspace when `None`
    /// (a Home conversation). A given slug must exist. Its agent, provider, model and effort
    /// are, most specific first: `choice`, the agent's default in the workspace (Settings ›
    /// Agents; none outside a workspace, and skipped when gone stale), the agent file's
    /// `model` (an exact `provider/model`, or a tier mapped on the provider the other steps
    /// leave: [`crate::tiers`]) and `effort`, the workspace's general default (same
    /// Settings page), the launch
    /// default (the Assistant, the first provider, its default model, the provider's effort).
    /// The agent must be loaded in that workspace. A later change of a default or of the file
    /// never changes a conversation already created.
    pub async fn create_conversation(
        &self,
        slug: Option<&WorkspaceSlug>,
        choice: &ChoicePatch,
    ) -> Result<Conversation, EngineError> {
        self.create_conversation_with(slug, choice, None).await
    }

    /// [`Engine::create_conversation`] with the choice of a working folder of its own:
    /// `own_working_folder` says it, or `None` takes the workspace's setting "Own working
    /// folder by default". It only counts in a workspace with a plugin filling
    /// `conversation.workingFolder`; otherwise the conversation works in the workspace folder.
    /// The folder is made before its first turn ([`Conversation::own_working_folder`]).
    pub async fn create_conversation_with(
        &self,
        slug: Option<&WorkspaceSlug>,
        choice: &ChoicePatch,
        own_working_folder: Option<bool>,
    ) -> Result<Conversation, EngineError> {
        let (mut conv, ws) = self.resolved_conversation(slug, choice).await?;
        if let (Some(slug), Some(ws)) = (slug, &ws) {
            let wanted = own_working_folder.unwrap_or(ws.settings.own_working_folder_by_default);
            conv.own_working_folder = wanted && self.has_working_folder_filler(slug).await?;
        }
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        Ok(conv)
    }

    /// A new conversation's header in `slug`, its agent, provider, model, effort and approval
    /// level resolved as [`Engine::create_conversation`] says, not saved; with the workspace,
    /// when it is in one.
    pub(super) async fn resolved_conversation(
        &self,
        slug: Option<&WorkspaceSlug>,
        choice: &ChoicePatch,
    ) -> Result<(Conversation, Option<crate::conversation::Workspace>), EngineError> {
        let agent = choice.agent.as_deref().unwrap_or(ASSISTANT);
        if let Some(mode) = &choice.approval_mode {
            let scope = crate::approval_levels::LevelScope::of(slug);
            self.ensure_level(&scope, mode).await?;
        }
        let (ws, agent_default, general) = match slug {
            Some(slug) => (
                Some(self.workspace(slug).await?),
                self.ports.store.agent_defaults(slug).await?.remove(agent),
                self.ports.store.general_agent_default(slug).await?,
            ),
            None => (None, None, None),
        };
        // One read of the agents gives both the file's step and what the chip offers.
        let (agents, options) = self.agent_choices(slug).await?;
        // Outside a workspace no agent is listed: the Assistant's model and effort are its
        // shipped file's (its Home file names none, which a test holds).
        let file = file_choice_in(&agents, agent);
        let chosen = options.resolve_new(
            &file,
            agent_default.as_ref(),
            general.as_ref(),
            choice,
            &self.ports.providers.tiers(),
        )?;
        let mut conv = self.blank_conversation(slug);
        conv.set_choice(chosen);
        Ok((conv, ws))
    }

    /// A new conversation's header, on the person's turn, with no title, choice or message.
    pub(super) fn blank_conversation(&self, slug: Option<&WorkspaceSlug>) -> Conversation {
        let now = self.ports.clock.now();
        Conversation {
            id: ConversationId::generate(self.ports.ids.as_ref()),
            workspace: slug.cloned(),
            title: String::new(),
            tags: Vec::new(),
            meta: Vec::new(),
            state: ConversationState::YourTurn,
            agent: String::new(),
            provider: String::new(),
            model: String::new(),
            effort: None,
            approval_mode: Default::default(),
            model_chosen: false,
            effort_chosen: false,
            cost_micros: 0,
            message_count: 0,
            outside_session: None,
            next_message: None,
            compactions: Vec::new(),
            context_tokens: None,
            context_window: None,
            learning_from: Vec::new(),
            tool_changes: Vec::new(),
            own_working_folder: false,
            working_folder: None,
            proposed_by: None,
            prepared_by: None,
            tool_bound: Vec::new(),
            automation: None,
            waiting_for_place_since: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// [`Engine::choose_live`], the conversation alone.
    pub async fn choose(
        &self,
        id: &ConversationId,
        patch: &ChoicePatch,
    ) -> Result<Conversation, EngineError> {
        Ok(self.choose_live(id, patch).await?.conversation)
    }

    /// Changes any of a conversation's agent, provider, model, effort and approval level.
    /// A change of agent also gives the new agent's model and effort (see `with_agent_choice`),
    /// except the ones the person set on this conversation.
    /// Each value named is checked: an unknown agent, a provider not configured or a model its
    /// provider does not offer is [`EngineError::Invalid`]. Published on the conversation's
    /// topics before it returns.
    ///
    /// A turn running now takes the level from its next gate decision and, on Papote's own
    /// loop, a model or effort of the same agent and provider from its next model call; what
    /// it keeps until the next turn is [`Chosen::next_turn`] ([`crate::choice_switch`]). A card
    /// already shown is not judged again. While a turn is driven, the returned conversation's
    /// other fields (state, cost) are as last saved; the loop publishes newer ones.
    /// [`EngineError::Busy`] when a short action (a send, a card answer) holds the
    /// conversation, or in the instant a loop lets go of it. [`EngineError::Conflict`] for an
    /// automation's hidden run, which is read only.
    pub async fn choose_live(
        &self,
        id: &ConversationId,
        patch: &ChoicePatch,
    ) -> Result<Chosen, EngineError> {
        // An automation's run is read only: its PAME is the automation's.
        self.refuse_hidden(id).await?;
        let conv = self.conversation(id).await?;
        if let Some(mode) = &patch.approval_mode {
            let scope = crate::approval_levels::LevelScope::of(conv.workspace.as_ref());
            self.ensure_level(&scope, mode).await?;
        }
        let mode_before = conv.approval_mode.clone();
        // The workspace's agents are read only when the agent changes.
        let (agents, options) = match patch.agent {
            Some(_) => self.agent_choices(conv.workspace.as_ref()).await?,
            None => (Vec::new(), self.choice_options()),
        };
        let full = self
            .with_agent_choice(&conv, patch, (&agents, &options))
            .await?;
        let driven = {
            let map = self.busy.lock().unwrap_or_else(|p| p.into_inner());
            match map.get(id).map(|held| &held.signals) {
                Some(Some(signals)) => Some(signals.clone()),
                Some(None) => return Err(EngineError::Busy),
                None => None,
            }
        };
        if let Some(signals) = driven {
            return self
                .choose_driven(conv, patch, (&full, &options), &signals, &mode_before)
                .await;
        }
        let _hold = self.hold(id)?;
        let mut conv = self.conversation(id).await?;
        let mut next = options.apply(&conv.choice(), &full)?;
        next.mark_chosen(patch);
        if next != conv.choice() {
            conv.set_choice(next);
            self.mode_changed(&conv, &mode_before);
            conv.updated_at = self.ports.clock.now();
            self.commit(ChangeSet {
                conversations: vec![conv.clone()],
                ..Default::default()
            })
            .await?;
            self.publish_conversation(&conv);
        }
        Ok(Chosen {
            conversation: conv,
            next_turn: Vec::new(),
        })
    }

    /// [`Engine::choose_live`] while the loop drives a turn: the change is handed to it, with
    /// the level it names, read first, so the turn's gates judge by it from their next
    /// decision.
    async fn choose_driven(
        &self,
        mut conv: Conversation,
        patch: &ChoicePatch,
        (full, options): (&ChoicePatch, &ChoiceOptions),
        signals: &RunSignals,
        mode_before: &crate::choice::ApprovalMode,
    ) -> Result<Chosen, EngineError> {
        let level = match &patch.approval_mode {
            Some(mode) => Some(Arc::new(
                self.level_for(conv.workspace.as_ref(), mode).await,
            )),
            None => None,
        };
        let saved = conv.choice();
        let next = signals
            .choice
            .change(
                |latest| {
                    let mut next = options.apply(latest.unwrap_or(&saved), full)?;
                    next.mark_chosen(patch);
                    Ok::<_, crate::choice::ChoiceError>(next)
                },
                level,
            )
            .ok_or(EngineError::Busy)??;
        // Before the run is built, the drive runs on the conversation as saved.
        let running = signals.choice.running().unwrap_or(saved);
        let outside = self
            .ports
            .providers
            .get(&running.provider)
            .is_none_or(|p| p.outside().is_some());
        let next_turn = waits_for_next_turn(&running, &next, outside);
        conv.set_choice(next);
        self.mode_changed(&conv, mode_before);
        self.publish_choice(&conv);
        Ok(Chosen {
            conversation: conv,
            next_turn,
        })
    }

    /// What never-ask lent `conv` goes when its approval mode is no longer `before`: a mode
    /// that asks must not read it, and a program is looked for again on `PATH` the next time.
    fn mode_changed(&self, conv: &Conversation, before: &crate::choice::ApprovalMode) {
        if &conv.approval_mode != before {
            self.forget_never_ask(&conv.id);
        }
    }

    /// `patch` completed for a switch of agent: the new agent's model and effort, resolved in
    /// the usual order (Settings default › agent file › launch default), for each of them the
    /// person did not set on this conversation themselves (`model_chosen`, `effort_chosen`)
    /// and `patch` does not name. Without a change of agent, `patch` as it is. `agents` and
    /// `options` are the conversation's workspace's, read once ([`Engine::agent_choices`]).
    pub(super) async fn with_agent_choice(
        &self,
        conv: &Conversation,
        patch: &ChoicePatch,
        (agents, options): (&[Agent], &ChoiceOptions),
    ) -> Result<ChoicePatch, EngineError> {
        let mut full = patch.clone();
        let Some(agent) = patch.agent.as_deref().filter(|a| *a != conv.agent) else {
            return Ok(full);
        };
        let (file, default, general) = match &conv.workspace {
            Some(slug) => (
                file_choice_in(agents, agent),
                self.ports.store.agent_defaults(slug).await?.remove(agent),
                self.ports.store.general_agent_default(slug).await?,
            ),
            None => (file_choice_in(agents, agent), None, None),
        };
        let tiers = self.ports.providers.tiers();
        let Some(resolved) =
            options.resolve_default(agent, &file, default.as_ref(), general.as_ref(), &tiers)
        else {
            return Ok(full);
        };
        let resolved = resolved.choice;
        if !conv.model_chosen && patch.provider.is_none() && patch.model.is_none() {
            full.provider = Some(resolved.provider);
            full.model = Some(resolved.model);
        }
        if !conv.effort_chosen && patch.effort.is_none() {
            full.effort = Some(resolved.effort);
        }
        Ok(full)
    }

    /// Ends a driven turn as stopped, with any PAME change made meanwhile; or, when the server
    /// is stopping, leaves it running for `recover` ([`Engine::leave_interrupted`]).
    pub(super) async fn end_stopped_run(&self, run: &mut Run) -> Result<(), EngineError> {
        run.sync_choice();
        if run.interrupted_by_shutdown() {
            return self.leave_interrupted(run).await;
        }
        self.end_stopped(run.turn.clone(), run.conv.clone()).await?;
        // As ended, for a caller that reads them on (a nested run's).
        if let Some(turn) = self.ports.store.turn(&run.turn.id).await? {
            run.turn = turn;
        }
        run.conv = self.conversation(&run.conv.id).await?;
        Ok(())
    }

    /// Called by the loop, still holding the conversation, once it is done saving: saves what
    /// was handed to it after its last save, a PAME change, a title a model wrote
    /// ([`Engine::settle_title`]), then plugins' tags ([`Engine::settle_tags`]). All are tried;
    /// the first failure is returned.
    pub(super) async fn settle_handed(
        &self,
        signals: &RunSignals,
        id: &ConversationId,
    ) -> Result<(), EngineError> {
        let choice = self.settle_choice(signals, id).await;
        let title = self.settle_title(signals, id).await;
        let tags = self.settle_tags(signals, id).await;
        let tools = self.settle_tools(signals, id).await;
        choice.and(title).and(tags).and(tools)
    }

    /// Closes the slot and saves a change the loop's saves did not carry.
    async fn settle_choice(
        &self,
        signals: &RunSignals,
        id: &ConversationId,
    ) -> Result<(), EngineError> {
        let Some(latest) = signals.choice.close() else {
            return Ok(());
        };
        let mut conv = self.conversation(id).await?;
        if conv.choice() == latest {
            return Ok(());
        }
        conv.set_choice(latest);
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        Ok(())
    }

    /// Publishes only the four PAME fields and the approval mode: the rest of a driven
    /// conversation (state, cost) is the loop's to publish.
    fn publish_choice(&self, conv: &Conversation) {
        let ops = |root: Vec<crate::view::PathSeg>| {
            let at = |field: &str| {
                let mut p = root.clone();
                p.push(field.into());
                p
            };
            vec![
                PatchOp::set(at("agent"), &conv.agent),
                PatchOp::set(at("provider"), &conv.provider),
                PatchOp::set(at("model"), &conv.model),
                PatchOp::set(at("effort"), &conv.effort),
                PatchOp::set(at("approvalMode"), &conv.approval_mode),
            ]
        };
        self.ports.sink.publish(
            &Topic::Conversation(conv.id.clone()),
            ops(path!["conversation"]),
        );
        // An automation's hidden run is in no list.
        if conv.automation.is_some() {
            return;
        }
        let in_list = path!["conversations", conv.id.to_string()];
        self.ports
            .sink
            .publish(&Topic::Conversations, ops(in_list.clone()));
        if let Some(slug) = &conv.workspace {
            self.ports
                .sink
                .publish(&Topic::Workspace(slug.clone()), ops(in_list));
        }
    }
}
