//! A plugin view's `conversation.start*` asks ([`crate::plugin::plugin_start`]): a list checked
//! and kept under a one-time token ([`Engine::prepare_starts`]), then, on the person's go-ahead,
//! started ([`Engine::start_prepared`]), or dropped ([`Engine::cancel_starts`]).
//!
//! A started conversation is made as `papote.call_agent` in mode `start` makes one: the called
//! agent's own model and effort, the agent's default approval level (else the workspace's
//! general default; a plugin has no calling conversation whose level it could take), a working folder of its own when a plugin
//! fills `conversation.workingFolder`, the task sent as its first message and the turn handed
//! to the server to drive at once. It records the plugin that started it
//! ([`crate::conversation::Conversation::proposed_by`]). It draws on no budget pool: the normal
//! per-turn cap bounds it.

use super::plugin_asks::refusal;
use super::{Engine, EngineError};
use crate::choice::ChoicePatch;
use crate::conversation::Conversation;
use crate::ids::WorkspaceSlug;
use crate::plugin::names::PluginId;
use crate::plugin::plugin_asks::AskRefusal;
use crate::plugin::plugin_start::{
    START, START_PREPARE, StartEntry, StartInput, StartedConversation, check_inputs, new_token,
};
use crate::store::ChangeSet;

/// What [`Engine::start_prepared`] did: the conversations started, and why it stopped short.
#[derive(Debug)]
pub struct StartRun {
    /// The conversations started, in the list's order.
    pub started: Vec<StartedConversation>,
    /// Why the list was not started whole: a refusal when nothing started, a failure partway
    /// when some did.
    pub failure: Option<AskRefusal>,
}

impl StartRun {
    fn refused(e: AskRefusal) -> Self {
        Self {
            started: Vec::new(),
            failure: Some(e),
        }
    }
}

impl Engine {
    /// `conversation.startPrepare` by `plugin` in `ws`: `inputs` checked ([`check_inputs`]), each
    /// agent one the workspace has, the titles made; the list kept under a fresh token for
    /// [`Engine::start_prepared`] to take. Nothing starts and nothing is counted against the
    /// rate limit.
    ///
    /// # Errors
    /// [`AskRefusal::Invalid`] for an invalid entry or an agent the workspace lacks (the message
    /// names its index); [`AskRefusal::Refused`] for an unknown workspace or a plugin not added
    /// to it; [`AskRefusal::Unavailable`] when too many lists already wait.
    pub async fn prepare_starts(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        inputs: Vec<StartInput>,
    ) -> Result<(String, Vec<StartEntry>), AskRefusal> {
        let proposals = check_inputs(inputs)?;
        self.workspace(ws).await.map_err(refusal)?;
        self.ensure_added(ws, plugin).await?;
        let entries: Vec<StartEntry> = proposals
            .into_iter()
            .map(|p| StartEntry {
                title: p.title.unwrap_or_else(|| super::send::title_from(&p.task)),
                agent: p.agent,
                task: p.task,
            })
            .collect();
        self.ensure_agents(ws, &entries, START_PREPARE).await?;
        let token = new_token(self.ports.ids.as_ref())?;
        let now = self.ports.clock.now();
        self.asks
            .starts
            .put(token.clone(), ws, plugin, entries.clone(), now)?;
        Ok((token, entries))
    }

    /// `conversation.startCancel`: drops the list under `token` when it is `plugin`'s in `ws`.
    pub fn cancel_starts(&self, ws: &WorkspaceSlug, plugin: &PluginId, token: &str) {
        self.asks.starts.cancel(token, ws, plugin);
    }

    /// `conversation.start` by `plugin` in `ws`, the person having pressed Start: takes `token`
    /// (once, whatever follows), then starts exactly the list it holds, all or none as far as
    /// the checks go: the token, the plugin still added, the agents still there and the rate
    /// limit (each conversation counts one against
    /// [`crate::plugin::plugin_asks::PROPOSE_RATE`], shared with
    /// `conversation.propose`) are all checked before the first starts. A failure of the store
    /// partway leaves the ones already started running and says so in [`StartRun::failure`].
    pub async fn start_prepared(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        token: &str,
    ) -> StartRun {
        match self.start_list(ws, plugin, token).await {
            Ok(run) => run,
            Err(e) => StartRun::refused(e),
        }
    }

    async fn start_list(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        token: &str,
    ) -> Result<StartRun, AskRefusal> {
        let now = self.ports.clock.now();
        let entries = self.asks.starts.take(token, ws, plugin, now)?;
        self.workspace(ws).await.map_err(refusal)?;
        self.ensure_added(ws, plugin).await?;
        let Some(starter) = self.turn_starter.clone() else {
            return Err(AskRefusal::Unavailable(format!(
                "{START}: starting a conversation is not available here: nothing would drive it"
            )));
        };
        self.ensure_agents(ws, &entries, START).await?;
        if !self
            .asks
            .proposed
            .take_many(&(ws.clone(), plugin.clone()), now, entries.len())
        {
            // The token is spent: the person must confirm a new list.
            return Err(AskRefusal::Refused(
                "rate limited: too many conversations started from this plugin; nothing was \
                 started and this go-ahead is used up: wait a minute, then the person must \
                 confirm again"
                    .to_owned(),
            ));
        }
        let mut started = Vec::new();
        for entry in &entries {
            match self.start_one(ws, plugin, entry).await {
                Ok((conv, turn)) => {
                    starter.start(turn);
                    started.push(StartedConversation {
                        id: conv.id,
                        agent: entry.agent.clone(),
                        title: conv.title,
                    });
                }
                Err(e) => {
                    let said = format!(
                        "{START}: started {} of {} conversations, then: {e}",
                        started.len(),
                        entries.len()
                    );
                    return Ok(StartRun {
                        started,
                        failure: Some(AskRefusal::Unavailable(said)),
                    });
                }
            }
        }
        Ok(StartRun {
            started,
            failure: None,
        })
    }

    /// One conversation of the list: made, marked, its task sent as the first message.
    async fn start_one(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        entry: &StartEntry,
    ) -> Result<(Conversation, crate::ids::RunId), EngineError> {
        let patch = ChoicePatch {
            agent: Some(entry.agent.clone()),
            ..Default::default()
        };
        // Its own working folder, made before its first turn, when a plugin fills the slot.
        let mut conv = self
            .create_conversation_with(Some(ws), &patch, Some(true))
            .await?;
        conv.title.clone_from(&entry.title);
        conv.proposed_by = Some(plugin.clone());
        conv.updated_at = self.ports.clock.now();
        let saved = self
            .commit(ChangeSet {
                conversations: vec![conv.clone()],
                ..Default::default()
            })
            .await;
        // Made above and perhaps saved by a failed commit: either way it is not left behind.
        if let Err(e) = saved {
            self.discard_unstarted(&conv).await;
            return Err(e);
        }
        self.publish_conversation(&conv);
        match self.first_turn(&conv, &entry.task).await {
            Ok(turn) => Ok((conv, turn)),
            Err(e) => {
                self.discard_unstarted(&conv).await;
                Err(e)
            }
        }
    }

    async fn first_turn(
        &self,
        conv: &Conversation,
        task: &str,
    ) -> Result<crate::ids::RunId, EngineError> {
        let _hold = self.hold(&conv.id)?;
        let by = crate::tool_bound::SentBy::Papote;
        self.start_turn_in(conv.clone(), task, &[], None, by).await
    }

    /// Deletes a conversation whose first turn did not start, the person's own way (hidden,
    /// purged after the undo window), so it is not left titleless on "your turn"; it is neither
    /// in the run's `started` nor in Activity. A failed deletion changes nothing more.
    async fn discard_unstarted(&self, conv: &Conversation) {
        let _ = self.delete(&conv.id).await;
    }

    /// `Ok` when the workspace has every agent of `entries` ([`AskRefusal::Invalid`] naming the
    /// first it lacks, with the agents it has).
    async fn ensure_agents(
        &self,
        ws: &WorkspaceSlug,
        entries: &[StartEntry],
        ask: &str,
    ) -> Result<(), AskRefusal> {
        let options = self.choice_options_in(Some(ws)).await.map_err(refusal)?;
        for (i, entry) in entries.iter().enumerate() {
            if !options.agents.iter().any(|a| a.name == entry.agent) {
                let names: Vec<&str> = options.agents.iter().map(|a| a.name.as_str()).collect();
                return Err(AskRefusal::Invalid(format!(
                    "{ask}: conversations[{i}]: workspace {ws} has no agent `{}`; it has: {}",
                    entry.agent,
                    names.join(", ")
                )));
            }
        }
        Ok(())
    }
}
