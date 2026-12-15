//! Counting and moving what names an approval level the person deletes
//! ([`Engine::delete_level`]): conversations, Home ones included, and the agent and general
//! defaults of every workspace.
//!
//! The move changes the approval mode alone and checks nothing else: a default whose agent,
//! provider or model has gone since (`defaultUnavailable`, the Teacher's) is still moved, so a
//! deletion never stops half done on a default it did not have to judge.

use super::{Engine, EngineError};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::ids::WorkspaceSlug;
use crate::path;
use crate::permission_items::Preset;
use crate::view::{PatchOp, Topic};

use super::levels::LevelUses;

impl Engine {
    /// How many conversations (Home ones included) and defaults name the level `id`: what
    /// deleting it would move.
    pub async fn level_uses(&self, id: &ApprovalMode) -> Result<LevelUses, EngineError> {
        let mut uses = LevelUses {
            conversations: self
                .ports
                .store
                .all_conversations()
                .await?
                .iter()
                .filter(|c| &c.approval_mode == id)
                .count(),
            defaults: 0,
        };
        for ws in self.ports.store.workspaces().await? {
            let slug = &ws.slug;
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

    /// Deletes the person's own level `id`. The conversations and defaults that name it move to
    /// *Only most important*; what is counted ([`Engine::level_uses`]) is what moved, a
    /// conversation a turn drives right now excepted (it reads as the default from its next
    /// turn anyway). A built-in level cannot be deleted: [`EngineError::Invalid`].
    pub async fn delete_level(&self, id: &ApprovalMode) -> Result<LevelUses, EngineError> {
        if Preset::from_id(id.as_str()).is_some() {
            return Err(EngineError::Invalid(format!(
                "{id} is one of Papote's levels: it cannot be deleted, only reset"
            )));
        }
        self.ensure_level(id).await?;
        let uses = self.level_uses(id).await?;
        let to = ApprovalMode::default();
        self.move_conversations_off_level(id, &to).await?;
        for ws in self.ports.store.workspaces().await? {
            self.move_defaults_off_level(&ws.slug, id, &to).await?;
        }
        // As every writer of the levels ([`super::security_hold`]).
        let _edit = self.edit_security().await;
        self.levels.delete_level(id.as_str()).await?;
        self.levels.delete_overrides_of(id.as_str()).await?;
        Ok(uses)
    }

    /// Moves every conversation, Home ones included, that names level `from` to level `to`.
    async fn move_conversations_off_level(
        &self,
        from: &ApprovalMode,
        to: &ApprovalMode,
    ) -> Result<(), EngineError> {
        for conv in self.ports.store.all_conversations().await? {
            if &conv.approval_mode != from {
                continue;
            }
            let patch = ChoicePatch {
                approval_mode: Some(to.clone()),
                ..Default::default()
            };
            match self.choose(&conv.id, &patch).await {
                // Held by an action or a loop at this instant: it reads as the default at its
                // next turn, the level being gone. Deleted meanwhile: nothing to move.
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
