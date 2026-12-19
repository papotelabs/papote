//! A turn's state while the loop runs it ([`super::drive`]), and what a nested run, a handoff
//! and an outside agent's session take from it.

use super::levels::LevelHere;
use super::signal::RunSignals;
use crate::agent_file::ToolFilter;
use crate::choice::{ApprovalMode, Choice};
use crate::conversation::{Conversation, Turn};
use crate::conversation_tools::LiveTools;
use crate::message::Message;
use crate::permission_items::RiskSizes;
use crate::provider::Provider;
use std::sync::Arc;

/// A turn's state while the loop runs it.
pub(in crate::engine) struct Run {
    pub turn: Turn,
    /// The conversation as saved, with any PAME change made while the loop runs.
    pub conv: Conversation,
    pub history: Vec<Message>,
    /// The PAME this run uses: taken when the drive started, then, for the top run, the model
    /// and effort the person changed during the turn ([`Run::take_switch`]). Gates read the
    /// approval mode of [`Run::approval_mode`], never this one's.
    pub choice: Choice,
    /// The approval level [`Run::choice`] names and the workspace's Always deny list, read when
    /// the drive started ([`super::levels`]). Gates read [`Run::level_here`], which a change
    /// made during the turn replaces.
    pub here: Arc<LevelHere>,
    /// The Risk sizes table, read when the drive started: what sizes the acts the level judges.
    pub sizes: RiskSizes,
    /// The provider of [`Run::choice`], resolved once when the drive starts: a Detect that
    /// replaces the engine's set never changes a turn already running, and a change of provider
    /// waits for the next turn. `None`: not offered.
    pub provider: Option<Arc<dyn Provider>>,
    /// The agent of [`Run::choice`], read when the drive starts: its instructions and tools.
    pub agent: super::agents::RunAgent,
    /// Stop, interrupt and PAME changes, shared with the engine (set by [`super::drive`]).
    pub(in crate::engine) signals: Arc<RunSignals>,
    /// Where this run hands a nested run to the turn's driver ([`super::beside`]); the turn's
    /// own, shared down its call tree.
    pub(in crate::engine) beside: Arc<super::beside::NestDesk>,
}

impl Run {
    /// The level every gate of this run judges by now: the one the person (or
    /// `papote.set_conversation_level`) chose during the turn, else the drive's start's. Read
    /// at each decision, so a change applies from the next one; every run of the call tree
    /// shares it, a nested run having its caller's level.
    pub fn level_here(&self) -> Arc<LevelHere> {
        self.signals
            .choice
            .level()
            .unwrap_or_else(|| self.here.clone())
    }

    /// The conversation's approval mode now: [`Run::level_here`]'s id.
    pub fn approval_mode(&self) -> ApprovalMode {
        self.signals
            .choice
            .latest()
            .map_or_else(|| self.choice.approval_mode.clone(), |c| c.approval_mode)
    }

    /// Puts on the top run, before its next model call, the model and effort the person chose
    /// during the turn, when it can take them ([`crate::choice_switch::takes_now`]: same agent
    /// and provider; this is Papote's own loop). A nested run keeps its own agent's. Whether
    /// the model or the effort changed.
    pub fn take_switch(&mut self) -> bool {
        if self.turn.is_nested() {
            return false;
        }
        let Some(latest) = self.signals.choice.latest() else {
            return false;
        };
        if !crate::choice_switch::takes_now(&self.choice, &latest, false) {
            return false;
        }
        let changed = self.choice.model != latest.model || self.choice.effort != latest.effort;
        self.choice = latest;
        self.signals.choice.set_running(&self.choice);
        changed
    }

    /// Puts what was handed to the loop while it runs into `conv` before it is saved: the
    /// latest PAME change, so the loop never writes back the old one, and an auto title
    /// ([`Run::sync_title`]). A nested run's `conv` carries them too: the caller takes its
    /// `conv` back.
    pub fn sync_choice(&mut self) {
        if let Some(next) = self.signals.choice.latest() {
            self.conv.set_choice(next);
        }
        self.sync_title();
        self.sync_tags();
        self.sync_tools();
    }

    /// Puts the person's changes of the conversation's tools made meanwhile
    /// ([`super::conversation_tools`]) into `conv`, so the save carries them. Whether there
    /// were any.
    pub fn sync_tools(&mut self) -> bool {
        let pending = self.signals.take_tools();
        let changed = !pending.is_empty();
        self.conv.tool_changes.extend(pending);
        changed
    }

    /// The conversation's changes of its tools that bear on this run, those not saved yet
    /// included: what [`Run::tool_filter`] puts on the agent's file.
    pub fn live_tools(&self) -> LiveTools {
        let pending = self.signals.pending_tools();
        LiveTools::of(
            self.conv.tool_changes.iter().chain(pending.iter()),
            Some(&self.turn.id),
            self.turn.is_nested(),
        )
    }

    /// The tools this run may be offered and call now: read at every step and at every call,
    /// so a change made while a step runs applies to the next (wiki: Agent protocol › Tools of
    /// a conversation). An unattended run's leaves out the tools withheld from it.
    pub fn tool_filter(&self) -> ToolFilter {
        let filter = self.agent.effective(&self.live_tools());
        if self.turn.unattended {
            filter.unattended()
        } else {
            filter
        }
    }

    /// Whether call `id` added a tool in this run's turn (a granted `papote.request_tool`): only
    /// an agent's change carries its call, and an agent may reuse a call id in a later turn.
    pub fn added_by(&self, id: &crate::ids::ToolCallId) -> bool {
        self.conv
            .tool_changes
            .iter()
            .any(|c| c.tool_call.as_ref() == Some(id) && c.turn.as_ref() == Some(&self.turn.id))
    }

    /// Puts the tag changes plugins made meanwhile into `conv` ([`super::plugin_tags`]),
    /// adds past the cap left out (the tags may have changed since they were judged). Whether
    /// the tags changed.
    pub fn sync_tags(&mut self) -> bool {
        let pending = self.signals.take_tags();
        let before = self.conv.tags.clone();
        crate::plugin::conversation_tags::apply_ops(&mut self.conv.tags, &pending);
        self.conv.tags != before
    }

    /// [`Run::sync_tags`], the conversation's `updated_at` set to `now()` when they changed:
    /// once a plugin's call ended, the tags it gave (`conversation.tags.set`) are saved and
    /// published with its result, as the header's change.
    pub fn sync_tags_at(&mut self, now: impl FnOnce() -> crate::time::Timestamp) -> bool {
        let tagged = self.sync_tags();
        if tagged {
            self.conv.updated_at = now();
        }
        tagged
    }

    /// Puts the title a model wrote meanwhile into `conv`, while it still has the title its
    /// first message gave (a `papote.rename` since wins), and counts the call's cost in the
    /// conversation. Before a save that [`Run::sync_choice`] does not precede.
    pub fn sync_title(&mut self) {
        let (offer, cost) = self.signals.take_title();
        self.conv.cost_micros = self.conv.cost_micros.saturating_add(cost);
        if let Some(offer) = offer
            && self.conv.title == offer.placeholder
        {
            self.conv.title = offer.title;
        }
    }

    /// Whether the loop was told to let go because the server is stopping.
    pub fn interrupted_by_shutdown(&self) -> bool {
        self.signals.interrupt.is_raised()
    }

    /// A nested run inside this one's call: its own turn, history, PAME and agent, the same
    /// conversation (a copy, taken back when it ends), the same signals (Stop stops both) and
    /// the same driver.
    pub(in crate::engine) fn nested(
        &self,
        turn: Turn,
        history: Vec<Message>,
        choice: Choice,
        here: super::levels::LevelHere,
        provider: Option<Arc<dyn Provider>>,
        agent: super::agents::RunAgent,
    ) -> Run {
        Run {
            turn,
            conv: self.conv.clone(),
            history,
            choice,
            here: Arc::new(here),
            sizes: self.sizes.clone(),
            provider,
            agent,
            signals: self.signals.clone(),
            beside: self.beside.clone(),
        }
    }

    /// A handoff over a PAME change the person made during the turn: `apply` puts it on that
    /// change, so the loop's next save does not bring the old agent back. None made: nothing.
    /// A failure is logged: the handoff stands in the run, and the change the person made is
    /// kept as they made it.
    pub(in crate::engine) fn hand_over_latest<E: std::fmt::Display>(
        &self,
        apply: impl FnOnce(&Choice) -> Result<Choice, E>,
    ) {
        if self.signals.choice.latest().is_some() {
            let changed = self
                .signals
                .choice
                .change(|latest| apply(latest.unwrap_or(&self.choice)), None);
            if let Some(Err(e)) = changed {
                eprintln!(
                    "papote-core: turn {}: the handoff could not be put on the person's latest  change of agent or model: {e}",
                    self.turn.id
                );
            }
        }
    }

    /// The run's session at an outside agent: a nested run's own, else the conversation's.
    pub(in crate::engine) fn session(&self) -> Option<&crate::outside::OutsideSession> {
        match &self.turn.parent {
            Some(p) => p.outside_session.as_deref(),
            None => self.conv.outside_session.as_deref(),
        }
    }

    /// [`Run::session`], to change; saved with the turn and the conversation.
    pub(in crate::engine) fn session_mut(
        &mut self,
    ) -> &mut Option<Box<crate::outside::OutsideSession>> {
        match &mut self.turn.parent {
            Some(p) => &mut p.outside_session,
            None => &mut self.conv.outside_session,
        }
    }
}
