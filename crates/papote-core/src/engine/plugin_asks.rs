//! A plugin's asks of the person ([`crate::plugin::plugin_asks`]), from its backend (through the
//! plugin host's [`crate::plugin::conversation_tags::PluginConversations`]) or from a view
//! (through the server's methods): a conversation proposed with its task unsent, and a word in
//! the bell. And `turn.ended` ([`crate::turn_ended`]), which views of the workspace hear.
//!
//! Nothing here runs a turn: a proposed conversation waits for the person's Send, on the
//! workspace's default approval level, like any new one (`papote.call_agent` in mode `new` is
//! the agent's own way, on its caller's level).

use super::{Engine, EngineError};
use crate::choice::ChoicePatch;
use crate::conversation::{Conversation, ConversationState, Turn, TurnStatus};
use crate::ids::WorkspaceSlug;
use crate::notification::{NewNotification, NotificationKind};
use crate::plugin::names::PluginId;
use crate::plugin::plugin_asks::{
    AskRefusal, PROPOSE, PROPOSE_RATE, PluginNote, Proposal, RateBook, folder_within,
    proposed_folder,
};
use crate::store::ChangeSet;
use crate::turn_ended::{TurnEnded, TurnOutcome};

/// How often each plugin asked, per workspace, in the last minute. In memory.
pub(super) struct AskRates {
    /// Conversations proposed or started: one limit for both.
    pub(super) proposed: RateBook<(WorkspaceSlug, PluginId)>,
    notified: RateBook<(WorkspaceSlug, PluginId)>,
    /// The lists a view's `conversation.startPrepare` kept for the person's go-ahead.
    pub(super) starts: crate::plugin::plugin_start::PendingStarts,
}

impl Default for AskRates {
    fn default() -> Self {
        Self {
            proposed: RateBook::new(PROPOSE_RATE),
            notified: RateBook::new(crate::notify::RATE_LIMIT),
            starts: Default::default(),
        }
    }
}

/// An engine error as the plugin is told it.
pub(super) fn refusal(e: EngineError) -> AskRefusal {
    match e {
        EngineError::NotFound { .. } => AskRefusal::Refused(e.to_string()),
        EngineError::Invalid(why) => AskRefusal::Invalid(why),
        other => AskRefusal::Unavailable(other.to_string()),
    }
}

impl Engine {
    /// `conversation.propose` by `plugin` in `ws`: a new conversation for `proposal.agent`, its
    /// task as the composer's unsent text ([`Conversation::next_message`], as `call_agent`'s
    /// mode `new` leaves it), titled with `title` or from the task, marked
    /// [`Conversation::proposed_by`]. Nothing is sent.
    ///
    /// A `workingFolder` must be the workspace folder or inside it ([`folder_within`]; the
    /// caller checks it exists, the core reads no disk): the conversation then works there
    /// and asks no filler for a folder of its own; a folder another conversation of the
    /// workspace works in is taken with its label ([`proposed_folder`]).
    ///
    /// # Errors
    /// [`AskRefusal::Refused`] for an unknown workspace, a plugin not added to it, a folder
    /// outside it; [`AskRefusal::Invalid`] for an agent the workspace does not have (the
    /// message lists those it has); [`AskRefusal::RateLimited`] past [`PROPOSE_RATE`] a minute.
    pub async fn propose_conversation(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        proposal: &Proposal,
    ) -> Result<Conversation, AskRefusal> {
        let workspace = self.workspace(ws).await.map_err(refusal)?;
        self.ensure_added(ws, plugin).await?;
        let options = self.choice_options_in(Some(ws)).await.map_err(refusal)?;
        if !options.agents.iter().any(|a| a.name == proposal.agent) {
            let names: Vec<&str> = options.agents.iter().map(|a| a.name.as_str()).collect();
            return Err(AskRefusal::Invalid(format!(
                "{PROPOSE}: workspace {ws} has no agent `{}`; it has: {}",
                proposal.agent,
                names.join(", ")
            )));
        }
        let folder = match &proposal.working_folder {
            None => None,
            Some(asked) => {
                let root = workspace.folder.as_deref().ok_or_else(|| {
                    AskRefusal::Refused(format!(
                        "{PROPOSE}: workspace {ws} has no folder, so no `workingFolder` is in it"
                    ))
                })?;
                Some(folder_within(root, asked)?)
            }
        };
        if !self
            .asks
            .proposed
            .take(&(ws.clone(), plugin.clone()), self.ports.clock.now())
        {
            return Err(AskRefusal::RateLimited("conversations proposed"));
        }
        let patch = ChoicePatch {
            agent: Some(proposal.agent.clone()),
            ..Default::default()
        };
        // A folder named is the one it works in: none of its own is made.
        let own = folder.as_ref().map(|_| false);
        let mut conv = self
            .create_conversation_with(Some(ws), &patch, own)
            .await
            .map_err(refusal)?;
        if let Some(Some(path)) = &folder {
            let others = self
                .ports
                .store
                .conversations(ws)
                .await
                .map_err(|e| refusal(e.into()))?;
            let known = others.iter().filter_map(|c| c.working_folder.as_deref());
            conv.working_folder = Some(Box::new(proposed_folder(path, plugin.as_str(), known)));
        }
        conv.title = match &proposal.title {
            Some(title) => title.clone(),
            None => super::send::title_from(&proposal.task),
        };
        conv.next_message = Some(proposal.task.clone());
        conv.proposed_by = Some(plugin.clone());
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await
        .map_err(refusal)?;
        self.publish_conversation(&conv);
        Ok(conv)
    }

    /// `notify` by `plugin` in `ws`: a bell entry of kind `notify` about no conversation, its
    /// title signed `<plugin name>: …`, its button `note`'s link. The shell then does what it
    /// does for `papote.notify` (a toast, a desktop notification when Papote is not in front).
    ///
    /// # Errors
    /// [`AskRefusal::Refused`] for an unknown workspace or a plugin not added to it;
    /// [`AskRefusal::RateLimited`] past [`crate::notify::RATE_LIMIT`] a minute;
    /// [`AskRefusal::Unavailable`] without a bell or when it cannot be saved.
    pub async fn plugin_notify(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        note: &PluginNote,
    ) -> Result<(), AskRefusal> {
        self.workspace(ws).await.map_err(refusal)?;
        self.ensure_added(ws, plugin).await?;
        let Some(bell) = &self.notifications else {
            return Err(AskRefusal::Unavailable(
                "this Papote has no bell for plugins".into(),
            ));
        };
        if !self
            .asks
            .notified
            .take(&(ws.clone(), plugin.clone()), self.ports.clock.now())
        {
            return Err(AskRefusal::RateLimited("notifications"));
        }
        let found = self.ports.plugins.found();
        let name = found
            .get(plugin.as_str())
            .map_or_else(|| plugin.to_string(), |m| m.name.clone());
        let new = NewNotification {
            workspace: Some(ws.clone()),
            body: note.body.clone(),
            action: note.action.clone(),
            ..NewNotification::new(NotificationKind::Notify, format!("{name}: {}", note.title))
        };
        bell.raise(new)
            .await
            .map_err(|e| AskRefusal::Unavailable(e.to_string()))?;
        Ok(())
    }

    /// `Ok` when `plugin` is added to `ws`.
    pub(super) async fn ensure_added(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
    ) -> Result<(), AskRefusal> {
        let added = self
            .ports
            .store
            .added_plugins(ws)
            .await
            .map_err(|e| refusal(e.into()))?;
        if added.iter().any(|g| &g.plugin == plugin) {
            Ok(())
        } else {
            Err(AskRefusal::Refused(format!(
                "plugin {plugin} is not added to workspace {ws}"
            )))
        }
    }

    /// What follows a turn's end once saved and published: what was lent for it goes
    /// ([`Engine::turn_over`]), and the views are told ([`Engine::tell_turn_ended`]).
    pub(super) fn turn_ended(&self, conv: &Conversation, turn: &Turn) {
        self.turn_over(&turn.id);
        self.tell_turn_ended(conv, turn);
    }

    /// Tells the views of `conv`'s workspace that `turn` ended, once its end is saved and
    /// published. Nothing for a nested run, a conversation outside any workspace, or a turn
    /// that has not ended.
    pub(super) fn tell_turn_ended(&self, conv: &Conversation, turn: &Turn) {
        let Some(workspace) = &conv.workspace else {
            return;
        };
        if turn.is_nested() {
            return;
        }
        let outcome = match (turn.status, conv.state) {
            (TurnStatus::Stopped, _) => TurnOutcome::Stopped,
            (TurnStatus::Completed, ConversationState::Ended) => TurnOutcome::Closed,
            (TurnStatus::Completed, _) => TurnOutcome::Completed,
            (TurnStatus::Running | TurnStatus::Waiting, _) => return,
        };
        self.ports.sink.turn_ended(TurnEnded {
            workspace: workspace.clone(),
            conversation: conv.id.clone(),
            turn: turn.id.clone(),
            outcome,
        });
    }
}
