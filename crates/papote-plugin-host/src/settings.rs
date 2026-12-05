//! Plugin settings as the host holds them (wiki: Plugin manifest, Stored values): the file
//! `<workspace folder>/.papote/settings/<plugin id>.json`, read and resolved by the core's rules
//! ([`papote_core::plugin::settings`]), kept per workspace and plugin, and written atomically
//! (a temporary file in the same folder, then a rename) from the settings page.
//!
//! Whenever what a plugin gets changes, from the watcher ([`crate::settings_watch`]), a write, an
//! approval or a new folder, the running process gets `papote/settings.changed`
//! `{ changed, settings }` and the view is patched at `["plugins", id, "settings"]`. A process
//! asks for them with `settings.get` ([`Inner::settings_answer`]) and gets them in `initialize`.
//! While the folder is gone the values last read stay in use and the page is read-only.

use crate::host::{Inner, lock, running};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginError;
use papote_core::plugin::manifest::Manifest;
use papote_core::plugin::settings::edit::set_value;
use papote_core::plugin::settings::resolve::{changed, resolve};
use papote_core::plugin::settings::{
    MAX_FILE, PluginSettings, ReadOnlyReason, SETTINGS_CHANGED, SETTINGS_DIR, SettingApproval,
    SettingsError, SettingsPage, SettingsRefusal,
};
use papote_core::plugin::view::paths;
use papote_core::view::{PatchOp, Topic};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// What was seen of a settings file, to tell a change without reading it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Seen {
    /// The workspace has no folder.
    NoFolder,
    /// The workspace's folder is not there.
    FolderGone,
    /// No settings file.
    Absent,
    /// A file of this size and modification time.
    File(u64, Option<SystemTime>),
}

/// One plugin's settings in one workspace, as last read.
#[derive(Debug, Clone)]
pub(crate) struct Cached {
    pub seen: Seen,
    /// The file's text when it was read (kept to resolve again on a new approval).
    text: Option<String>,
    pub settings: PluginSettings,
}

/// The settings file of `plugin` under `folder`.
pub(crate) fn file_of(folder: &Path, plugin: &str) -> PathBuf {
    folder.join(SETTINGS_DIR).join(format!("{plugin}.json"))
}

/// Looks at the settings file of `plugin` in `folder` without reading it.
pub(crate) fn look(folder: Option<&Path>, plugin: &str) -> Seen {
    let Some(folder) = folder else {
        return Seen::NoFolder;
    };
    match std::fs::metadata(file_of(folder, plugin)) {
        Ok(m) => Seen::File(m.len(), m.modified().ok()),
        Err(_) if !folder.is_dir() => Seen::FolderGone,
        Err(_) => Seen::Absent,
    }
}

/// Reads the file seen as `seen`: its text, or why it is ignored whole.
fn read(folder: Option<&Path>, plugin: &str, seen: &Seen) -> Result<Option<String>, String> {
    match (seen, folder) {
        (Seen::File(len, _), _) if *len > MAX_FILE => {
            Err(format!("is over {} KiB", MAX_FILE / 1024))
        }
        (Seen::File(..), Some(folder)) => std::fs::read_to_string(file_of(folder, plugin))
            .map(Some)
            .map_err(|e| format!("cannot be read: {e}")),
        _ => Ok(None),
    }
}

impl Inner {
    /// The page of `m` in `ws`: from the cache, else read now (a small file, as the view's
    /// `workspaceHas` stats are).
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
        SettingsPage {
            plugin: m.id.to_string(),
            schema: m.settings.clone(),
            settings: cached.settings,
        }
    }

    /// Reads and resolves the settings of `m` in `ws`; `before` is what was held, kept while the
    /// folder is gone.
    fn read_settings(&self, ws: &WorkspaceSlug, m: &Manifest, before: Option<&Cached>) -> Cached {
        let folder = lock(&self.folders).get(ws).cloned();
        let plugin = m.id.as_str();
        let seen = look(folder.as_deref(), plugin);
        match &seen {
            Seen::NoFolder => Cached {
                settings: PluginSettings {
                    read_only: Some(ReadOnlyReason::NoFolder),
                    ..PluginSettings::defaults(plugin, &m.settings)
                },
                text: None,
                seen,
            },
            Seen::FolderGone => {
                let (text, held) = match before {
                    Some(b) => (b.text.clone(), b.settings.clone()),
                    None => (None, PluginSettings::defaults(plugin, &m.settings)),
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
                        let s = resolve(plugin, &m.settings, text.as_deref(), &approved);
                        (text, s)
                    }
                    Err(why) => {
                        let mut s = PluginSettings::defaults(plugin, &m.settings);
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

    fn is_added(&self, ws: &WorkspaceSlug, plugin: &str) -> bool {
        let added = lock(&self.added);
        self.grant_in(&added, ws, plugin).is_some()
    }

    /// The manifests of the plugins added to `ws` (those found).
    pub(crate) fn added_manifests(&self, ws: &WorkspaceSlug) -> Vec<Manifest> {
        let keys: Vec<String> = lock(&self.added)
            .get(ws)
            .into_iter()
            .flatten()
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
        for m in self.added_manifests(ws) {
            let key = (ws.clone(), m.id.to_string());
            let Some(before) = lock(&self.settings).get(&key).cloned() else {
                continue;
            };
            if matches!(before.seen, Seen::NoFolder | Seen::FolderGone) {
                continue;
            }
            let plugin = m.id.as_str();
            let mut now = before.clone();
            if before.settings.file_error.is_none() {
                let approved = self.approved(ws, plugin);
                now.settings = resolve(plugin, &m.settings, before.text.as_deref(), &approved);
            }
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
            write_file(folder.as_deref(), &m, &key, value)?;
            host.reread_settings(&ws2, &m);
            Ok::<_, SettingsError>(())
        })
        .await
        .map_err(|e| SettingsError::Io(e.to_string()))??;
        Ok(self.settings_of(ws, &manifest))
    }
}

/// Sets `key` in the file of `m` under `folder`: written through a temporary file and a rename,
/// or deleted when no override is left.
fn write_file(
    folder: Option<&Path>,
    m: &Manifest,
    key: &str,
    value: Option<Value>,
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
    let path = file_of(folder, plugin);
    let io = |e: std::io::Error| SettingsError::Io(format!("{}: {e}", path.display()));
    match set_value(&m.settings, text.as_deref(), key, value)? {
        None => match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(e)),
            _ => Ok(()),
        },
        Some(new) => {
            let dir = folder.join(SETTINGS_DIR);
            std::fs::create_dir_all(&dir).map_err(io)?;
            let temp = dir.join(format!(".{plugin}.json.tmp"));
            std::fs::write(&temp, new).map_err(io)?;
            std::fs::rename(&temp, &path).map_err(|e| {
                let _ = std::fs::remove_file(&temp);
                io(e)
            })
        }
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod settings_tests;
