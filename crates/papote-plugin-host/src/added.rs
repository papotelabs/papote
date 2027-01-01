//! The plugins added to each workspace, as the host holds them, and the views of the
//! `workspace/<slug>/plugins` topic built from them.
//!
//! The store keeps the records; the core tells the host ([`PluginHost::set_added`]) after each
//! change and once at start. A plugin not added to a workspace has no slot there: it never
//! starts, offers no tools, takes no calls, and its view draws nothing. Removing one stops its
//! process in that workspace at once.
//!
//! [`PluginHost::set_added`]: papote_core::plugin::PluginHost::set_added

use crate::catalog::Entry;
use crate::host::{Host, lock};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::{Found, PluginGrant, required_by};
use papote_core::plugin::manifest::{BackendKind, Manifest};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::slot_view::slot_views;
use papote_core::plugin::unusable::{HostPlace, UnusableRoot};
use papote_core::plugin::view::{
    MenuPlace, PluginState, PluginView, PluginsSnapshot, StatusView, paths,
};
use papote_core::view::{PatchOp, Topic};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The error shown for a plugin added to a workspace whose folder is no longer found.
pub const NOT_FOUND_ANY_MORE: &str =
    "this plugin is added to the workspace but is no longer found in the plugin folders";

/// The ids of the plugins whose grant is in `old` or in `new` but not in both.
fn changed_plugins(old: &[PluginGrant], new: &[PluginGrant]) -> BTreeSet<String> {
    let only_in = |a: &[PluginGrant], b: &[PluginGrant]| {
        a.iter()
            .filter(|g| !b.contains(g))
            .map(|g| g.plugin.to_string())
            .collect::<Vec<_>>()
    };
    let mut changed: BTreeSet<String> = only_in(old, new).into_iter().collect();
    changed.extend(only_in(new, old));
    changed
}

impl Host {
    /// The grant of `plugin` in `ws` as the host holds it, read without waiting: `None` when it
    /// is not added there, or when the list is locked at this moment. For a caller that must
    /// never wait (the refusal desk, fed by the event sink, may run while this thread holds it).
    pub fn grant_now(&self, ws: &WorkspaceSlug, plugin: &str) -> Option<PluginGrant> {
        let added = match self.inner.added.try_lock() {
            Ok(added) => added,
            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return None,
        };
        self.inner.grant_in(&added, ws, plugin).cloned()
    }

    /// Every plugin found: the valid manifests and the refused folders with their fault.
    pub(crate) fn found_plugins(&self) -> Found {
        self.inner.catalog().found()
    }

    /// Replaces the plugins added to `ws`; stops and forgets the removed ones' processes there
    /// and publishes the view of each plugin whose grant changed, and of each plugin those
    /// require (its `requiredBy` changed with them).
    pub(crate) fn apply_added(&self, ws: &WorkspaceSlug, list: Vec<PluginGrant>) {
        let found = self.found_plugins();
        let (dropped, mut changed, members_changed, gone) = {
            let mut added = lock(&self.inner.added);
            let old = added.insert(ws.clone(), list.clone()).unwrap_or_default();
            let ids = |l: &[PluginGrant]| l.iter().map(|g| g.plugin.clone()).collect::<Vec<_>>();
            let members_changed = ids(&old) != ids(&list);
            let gone: Vec<_> = ids(&old)
                .into_iter()
                .filter(|p| !list.iter().any(|n| &n.plugin == p))
                .collect();
            let changed = changed_plugins(&old, &list);
            let mut slots = lock(&self.inner.slots);
            let dropped: Vec<_> = old
                .iter()
                .filter(|g| !list.iter().any(|n| n.plugin == g.plugin))
                .filter_map(|g| slots.remove(&(ws.clone(), g.plugin.to_string())))
                .collect();
            (dropped, changed, members_changed, gone)
        };
        // Its terminals end with it (Terminal plugin, What happens to a session), and its
        // runs (Runner plugin, Where the processes live).
        self.end_sessions_of(ws, &gone);
        self.forget_state_of(ws, &gone);
        let required: Vec<String> = changed
            .iter()
            .filter_map(|id| found.get(id))
            .flat_map(|m| m.requires.keys().cloned())
            .collect();
        changed.extend(required);
        self.precompile(&list);
        // A grant changed while its runner runs (an **Always allow**): it is told at once.
        for g in &list {
            if changed.contains(g.plugin.as_str()) {
                self.inner.push_live(ws, g.plugin.as_str());
            }
        }
        for slot in dropped {
            let client = {
                let mut st = lock(&slot.state);
                st.generation += 1;
                st.removed = true;
                st.client.take()
            };
            if let Some(client) = client {
                self.inner.stopping.add(ws, client.gone());
                client.kill();
            }
            // It and its programs lose the proxy with it.
            self.inner.withdraw_credential(&slot);
        }
        for key in &changed {
            let view = self.view_by_key(ws, key, &found);
            self.inner.sink.publish(
                &Topic::Plugins(ws.clone()),
                vec![PatchOp::set(paths::plugin(key), &view)],
            );
        }
        // A contributor added or removed changes the owners' `slot.list`.
        // Any plugin added, removed or reordered changes the `plugins` every owner reads.
        if members_changed {
            self.inner.tell_every_slot_owner(ws);
        } else {
            let changed: Vec<&str> = changed.iter().map(String::as_str).collect();
            self.inner.tell_slot_owners(ws, &changed);
        }
    }

    /// Ends the terminals and runs of the `gone` plugins in `ws`.
    fn end_sessions_of(&self, ws: &WorkspaceSlug, gone: &[PluginId]) {
        let Some(sandbox) = self.inner.sandbox.as_ref() else {
            return;
        };
        for plugin in gone {
            if let Some(terminals) = &sandbox.terminal.terminals {
                terminals.end_soon(ws, plugin);
            }
            if let Some(runs) = &sandbox.run.tables {
                runs.end_soon(ws, plugin);
            }
        }
    }

    /// Forgets what the host kept of the `gone` plugins in `ws`: what **Allow once** lent them,
    /// their settings as last read and those kept on this computer. Added again, a plugin
    /// starts with no loan, and its settings are read anew.
    fn forget_state_of(&self, ws: &WorkspaceSlug, gone: &[PluginId]) {
        if gone.is_empty() {
            return;
        }
        let keys: Vec<(WorkspaceSlug, String)> =
            gone.iter().map(|p| (ws.clone(), p.to_string())).collect();
        let mut lent = lock(&self.inner.lent);
        for key in &keys {
            lent.remove(key);
        }
        drop(lent);
        let mut settings = lock(&self.inner.settings);
        for key in &keys {
            settings.remove(key);
        }
        drop(settings);
        // As the store drops their rows: added again, they start without a chosen folder.
        if let Some(local) = lock(&self.inner.local_settings).get_mut(ws) {
            local.retain(|l| !gone.iter().any(|p| p.as_str() == l.plugin));
        }
    }

    /// The view of `key` in `ws`: of the plugin found, of an added plugin no longer found, or
    /// `None` when the key is in neither (it leaves the snapshot).
    pub(crate) fn view_by_key(
        &self,
        ws: &WorkspaceSlug,
        key: &str,
        found: &Found,
    ) -> Option<PluginView> {
        if let Some(entry) = self.inner.entry(key) {
            return Some(self.view_of(ws, &entry, found, &self.place_in(Some(ws))));
        }
        let added = lock(&self.inner.added);
        let list = added.get(ws).map(Vec::as_slice).unwrap_or_default();
        self.inner
            .stored_grant_in(&added, ws, key)
            .map(|g| missing_view(g, found, list))
    }

    /// The topic's snapshot: every plugin found, then the added ones no longer found.
    pub(crate) fn snapshot_of(&self, ws: &WorkspaceSlug) -> PluginsSnapshot {
        let found = self.found_plugins();
        let place = self.place_in(Some(ws));
        let mut out = PluginsSnapshot::default();
        for entry in &self.inner.catalog().entries {
            let view = self.view_of(ws, entry, &found, &place);
            out.plugins.insert(view.id.clone(), Some(view));
        }
        let added = lock(&self.inner.added).get(ws).cloned().unwrap_or_default();
        for grant in &added {
            out.plugins
                .entry(grant.plugin.to_string())
                .or_insert_with(|| Some(missing_view(grant, &found, &added)));
        }
        out
    }

    /// One plugin found, in `ws`. Not added: its state as if idle and no contributions.
    /// `found` is [`Host::found_plugins`], for `requiredBy`; `place` is [`Host::place_in`] for
    /// `ws`, for `unusableHere`.
    pub(crate) fn view_of(
        &self,
        ws: &WorkspaceSlug,
        entry: &Entry,
        found: &Found,
        place: &HostPlace,
    ) -> PluginView {
        let m = match &entry.manifest {
            Ok(m) => m,
            Err(e) => {
                return PluginView {
                    error: Some(e.clone()),
                    origin: entry.origin.clone(),
                    ..empty_view(entry.key(), entry.folder.clone(), PluginState::Failed)
                };
            }
        };
        let (stored, held_back, required_by) = {
            let added = lock(&self.inner.added);
            let list = added.get(ws).map(Vec::as_slice).unwrap_or_default();
            let stored = self
                .inner
                .stored_grant_in(&added, ws, m.id.as_str())
                .cloned();
            let held_back = stored.as_ref().and_then(|g| self.inner.held_back(g));
            (stored, held_back, required_by(found, list, m.id.as_str()))
        };
        // Held back (given to another copy): listed as added and failed, with why, and none of
        // its contributions, so it can only be removed.
        let grant = stored.clone().filter(|_| held_back.is_none());
        let idle = if m.backend.is_some() {
            PluginState::Idle
        } else {
            PluginState::NoBackend
        };
        let mut view = PluginView {
            version: m.version.clone(),
            description: m.description.clone(),
            category: m.category.clone(),
            logo: m.logo.clone(),
            icon: m.icon.clone(),
            mark: m.mark.clone(),
            publisher: m.store.publisher.clone(),
            keywords: m.store.keywords.clone(),
            origin: entry.origin.clone(),
            warnings: m.warnings.clone(),
            required_by,
            unusable_here: unusable_here(m, stored.as_ref(), place),
            keep_alive: m.backend.as_ref().is_some_and(|b| b.keep_alive),
            experimental: m.experimental,
            ..empty_view(m.id.to_string(), m.name.clone(), idle)
        };
        if let Some(why) = held_back {
            view.state = PluginState::Failed;
            view.error = Some(why);
            view.added = stored;
            return view;
        }
        let Some(granted) = &grant else {
            return view;
        };
        let mut status: Vec<StatusView> = m
            .contribute
            .status
            .iter()
            .map(StatusView::from_entry)
            .collect();
        if let Some(slot) = self.inner.existing(ws, m.id.as_str()) {
            let st = lock(&slot.state);
            for (view, value) in status.iter_mut().zip(&st.values) {
                view.value = value.clone();
            }
            view.state = st.phase;
            view.error = st.error.clone();
        }
        // A backend the grant does not allow (gained since it was added, or of another kind)
        // never starts: said at once rather than at the first start.
        if let Some(backend) = &m.backend
            && let Err(e) = granted.allows(backend.kind())
        {
            view.state = PluginState::Failed;
            view.error = Some(e.to_string());
        }
        view.host = granted.permissions.host.clone();
        // The interface changes only for a grant that records a power plugin: an edited
        // `plugin.json` cannot gain them without the plugin being added again.
        if granted.power {
            view.ui = m.ui.clone();
        }
        view.frames = m.frames.clone();
        view.added = grant.clone();
        view.tabs = m.contribute.tabs.clone();
        view.status = status;
        view.cards = m.contribute.cards.clone();
        view.panes = m.contribute.panes.clone();
        view.commands = m.contribute.commands.clone();
        view.menus = m.contribute.menus.clone();
        view.menu_places = MenuPlace::offered_by(m);
        view.viewers = m.contribute.viewers.clone();
        view.search = m.contribute.search.clone();
        view.links = m.contribute.links.clone();
        view.fences = m.contribute.fences.clone();
        view.working_folder = m.contribute.working_folder.clone();
        view.slot_views = slot_views(m, found);
        let folder = lock(&self.inner.folders).get(ws).cloned();
        view.workspace_has = self.workspace_facts(m, folder.as_deref());
        view.settings = Some(self.inner.settings_of(ws, m).settings);
        view
    }
}

fn empty_view(id: String, name: String, state: PluginState) -> PluginView {
    PluginView {
        id,
        name,
        version: String::new(),
        description: String::new(),
        category: None,
        logo: None,
        icon: None,
        mark: None,
        publisher: None,
        keywords: Vec::new(),
        origin: Default::default(),
        warnings: Vec::new(),
        added: None,
        host: Vec::new(),
        unusable_here: Vec::new(),
        required_by: Vec::new(),
        state,
        keep_alive: false,
        experimental: false,
        error: None,
        tabs: Vec::new(),
        status: Vec::new(),
        cards: Vec::new(),
        panes: Vec::new(),
        commands: Vec::new(),
        menus: Vec::new(),
        menu_places: Vec::new(),
        viewers: Vec::new(),
        search: Vec::new(),
        links: Vec::new(),
        fences: Vec::new(),
        working_folder: Vec::new(),
        slot_views: Vec::new(),
        workspace_has: BTreeMap::new(),
        settings: None,
        ui: None,
        frames: BTreeMap::new(),
    }
}

/// Whether any `when` of `m`'s contributions names a `workspaceHas` path.
pub(crate) fn names_workspace_paths(m: &Manifest) -> bool {
    m.contribute
        .whens()
        .any(|w| !w.workspace_paths().is_empty())
}

/// A plugin added to the workspace (whose added plugins are `added`) whose folder is no longer
/// found: failed, so the person sees it and can remove it. No `unusableHere`: with no manifest
/// its backend kind is unknown, and the error already says why it does not start.
fn missing_view(grant: &PluginGrant, found: &Found, added: &[PluginGrant]) -> PluginView {
    PluginView {
        version: grant.version.clone(),
        error: Some(NOT_FOUND_ANY_MORE.into()),
        added: Some(grant.clone()),
        host: grant.permissions.host.clone(),
        required_by: required_by(found, added, grant.plugin.as_str()),
        ..empty_view(
            grant.plugin.to_string(),
            grant.plugin.to_string(),
            PluginState::Failed,
        )
    }
}

/// The backend kind `m` is judged on for `unusableHere`: none when its manifest has no backend
/// (nothing starts), else the kind its `grant` recorded when added, which is the only kind a
/// start allows ([`PluginGrant::allows`]), else the manifest's.
pub(crate) fn judged_kind(m: &Manifest, grant: Option<&PluginGrant>) -> Option<BackendKind> {
    let now = m.backend.as_ref()?.kind();
    Some(grant.map_or(now, |g| g.backend))
}

/// The roots `m` could not start with here: judged on [`judged_kind`] and, when added, on its
/// grant's permissions (never the manifest's, which may have grown since).
fn unusable_here(
    m: &Manifest,
    grant: Option<&PluginGrant>,
    place: &HostPlace,
) -> Vec<UnusableRoot> {
    let permissions = grant.map_or(&m.permissions, |g| &g.permissions);
    place.unusable_for_kind(judged_kind(m, grant), permissions)
}

/// Whether `p`, relative to `folder`, exists there; a trailing `/` asks for a folder. Blocking.
pub(crate) fn path_exists(folder: &Path, p: &str) -> bool {
    let full = folder.join(p.trim_end_matches('/'));
    if p.ends_with('/') {
        full.is_dir()
    } else {
        full.exists()
    }
}

#[cfg(test)]
#[path = "added_tests.rs"]
mod tests;
