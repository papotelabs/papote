//! `papote.call_agent` in mode `new`: a conversation prepared for the called agent, the task
//! waiting in it unsent.
//!
//! The called agent brings its own model and effort, resolved as for any new conversation (its
//! Settings default, its file, the workspace's general default, the launch default). It never
//! brings an approval level: the conversation gets the level the calling turn runs under,
//! neither stricter nor more lenient, as a nested run and a handoff keep it. The level a
//! default names is not read here.

use super::drive::Run;
use super::{Engine, EngineError};
use crate::call_agent::{self, CallPlan};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::notify::NotificationData;
use crate::store::ChangeSet;

impl Engine {
    /// `new`: the conversation, with the called agent and the task as its next message, unsent,
    /// on the caller's approval level ([`Engine::callers_level`]). Naming the level is no
    /// choice of the person's of a model or an effort: a later switch of agent in the chip
    /// still resolves both.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] outside a workspace, or when the caller's level no longer
    /// exists: nothing is prepared then.
    pub(super) async fn prepare_conversation(
        &self,
        run: &Run,
        plan: &CallPlan,
    ) -> Result<(String, NotificationData), EngineError> {
        let slug = run.conv.workspace.clone().ok_or_else(|| {
            EngineError::Invalid("a conversation outside any workspace has no agents".into())
        })?;
        let patch = ChoicePatch {
            agent: Some(plan.agent.clone()),
            approval_mode: Some(self.callers_level(run).await?),
            ..Default::default()
        };
        let mut conv = self.create_conversation(Some(&slug), &patch).await?;
        conv.title = super::send::title_from(&plan.task);
        conv.next_message = Some(plan.task.clone());
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        let link = format!("/w/{slug}?c={}", conv.id);
        Ok((
            call_agent::prepared_text(&plan.agent, &conv.title, &link),
            call_agent::prepared_notification(&plan.agent, &conv.title, &link),
        ))
    }

    /// The approval level `run` runs under, for a conversation it prepares: the one its drive
    /// started with ([`Run::choice`]; a nested run's is its caller's), not one the person
    /// picked since, which this turn does not run under either.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] when that level no longer exists (deleted behind the
    /// conversation's back; its own turns then run as the default level). The call fails
    /// rather than prepare a conversation on a level the caller does not name.
    async fn callers_level(&self, run: &Run) -> Result<ApprovalMode, EngineError> {
        let level = run.choice.approval_mode.clone();
        match self.ensure_level(&level).await {
            Ok(()) => Ok(level),
            Err(EngineError::NotFound { .. }) => Err(EngineError::Invalid(format!(
                "this conversation's approval level `{level}` no longer exists, and a new \
                 conversation gets the level of the one that prepares it: nothing was prepared. \
                 Tell the person to pick an approval level for this conversation, then call again."
            ))),
            Err(e) => Err(e),
        }
    }
}
