//! Retention of saved command outputs: a workspace's `commandOutputsKeepDays` and
//! `commandOutputsMaxMib` ([`crate::command::output::OutputRetention`]), applied at the moments
//! the Activity log's retention is: after a run saved an output (the log's flush), after the
//! retention setting changed, and for every workspace at start and every hour (the server's
//! timer calls [`Engine::prune_all_outputs`]). A failure never fails a run or a settings change.

use super::{Engine, EngineError};
use crate::command::output::OutputRetention;
use crate::conversation::WorkspaceSettings;
use crate::ids::WorkspaceSlug;

impl Engine {
    /// Removes what `slug`'s retention no longer keeps of its saved outputs (the defaults for a
    /// workspace the store does not know). Returns how many outputs were removed; 0 without
    /// command ports.
    pub async fn prune_outputs(&self, slug: &WorkspaceSlug) -> Result<u64, EngineError> {
        let Some(ports) = self.commands.clone() else {
            return Ok(0);
        };
        let settings = match self.ports.store.workspace(slug).await? {
            Some(ws) => ws.settings,
            None => WorkspaceSettings::default(),
        };
        let now = self.ports.clock.now();
        Ok(OutputRetention::of(&settings)
            .apply(ports.outputs.as_ref(), slug, now)
            .await?)
    }

    /// [`Engine::prune_outputs`] for every workspace. Returns how many outputs were removed.
    /// A workspace whose outputs cannot be pruned is logged and passed over: the others are
    /// pruned all the same. Fails only when the workspaces cannot be listed.
    pub async fn prune_all_outputs(&self) -> Result<u64, EngineError> {
        let mut removed = 0;
        for ws in self.ports.store.workspaces().await? {
            match self.prune_outputs(&ws.slug).await {
                Ok(n) => removed += n,
                Err(e) => log_failed(&ws.slug, &e),
            }
        }
        Ok(removed)
    }

    /// [`Engine::prune_outputs`], its failure logged: for the moments it must not fail.
    pub(super) async fn prune_outputs_logged(&self, slug: &WorkspaceSlug) {
        if let Err(e) = self.prune_outputs(slug).await {
            log_failed(slug, &e);
        }
    }
}

fn log_failed(slug: &WorkspaceSlug, e: &EngineError) {
    eprintln!("papote-core: command outputs: pruning {slug} failed: {e}");
}
