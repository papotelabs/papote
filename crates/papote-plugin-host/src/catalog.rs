//! Finding plugins: every folder holding a `plugin.json` under the local plugin folders given,
//! then the active version of each installed plugin (wiki: Updates and distribution ›
//! Installed plugins; Local folders › Shadowing).
//!
//! Read once at start. A refused manifest is kept as an entry with its fault, so the shell can
//! show the plugin as failed rather than have it vanish. A plugin of a folder given
//! (`--plugins-dir`, a debug build's `plugins/`) **shadows** an installed one of the same id:
//! the installed one is not loaded, and the local entry's origin names it, so the cards can say
//! so. One of a saved local folder source does so only when a grant was given to that folder
//! and none to the installed copy; otherwise it is refused ([`Catalog::load_sources`]).
//!
//! Each entry knows where its copy lives ([`Entry::place`]): a grant runs only the copy it was
//! given to ([`papote_core::plugin::grant_place::fits`]).

use crate::installed::InstalledStore;
use papote_core::plugin::added::Found;
use papote_core::plugin::grant_place::{GrantPlace, GrantedPlaces, fits};
use papote_core::plugin::install::{PluginOrigin, ShadowedInstall};
use papote_core::plugin::manifest::Manifest;
use papote_core::plugin::names::{PluginId, REFUSED_KEY_PREFIX, refused_key};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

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
    /// A folder given at start lists it (`--plugins-dir`, a debug build's `plugins/`): its
    /// place is [`GrantPlace::Given`], not [`GrantPlace::Folder`].
    pub(crate) given: bool,
    /// The id it claims, even when refused: its `plugin.json`'s when that parses, the index's
    /// for an installed one. A grant of that id is judged against this copy's place. `None`
    /// once refused because another copy holds the id ([`id_taken`], [`refuse_taken_id`]):
    /// that copy never answers for the id, so it is never the place an earlier grant is given
    /// ([`Catalog::place_of`]); reading it again ([`read_entry`]) claims it anew.
    pub(crate) claimed: Option<PluginId>,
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

    /// The id this copy holds or claims ([`Entry::claimed`]).
    pub(crate) fn id(&self) -> Option<&PluginId> {
        match &self.manifest {
            Ok(m) => Some(&m.id),
            Err(_) => self.claimed.as_ref(),
        }
    }

    /// Where this copy lives, as a grant records it: an installed version by where it came
    /// from, a local one by its folder. An installed record without a version (its index was
    /// damaged) is not known.
    pub fn place(&self) -> GrantPlace {
        match &self.origin {
            PluginOrigin::Installed { origin, .. } => GrantPlace::Installed {
                origin: origin.clone(),
            },
            PluginOrigin::Local { .. } if self.dir.as_os_str().is_empty() => GrantPlace::Unknown,
            PluginOrigin::Local { .. } => GrantPlace::folder(&self.dir, self.given),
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
        Self::load_sources(dirs, &[], installed, &GrantedPlaces::new(), report)
    }

    /// [`Catalog::load_with`] of the folders `given` (`--plugins-dir`, a debug build's
    /// repository `plugins/`: the dev loop's, whose plugins shadow installed ones of their
    /// ids), then the saved local folder sources `saved`.
    ///
    /// When a plugin of a saved source only (no folder given lists it) and an installed one
    /// have one id, the copy loaded is the one its grants were given to, as `granted` (every
    /// workspace's grants, read from the store) records them: the installed one when a grant
    /// was given to it or no grant records a place, and then the folder's plugin is refused,
    /// naming the id, as when such a folder is added while Papote runs
    /// ([`Host::sync_local_folder`](crate::Host)); the folder's when only a grant given to that
    /// folder is recorded, and then it shadows the installed one.
    pub fn load_sources(
        given: &[PathBuf],
        saved: &[PathBuf],
        installed: Option<&InstalledStore>,
        granted: &GrantedPlaces,
        report: &mut dyn FnMut(Loading<'_>),
    ) -> (Catalog, Vec<String>) {
        let mut warnings = Vec::new();
        let mut folders: Vec<_> = (list_folders(given, &mut warnings).into_iter())
            .map(|(source, folder)| (source, folder, false))
            .collect();
        folders.extend(
            (list_folders(saved, &mut warnings).into_iter())
                .map(|(source, folder)| (source, folder, true)),
        );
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
        for (source, folder, from_saved) in folders {
            // A folder listed through two saved sources is one entry, which both keep.
            if let Some(at) = entries.iter().position(|e| same_path(&e.dir, &folder)) {
                entries[at].sources.push(source);
                entries[at].given |= !from_saved;
                progress.done += 1;
                continue;
            }
            let began = Instant::now();
            let mut entry = read_entry(&folder);
            entry.sources.push(source);
            entry.given = !from_saved;
            refuse_taken_id(&mut entry, &entries);
            progress.read(&entry, began);
            entries.push(entry);
        }
        let Some(store) = installed else {
            return (Catalog::of(entries), warnings);
        };
        for (id, plugin) in &loaded.index.plugins {
            let began = Instant::now();
            let dir = store.version_dir(id.as_str(), &plugin.active);
            let local = entries.iter().position(|e| {
                matches!(e.origin, PluginOrigin::Local { .. })
                    && matches!(&e.manifest, Ok(m) if m.id == *id)
            });
            let installed_place = (plugin.active_version()).map(|v| GrantPlace::Installed {
                origin: v.origin.clone(),
            });
            let folder_wins = local.is_some_and(|at| {
                entries[at].given
                    || folder_was_granted(granted.get(id.as_str()), &entries[at], installed_place)
            });
            if let (Some(at), false) = (local, folder_wins) {
                let taken = id_taken(id.as_str(), true, dir.as_deref().unwrap_or(Path::new("")));
                warnings.push(format!("{}: {taken}", entries[at].dir.display()));
                entries[at].manifest = Err(taken);
                entries[at].claimed = None;
            } else if let (Some(at), Some(active)) = (local, plugin.active_version()) {
                entries[at].origin = PluginOrigin::Local {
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
            let mut entry = match dir {
                Ok(dir) => read_entry(&dir),
                Err(e) => Entry {
                    manifest: Err(e.to_string()),
                    ..empty_entry(String::new())
                },
            };
            entry.folder = format!("{id}@{}", plugin.active);
            entry.claimed = Some(id.clone());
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

    /// Where the copy of `plugin` found now lives: the valid entry of the id, else the refused
    /// one that claims it ([`Entry::claimed`]: never one refused because another copy holds the
    /// id), the installed one first, as the start keeps it over a saved folder's; `None` when no
    /// folder holds it.
    pub fn place_of(&self, plugin: &str) -> Option<GrantPlace> {
        let valid =
            (self.entries.iter()).find(|e| matches!(&e.manifest, Ok(m) if m.id.as_str() == plugin));
        let claims = |e: &&Arc<Entry>| e.id().is_some_and(|id| id.as_str() == plugin);
        let installed = || {
            (self.entries.iter())
                .find(|e| matches!(e.origin, PluginOrigin::Installed { .. }) && claims(e))
        };
        let any = || self.entries.iter().find(claims);
        valid.or_else(installed).or_else(any).map(|e| e.place())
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

/// An entry with nothing read yet, named `folder`.
pub(crate) fn empty_entry(folder: String) -> Entry {
    Entry {
        dir: PathBuf::new(),
        folder,
        manifest: Err(String::new()),
        origin: PluginOrigin::default(),
        sources: Vec::new(),
        given: false,
        claimed: None,
    }
}

/// Whether a saved folder's copy (`local`) is loaded rather than the installed one of its id
/// (at `installed`): only when some grant was given to that folder and none to the installed
/// copy. Grants that record no place (saved before places were) keep the installed one, as
/// before.
fn folder_was_granted(
    places: Option<&Vec<GrantPlace>>,
    local: &Entry,
    installed: Option<GrantPlace>,
) -> bool {
    let places = places.map(Vec::as_slice).unwrap_or_default();
    if installed.is_some_and(|i| places.iter().any(|p| fits(p, &i))) {
        return false;
    }
    let folder = local.place();
    places.iter().any(|p| fits(p, &folder))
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

/// Why a local source's plugin of `id` is refused: a plugin in `dir` (an installed one when
/// `installed`) already has it, and one id names one plugin in the catalogue.
pub(crate) fn id_taken(id: &str, installed: bool, dir: &Path) -> String {
    let what = if installed {
        "by the installed plugin in"
    } else {
        "by"
    };
    format!(
        "plugin id {id:?} is already used {what} {}: a local source cannot take the id of an \
         installed plugin; change its id, or remove the other plugin first",
        dir.display()
    )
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
        entry.claimed = None;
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

#[path = "catalog_read.rs"]
mod read;
pub(crate) use papote_core::plugin::grant_place::same_path;
pub(crate) use read::{list_folders, parse_manifest, read_entry, read_manifest};
#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
