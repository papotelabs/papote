//! One `<handler>.create` or `<handler>.resolve` of a working folder at a time per filler, in
//! each workspace.
//!
//! A filler's backend serves one call at a time (a WASM runner hands the component one message
//! after the other), while the host counts each call's timeout ([`CREATE_TIMEOUT`] for a create)
//! from when the core sent it. Conversations started at once would send their creates together:
//! the second and third would spend their time queued behind the first in the plugin, and time
//! out on a repository whose checkout takes a third of it (seen with three `call_agent` starts on
//! Windows). The core sends the next call once the one before answered or timed out, so it no
//! longer waits behind another create or resolve. A slow call of another kind already queued in
//! the plugin (a git tool call) still eats into its time: only the runner knows when a call
//! starts. Waiting here is not bounded: each call ahead is, by its own timeout, and a create is
//! let finish even when its turn is stopped. In memory, per workspace and filler.
//!
//! [`CREATE_TIMEOUT`]: crate::plugin::working_folder::CREATE_TIMEOUT

use super::Engine;
use crate::ids::WorkspaceSlug;
use crate::plugin::names::PluginId;
use futures_util::lock::{Mutex as AsyncMutex, OwnedMutexGuard};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The lock of each filler of each workspace that made or found a folder so far.
pub(super) type FolderCreates = Mutex<HashMap<(WorkspaceSlug, PluginId), Arc<AsyncMutex<()>>>>;

impl Engine {
    /// Holds `filler` of `slug` for one create or resolve, waiting while another holds it; let
    /// go on drop.
    pub(super) async fn filler_turn(
        &self,
        slug: &WorkspaceSlug,
        filler: &PluginId,
    ) -> OwnedMutexGuard<()> {
        let lock = {
            let mut locks = self
                .folder_creates
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let key = (slug.clone(), filler.clone());
            locks.entry(key).or_default().clone()
        };
        lock.lock_owned().await
    }
}
