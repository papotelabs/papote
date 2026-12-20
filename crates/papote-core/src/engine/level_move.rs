//! Counting and moving what names an approval level the person deletes
//! ([`Engine::delete_level`]). Levels are per workspace: deleting one of a workspace moves its
//! conversations and its agent and general defaults; deleting one of the template moves the
//! conversations outside any workspace (Home ones), which read the template.
//!
//! The move changes the approval mode alone and checks nothing else: a default whose agent,
//! provider or model has gone since (`defaultUnavailable`, the Teacher's) is still moved, so a
//! deletion never stops half done on a default it did not have to judge.

use super::{Engine, EngineError};
use crate::approval_levels::LevelScope;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::ids::WorkspaceSlug;
use crate::path;
use crate::permission_items::Preset;
use crate::view::{PatchOp, Topic};

use super::levels::LevelUses;

impl Engine {
    /// How many conversations (Home ones included, for the template) and defaults name the
    /// level `id` of `scope`: what deleting it would move.
    pub async fn level_uses(
        &self,
        scope: &LevelScope,
        id: &ApprovalMode,
    ) -> Result<LevelUses, EngineError> {
        self.check_scope(scope).await?;
        let mut uses = LevelUses {
            conversations: self
                .ports
                .store
                .all_conversations()
                .await?
                .iter()
                .filter(|c| c.workspace.as_ref() == scope.workspace() && &c.approval_mode == id)
                .count(),
            defaults: 0,
        };
        if let Some(slug) = scope.workspace() {
            uses.defaults += self
                .ports
                .store
                .agent_defaults(slug)
                .await?
                .values()
                .filter(|d| d.approval_mode.as_ref() == Some(id))
                .count();
            uses.defaults += usize::from(
                self.ports
                    .store
                    .general_agent_default(slug)
                    .await?
                    .is_some_and(|d| d.approval_mode.as_ref() == Some(id)),
            );
        }
        Ok(uses)
    }

    /// Deletes the person's own level `id` of `scope`. The conversations and defaults that
    /// name it there ([`Engine::level_uses`]) move to *Only most important*, a turn running in
    /// one judging its next act by it; what is counted is what moved, a conversation a short
    /// action holds at that instant excepted (it reads as the default anyway). A built-in level cannot be deleted: [`EngineError::Invalid`].
    pub async fn delete_level(
        &self,
        scope: &LevelScope,
        id: &ApprovalMode,
    ) -> Result<LevelUses, EngineError> {
        if Preset::from_id(id.as_str()).is_some() {
            return Err(EngineError::Invalid(format!(
                "{id} is one of Papote's levels: it cannot be deleted, only reset"
            )));
        }
        self.ensure_level(scope, id).await?;
        let uses = self.level_uses(scope, id).await?;
        let to = ApprovalMode::default();
        self.move_conversations_off_level(scope, id, &to).await?;
        if let Some(slug) = scope.workspace() {
            self.move_defaults_off_level(slug, id, &to).await?;
        }
        // As every writer of the levels ([`super::security_hold`]).
        let _edit = self.edit_security().await;
        self.levels.delete_level(scope, id.as_str()).await?;
        Ok(uses)
    }

    /// Moves every conversation of `scope` (outside any workspace, for the template) that
    /// names level `from` to level `to`.
    async fn move_conversations_off_level(
        &self,
        scope: &LevelScope,
        from: &ApprovalMode,
        to: &ApprovalMode,
    ) -> Result<(), EngineError> {
        for conv in self.ports.store.all_conversations().await? {
            if &conv.approval_mode != from || conv.workspace.as_ref() != scope.workspace() {
                continue;
            }
            let patch = ChoicePatch {
                approval_mode: Some(to.clone()),
                ..Default::default()
            };
            match self.choose(&conv.id, &patch).await {
                // Held by a short action at this instant: it reads as the default, the level
                // being gone. Deleted meanwhile: nothing to move.
                Ok(_) | Err(EngineError::Busy) | Err(EngineError::NotFound { .. }) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Moves the agent defaults of `slug`, and its general default, that name level `from` to
    /// level `to`, written as they are: only their approval mode changes.
    async fn move_defaults_off_level(
        &self,
        slug: &WorkspaceSlug,
        from: &ApprovalMode,
        to: &ApprovalMode,
    ) -> Result<(), EngineError> {
        // Read to write, as every writer of the agent defaults holds it.
        let _edit = self.edit_workspace(slug).await;
        let topic = Topic::Workspace(slug.clone());
        for (agent, mut d) in self.ports.store.agent_defaults(slug).await? {
            if d.approval_mode.as_ref() == Some(from) {
                d.approval_mode = Some(to.clone());
                let d = Some(d);
                self.ports
                    .store
                    .set_agent_default(slug, &agent, d.clone())
                    .await?;
                self.ports.sink.publish(
                    &topic,
                    vec![PatchOp::set(path!["agentDefaults", agent.as_str()], &d)],
                );
            }
        }
        if let Some(mut d) = self.ports.store.general_agent_default(slug).await?
            && d.approval_mode.as_ref() == Some(from)
        {
            d.approval_mode = Some(to.clone());
            let d = Some(d);
            self.ports
                .store
                .set_general_agent_default(slug, d.clone())
                .await?;
            self.ports
                .sink
                .publish(&topic, vec![PatchOp::set(path!["generalAgentDefault"], &d)]);
        }
        Ok(())
    }
}
