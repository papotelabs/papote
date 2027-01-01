//! The unattended run (wiki: Automated notes › A run, Unattended runs): one turn in a new
//! hidden conversation, with nobody to answer.
//!
//! - **Opening** ([`Engine::open_unattended`]) makes the hidden conversation and its turn,
//!   with the automation's prompt as the person's message, and calls no model.
//! - **Running** ([`Engine::run_unattended`]) checks the monthly budget, then drives the turn
//!   with the loop every turn runs on, and says how it ended.
//! - **Nothing waits for the person.** The turn is marked `unattended`, and every place that
//!   would show a card answers instead: a tool call held on a card is not run
//!   ([`Engine::unattended_step`]), a card that would suspend the turn ends it failed
//!   ([`Engine::fail_unattended`], from [`Engine::wait_on`] and [`Engine::pause`]), the cards a
//!   result carries are dropped ([`Engine::attended_result`]). What a plugin asks during its
//!   call is refused where it is judged ([`super::grant_hold`], [`super::plugin_confirm`],
//!   [`super::plugin_call`]).
//! - **Why a run failed** is kept here, in memory, until its launcher reads it: the turn
//!   itself only says `stopped`.

use super::drive::Run;
use super::tools::{CallResult, PendingCall, ToolStep, plugin_tool};
use super::{Engine, EngineError};
use crate::agent_file::Tier;
use crate::automation::unattended::{
    EMPTY_ANSWER, MONTHLY_BUDGET_REACHED, STOPPED, UNATTENDED_REFUSAL, system_block, withheld,
    withheld_text,
};
use crate::automation::{
    Automation, AutomationRef, AutomationTag, CLOSED_DURING_RUN, MonthBudget, NoMonthBudget,
    OpenedRun, RunOutcome,
};
use crate::choice::ChoicePatch;
use crate::conversation::TurnStatus;
use crate::ids::{ConversationId, RunId, WorkspaceSlug};
use crate::message::{Block, MessageStatus, Role};
use crate::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use crate::plugin::names::GrantOwner;
use crate::store::ChangeSet;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// What the engine keeps of one run while it goes on.
#[derive(Debug)]
struct Going {
    /// Where it runs: a workspace with a run going is not deleted, nor its plugins updated.
    workspace: WorkspaceSlug,
    /// Its hidden conversation.
    conversation: ConversationId,
    /// The size its output is held to, as its automation names it.
    max_output_kb: Option<u32>,
    /// Why it failed, once it has: the first reason stands.
    failure: Option<String>,
}

/// The runs going on, by their turn, and the budget they are checked against.
pub(super) struct Unattended {
    going: Mutex<HashMap<RunId, Going>>,
    /// Runs whose turn could not be written ended (the store failed): their conversation, by
    /// turn, closed at the next opening or [`Engine::close_unattended_left`]. They hold no
    /// workspace and no later run back.
    unclosed: Mutex<HashMap<RunId, ConversationId>>,
    budget: Arc<dyn MonthBudget>,
}

/// Why [`Engine::open_unattended`] opened no run.
#[derive(Debug)]
pub struct OpenFailed {
    /// What stopped the opening.
    pub error: EngineError,
    /// The hidden conversation the opening saved and then could not remove (the store
    /// failed), with a run id made for it alone (no turn has it): no run row holds the
    /// conversation, so the caller marks it for the automations' cleanup under that id.
    /// `None` when nothing was left behind.
    pub left: Option<OpenedRun>,
}

impl From<EngineError> for OpenFailed {
    fn from(error: EngineError) -> Self {
        Self { error, left: None }
    }
}

impl std::fmt::Display for OpenFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(f)
    }
}

impl Default for Unattended {
    fn default() -> Self {
        Self {
            going: Mutex::default(),
            unclosed: Mutex::default(),
            budget: Arc::new(NoMonthBudget),
        }
    }
}

impl Engine {
    /// Where the workspaces' monthly budget is read before an unattended run calls a model.
    /// Without it no budget is ever reached.
    pub fn with_month_budget(mut self, budget: Arc<dyn MonthBudget>) -> Self {
        self.unattended.budget = budget;
        self
    }

    fn going(&self) -> MutexGuard<'_, HashMap<RunId, Going>> {
        let going = &self.unattended.going;
        going.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn unclosed(&self) -> MutexGuard<'_, HashMap<RunId, ConversationId>> {
        let unclosed = &self.unattended.unclosed;
        unclosed.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Takes `run` out of the runs going on, then calls the release hook: the run held its
    /// workspace's plugins back from an update (`turn_in_progress_where_added`) past the
    /// release of its conversation, so a postponed update is tried again now.
    fn leave_going(&self, run: &RunId) -> Option<Going> {
        let left = self.going().remove(run);
        if left.is_some()
            && let Some(hook) = &self.on_release
        {
            hook();
        }
        left
    }

    /// Opens a run of `automation`: a hidden conversation in its workspace, titled `title`,
    /// run by its agent on the provider, model and effort it names (the rest resolved as for a
    /// new conversation of that agent, the approval level included: the agent's default in the
    /// workspace, else the workspace's, else *Only most important*), working in the workspace
    /// folder; and its one turn, with the prompt as the person's message. No model is called:
    /// [`Engine::run_unattended`] runs it.
    ///
    /// # Errors
    /// The workspace or the agent is not there, the provider is not configured or lacks the
    /// model, or the store failed: nothing is left behind, but a hidden conversation saved
    /// before its turn failed and that could not be removed either ([`OpenFailed::left`]).
    pub async fn open_unattended(
        &self,
        at: &AutomationRef,
        automation: &Automation,
        title: &str,
    ) -> Result<OpenedRun, OpenFailed> {
        let tier = automation.model.as_deref().and_then(Tier::parse);
        let patch = ChoicePatch {
            agent: Some(automation.agent.clone()),
            provider: automation.provider.clone(),
            model: automation.model.clone().filter(|_| tier.is_none()),
            effort: automation.effort.map(Some),
            approval_mode: None,
        };
        // A run left unclosed earlier is closed first, now the store may answer again.
        self.close_unattended_left().await;
        // Held from the workspace's read until the run is going: a deletion that comes first
        // leaves no workspace to open in; one that comes after finds the run going.
        let _edit = self.edit_workspace(&at.workspace).await;
        let slug = Some(&at.workspace);
        let (mut conv, _) = self.resolved_conversation(slug, &patch).await?;
        // A tier is mapped on the provider the run got; one mapped nowhere fails the run once
        // it is open, as `no-tier-mapped` would a turn.
        let mut unmapped = None;
        if let Some(tier) = tier {
            let map = self.ports.providers.tiers().provider(&conv.provider);
            match map.resolve(tier) {
                Some((_, model)) => conv.model = model.to_owned(),
                None => {
                    unmapped = Some(format!(
                        "No model is mapped to the tier {} on {}",
                        tier.as_str(),
                        conv.provider
                    ));
                }
            }
        }
        conv.title = title.to_owned();
        conv.automation = Some(AutomationTag {
            plugin: at.plugin.clone(),
            key: at.key.clone(),
        });
        let conversation = conv.id.clone();
        let _hold = self.hold(&conversation)?;
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        let (prompt, by) = (automation.prompt.trim(), crate::tool_bound::SentBy::Papote);
        let run = match self.start_turn_in(conv, prompt, &[], None, by).await {
            Ok(run) => run,
            Err(error) => {
                // Nothing of a run that never opened is kept; what cannot be removed now is
                // said, for the caller to mark for the cleanup.
                let purged = self.ports.store.purge_conversation(&conversation).await;
                let left = purged.is_err().then(|| OpenedRun {
                    run: RunId::generate(self.ports.ids.as_ref()),
                    conversation,
                });
                return Err(OpenFailed { error, left });
            }
        };
        let going = Going {
            workspace: at.workspace.clone(),
            conversation: conversation.clone(),
            max_output_kb: automation.max_output_kb,
            failure: unmapped,
        };
        self.going().insert(run.clone(), going);
        Ok(OpenedRun { run, conversation })
    }

    /// Runs the turn [`Engine::open_unattended`] opened until it ends, and says how: its last
    /// assistant message's text, or why there is none. The workspace's monthly budget is
    /// checked first: past it, no model is called. It never waits for the person; a stop
    /// ([`Engine::stop`] of its conversation) ends it as `Stopped`.
    pub async fn run_unattended(&self, opened: &OpenedRun) -> RunOutcome {
        let early = match self.unattended_failure(&opened.run) {
            Some(failure) => Some(failure),
            None => self.budget_reached(&opened.run).await,
        };
        match early {
            Some(error) => self.note_unattended_failure(&opened.run, error),
            None => {
                if let Err(e) = self.drive(&opened.run).await {
                    self.note_unattended_failure(&opened.run, e.to_string());
                }
            }
        }
        // Not driven, or let go by a failure of the store: the turn does not stay open. When
        // even that write fails, the run is kept apart to close later, never as going.
        if let Err(e) = self.close_unattended(opened).await {
            self.note_unattended_failure(&opened.run, e.to_string());
            self.unclosed()
                .insert(opened.run.clone(), opened.conversation.clone());
        }
        let failure = self.leave_going(&opened.run).and_then(|g| g.failure);
        match failure {
            Some(error) => RunOutcome::Failed { error },
            None => self.unattended_outcome(opened).await,
        }
    }

    /// Removes an automation's hidden conversation for good, with everything kept for it, and
    /// not through the trash: a run purged past `automationRunsKept`, or one of an automation
    /// turned off. `false`, and nothing removed, for a conversation that is not a hidden run
    /// (or is gone already). A turn still going there is stopped first.
    pub async fn purge_unattended(&self, id: &ConversationId) -> Result<bool, EngineError> {
        let Some(conv) = self.ports.store.conversation(id).await? else {
            return Ok(false);
        };
        if conv.automation.is_none() {
            return Ok(false);
        }
        self.stop(id).await?;
        let Ok(_hold) = self.hold_when_free(id, None).await else {
            return Err(EngineError::Busy);
        };
        let turns = self.ports.store.turns(id).await?;
        self.ports.store.purge_conversation(id).await?;
        for turn in &turns {
            self.leave_going(&turn.id);
            self.unclosed().remove(&turn.id);
            self.turn_over(&turn.id);
        }
        self.forget(id);
        self.close_page(id).await;
        self.tell_outside_agents(id).await;
        Ok(true)
    }

    /// `Conflict` when conversation `id` is an automation's hidden run: it is read only, so
    /// the person sends it nothing and never reopens it (wiki: Automated notes › Conversation
    /// links).
    pub(super) async fn refuse_hidden(&self, id: &ConversationId) -> Result<(), EngineError> {
        match self.ports.store.conversation(id).await? {
            Some(conv) if conv.automation.is_some() => Err(EngineError::Conflict(
                "this conversation is an automated run: it is read only".into(),
            )),
            _ => Ok(()),
        }
    }

    /// `Monthly budget reached` when the run's workspace is past its budget. The workspace is
    /// the one the run went on in, held in memory: no failed read can skip the check. A run
    /// no longer going (purged meanwhile) is not driven anyway.
    async fn budget_reached(&self, run: &RunId) -> Option<String> {
        let workspace = self.going().get(run).map(|g| g.workspace.clone())?;
        let reached = self.unattended.budget.reached(&workspace).await;
        reached.then(|| MONTHLY_BUDGET_REACHED.to_owned())
    }

    /// Ends the run's turn when it is still open (never driven, or its drive failed), as a
    /// stop does. A turn the stopping server left running stays so, for `recover`.
    async fn close_unattended(&self, opened: &OpenedRun) -> Result<(), EngineError> {
        let turn = self.turn(&opened.run).await?;
        if !matches!(turn.status, TurnStatus::Running | TurnStatus::Waiting) {
            return Ok(());
        }
        if self.closing.is_raised() {
            return Ok(());
        }
        let _hold = self.hold(&opened.conversation)?;
        let conv = self.conversation(&opened.conversation).await?;
        self.end_stopped(turn, conv).await
    }

    /// A run whose driver went away before [`Engine::run_unattended`] returned (its task
    /// panicked): it goes on no more, so it holds its workspace back no more, and its turn,
    /// when still open, is ended by [`Engine::close_unattended_left`], tried again until it is.
    /// Nothing for a run that returned or was purged. Synchronous, for a drop guard.
    pub fn abandon_unattended(&self, opened: &OpenedRun) {
        if self.leave_going(&opened.run).is_some() {
            self.unclosed()
                .insert(opened.run.clone(), opened.conversation.clone());
        }
    }

    /// Ends, as a stop does, the turns of runs whose end could not be written when they
    /// ended (the store failed); those it still cannot end are tried again at the next call.
    /// Each run's opening calls it; the server may call it on a timer. A Papote closed
    /// meanwhile leaves them to `recover`.
    pub async fn close_unattended_left(&self) {
        let left: Vec<(RunId, ConversationId)> = self
            .unclosed()
            .iter()
            .map(|(run, conv)| (run.clone(), conv.clone()))
            .collect();
        for (run, conversation) in left {
            let opened = OpenedRun {
                run: run.clone(),
                conversation,
            };
            let closed = match self.close_unattended(&opened).await {
                Ok(()) => true,
                // Purged meanwhile: nothing is left to close.
                Err(EngineError::NotFound { .. }) => true,
                Err(_) => false,
            };
            if closed {
                self.unclosed().remove(&run);
            }
        }
    }

    /// How the ended turn of `opened` reads, no failure having been noted for it.
    async fn unattended_outcome(&self, opened: &OpenedRun) -> RunOutcome {
        let failed = |error: String| RunOutcome::Failed { error };
        let status = match self.turn(&opened.run).await {
            Ok(turn) => turn.status,
            Err(e) => return failed(e.to_string()),
        };
        match status {
            TurnStatus::Stopped => return failed(STOPPED.to_owned()),
            TurnStatus::Running | TurnStatus::Waiting => {
                return failed(CLOSED_DURING_RUN.to_owned());
            }
            TurnStatus::Completed => {}
        }
        let messages = match self.ports.store.messages(&opened.conversation).await {
            Ok(messages) => messages,
            Err(e) => return failed(e.to_string()),
        };
        let last = messages.iter().rev().find(|m| {
            m.turn_id == opened.run
                && m.role == Role::Assistant
                && m.status == MessageStatus::Complete
        });
        let texts: Vec<&str> = last
            .into_iter()
            .flat_map(|m| &m.blocks)
            // Trimmed only to tell an empty answer: the note keeps its text as written, the
            // indentation of its first line included.
            .filter_map(|b| match b {
                Block::Text { text } if !text.trim().is_empty() => Some(text.as_str()),
                _ => None,
            })
            .collect();
        if texts.is_empty() {
            return failed(EMPTY_ANSWER.to_owned());
        }
        RunOutcome::Done {
            text: texts.join("\n\n"),
        }
    }

    /// Why the run of turn `run` failed, when it has.
    fn unattended_failure(&self, run: &RunId) -> Option<String> {
        self.going().get(run).and_then(|g| g.failure.clone())
    }

    /// Notes why the run of turn `run` failed; the first reason stands. Nothing for a run
    /// that is gone (purged meanwhile).
    fn note_unattended_failure(&self, run: &RunId, error: String) {
        if let Some(run) = self.going().get_mut(run) {
            run.failure.get_or_insert(error);
        }
    }

    /// The hidden conversations of the runs going on in `workspace`: turns in progress there
    /// that no listing of its conversations shows.
    pub(super) fn unattended_going_in(&self, workspace: &WorkspaceSlug) -> Vec<ConversationId> {
        let going = self.going();
        let there = going.values().filter(|g| &g.workspace == workspace);
        there.map(|g| g.conversation.clone()).collect()
    }

    /// Ends `run`'s unattended turn as failed for `error`, where a turn with a person would
    /// wait on a card: the turn is ended as a stop ends it, with nothing left pending.
    pub(super) async fn fail_unattended(
        &self,
        run: &mut Run,
        error: String,
    ) -> Result<(), EngineError> {
        self.note_unattended_failure(&run.turn.id, error);
        run.sync_choice();
        self.end_stopped(run.turn.clone(), run.conv.clone()).await?;
        // As ended, for the loop that reads them on.
        if let Some(turn) = self.ports.store.turn(&run.turn.id).await? {
            run.turn = turn;
        }
        run.conv = self.conversation(&run.conv.id).await?;
        Ok(())
    }

    /// The block Papote adds after the agent's instructions in an unattended run; `None` for
    /// any other turn.
    pub(super) fn unattended_block(&self, run: &Run) -> Option<String> {
        if !run.turn.unattended {
            return None;
        }
        let kb = self.going().get(&run.turn.id).and_then(|g| g.max_output_kb);
        Some(system_block(&run.conv.id, kb))
    }

    /// The error a call of `name` answers when it is a tool withheld from `run`'s unattended
    /// turn; `None` for any other call.
    pub(super) fn withheld_step(&self, run: &Run, name: &str) -> Option<ToolStep> {
        (run.turn.unattended && withheld(name)).then(|| ToolStep::error(withheld_text(name)))
    }

    /// `step` as an unattended run takes it: a call that would wait on a card (the approval
    /// level asks, a first use, the person's own card) is not run, and answers
    /// [`UNATTENDED_REFUSAL`]; any other step is unchanged, as is every step of a turn with a
    /// person.
    pub(super) fn unattended_step(
        &self,
        run: &Run,
        call: PendingCall<'_>,
        step: ToolStep,
    ) -> ToolStep {
        match step {
            ToolStep::Show(_) | ToolStep::StillWaiting if run.turn.unattended => {
                ToolStep::error(self.refuse_unattended(run, call.name))
            }
            other => other,
        }
    }

    /// The refusal of a call of the dotted tool `tool` that would ask the person, logged in
    /// Activity under the tool's plugin (the core for its own tools): the words the call
    /// answers.
    pub(super) fn refuse_unattended(&self, run: &Run, tool: &str) -> String {
        if let Some(workspace) = &run.conv.workspace {
            let owner = match plugin_tool(tool) {
                Some((plugin, _)) => GrantOwner::from(plugin),
                None => GrantOwner::core(),
            };
            let entry = Activity::one(
                workspace.clone(),
                owner,
                ActivityInterface::Automation,
                tool.to_owned(),
                ActivityOutcome::Refused,
                0,
                Some(UNATTENDED_REFUSAL.to_owned()),
            );
            self.gateway.log_grant(&[entry]);
        }
        UNATTENDED_REFUSAL.to_owned()
    }

    /// `result` as `run` saves it: an unattended run's carries no card, whoever made it (a
    /// plugin's `_meta["papote/card"]`, a `permission-refused`), since nobody would answer.
    pub(super) fn attended_result(&self, run: &Run, mut result: CallResult) -> CallResult {
        if run.turn.unattended {
            result.cards.clear();
        }
        result
    }
}
