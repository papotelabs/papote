//! Whether agent turns are in progress where a plugin is added, and a hook told each time a
//! conversation is let go, for the auto-update policy (wiki: Updates and distribution ›
//! Updates and the policy, row 203 D11): no plugin is updated by itself while any turn is in
//! progress in a workspace where it is added, and a postponed update is tried again when the
//! turns end.
//!
//! **In progress** is what `workspace.delete` refuses for: a conversation whose state is
//! `working` or `needs-you` (a turn suspended on a card resumes and calls its tools again), or
//! one the loop is driving.

use super::{Engine, EngineError};
use crate::conversation::ConversationState;
use crate::plugin::names::PluginId;
use std::sync::Arc;

/// Called each time a conversation's hold is released: a turn ended, paused on a card, or a
/// short action (an answer, a stop) finished. It must not block: it runs where the hold drops.
pub type ReleaseHook = Arc<dyn Fn() + Send + Sync>;

impl Engine {
    /// Calls `hook` each time a conversation is let go ([`ReleaseHook`]).
    pub fn with_release_hook(mut self, hook: ReleaseHook) -> Self {
        self.on_release = Some(hook);
        self
    }

    /// Whether a turn is in progress (see the module) in any workspace where `plugin` is
    /// added. Reads the store: call it just before acting on the answer.
    pub async fn turn_in_progress_where_added(
        &self,
        plugin: &PluginId,
    ) -> Result<bool, EngineError> {
        for workspace in self.ports.store.workspaces().await? {
            let added = self.ports.store.added_plugins(&workspace.slug).await?;
            if !added.iter().any(|g| &g.plugin == plugin) {
                continue;
            }
            let conversations = self.ports.store.conversations(&workspace.slug).await?;
            let driven = {
                let busy = self.busy.lock().unwrap_or_else(|p| p.into_inner());
                conversations
                    .iter()
                    .any(|c| busy.get(&c.id).is_some_and(|h| h.signals.is_some()))
            };
            let pending = conversations.iter().any(|c| {
                matches!(
                    c.state,
                    ConversationState::Working
                        | ConversationState::NeedsYou
                        | ConversationState::Interrupted
                )
            });
            // An automation's run is a turn in progress in a conversation no listing shows.
            let unattended = !self.unattended_going_in(&workspace.slug).is_empty();
            if driven || pending || unattended {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
