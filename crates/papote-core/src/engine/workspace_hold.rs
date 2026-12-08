//! One change of a workspace's record, or of its presets, at a time.
//!
//! [`Engine::set_settings`] and [`Engine::rename_workspace`] read the whole [`Workspace`]
//! record, patch it and save it whole; the presets' changes check [`crate::presets::MAX_OWN`]
//! against the rows read before the write. Two of them at once on one workspace (two windows
//! saving) would lose one change, or pass the cap. Each holds the workspace's lock from its
//! read to its save; a second one waits for the first rather than failing, since neither asks
//! the person anything. In memory, per workspace slug.
//!
//! [`Workspace`]: crate::conversation::Workspace

use super::Engine;
use crate::ids::WorkspaceSlug;
use futures_util::lock::{Mutex as AsyncMutex, OwnedMutexGuard};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The lock of each workspace changed so far.
pub(super) type WorkspaceLocks = Mutex<HashMap<WorkspaceSlug, Arc<AsyncMutex<()>>>>;

/// Holds a workspace for one change; let go on drop.
pub(super) type WorkspaceEdit = OwnedMutexGuard<()>;

impl Engine {
    /// Holds `slug` for one change of its record or presets, waiting while another holds it.
    pub(super) async fn edit_workspace(&self, slug: &WorkspaceSlug) -> WorkspaceEdit {
        let lock = {
            let mut locks = self
                .workspace_locks
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            locks.entry(slug.clone()).or_default().clone()
        };
        lock.lock_owned().await
    }
}
