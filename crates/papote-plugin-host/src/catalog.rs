//! Finding plugins: every folder holding a `plugin.json` under the local plugin folders given,
//! then the active version of each installed plugin (wiki: Updates and distribution ›
//! Installed plugins; Local folders › Shadowing).
//!
//! Read once at start. A refused manifest is kept as an entry with its fault, so the shell can
//! show the plugin as failed rather than have it vanish. A local plugin **shadows** an
//! installed one of the same id: the installed one is not loaded, and the local entry's origin
//! names it, so the cards can say so.

use crate::installed::InstalledStore;
use papote_core::plugin::added::Found;
use papote_core::plugin::install::{PluginOrigin, ShadowedInstall};
use papote_core::plugin::manifest::{self, Manifest, PAPOTE_VERSION, is_bare_program};
use papote_core::plugin::names::{REFUSED_KEY_PREFIX, refused_key};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Largest `plugin.json` read.
const MAX_MANIFEST: u64 = 1024 * 1024;

/// One plugin folder.
#[derive(Debug, Clone)]
pub struct Entry {
    /// The plugin's folder; its process runs here and its paths are relative to it.
    pub dir: PathBuf,
    /// The folder's name: a refused manifest is keyed `folder:<name>` from it.
    pub folder: String,
    /// The checked manifest, or why it was refused.
    pub manifest: Result<Manifest, String>,
    /// Read from a local folder (hiding an installed plugin or not), or installed.
    pub origin: PluginOrigin,
    /// The saved local folders that list it: one folder may sit inside another saved one
    /// (`C:/p` and `C:/p/x`). Taking one out drops the entry only once none is left. Empty
    /// for an installed plugin.
    pub(crate) sources: Vec<PathBuf>,
}

impl Entry {
    /// The key the topic uses: the id, or `folder:<name>` for a refused manifest. The prefix
    /// keeps a broken folder named like a valid plugin's id from taking that plugin's calls.
    pub fn key(&self) -> String {
        match &self.manifest {
            Ok(m) => m.id.to_string(),
            Err(_) => refused_key(&self.folder),
        }
    }
}

/// The plugins found, sorted by folder name.
#[derive(Debug, Default, Clone)]
pub struct Catalog {
    /// Each folder with a `plugin.json`.
    pub entries: Vec<Arc<Entry>>,
}

impl Catalog {
    /// Reads every `<dir>/<plugin>/plugin.json`. Blocking: call it before serving or from
    /// `spawn_blocking`. Returns the catalog and the folders that could not be read.
    ///
    /// A relative `dir` is made absolute against the current folder first, so every
    /// [`Entry::dir`] is absolute: a plugin's process runs in its folder and is given paths
    /// inside it, which a relative folder would resolve against itself.
    pub fn load(dirs: &[PathBuf]) -> (Catalog, Vec<String>) {
        Self::load_reporting(dirs, &mut |_| {})
    }

    /// [`Catalog::load`], telling `report` how many plugin folders there are once they are
    /// listed, then each entry as it is read: the server's start-up progress ("14 of 17").
    pub fn load_reporting(
        dirs: &[PathBuf],
        report: &mut dyn FnMut(Loading<'_>),
    ) -> (Catalog, Vec<String>) {
        Self::load_with(dirs, None, report)
    }

    /// [`Catalog::load_reporting`] of the local folders `dirs`, then of the plugins installed
    /// in `installed` ([`InstalledStore::load`], which repairs and sweeps its folder first; its
    /// warnings join the others). An installed plugin whose id a valid local one has is not
    /// read: the local entry's origin names it ([`PluginOrigin::Local`]'s `shadows`).
    pub fn load_with(
        dirs: &[PathBuf],
        installed: Option<&InstalledStore>,
        report: &mut dyn FnMut(Loading<'_>),
    ) -> (Catalog, Vec<String>) {
        let mut warnings = Vec::new();
        let folders = list_folders(dirs, &mut warnings);
        let loaded = installed.map(InstalledStore::load).unwrap_or_default();
        warnings.extend(
            loaded
                .warnings
                .iter()
                .map(|w| format!("installed plugins: {w}")),
        );
        let total = folders.len() + loaded.index.plugins.len();
        report(Loading::Found { total });
        let mut entries: Vec<Entry> = Vec::new();
        let mut progress = Progress {
            report,
            done: 0,
            total,
        };
        for (source, folder) in folders {
            // A folder listed through two saved sources is one entry, which both keep.
            if let Some(there) = entries.iter_mut().find(|e| same_path(&e.dir, &folder)) {
                there.sources.push(source);
                progress.done += 1;
                continue;
            }
            let began = Instant::now();
            let mut entry = read_entry(&folder);
            entry.sources.push(source);
            refuse_taken_id(&mut entry, &entries);
            progress.read(&entry, began);
            entries.push(entry);
        }
        let Some(store) = installed else {
            return (Catalog::of(entries), warnings);
        };
        for (id, plugin) in &loaded.index.plugins {
            let began = Instant::now();
            let local = entries.iter_mut().find(|e| {
                matches!(e.origin, PluginOrigin::Local { .. })
                    && matches!(&e.manifest, Ok(m) if m.id == *id)
            });
            if let (Some(local), Some(active)) = (local, plugin.active_version()) {
                local.origin = PluginOrigin::Local {
                    shadows: Some(ShadowedInstall {
                        version: plugin.active.clone(),
                        origin: active.origin.clone(),
                    }),
                };
                progress.done += 1;
                (progress.report)(Loading::Shadowed {
                    id: id.as_str(),
                    version: &plugin.active,
                    done: progress.done,
                    total,
                });
                continue;
            }
            let mut entry = match store.version_dir(id.as_str(), &plugin.active) {
                Ok(dir) => read_entry(&dir),
                Err(e) => Entry {
                    dir: PathBuf::new(),
                    folder: String::new(),
                    manifest: Err(e.to_string()),
                    origin: PluginOrigin::default(),
                    sources: Vec::new(),
                },
            };
            entry.folder = format!("{id}@{}", plugin.active);
            check_installed(&mut entry, id.as_str(), &plugin.active);
            entry.origin = PluginOrigin::installed(plugin).unwrap_or_default();
            progress.read(&entry, began);
            entries.push(entry);
        }
        (Catalog::of(entries), warnings)
    }

    fn of(entries: Vec<Entry>) -> Self {
        Catalog {
            entries: entries.into_iter().map(Arc::new).collect(),
        }
    }

    /// The entry keyed `key` (see [`Entry::key`]).
    pub fn get(&self, key: &str) -> Option<&Arc<Entry>> {
        // On every call, view and status refresh: no key is built per entry.
        self.entries.iter().find(|e| match &e.manifest {
            Ok(m) => m.id.as_str() == key,
            Err(_) => key.strip_prefix(REFUSED_KEY_PREFIX) == Some(e.folder.as_str()),
        })
    }

    /// Every plugin found, as the add and install rules read them.
    pub fn found(&self) -> Found {
        let mut found = Found::default();
        for entry in &self.entries {
            match &entry.manifest {
                Ok(m) => found.valid.push(m.clone()),
                Err(e) => {
                    found.refused.insert(entry.key(), e.clone());
                }
            }
        }
        found
    }

    /// The ids of the valid plugins read from local folders: an install of one of them is
    /// shadowed ([`papote_core::plugin::install_plan::InstallScope::local`]).
    pub fn local_ids(&self) -> BTreeSet<String> {
        (self.entries.iter())
            .filter(|e| matches!(e.origin, PluginOrigin::Local { .. }))
            .filter_map(|e| e.manifest.as_ref().ok().map(|m| m.id.to_string()))
            .collect()
    }
}

/// Counts what [`Catalog::load_with`] read, for its report.
struct Progress<'r> {
    report: &'r mut dyn FnMut(Loading<'_>),
    done: usize,
    total: usize,
}

impl Progress<'_> {
    fn read(&mut self, entry: &Entry, began: Instant) {
        self.done += 1;
        (self.report)(Loading::Read {
            entry,
            took: began.elapsed(),
            done: self.done,
            total: self.total,
        });
    }
}

/// Refuses the entry of an installed version when its `plugin.json` names another plugin or
/// version than the record (`id` `version`): the folder was changed by hand. At load, at a
/// swap after an install or Undo, and at a Reload alike.
pub(crate) fn check_installed(entry: &mut Entry, id: &str, version: &str) {
    if let Ok(m) = &entry.manifest
        && (m.id.as_str() != id || m.version != version)
    {
        entry.manifest = Err(format!(
            "installed as {id} {version} but its plugin.json says {} {}",
            m.id, m.version
        ));
    }
}

/// Refuses `entry` when a valid entry read before it has its id: the first folder keeps it.
fn refuse_taken_id(entry: &mut Entry, before: &[Entry]) {
    let Ok(m) = &entry.manifest else {
        return;
    };
    let taken = before
        .iter()
        .find(|e| matches!(&e.manifest, Ok(o) if o.id == m.id));
    if let Some(first) = taken {
        entry.manifest = Err(format!(
            "id {:?} is already used by {}",
            m.id.as_str(),
            first.dir.display()
        ));
    }
}

/// How far [`Catalog::load_reporting`] is.
#[derive(Debug)]
pub enum Loading<'a> {
    /// The plugin folders are listed: `total` of them are read next.
    Found {
        /// How many.
        total: usize,
    },
    /// One more folder read.
    Read {
        /// What it holds.
        entry: &'a Entry,
        /// How long reading it took.
        took: Duration,
        /// Folders read so far, this one included.
        done: usize,
        /// Folders in all.
        total: usize,
    },
    /// An installed plugin not read: a local folder's plugin of the same id shadows it.
    Shadowed {
        /// Its id.
        id: &'a str,
        /// Its active version.
        version: &'a str,
        /// Plugins read or passed over so far, this one included.
        done: usize,
        /// Plugins in all.
        total: usize,
    },
}

/// Every folder holding a `plugin.json`, in the order of `dirs`, sorted by name within each,
/// each beside the `dir` (made absolute) that lists it. A relative `dir` is made absolute
/// first; a folder that cannot be listed is a warning. A `dir` that holds a `plugin.json`
/// itself is one plugin's folder, and lists as itself only (a saved local folder source may be
/// the plugin's own folder).
pub(crate) fn list_folders(
    dirs: &[PathBuf],
    warnings: &mut Vec<String>,
) -> Vec<(PathBuf, PathBuf)> {
    let mut all = Vec::new();
    for dir in dirs {
        let dir = match std::path::absolute(dir) {
            Ok(dir) => dir,
            Err(e) => {
                warnings.push(format!("{}: {e}", dir.display()));
                continue;
            }
        };
        let dir = &dir;
        if dir.join("plugin.json").is_file() {
            all.push((dir.clone(), dir.clone()));
            continue;
        }
        let list = match std::fs::read_dir(dir) {
            Ok(list) => list,
            Err(e) => {
                warnings.push(format!("{}: {e}", dir.display()));
                continue;
            }
        };
        let mut folders: Vec<PathBuf> = list
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join("plugin.json").is_file())
            .collect();
        folders.sort();
        all.extend(folders.into_iter().map(|f| (dir.clone(), f)));
    }
    all
}

/// Whether `a` and `b` name the same path as written, part by part: on Windows without
/// regard to case, as its file system compares names (`c:/p` is `C:/p`).
pub(crate) fn same_path(a: &Path, b: &Path) -> bool {
    if !cfg!(windows) {
        return a == b;
    }
    a.components().count() == b.components().count()
        && a.components()
            .zip(b.components())
            .all(|(x, y)| x.as_os_str().eq_ignore_ascii_case(y.as_os_str()))
}

/// The entry of one plugin folder, its manifest read and checked, its `papote` range against
/// this Papote included: one that leaves it out is not loadable (a **Reload** reads it again).
pub(crate) fn read_entry(dir: &Path) -> Entry {
    let folder = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let manifest = read_manifest(dir).and_then(|m| match m.papote_fault(PAPOTE_VERSION) {
        None => Ok(m),
        Some(fault) => Err(format!("plugin.json: {fault}")),
    });
    Entry {
        dir: dir.to_owned(),
        folder,
        manifest,
        origin: PluginOrigin::default(),
        sources: Vec::new(),
    }
}

/// `dir`'s `plugin.json` read and checked by itself, before any file it names is looked for.
pub(crate) fn parse_manifest(dir: &Path) -> Result<Manifest, String> {
    let path = dir.join("plugin.json");
    let bytes = crate::files::read_capped(&path, MAX_MANIFEST).map_err(|e| match e {
        crate::files::ReadError::TooLarge(_) => format!("plugin.json is over {MAX_MANIFEST} bytes"),
        crate::files::ReadError::Io(e) => e.to_string(),
    })?;
    let text = String::from_utf8(bytes).map_err(|_| "plugin.json is not UTF-8 text".to_owned())?;
    manifest::parse(&text).map_err(|e| e.to_string())
}

/// `dir`'s manifest checked against its folder too (views, backend, images), not against the
/// running Papote: a package's `papote` range is an install problem, not a refusal to read it.
pub(crate) fn read_manifest(dir: &Path) -> Result<Manifest, String> {
    let mut m = parse_manifest(dir)?;
    crate::assets::check(dir, &mut m);
    for view in m.contribute.views() {
        if !dir.join(view).is_file() {
            return Err(format!("plugin.json: view {view:?} does not exist"));
        }
    }
    for frame in m.contribute.frames() {
        if !dir.join(frame).is_file() {
            return Err(format!("plugin.json: frame {frame:?} does not exist"));
        }
    }
    for file in m.ui_files() {
        if !dir.join(file).is_file() {
            return Err(format!("plugin.json: ui file {file:?} does not exist"));
        }
    }
    if let Some(component) = m.backend.as_ref().and_then(|b| b.component.as_deref())
        && !dir.join(component).is_file()
    {
        return Err(format!(
            "plugin.json: backend component {component:?} does not exist"
        ));
    }
    if let Some(backend) = &m.backend {
        let program = backend.argv(std::env::consts::OS).first();
        if let Some(program) = program.filter(|p| !is_bare_program(p))
            && !dir.join(program).is_file()
        {
            return Err(format!(
                "plugin.json: backend program {program:?} does not exist"
            ));
        }
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    /// A relative `--plugins-dir` gives absolute plugin folders: a wasm plugin's runner runs in
    /// its folder and is handed `<folder>/<component>`, which a relative folder would make
    /// relative to the folder twice.
    #[test]
    fn plugin_folders_are_absolute_when_the_folder_given_is_relative() {
        // `cargo test` runs in the package's folder.
        let (catalog, warnings) = Catalog::load(&[PathBuf::from("tests/fixtures/slow")]);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!catalog.entries.is_empty());
        for entry in &catalog.entries {
            assert!(entry.dir.is_absolute(), "{}", entry.dir.display());
            assert!(entry.dir.join("plugin.json").is_file());
        }
    }

    /// The count comes first, then one report per folder, numbered up to it.
    #[test]
    fn loading_reports_the_count_then_each_folder() {
        let mut seen = Vec::new();
        let (catalog, _) =
            Catalog::load_reporting(&[PathBuf::from("tests/fixtures/slow")], &mut |l| {
                seen.push(match l {
                    Loading::Found { total } => (0, total, String::new()),
                    Loading::Read {
                        entry, done, total, ..
                    } => (done, total, entry.key()),
                    Loading::Shadowed { id, .. } => (0, 0, format!("shadowed {id}")),
                })
            });
        let n = catalog.entries.len();
        assert!(n > 0);
        assert_eq!(seen.len(), n + 1);
        assert_eq!(seen[0], (0, n, String::new()));
        for (i, (done, total, key)) in seen.iter().skip(1).enumerate() {
            assert_eq!((*done, *total), (i + 1, n));
            assert_eq!(key, &catalog.entries[i].key());
        }
    }
}
