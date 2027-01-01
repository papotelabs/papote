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
//! `installed.json.bad` (`.bad.2`, … when one is there already) and rebuilt from the folders
//! (origin `recovered`, the highest version active, the next kept for Undo). Then what no record
//! names is swept: leftovers of an install cut short, versions pruned while a file was held.
//! A record that exists but cannot be read now (held by another program) is tried again for a
//! moment, then only rebuilt in memory: it is never written over, nor are the folders swept,
//! and a change refuses until it can be read. A rebuild is written only once the original is
//! safely set aside.
//!
//! **Changes** (install, Undo, removal: [`apply`]) take the store's lock, one at a time, and
//! put the files in place before the record names them: a failure on the way puts back what
//! was there, so no version is ever half installed.

mod apply;
mod package;
pub(crate) mod tree;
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
/// How many corrupt records are kept set aside before a new one is refused.
const MAX_BAD: u32 = 20;
/// How many times a record held by another program is tried, and the pause between tries.
const READ_TRIES: u32 = 5;
const READ_PAUSE: std::time::Duration = std::time::Duration::from_millis(60);
const STAGING: &str = ".staging";
const TRASH: &str = ".trash";

/// Numbers the staging, trash and candidate folders of this process.
static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A folder name no other change or candidate of this server, nor of another, uses: the
/// process id and a count.
fn unique() -> String {
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{}-{n}", std::process::id())
}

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

    /// The folder of one version. Refused when `id` is not a plugin id or `version` not one
    /// plain path segment: the folder is moved into, set aside and deleted, so an id or a
    /// version read from a manifest or from `installed.json` must never reach outside
    /// `<app data>/plugins/<id>/`, whatever the semver reader let by.
    pub fn version_dir(&self, id: &str, version: &str) -> Result<PathBuf, InstallError> {
        // The id is joined too: a plugin id is a plain lowercase name, never a path.
        let id = PluginId::parse(id)
            .map_err(|e| InstallError::Package(format!("{id:?} cannot name a folder: {e}")))?;
        if !is_plain_segment(version) {
            return Err(InstallError::Package(format!(
                "version {version:?} cannot name a folder"
            )));
        }
        Ok(self.root.join(id.as_str()).join(version))
    }

    /// Reads the record, rebuilding it when it is missing or corrupt, then sweeps what it does
    /// not name. Blocking.
    ///
    /// A record that exists but cannot be read now (held by another program, refused) is
    /// tried a few times; if it stays unreadable, the plugins are rebuilt from the folders **in
    /// memory only**: nothing is written and nothing swept, so the record is whole when it can
    /// be read again.
    pub fn load(&self) -> Loaded {
        let _hold = self.hold();
        let Read { mut loaded, safe } = self.read_or_recover();
        if safe {
            self.sweep(&loaded.index, &mut loaded.warnings);
        }
        loaded
    }

    /// The record of `id` as `installed.json` holds it now (repaired if it must be); `None`
    /// when it is not installed. Sweeps nothing. Blocking.
    pub fn record(&self, id: &str) -> Option<InstalledPlugin> {
        let _hold = self.hold();
        self.read_or_recover().loaded.index.get(id).cloned()
    }

    fn hold(&self) -> MutexGuard<'_, ()> {
        self.change.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The record a change starts from. Refused when the record on disk is not safe to write
    /// over (it cannot be read now, or it is corrupt and could not be set aside): the change
    /// would replace it with a rebuild that knows no origin. The caller holds the lock.
    fn read_for_change(&self) -> Result<InstalledIndex, InstallError> {
        let Read { loaded, safe } = self.read_or_recover();
        if safe {
            return Ok(loaded.index);
        }
        Err(InstallError::Disk(format!(
            "{INDEX_FILE} cannot be read or set aside now, so nothing was changed ({}); \
             try again once no other program holds it",
            loaded.warnings.join("; ")
        )))
    }

    /// The record; rebuilt from the folders when it is missing beside them or corrupt. A
    /// rebuild is written only once the original is set aside (or there was none); a record
    /// that cannot be read now is never rebuilt on disk. The caller holds the lock.
    fn read_or_recover(&self) -> Read {
        let path = self.root.join(INDEX_FILE);
        let fault = match retried(|| std::fs::read(&path)) {
            Ok(bytes) => match serde_json::from_slice::<InstalledIndex>(&bytes) {
                Ok(index) => match index.check() {
                    Ok(()) => return Read::safe(index, Vec::new()),
                    Err(e) => e,
                },
                Err(e) => e.to_string(),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if self.plugin_folders().is_empty() {
                    return Read::safe(InstalledIndex::default(), Vec::new());
                }
                "it is missing".to_owned()
            }
            Err(e) => {
                let index = self.rebuild();
                let warning = format!(
                    "{} cannot be read now ({e}): the {} plugin folder(s) found are used \
                     for this run, their origin unknown; the record is left as it is",
                    path.display(),
                    index.plugins.len()
                );
                return Read::held(index, vec![warning]);
            }
        };
        let index = self.rebuild();
        let rebuilt = format!(
            "{} could not be read ({fault}): rebuilt from the {} plugin folder(s) found, their \
             origin unknown",
            path.display(),
            index.plugins.len()
        );
        let mut warnings = vec![rebuilt];
        if path.exists() {
            match self.set_aside_index(&path) {
                Ok(name) => {
                    warnings[0].push_str(&format!("; the unreadable file is kept as {name}"))
                }
                Err(e) => {
                    warnings.push(format!(
                        "cannot set aside {}: {e}; it is left as it is and the rebuild is used \
                         for this run only",
                        path.display()
                    ));
                    return Read::held(index, warnings);
                }
            }
        }
        if let Err(e) = self.write_index(&index) {
            warnings.push(format!("cannot write the rebuilt record: {e}"));
        }
        Read::safe(index, warnings)
    }

    /// Renames the corrupt record to the first free name of `installed.json.bad`,
    /// `installed.json.bad.2`, …, so an earlier one is never replaced. Returns the name.
    fn set_aside_index(&self, path: &Path) -> std::io::Result<String> {
        let name = (1..=MAX_BAD)
            .map(|n| match n {
                1 => INDEX_BAD.to_owned(),
                n => format!("{INDEX_BAD}.{n}"),
            })
            .find(|name| !self.root.join(name).exists())
            .ok_or_else(|| {
                std::io::Error::other(format!("{MAX_BAD} earlier records are already set aside"))
            })?;
        retried(|| std::fs::rename(path, self.root.join(&name)))?;
        Ok(name)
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
        // `create_new` never opens a name planted there (a link included); a leftover of an
        // earlier write is removed first.
        match std::fs::remove_file(&tmp) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let written = (|| {
            use std::io::Write as _;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)?;
            file.write_all(&text)?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&tmp, self.root.join(INDEX_FILE))
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        written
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

/// The record as read, and whether the file on disk may be written over and the folders swept:
/// `false` when it could not be read now, or was corrupt and could not be set aside.
struct Read {
    loaded: Loaded,
    safe: bool,
}

impl Read {
    fn safe(index: InstalledIndex, warnings: Vec<String>) -> Self {
        Self {
            loaded: Loaded { index, warnings },
            safe: true,
        }
    }

    /// The original is still in place and must not be written over.
    fn held(index: InstalledIndex, warnings: Vec<String>) -> Self {
        Self {
            loaded: Loaded { index, warnings },
            safe: false,
        }
    }
}

/// Runs `io` again while it fails for a reason other than a missing file, a few times with a
/// short pause: another program (an antivirus, a backup) may hold the record for a moment.
fn retried<T>(mut io: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut tries = 1;
    loop {
        match io() {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tries < READ_TRIES => {
                tries += 1;
                std::thread::sleep(READ_PAUSE);
            }
            done => return done,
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
mod tests_held;
#[cfg(test)]
mod tests_named;
#[cfg(test)]
mod tests_package;
