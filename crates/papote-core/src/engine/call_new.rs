//! `papote.call_agent` in mode `new`: a conversation prepared for the called agent, the task
//! waiting in it unsent.
//!
//! **Its tools.** The caller's bound is recorded at preparation ([`Conversation::tool_bound`]),
//! but it is the person's task once they send it: their own send of its first message lifts
//! that bound whole ([`crate::tool_bound::lift_on_send`]), so it has its own agent's tools, and
//! its Tools list shows them so until then. Sent first by anything else (an agent's
//! `papote.send_message`), it stays within the caller's tools for good, as a `start` does.
//!
//! The called agent brings its own model and effort, resolved as for any new conversation (its
//! Settings default, its file, the workspace's general default, the launch default). It never
//! brings an approval level: the conversation gets the level the calling turn runs under,
//! neither stricter nor more lenient, as a nested run and a handoff keep it. The level a
//! default names is not read here.
//!
//! **Its working folder.** As any new conversation's, unless the call says
//! `workingFolder: "caller"`: it then works where the calling turn's tools run, in a copy of
//! the caller's saved folder that it does not own (no folder is made for it, and it cannot end
//! that one: [`Conversation::owns_working_folder`]), or in the workspace folder when the caller
//! has none of its own. A nested run's caller is its conversation: the folder is the same.
//! When the owner later leaves or ends the folder, the next turn here waits on a
//! `working-folder-failed` card ([`Engine::prepare_working_folder`]). A caller working in a
//! folder a plugin proposed it in has no such owner: the prepared conversation works there
//! unchecked, as the caller does (`sharedFolder` is then `false`).

use super::agent_label::label_in;
use super::drive::Run;
use super::{Engine, EngineError};
use crate::call_agent::{self, CallPlan, WorkingFolderOf};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::{Conversation, PreparedBy, WorkingFolder};
use crate::notify::NotificationData;
use crate::plugin::working_folder::check_path;
use crate::store::ChangeSet;
use crate::tool_bound::{BoundAgent, bind_to};

impl Engine {
    /// `new`: the conversation, with the called agent and the task as its next message, unsent,
    /// on the caller's approval level ([`Engine::callers_level`]). Naming the level is no
    /// choice of the person's of a model or an effort: a later switch of agent in the chip
    /// still resolves both. It records who prepared it ([`Conversation::prepared_by`]).
    ///
    /// # Errors
    /// [`EngineError::Invalid`] outside a workspace, or when the caller's level no longer
    /// exists: nothing is prepared then.
    pub(super) async fn prepare_conversation(
        &self,
        run: &Run,
        plan: &CallPlan,
    ) -> Result<(String, NotificationData), EngineError> {
        // The card the person reads names the agent by its label; the result, by its name.
        let (_, options) = self.agent_choices(run.conv.workspace.as_ref()).await?;
        let (conv, slug, reuse) = self.make_prepared(run, plan, false).await?;
        let shared = conv.working_folder.as_deref().map(|f| f.path.clone());
        let link = call_agent::prepared_link(&slug, &conv.id);
        let mut text = call_agent::prepared_text(&plan.agent, &conv.title, &link);
        if reuse {
            text.push_str(&call_agent::shared_folder_text(shared.as_deref()));
        }
        let label = label_in(&options, &plan.agent);
        Ok((
            text,
            call_agent::prepared_notification(&label, &conv.title, &link),
        ))
    }

    /// The conversation `new` and `start` make, saved and published: the called agent, the
    /// caller's approval level, the folder the plan names, [`Conversation::prepared_by`] set
    /// (with `started` for a `start`, which sends the task itself: nothing waits in the
    /// composer then). Also its workspace and whether it works in the caller's folder.
    pub(super) async fn make_prepared(
        &self,
        run: &Run,
        plan: &CallPlan,
        started: bool,
    ) -> Result<(Conversation, crate::ids::WorkspaceSlug, bool), EngineError> {
        let slug = run.conv.workspace.clone().ok_or_else(|| {
            EngineError::Invalid("a conversation outside any workspace has no agents".into())
        })?;
        let patch = ChoicePatch {
            agent: Some(plan.agent.clone()),
            approval_mode: Some(self.callers_level(run).await?),
            ..Default::default()
        };
        // In the caller's folder it makes none of its own, whatever the workspace's default.
        let reuse = plan.working_folder == Some(WorkingFolderOf::Caller);
        let own = reuse.then_some(false);
        // Started from a secret conversation, it is secret too.
        let mut conv = self
            .create_conversation_with_secret(Some(&slug), &patch, own, run.conv.secret)
            .await?;
        if reuse {
            conv.working_folder = callers_folder(&run.conv);
        }
        let shared = conv.working_folder.as_deref().map(|f| f.path.clone());
        conv.prepared_by = Some(PreparedBy {
            conversation: run.conv.id.clone(),
            agent: run.choice.agent.clone(),
            shared_folder: shared.is_some() && has_an_owner(&run.conv),
            started,
        });
        // Never more tools than its caller has, unless the person sends the task themselves
        // (`new`: their first send lifts it, [`crate::tool_bound::lift_on_send`]): the tools its
        // run could be offered now, recorded, so its own conversation's agent, its callers (a
        // nested run's), the agents it was handed over from and its conversation's bound all
        // bound this one too. A `start`, or a `new` an agent sends first, keeps it for good.
        conv.tool_bound = run.conv.tool_bound.clone();
        bind_to(&mut conv.tool_bound, [callers_bound(run)]);
        conv.title = super::send::title_from(&plan.task);
        conv.next_message = (!started).then(|| plan.task.clone());
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        Ok((conv, slug, reuse))
    }

    /// The approval level `run` runs under now, for a conversation it prepares
    /// ([`Run::approval_mode`]: a change the person made during the turn included; a nested
    /// run's is its caller's).
    ///
    /// # Errors
    /// [`EngineError::Invalid`] when that level no longer exists (deleted behind the
    /// conversation's back; its own turns then run as the default level). The call fails
    /// rather than prepare a conversation on a level the caller does not name.
    async fn callers_level(&self, run: &Run) -> Result<ApprovalMode, EngineError> {
        let level = run.approval_mode();
        let scope = crate::approval_levels::LevelScope::of(run.conv.workspace.as_ref());
        match self.ensure_level(&scope, &level).await {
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

/// What `run`'s agent bounds a conversation by ([`Conversation::tool_bound`]): the tools the
/// run may be offered now, with the conversation's changes, as recorded layers.
pub(super) fn callers_bound(run: &Run) -> BoundAgent {
    BoundAgent::recorded(
        run.choice.agent.clone(),
        &run.agent.effective(&run.live_tools()),
    )
}

/// The saved working folder of `caller`, copied for a conversation prepared in it; `None` when
/// it has none, or one whose path is not inside the workspace folder (its own tools then run
/// in the workspace folder: [`super::working_folder::working_folder_in`]).
pub(super) fn callers_folder(caller: &Conversation) -> Option<Box<WorkingFolder>> {
    caller
        .working_folder
        .clone()
        .filter(|f| check_path(&f.path).is_ok())
}

/// Whether the folder `caller` works in was made for a conversation that may end it: its own,
/// or one it shares itself with its owner. Not a folder a plugin proposed it in
/// (`conversation.propose`), which no end action removes: a conversation prepared there works
/// in it as the caller does, with no owner to look for before each turn.
pub(super) fn has_an_owner(caller: &Conversation) -> bool {
    caller.owns_working_folder()
        || caller
            .prepared_by
            .as_ref()
            .is_some_and(|by| by.shared_folder)
}
