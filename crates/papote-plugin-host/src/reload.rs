//! **Reload** of a plugin from its folder (wiki: Plugin runtime › As built: Reload): its
//! `plugin.json` read again into the catalogue ([`Host::reread_entry`]), then put in force in
//! every workspace it is added to ([`Host::put_in_force`]).
//!
//! A slot holds the manifest it was made with, so putting a new one in force replaces the slot:
//! the old one is marked removed (nothing more is published for it, and a start under way then
//! is stopped when it ends) and its process killed, as when the plugin is removed; the new slot
//! is made from the new entry, keeps the count of the views open in the shell (so the idle stop
//! still sees them) and, when the old process ran, is started at once, from a new dev copy of
//! the folder as it is now ([`crate::devcopy`]). A plugin not running starts on its next call.
//! The grant is not touched: what the new manifest asks for beyond it is the core's to ask
//! ([`papote_core::plugin::reload`]).

use crate::catalog::{Entry, check_installed, id_taken, read_entry};
use crate::host::{Host, lock};
use crate::local_folders::holds_id;
use papote_core::ids::WorkspaceSlug;
use papote_core::not_found::NotFoundReason;
use papote_core::plugin::PluginError;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::install::PluginOrigin;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::view::{PluginState, paths};
use papote_core::view::{PatchOp, Topic};
use std::sync::Arc;

impl Host {
    /// Reads the `plugin.json` of the entry keyed `key` again from its folder and replaces the
    /// entry. Returns the plugin's id. Refused, the entry left as it was, when the manifest no
    /// longer reads or names another id than before (slots, grants and settings are keyed by
    /// it), or an id another folder has; a refused folder's entry takes its new error.
    pub(crate) async fn reread_entry(&self, key: &str) -> Result<PluginId, PluginError> {
        let old = self.inner.entry(key).ok_or_else(|| {
            PluginError::not_found(NotFoundReason::UnknownPlugin, format!("plugin {key}"))
        })?;
        let dir = old.dir.clone();
        let mut new = tokio::task::spawn_blocking(move || read_entry(&dir))
            .await
            .map_err(|e| PluginError::Unavailable(e.to_string()))?;
        // Read from the same folder: still local or installed, and named as it was.
        new.origin = old.origin.clone();
        new.folder = old.folder.clone();
        new.sources = old.sources.clone();
        new.given = old.given;
        if let PluginOrigin::Installed { .. } = &old.origin {
            new.claimed = old.claimed.clone();
        }
        // An installed version is checked against its record as at load: its folder is named
        // `<id>@<version>` after it.
        if let PluginOrigin::Installed { .. } = &old.origin
            && let Some((id, version)) = old.folder.split_once('@')
        {
            check_installed(&mut new, id, version);
        }
        let id = self.replace_entry(&old, new)?;
        // A refused folder that reads now changes key: `folder:<name>` leaves the snapshots.
        if id.as_str() != key {
            self.publish_everywhere(key);
        }
        Ok(id)
    }

    /// Puts `new` in `old`'s place in the catalogue under the rules of [`Host::reread_entry`].
    fn replace_entry(&self, old: &Arc<Entry>, mut new: Entry) -> Result<PluginId, PluginError> {
        let mut catalog = self
            .inner
            .catalog
            .write()
            .unwrap_or_else(|p| p.into_inner());
        let at = (catalog.entries.iter())
            .position(|e| Arc::ptr_eq(e, old))
            .ok_or_else(|| PluginError::Unavailable("reloaded meanwhile: try again".into()))?;
        let invalid = |e: String| Err(PluginError::Invalid(e));
        match (&old.manifest, &new.manifest) {
            (Ok(_), Err(e)) => invalid(format!(
                "plugin.json no longer reads ({e}); the plugin stays as it was"
            )),
            (Err(_), Err(e)) => {
                let e = e.clone();
                // A copy that claimed no id (refused for one another copy held) claims none
                // still while another copy holds or claims it: it never answers for that id.
                let held = new.id().is_some_and(|id| {
                    (catalog.entries.iter().enumerate()).any(|(i, o)| i != at && o.id() == Some(id))
                });
                if old.claimed.is_none() && held {
                    new.claimed = None;
                }
                catalog.entries[at] = Arc::new(new);
                drop(catalog);
                self.publish_everywhere(&old.key());
                invalid(e)
            }
            (Ok(was), Ok(m)) if was.id != m.id => invalid(format!(
                "its id changed from {} to {}: restart Papote to read it under its new id",
                was.id, m.id
            )),
            (_, Ok(m)) => {
                // A saved folder's copy never takes an id an installed copy claims, refused or
                // not, as at start; one of a folder given at start shadows installed ones.
                let holds = |e: &Entry| match new.given {
                    true => matches!(&e.manifest, Ok(o) if o.id == m.id),
                    false => holds_id(e, &m.id),
                };
                let taken =
                    (catalog.entries.iter().enumerate()).find(|(i, e)| *i != at && holds(e));
                if let Some((_, other)) = taken {
                    if let PluginOrigin::Installed { .. } = other.origin {
                        return invalid(id_taken(m.id.as_str(), true, &other.dir));
                    }
                    return invalid(format!(
                        "id {:?} is already used by {}",
                        m.id.as_str(),
                        other.dir.display()
                    ));
                }
                let id = m.id.clone();
                catalog.entries[at] = Arc::new(new);
                Ok(id)
            }
        }
    }

    /// Puts the manifest of `id` now in the catalogue in force: in each workspace it is added
    /// to, its slot replaced (restarted when its process ran) and its settings read again under
    /// the new manifest; in every workspace, its view published again and the owners of view
    /// slots told (its contributions and its name may have changed). Where its grant is held
    /// back (the copy now is not the one it was given to), its process is stopped and nothing
    /// of it starts again.
    pub(crate) fn put_in_force(&self, id: &PluginId) {
        let workspaces: Vec<(WorkspaceSlug, Option<PluginGrant>)> = lock(&self.inner.added)
            .iter()
            .map(|(ws, list)| (ws.clone(), list.iter().find(|g| g.plugin == *id).cloned()))
            .collect();
        let grants: Vec<PluginGrant> = workspaces.iter().filter_map(|(_, g)| g.clone()).collect();
        self.precompile(&grants);
        let manifest = self
            .inner
            .entry(id.as_str())
            .and_then(|e| e.manifest.as_ref().ok().cloned());
        for (ws, grant) in workspaces {
            let restart = grant.is_some() && self.swap_slot(&ws, id);
            let in_force = grant.filter(|g| self.inner.held_back(g).is_none());
            if let (Some(_), Some(m)) = (&in_force, &manifest) {
                self.inner.reread_settings(&ws, m);
            }
            self.publish_view(&ws, id.as_str());
            self.inner.tell_every_slot_owner(&ws);
            if restart && let Ok(slot) = self.inner.slot(&ws, id.as_str()) {
                self.inner.start_in_background(slot);
            }
        }
    }

    /// Replaces the slot of `id` in `ws` by one made from the catalogue as it is now, carrying
    /// the open views over; `true` when the old one's process ran or was starting.
    fn swap_slot(&self, ws: &WorkspaceSlug, id: &PluginId) -> bool {
        let Some(old) = lock(&self.inner.slots).remove(&(ws.clone(), id.to_string())) else {
            return false;
        };
        let (client, views, ran) = {
            let mut st = lock(&old.state);
            st.generation += 1;
            st.removed = true;
            let ran = matches!(st.phase, PluginState::Starting | PluginState::Running);
            (st.client.take(), st.busy.views(), ran)
        };
        if let Some(client) = client {
            client.kill();
        }
        self.inner.withdraw_credential(&old);
        if views > 0
            && let Ok(new) = self.inner.slot(ws, id.as_str())
        {
            lock(&new.state).busy.add_views(views);
        }
        ran
    }

    /// Publishes the view of `key` in `ws` (`null` when it is no longer a key).
    fn publish_view(&self, ws: &WorkspaceSlug, key: &str) {
        let view = self.view_by_key(ws, key, &self.found_plugins());
        self.inner.sink.publish(
            &Topic::Plugins(ws.clone()),
            vec![PatchOp::set(paths::plugin(key), &view)],
        );
    }

    /// [`Host::publish_view`] in every workspace the host knows.
    pub(crate) fn publish_everywhere(&self, key: &str) {
        let workspaces: Vec<WorkspaceSlug> = lock(&self.inner.added).keys().cloned().collect();
        for ws in workspaces {
            self.publish_view(&ws, key);
        }
    }
}

#[cfg(test)]
#[path = "reload_tests.rs"]
mod tests;
