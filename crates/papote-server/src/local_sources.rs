//! Local folder sources (wiki: Updates and distribution › Local folders, build step 14): a
//! folder on disk that holds one plugin (its own `plugin.json`) or several
//! (`<folder>/<plugin>/plugin.json`), read **in place**, unsigned, never a badge.
//!
//! - **At start** the enabled saved ones join the command line's folders as the local plugin
//!   folders ([`saved_folders`]); a local plugin shadows an installed one of its id.
//! - **Added, turned on, turned off or removed**, their plugins come into the catalogue or leave
//!   it at once, put in force as a Reload does ([`App::sync_local_folder`]); an installed plugin
//!   one of them hid is put back.
//! - **`plugin.sourceReload { id }`** (the row's **Reload**): the folder read again, what is new
//!   added, what was there reloaded; answers what each manifest asks for beyond the grants
//!   (`plugin.grantNew` confirms it). A folder that is off is refused `source-off`.
//! - **The rows:** a saved one is `ok` with the count of plugin folders it holds, or
//!   `unreachable` when the folder is gone; the command line's folders are listed too, `derived`
//!   (not movable, removable or turned off), as "Local folder · added by the command line".
//!
//! Nothing here touches the network: all of it works while `remoteMarketplace` is off
//! ([`crate::source_gate`]).

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use crate::sources_methods::blocking;
use papote_core::plugin::install_package::InstalledNow;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::reload::{PluginReload, PluginReloaded};
use papote_core::plugin::sources::{SavedSource, SourceChannel, SourceId, SourceKind, SourcesFile};
use papote_core::plugin::sources_edit::SourceRefusal;
use papote_core::plugin::sources_view::{SourceState, SourceView};
use papote_core::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use ts_rs::TS;

/// The methods of this module, for the `plugin.*` dispatch.
pub(crate) const METHODS: [&str; 1] = ["plugin.sourceReload"];

/// The row of a folder gone from the disk.
const GONE: &str = "This folder is not there.";

/// `plugin.sourceReload` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct PluginSourceReloadParams {
    /// A saved local folder source (or a command line folder's derived id).
    pub id: String,
}

/// `plugin.sourceReload` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginSourceReloadResult {
    /// Each plugin of the folder read again or new, with what its manifest asks for beyond the
    /// grant of each workspace it is added to.
    pub plugins: Vec<PluginReload>,
    /// Plugin folders refused, each with why (a manifest that does not read, an id taken).
    pub refused: Vec<String>,
}

/// The row of a folder written as a network path, never read.
const NETWORK: &str = "A network (UNC) path is not read.";

/// Whether the local folder `address` must never be read: a network path (`\\host\share`),
/// which Windows would answer by sending the person's NTLM credentials to `host`. `sourceAdd`
/// refuses one, but a source saved before that check, or written into `sources.json` by hand,
/// still holds it, so every reader of a saved address asks this first.
fn is_network(address: &str) -> bool {
    papote_core::plugin::granted_roots::is_network_path(address)
}

/// The enabled saved local folders, in priority order: read at start with the command line's.
/// One written as a network path is left out, with a log line (wiki: Threat model).
pub fn saved_folders(file: &SourcesFile) -> Vec<PathBuf> {
    file.sources
        .iter()
        .filter(|s| s.enabled && s.kind == SourceKind::LocalFolder)
        .filter_map(|s| s.address.as_deref())
        .filter(|address| {
            let network = is_network(address);
            if network {
                eprintln!(
                    "papote-server: local folder {address}: a network (UNC) path is not read"
                );
            }
            !network
        })
        .map(PathBuf::from)
        .collect()
}

/// When each local folder's plugins were last read (at start, by a Reload, or when its source
/// was added or turned on): a row's `lastChecked`. In memory only, by folder: the command line's
/// rows are not saved, and their ids shift as saved sources are added, the folder does not.
#[derive(Debug, Default)]
pub struct FolderReads(Mutex<HashMap<PathBuf, Timestamp>>);

impl FolderReads {
    /// Records that `dir` was read at `at`.
    pub fn read(&self, dir: &Path, at: Timestamp) {
        self.lock().insert(dir.to_path_buf(), at);
    }

    /// When `dir` was last read, if it was since the server started.
    pub fn last(&self, dir: &Path) -> Option<Timestamp> {
        self.lock().get(dir).copied()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<PathBuf, Timestamp>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// How many plugin folders `dir` holds: one when it has a `plugin.json` itself, else its
/// subfolders that have one; `None` when it is not a folder. Blocking.
pub(crate) fn count_plugins(dir: &Path) -> Option<u32> {
    if dir.join("plugin.json").is_file() {
        return Some(1);
    }
    let list = std::fs::read_dir(dir).ok()?;
    let n = list
        .flatten()
        .filter(|e| e.path().join("plugin.json").is_file())
        .count();
    Some(u32::try_from(n).unwrap_or(u32::MAX))
}

/// A local folder's row with its state from the disk (it is never checked as a repository):
/// `ok` with the count of its plugins, or `unreachable` when the folder is gone, and
/// `lastChecked` when its plugins were last read (`reads`). An off row stays off. A network
/// path is `unreachable` without touching it. Blocking.
pub(crate) fn local_state(mut view: SourceView, reads: &FolderReads) -> SourceView {
    if view.kind != SourceKind::LocalFolder || !view.enabled {
        return view;
    }
    if view.address.as_deref().is_some_and(is_network) {
        view.state = SourceState::Unreachable;
        view.plugin_count = None;
        view.message = Some(NETWORK.to_owned());
        return view;
    }
    if let Some(at) = view
        .address
        .as_deref()
        .and_then(|a| reads.last(Path::new(a)))
    {
        view.last_checked = Some(at);
    }
    let count = view
        .address
        .as_deref()
        .and_then(|a| count_plugins(Path::new(a)));
    match count {
        Some(n) => {
            view.state = SourceState::Ok;
            view.plugin_count = Some(n);
            view.message = None;
        }
        None => {
            view.state = SourceState::Unreachable;
            view.plugin_count = None;
            view.message = Some(GONE.to_owned());
        }
    }
    view
}

/// The command line's folders (`--plugins-dir`, a debug build's `plugins/`) as rows, `derived`:
/// ids `command-line`, `command-line-2`, …, avoiding the saved ones'. Blocking.
pub(crate) fn derived_rows(
    dirs: &[PathBuf],
    file: &SourcesFile,
    reads: &FolderReads,
) -> Vec<SourceView> {
    let mut rows = Vec::new();
    for (i, dir) in dirs.iter().enumerate() {
        let mut n = i + 1;
        let id = loop {
            let name = match n {
                1 => "command-line".to_owned(),
                n => format!("command-line-{n}"),
            };
            if file.get(&name).is_none() {
                break name;
            }
            n += 1;
        };
        let Ok(id) = SourceId::parse(&id) else {
            continue;
        };
        let name = dir
            .file_name()
            .map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().into());
        let row = SourceView {
            id,
            kind: SourceKind::LocalFolder,
            name,
            address: Some(dir.display().to_string()),
            channel: SourceChannel::Stable,
            enabled: true,
            built_in: false,
            derived: true,
            badge: None,
            root_fingerprint: None,
            state: SourceState::Checking,
            since: None,
            last_checked: None,
            plugin_count: None,
            message: None,
        };
        rows.push(local_state(row, reads));
    }
    rows
}

impl App {
    /// The methods of [`METHODS`].
    pub(crate) async fn call_local_sources_method(
        &self,
        method: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        self.require_source_gate(method, &params).await?;
        match method {
            "plugin.sourceReload" => self.source_reload(params).await,
            other => Err(RpcError::new(
                codes::METHOD_NOT_FOUND,
                format!("unknown method {other}"),
            )),
        }
    }

    async fn source_reload(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginSourceReloadParams = parse_params(params)?;
        let (sync, plugins) = self.reload_folder_source(&p.id).await?;
        to_json(&PluginSourceReloadResult {
            plugins,
            refused: sync.refused,
        })
    }

    /// The local folder source `id` (saved, or a command line folder's derived id) read again:
    /// what is new added, what was there reloaded, put in force and told to every window.
    /// Refused: a source that is not a local folder (`-32602`), an unknown one or one that is
    /// off (`unknown-source`: its plugins are not loaded, so there is nothing to read again).
    pub(crate) async fn reload_folder_source(
        &self,
        id: &str,
    ) -> Result<
        (
            papote_core::plugin::local_folder::FolderSync,
            Vec<PluginReload>,
        ),
        RpcError,
    > {
        let sources = self.plugin_sources()?;
        let store = sources.store.clone();
        let ((), read) = blocking(move || Ok(((), store.read()))).await?;
        let folder = match read.file.get(id) {
            Some(s) if s.kind != SourceKind::LocalFolder => {
                return Err(RpcError::new(
                    codes::INVALID_PARAMS,
                    format!("source {id} is not a local folder: Check now reads it"),
                ));
            }
            // Off: its plugins are not loaded, so there is nothing to read again.
            Some(s) if !s.enabled => None,
            Some(s) => s.address.clone().map(PathBuf::from),
            None => derived_rows(&sources.command_line, &read.file, &sources.folder_reads)
                .into_iter()
                .find(|r| r.id.as_str() == id)
                .and_then(|r| r.address.map(PathBuf::from)),
        };
        let folder = folder.ok_or_else(|| SourceRefusal::UnknownSource { id: id.to_owned() })?;
        let read = self.apply_folder(&folder, true).await?;
        // Its row now says when it was read (`apply_folder` recorded it).
        self.hub.plugin_sources_changed();
        Ok(read)
    }

    /// The saved local folder source `id` as it is now, if it is one. A read that fails is
    /// logged, so the sync it skips is not silent.
    pub(crate) async fn local_folder_of(
        &self,
        sources: &crate::sources_methods::PluginSources,
        id: &str,
    ) -> Option<SavedSource> {
        let store = sources.store.clone();
        let read = match tokio::task::spawn_blocking(move || store.read()).await {
            Ok(read) => read,
            Err(e) => {
                eprintln!("papote-server: the plugin sources could not be read for {id}: {e}");
                return None;
            }
        };
        read.file
            .get(id)
            .filter(|s| s.kind == SourceKind::LocalFolder)
            .cloned()
    }

    /// Puts the plugins of the local folder source `source` in the catalogue (`present`) or takes
    /// them out, after it was added, turned on or off, or removed. A folder that is not a local
    /// one, or has no address, changes nothing. Nothing is refused: a folder that is gone or
    /// whose plugins do not read shows on the row and in the log.
    pub(crate) async fn sync_local_folder(&self, source: &SavedSource, present: bool) {
        let (SourceKind::LocalFolder, Some(address)) = (source.kind, source.address.as_deref())
        else {
            return;
        };
        match self.apply_folder(Path::new(address), present).await {
            Ok((sync, _)) => {
                for why in sync.refused {
                    eprintln!("papote-server: local folder {address}: {why}");
                }
            }
            Err(e) => eprintln!("papote-server: local folder {address}: {}", e.message),
        }
    }

    /// The catalogue change of one folder, put in force and told to every window. A network
    /// path is refused `bad-address` before anything touches it ([`is_network`]).
    pub(crate) async fn apply_folder(
        &self,
        folder: &Path,
        present: bool,
    ) -> Result<
        (
            papote_core::plugin::local_folder::FolderSync,
            Vec<PluginReload>,
        ),
        RpcError,
    > {
        if is_network(&folder.to_string_lossy()) {
            return Err(SourceRefusal::BadAddress {
                message: NETWORK.to_owned(),
            }
            .into());
        }
        let (sync, reloads) = self.plugins.local_folder_changed(folder, present).await?;
        if let (true, Some(sources)) = (present, self.sources.as_ref()) {
            sources.folder_reads.read(folder, self.installs.now());
        }
        for id in &sync.changed {
            self.hub
                .plugin_reloaded(&PluginReloaded { plugin: id.clone() });
        }
        for id in &sync.unshadow {
            self.put_back_installed(id).await?;
        }
        if !sync.changed.is_empty() {
            self.spawn_announce_updates();
        }
        Ok((sync, reloads))
    }

    /// The installed plugin `id`, which a local folder's plugin hid, back in the catalogue.
    async fn put_back_installed(&self, id: &PluginId) -> Result<(), RpcError> {
        let Some(installed) = self.installed.clone() else {
            return Ok(());
        };
        let plugin = id.to_string();
        let now = tokio::task::spawn_blocking(move || {
            let record = installed.store.record(&plugin)?;
            let dir = installed.store.version_dir(&plugin, &record.active).ok()?;
            Some(InstalledNow { dir, record })
        })
        .await
        .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?;
        let Some(now) = now else {
            return Ok(());
        };
        // The record did not change: only what the catalogue holds, so no `installedChanged`.
        if self
            .plugins
            .installed_changed(id, Some(now))
            .await?
            .is_some()
        {
            self.hub
                .plugin_reloaded(&PluginReloaded { plugin: id.clone() });
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "local_sources_tests.rs"]
mod tests;
