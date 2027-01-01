//! Plugin settings as the host holds them (wiki: Plugin manifest, Stored values): the file
//! `<workspace folder>/.papote/settings/<plugin id>.json`, read and resolved by the core's rules
//! ([`papote_core::plugin::settings`]), kept per workspace and plugin, and written atomically
//! from the settings page. A cloned repository controls that file, so it is read and written
//! only as [`crate::settings_file`] allows: never through a link, never past its cap.
//!
//! Whenever what a plugin gets changes, from the watcher ([`crate::settings_watch`]), a write, an
//! approval or a new folder, the running process gets `papote/settings.changed`
//! `{ changed, settings }` and the view is patched at `["plugins", id, "settings"]`. A process
//! asks for them with `settings.get` ([`Inner::settings_answer`]) and gets them in `initialize`.
//! While the folder is gone the values last read stay in use and the page is read-only.

use crate::host::{Inner, lock, running};
use crate::settings_file::{self, Seen, look, read};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginError;
use papote_core::plugin::manifest::Manifest;
use papote_core::plugin::settings::edit::set_value;
use papote_core::plugin::settings::resolve::{changed, resolve_with};
use papote_core::plugin::settings::{
    LocalSetting, PluginSettings, ReadOnlyReason, SETTINGS_CHANGED, SettingApproval, SettingsError,
    SettingsPage, SettingsRefusal,
};
use papote_core::plugin::view::paths;
use papote_core::view::{PatchOp, Topic};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// One plugin's settings in one workspace, as last read.
#[derive(Debug, Clone)]
pub(crate) struct Cached {
    pub seen: Seen,
    /// The file's text when it was read (kept to resolve again on a new approval).
    text: Option<String>,
    pub settings: PluginSettings,
}

impl Inner {
    /// The page of `m` in `ws`: from the cache, else read now (a small, capped file, as the
    /// view's `workspaceHas` stats are). Blocking on a miss: an async path calls
    /// [`Inner::fill_settings`] first.
    pub(crate) fn settings_of(&self, ws: &WorkspaceSlug, m: &Manifest) -> SettingsPage {
        let key = (ws.clone(), m.id.to_string());
        let cached = lock(&self.settings).get(&key).cloned();
        let cached = match cached {
            Some(c) => c,
            None => {
                let c = self.read_settings(ws, m, None);
                lock(&self.settings).insert(key, c.clone());
                c
            }
        };
        SettingsPage::new(
            m.id.to_string(),
            m.settings.clone(),
            &m.settings_order,
            cached.settings,
        )
    }

    /// Reads, off the async threads, the settings of those of `manifests` not cached yet in `ws`,
    /// so that the [`Inner::settings_of`] calls that follow are served from the cache. The
    /// async paths (`slot.call`, `slot.list`, a start's `initialize`) call it first: a miss
    /// would otherwise stat and read the repository's file on a runtime thread.
    pub(crate) async fn fill_settings(
        self: &Arc<Self>,
        ws: &WorkspaceSlug,
        manifests: &[Manifest],
    ) {
        let missing: Vec<Manifest> = {
            let cache = lock(&self.settings);
            manifests
                .iter()
                .filter(|m| !cache.contains_key(&(ws.clone(), m.id.to_string())))
                .cloned()
                .collect()
        };
        if missing.is_empty() {
            return;
        }
        let (host, ws) = (self.clone(), ws.clone());
        // A failed task leaves the misses to `settings_of`, which reads them then.
        let _ = tokio::task::spawn_blocking(move || {
            for m in &missing {
                host.settings_of(&ws, m);
            }
        })
        .await;
    }

    /// Reads and resolves the settings of `m` in `ws`; `before` is what was held, kept while the
    /// folder is gone. The settings kept on this computer (absolute folders) apply in every
    /// case, the folder's absence included: they never come from it.
    fn read_settings(&self, ws: &WorkspaceSlug, m: &Manifest, before: Option<&Cached>) -> Cached {
        let folder = lock(&self.folders).get(ws).cloned();
        let plugin = m.id.as_str();
        let seen = look(folder.as_deref(), plugin);
        let local = self.local(ws, plugin);
        match &seen {
            Seen::NoFolder => Cached {
                settings: PluginSettings {
                    read_only: Some(ReadOnlyReason::NoFolder),
                    ..resolve_with(plugin, &m.settings, None, &BTreeMap::new(), &local)
                },
                text: None,
                seen,
            },
            Seen::FolderGone => {
                let (text, held) = match before {
                    Some(b) => (b.text.clone(), b.settings.clone()),
                    None => (
                        None,
                        resolve_with(plugin, &m.settings, None, &BTreeMap::new(), &local),
                    ),
                };
                Cached {
                    settings: PluginSettings {
                        read_only: Some(ReadOnlyReason::FolderGone),
                        ..held
                    },
                    text,
                    seen,
                }
            }
            _ => {
                let approved = self.approved(ws, plugin);
                let (text, settings) = match read(folder.as_deref(), plugin, &seen) {
                    Ok(text) => {
                        let s =
                            resolve_with(plugin, &m.settings, text.as_deref(), &approved, &local);
                        (text, s)
                    }
                    Err(why) => {
                        let mut s = resolve_with(plugin, &m.settings, None, &approved, &local);
                        s.file_error = Some(why);
                        (None, s)
                    }
                };
                Cached {
                    seen,
                    text,
                    settings,
                }
            }
        }
    }

    /// The hashes of the approved values of `plugin` in `ws`, by key.
    fn approved(&self, ws: &WorkspaceSlug, plugin: &str) -> BTreeMap<String, String> {
        lock(&self.approvals)
            .get(ws)
            .into_iter()
            .flatten()
            .filter(|a| a.plugin == plugin)
            .map(|a| (a.key.clone(), a.hash.clone()))
            .collect()
    }

    /// The values of `plugin` in `ws` kept on this computer, by key.
    fn local(&self, ws: &WorkspaceSlug, plugin: &str) -> BTreeMap<String, Value> {
        lock(&self.local_settings)
            .get(ws)
            .into_iter()
            .flatten()
            .filter(|l| l.plugin == plugin)
            .map(|l| (l.key.clone(), l.value.clone()))
            .collect()
    }

    /// Reads the settings of `m` in `ws` again and, when they changed, tells the running
    /// process and the topic.
    pub(crate) fn reread_settings(&self, ws: &WorkspaceSlug, m: &Manifest) {
        // One re-read at a time (the watcher, a write, a new folder): each compares with what
        // the one before it stored, so a change is told once.
        let _rereading = lock(&self.rereading);
        let key = (ws.clone(), m.id.to_string());
        let before = lock(&self.settings).get(&key).cloned();
        let now = self.read_settings(ws, m, before.as_ref());
        self.replace_settings(ws, m, before, now);
    }

    /// Stores `now` and tells what changed since `before`.
    fn replace_settings(
        &self,
        ws: &WorkspaceSlug,
        m: &Manifest,
        before: Option<Cached>,
        now: Cached,
    ) {
        let key = (ws.clone(), m.id.to_string());
        lock(&self.settings).insert(key, now.clone());
        let Some(before) = before else {
            return;
        };
        if before.settings == now.settings || !self.is_added(ws, m.id.as_str()) {
            return;
        }
        let diff = changed(&before.settings.values, &now.settings.values);
        if !diff.is_empty()
            && let Some(slot) = self.existing(ws, m.id.as_str())
            && let Some(client) = running(&slot)
        {
            client.notify(
                SETTINGS_CHANGED,
                json!({ "changed": diff, "settings": now.settings.values }),
            );
        }
        self.sink.publish(
            &Topic::Plugins(ws.clone()),
            vec![PatchOp::set(paths::settings(&m.id), &now.settings)],
        );
        // A contribution's `when.setting` may have turned: its slots' owners ask again.
        if !diff.is_empty() {
            self.tell_slot_owners(ws, &[m.id.as_str()]);
        }
    }

    /// Whether `plugin` is added to `ws` (its grant is recorded there).
    pub(crate) fn is_added(&self, ws: &WorkspaceSlug, plugin: &str) -> bool {
        let added = lock(&self.added);
        self.grant_in(&added, ws, plugin).is_some()
    }

    /// The manifests of the plugins added to `ws` (those found) whose grant is in force there:
    /// a held-back one has no settings hooks, slots or `when` of its own.
    pub(crate) fn added_manifests(&self, ws: &WorkspaceSlug) -> Vec<Manifest> {
        let keys: Vec<String> = (self.in_force_in(&lock(&self.added), ws).iter())
            .map(|g| g.plugin.to_string())
            .collect();
        keys.iter()
            .filter_map(|k| self.entry(k)?.manifest.as_ref().ok().cloned())
            .collect()
    }

    /// Reads every added plugin's settings in `ws` again: its folder changed.
    pub(crate) fn reread_workspace_settings(&self, ws: &WorkspaceSlug) {
        for m in self.added_manifests(ws) {
            self.reread_settings(ws, &m);
        }
    }

    /// Records the approvals of `ws` and resolves its cached settings again with them.
    pub(crate) fn apply_approvals(&self, ws: &WorkspaceSlug, list: Vec<SettingApproval>) {
        let _rereading = lock(&self.rereading);
        lock(&self.approvals).insert(ws.clone(), list);
        self.resolve_cached(ws);
    }

    /// Records the settings of `ws` kept on this computer and resolves its cached settings
    /// again with them.
    pub(crate) fn apply_local_settings(&self, ws: &WorkspaceSlug, list: Vec<LocalSetting>) {
        let _rereading = lock(&self.rereading);
        lock(&self.local_settings).insert(ws.clone(), list);
        self.resolve_cached(ws);
    }

    /// Resolves the cached settings of every plugin added to `ws` again from the text last
    /// read, with the approvals and local settings held now, and tells what changed. A file
    /// that was not read whole stays so (its error kept, none of its values); a page that was
    /// read-only stays read-only. The caller holds `rereading`.
    fn resolve_cached(&self, ws: &WorkspaceSlug) {
        for m in self.added_manifests(ws) {
            let key = (ws.clone(), m.id.to_string());
            let Some(before) = lock(&self.settings).get(&key).cloned() else {
                continue;
            };
            let plugin = m.id.as_str();
            let (approved, local) = (self.approved(ws, plugin), self.local(ws, plugin));
            let resolved = resolve_with(
                plugin,
                &m.settings,
                before.text.as_deref(),
                &approved,
                &local,
            );
            let mut now = before.clone();
            now.settings = PluginSettings {
                file_error: before.settings.file_error.clone(),
                read_only: before.settings.read_only,
                ..resolved
            };
            self.replace_settings(ws, &m, Some(before), now);
        }
    }

    /// What `settings.get` answers the process of `plugin` in `ws`: its values.
    pub(crate) fn settings_answer(&self, ws: &WorkspaceSlug, plugin: &str) -> Option<Value> {
        let m = self.entry(plugin)?.manifest.as_ref().ok()?.clone();
        let values = self.settings_of(ws, &m).settings.values;
        serde_json::to_value(values).ok()
    }

    /// The page of `plugin` in `ws`, for `plugin.settings`; a plugin not added is not found.
    pub(crate) fn settings_page(
        &self,
        ws: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<SettingsPage, PluginError> {
        let slot = self.slot(ws, plugin)?;
        Ok(self.settings_of(ws, &slot.manifest))
    }

    /// Writes `key` (`None`: its default) into the file of `plugin` in `ws`, then reads it back.
    pub(crate) async fn write_setting(
        self: &Arc<Self>,
        ws: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: Option<Value>,
    ) -> Result<SettingsPage, SettingsError> {
        let manifest = self.slot(ws, plugin)?.manifest.clone();
        let folder = lock(&self.folders).get(ws).cloned();
        let (key, m) = (key.to_owned(), manifest.clone());
        let host = self.clone();
        let ws2 = ws.clone();
        tokio::task::spawn_blocking(move || {
            // One write at a time: two saves never interleave their read and rename.
            let _writing = lock(&host.writing);
            // Read under the lock: an approval given meanwhile counts for this write.
            let approved = host.approved(&ws2, m.id.as_str());
            write_file(folder.as_deref(), &m, &key, value, &approved)?;
            host.reread_settings(&ws2, &m);
            Ok::<_, SettingsError>(())
        })
        .await
        .map_err(|e| SettingsError::Io(e.to_string()))??;
        Ok(self.settings_of(ws, &manifest))
    }
}

/// Sets `key` in the file of `m` under `folder`: written through a fresh temporary file and a
/// rename, or deleted when no override is left; never through a link ([`settings_file`]). The
/// file's text is read here, so a `sensitive` value waiting for approval in it (by `approved`)
/// is refused over as the file holds it now, a hand edit of a moment ago included.
fn write_file(
    folder: Option<&Path>,
    m: &Manifest,
    key: &str,
    value: Option<Value>,
    approved: &BTreeMap<String, String>,
) -> Result<(), SettingsError> {
    let plugin = m.id.as_str();
    let seen = look(folder, plugin);
    let folder = match (folder, &seen) {
        (None, _) | (_, Seen::NoFolder) => {
            return Err(SettingsError::refused(
                SettingsRefusal::NoFolder,
                "this workspace has no folder: its plugins' settings are their defaults",
            ));
        }
        (_, Seen::FolderGone) => {
            return Err(SettingsError::refused(
                SettingsRefusal::FolderGone,
                "the workspace's folder is gone: its settings cannot be saved",
            ));
        }
        (Some(f), _) => f,
    };
    let text = read(Some(folder), plugin, &seen).map_err(|why| {
        SettingsError::refused(
            SettingsRefusal::FileInvalid,
            format!("the settings file {why}: nothing was written"),
        )
    })?;
    let path = settings_file::file_of(folder, plugin);
    let io = |e: std::io::Error| SettingsError::Io(format!("{}: {e}", path.display()));
    match set_value(&m.settings, text.as_deref(), key, value, approved)? {
        None => settings_file::remove(folder, plugin).map_err(io),
        Some(new) => settings_file::write(folder, plugin, &new).map_err(io),
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod settings_tests;

#[cfg(test)]
#[path = "settings_link_tests.rs"]
mod settings_link_tests;

#[cfg(test)]
#[path = "settings_local_tests.rs"]
mod settings_local_tests;
