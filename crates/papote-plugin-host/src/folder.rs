//! The workspace's folder as the host holds it: `${workspace}` of the workspace's wasm plugins
//! ([`papote_core::plugin::PluginHost::set_workspace_folder`]).
//!
//! A running wasm plugin was given its pre-opens when it started, so a new folder only reaches
//! it through a new start. A change concerns only the wasm plugins whose recorded grant names
//! `${workspace}` in `files.*`: it restarts those running or starting, and sets those that
//! failed back to idle (a failure may have been the missing folder), so their next call starts
//! them on it. Idle ones start on it when first called. The others, and native plugins, are
//! left as they are. Each plugin is restarted in a task of its own, so a slow start does not
//! hold the others back.
//!
//! Whether the workspace has a folder also decides the `noFolder` entries of the views'
//! `unusableHere` ([`Host::place_in`]): when it gains or loses one, the view of every wasm
//! plugin found whose effective permissions name `${workspace}` is published again on
//! `workspace/<slug>/plugins` (`set ["plugins", key]`), added or not. Any change of folder also
//! publishes again each added plugin whose `when.workspaceHas` names a path: its
//! `workspaceHas` facts are read in the new folder.

use crate::added::{judged_kind, names_workspace_paths};
use crate::host::{Host, Inner, Slot, lock};
use crate::lifecycle::reset;
use crate::sandbox::Sandbox;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::manifest::BackendKind;
use papote_core::plugin::unusable::HostPlace;
use papote_core::plugin::view::{PluginState, paths};
use papote_core::view::{PatchOp, Topic};
use std::path::PathBuf;
use std::sync::Arc;

impl Host {
    /// Records `folder` for `ws`; when it changed, restarts the workspace's wasm plugins that
    /// use it, each in a task of its own. Outside a tokio runtime nothing is restarted: the
    /// folder is only recorded (the server always calls it within one). When the workspace
    /// gains or loses a folder, the views whose `noFolder` entries change are published again,
    /// runtime or not; on any change, so are those with `workspaceHas` facts.
    pub(crate) fn apply_folder(&self, ws: &WorkspaceSlug, folder: Option<PathBuf>) {
        let (changed, flipped) = {
            let mut folders = lock(&self.inner.folders);
            let old = match &folder {
                Some(f) => folders.insert(ws.clone(), f.clone()),
                None => folders.remove(ws),
            };
            (old != folder, old.is_some() != folder.is_some())
        };
        if !changed {
            return;
        }
        // The settings files are read in the new folder (or held while it is gone).
        self.inner.reread_workspace_settings(ws);
        self.publish_folder_views(ws, flipped);
        // Every contribution's `when.workspaceHas` is judged in the new folder.
        let added: Vec<String> = self
            .inner
            .added_manifests(ws)
            .iter()
            .map(|m| m.id.to_string())
            .collect();
        let added: Vec<&str> = added.iter().map(String::as_str).collect();
        self.inner.tell_slot_owners(ws, &added);
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        for slot in workspace_slots(&self.inner, ws) {
            let inner = self.inner.clone();
            runtime.spawn(async move {
                let phase = lock(&slot.state).phase;
                match phase {
                    PluginState::Running | PluginState::Starting => {
                        reset(&inner, &slot).await;
                        inner.start_in_background(slot);
                    }
                    PluginState::Failed => reset(&inner, &slot).await,
                    _ => {}
                }
            });
        }
    }

    /// Where Papote runs ([`Sandbox::place`], or the OS only without the runner) and, for
    /// `ws`, whether it has a folder as last set: a workspace never set has none.
    pub(crate) fn place_in(&self, ws: Option<&WorkspaceSlug>) -> HostPlace {
        let place = self
            .inner
            .sandbox
            .as_ref()
            .map_or_else(HostPlace::os_only, Sandbox::place);
        match ws {
            Some(ws) => {
                let has = lock(&self.inner.folders).contains_key(ws);
                place.in_workspace(has)
            }
            None => place,
        }
    }

    /// Publishes again, when the folder was gained or lost (`flipped`), the view of each plugin
    /// found judged as wasm ([`judged_kind`]) whose effective permissions (its grant in `ws`
    /// when added, else its manifest's) name `${workspace}`: its `noFolder` entries follow the
    /// folder. Always, the view of each added plugin whose `when.workspaceHas` names a path.
    pub(crate) fn publish_folder_views(&self, ws: &WorkspaceSlug, flipped: bool) {
        let found = self.found_plugins();
        let keys: Vec<String> = {
            let added = lock(&self.inner.added);
            found
                .valid
                .iter()
                .filter(|m| {
                    let grant = self.inner.grant_in(&added, ws, m.id.as_str());
                    let no_folder = flipped
                        && judged_kind(m, grant) == Some(BackendKind::Wasm)
                        && grant
                            .map_or(&m.permissions, |g| &g.permissions)
                            .files
                            .names_workspace();
                    no_folder || (grant.is_some() && names_workspace_paths(m))
                })
                .map(|m| m.id.to_string())
                .collect()
        };
        for key in keys {
            let view = self.view_by_key(ws, &key, &found);
            self.inner.sink.publish(
                &Topic::Plugins(ws.clone()),
                vec![PatchOp::set(paths::plugin(&key), &view)],
            );
        }
    }
}

/// The slots of `ws` whose backend is wasm and whose recorded grant names `${workspace}`.
fn workspace_slots(inner: &Inner, ws: &WorkspaceSlug) -> Vec<Arc<Slot>> {
    // `added` before `slots`, the host's lock order.
    let added = lock(&inner.added);
    lock(&inner.slots)
        .iter()
        .filter(|((w, key), slot)| {
            w == ws
                && slot
                    .manifest
                    .backend
                    .as_ref()
                    .is_some_and(|b| b.kind() == BackendKind::Wasm)
                && inner
                    .grant_in(&added, ws, key)
                    .is_some_and(|g| g.permissions.files.names_workspace())
        })
        .map(|(_, slot)| slot.clone())
        .collect()
}
