//! The installed plugins on disk (wiki: Updates and distribution › Installed plugins):
//!
//! ```text
//! <app data>/plugins/
//!   installed.json      the record (papote_core::plugin::install::InstalledIndex)
//!   <id>/<version>/     a version, unpacked, its files read-only
//!   .staging/ .trash/   an install under way; swept when found at a load
//! ```
//!
//! `<app data>` is the server's `--data-dir`, which the desktop app already points at its
//! `dev` subfolder in a debug build. The record is written whole to `installed.json.tmp`, then
//! renamed over `installed.json`, so a reader never sees half of it.
//!
//! **Reading** ([`InstalledStore::load`]) never fails: a record that is missing while version
//! folders exist, does not parse, or breaks its invariants is set aside as
//! `installed.json.bad` and rebuilt from the folders (origin `recovered`, the highest version
//! active, the next kept for Undo). Then what no record names is swept: leftovers of an install
//! cut short, versions pruned while a file was held.
//!
//! **Changes** (install, Undo, removal: [`apply`]) take the store's lock, one at a time, and
//! put the files in place before the record names them: a failure on the way puts back what
//! was there, so no version is ever half installed.

mod apply;
mod package;
mod tree;
mod unzip;

pub use apply::{Applied, Candidate, InstallError};
pub use package::{
    Download, INCOMING_FOLDER, Incoming, Limits, MAX_PACKAGE_BYTES, MAX_PACKAGE_ENTRIES, Package,
};
pub(crate) use tree::set_writable;

use papote_core::plugin::install::{
    InstallOrigin, InstalledIndex, InstalledPlugin, InstalledVersion,
};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::semver::Version;
use papote_core::time::Timestamp;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::UNIX_EPOCH;

/// The folder of the installed plugins, under the app data folder.
pub const INSTALLED_FOLDER: &str = "plugins";
/// The record, in [`INSTALLED_FOLDER`].
pub const INDEX_FILE: &str = "installed.json";
const INDEX_TMP: &str = "installed.json.tmp";
const INDEX_BAD: &str = "installed.json.bad";
const STAGING: &str = ".staging";
const TRASH: &str = ".trash";

/// Whether `name` is one folder name: not empty, not `.` or `..`, no separator (`/`, `\`), no
/// drive or stream marker (`:`), no control character.
fn is_plain_segment(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
}

/// The installed plugins of one app data folder. Share one per folder (an `Arc`): its lock is
/// what keeps two changes from interleaving.
#[derive(Debug)]
pub struct InstalledStore {
    root: PathBuf,
    change: Mutex<()>,
}

/// The record as read, and what reading it had to repair or could not clean.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Loaded {
    /// What is installed.
    pub index: InstalledIndex,
    /// One line each: a record rebuilt, a leftover that could not be removed.
    pub warnings: Vec<String>,
}

impl InstalledStore {
    /// The store under `app_data` (`<app_data>/plugins`). Touches nothing.
    pub fn new(app_data: &Path) -> Self {
        Self {
            root: app_data.join(INSTALLED_FOLDER),
            change: Mutex::new(()),
        }
    }

    /// `<app data>/plugins`.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The folder of one version. Refused when `version` is not one plain path segment: the
    /// folder is moved into, set aside and deleted, so a version read from a manifest or from
    /// `installed.json` must never reach outside `<id>/`, whatever the semver reader let by.
    pub fn version_dir(&self, id: &str, version: &str) -> Result<PathBuf, InstallError> {
        if !is_plain_segment(version) {
            return Err(InstallError::Package(format!(
                "version {version:?} cannot name a folder"
            )));
        }
        Ok(self.root.join(id).join(version))
    }

    /// Reads the record, rebuilding it when it cannot be read, then sweeps what it does not
    /// name. Blocking.
    pub fn load(&self) -> Loaded {
        let _hold = self.hold();
        let mut loaded = self.read_or_recover();
        self.sweep(&loaded.index, &mut loaded.warnings);
        loaded
    }

    /// The record of `id` as `installed.json` holds it now (repaired if it must be); `None`
    /// when it is not installed. Sweeps nothing. Blocking.
    pub fn record(&self, id: &str) -> Option<InstalledPlugin> {
        let _hold = self.hold();
        self.read_or_recover().index.get(id).cloned()
    }

    fn hold(&self) -> MutexGuard<'_, ()> {
        self.change.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The record; rebuilt from the folders when it is missing beside them or unreadable.
    /// The caller holds the lock.
    fn read_or_recover(&self) -> Loaded {
        let path = self.root.join(INDEX_FILE);
        let fault = match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<InstalledIndex>(&text) {
                Ok(index) => match index.check() {
                    Ok(()) => {
                        return Loaded {
                            index,
                            warnings: Vec::new(),
                        };
                    }
                    Err(e) => e,
                },
                Err(e) => e.to_string(),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if self.plugin_folders().is_empty() {
                    return Loaded::default();
                }
                "it is missing".to_owned()
            }
            Err(e) => e.to_string(),
        };
        let mut warnings = Vec::new();
        if path.exists() {
            if let Err(e) = std::fs::rename(&path, self.root.join(INDEX_BAD)) {
                warnings.push(format!("cannot set aside {}: {e}", path.display()));
            }
        }
        let index = self.rebuild();
        warnings.insert(
            0,
            format!(
                "{} could not be read ({fault}): rebuilt from the {} plugin folder(s) found, \
                 their origin unknown; the unreadable file is kept as {INDEX_BAD}",
                path.display(),
                index.plugins.len()
            ),
        );
        if let Err(e) = self.write_index(&index) {
            warnings.push(format!("cannot write the rebuilt record: {e}"));
        }
        Loaded { index, warnings }
    }

    /// The `<id>` folders whose name is a plugin id.
    fn plugin_folders(&self) -> Vec<(PluginId, PathBuf)> {
        let Ok(list) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut out: Vec<(PluginId, PathBuf)> = list
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| {
                let id = PluginId::parse(e.file_name().to_str()?).ok()?;
                Some((id, e.path()))
            })
            .collect();
        out.sort();
        out
    }

    /// A record of every `<id>/<version>/` holding a `plugin.json`: the highest version
    /// active, the next kept for Undo, the rest left out (swept next).
    fn rebuild(&self) -> InstalledIndex {
        let mut index = InstalledIndex::default();
        for (id, dir) in self.plugin_folders() {
            let Ok(list) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut versions: Vec<(Version, String, PathBuf)> = list
                .flatten()
                .filter(|e| e.path().join("plugin.json").is_file())
                .filter_map(|e| {
                    let name = e.file_name().to_str()?.to_owned();
                    Some((Version::parse(&name)?, name, e.path()))
                })
                .collect();
            versions.sort_by(|a, b| b.0.cmp(&a.0));
            let mut kept = versions.into_iter().take(2);
            let Some((_, active, active_dir)) = kept.next() else {
                continue;
            };
            let mut plugin = InstalledPlugin {
                active: active.clone(),
                previous: None,
                versions: [(active, recovered(&active_dir))].into(),
            };
            if let Some((_, previous, previous_dir)) = kept.next() {
                plugin
                    .versions
                    .insert(previous.clone(), recovered(&previous_dir));
                plugin.previous = Some(previous);
            }
            index.plugins.insert(id, plugin);
        }
        index
    }

    /// Writes the record whole beside it, then renames it over. The caller holds the lock.
    fn write_index(&self, index: &InstalledIndex) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        let text = serde_json::to_vec_pretty(index).map_err(std::io::Error::other)?;
        let tmp = self.root.join(INDEX_TMP);
        {
            use std::io::Write as _;
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(&text)?;
            file.sync_all()?;
        }
        std::fs::rename(&tmp, self.root.join(INDEX_FILE))
    }

    /// Removes what `index` does not name: the staging and trash folders, a temporary record,
    /// `<id>` folders not installed and versions not kept. A failure is a warning: the next
    /// load tries again. The caller holds the lock.
    fn sweep(&self, index: &InstalledIndex, warnings: &mut Vec<String>) {
        let Ok(list) = std::fs::read_dir(&self.root) else {
            return;
        };
        let mut gone = Vec::new();
        for item in list.flatten() {
            let path = item.path();
            let name = item.file_name().to_string_lossy().into_owned();
            let is_dir = item.file_type().is_ok_and(|t| t.is_dir());
            if name == INDEX_TMP || name == STAGING || name == TRASH {
                gone.push(path);
            } else if is_dir {
                match index.get(&name) {
                    None => gone.push(path),
                    Some(plugin) => gone.extend(unkept_versions(&path, plugin)),
                }
            }
        }
        for path in gone {
            if let Err(e) = remove_any(&path) {
                warnings.push(format!(
                    "cannot remove {}: {e}; the next start tries again",
                    path.display()
                ));
            }
        }
    }
}

/// The version folders under `dir` that `plugin` does not keep.
fn unkept_versions(dir: &Path, plugin: &InstalledPlugin) -> Vec<PathBuf> {
    let Ok(list) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    list.flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            !plugin.versions.contains_key(&name)
        })
        .map(|e| e.path())
        .collect()
}

/// Removes a file or a folder tree.
fn remove_any(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        tree::remove_tree(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// The record of a version found by a rebuild: origin unknown, its tree's checksum, the
/// folder's date.
fn recovered(dir: &Path) -> InstalledVersion {
    let at = std::fs::metadata(dir)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    InstalledVersion {
        origin: InstallOrigin::Recovered,
        checksum: tree::tree_sha256(dir).unwrap_or_default(),
        installed_at: Timestamp(at),
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_apply;
#[cfg(test)]
mod tests_named;
#[cfg(test)]
mod tests_package;
