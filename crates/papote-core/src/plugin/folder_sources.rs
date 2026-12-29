//! The port through which the engine adds a workspace's plugin folder as a local folder source,
//! and reads one again (`papote.add_plugin_source`, `papote.reload_plugin_source`;
//! [`crate::add_plugin_source`]). The core does no IO: the folder's canonical form, its
//! `plugin.json` and the saved sources are read through it.
//!
//! The server implements it over the same code as `plugin.sourceAdd` (a local folder) and
//! `plugin.sourceReload`, so a source the agent adds is the one the person would have added in
//! Settings › Marketplace.

use super::reload::PluginReload;
use async_trait::async_trait;
use std::path::{Path, PathBuf};

/// A path as it is on the disk now: its links and `..` resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundPath {
    /// The path, absolute and canonical, without a verbatim `\\?\` prefix before a drive.
    pub path: PathBuf,
    /// It is a folder (else a file or something else).
    pub is_dir: bool,
}

/// One of the Marketplace's sources, as these tools need it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEntry {
    /// Its id (a command line folder's derived id: `command-line`, `command-line-2`, …).
    pub id: String,
    /// The person's name for it.
    pub name: String,
    /// Its address: an absolute folder for a local folder, a URL for a repository; `None` for
    /// one without (the built-in catalogue).
    pub address: Option<String>,
    /// It is a local folder source, read in place.
    pub local_folder: bool,
    /// It is on.
    pub enabled: bool,
    /// One of the command line's folders (`--plugins-dir`): listed, never saved.
    pub derived: bool,
}

/// What reading a local folder put in the catalogue.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FolderRead {
    /// Each plugin of the folder read now, with its version and what its manifest asks for
    /// beyond the grant of each workspace it is added to.
    pub plugins: Vec<PluginReload>,
    /// Plugin folders refused, each with why (a manifest that does not read, an id taken).
    pub refused: Vec<String>,
}

/// The server's side of the two tools: the disk and the saved sources.
#[async_trait]
pub trait FolderSources: Send + Sync {
    /// `path` as it is on the disk ([`FoundPath`]); `Ok(None)` when nothing is there. A
    /// network (UNC) or verbatim path is refused before the disk is touched.
    async fn canonical(&self, path: &Path) -> Result<Option<FoundPath>, String>;

    /// The text of `<folder>/plugin.json`; `Ok(None)` when there is none.
    async fn manifest_text(&self, folder: &Path) -> Result<Option<String>, String>;

    /// Every source: the saved ones, then the command line's folders (`derived`).
    async fn sources(&self) -> Result<Vec<SourceEntry>, String>;

    /// Saves the local folder `folder` (absolute, canonical) as a source named `name`, then
    /// reads its plugins into the catalogue. Answers the new source's id and what was read; a
    /// refusal (a bad name, the folder already a source) is its reason, and nothing was saved.
    async fn add_folder(&self, name: &str, folder: &Path) -> Result<(String, FolderRead), String>;

    /// Reads the local folder source `id` again (its row's **Reload**). Refused: an unknown
    /// id, a source that is not a local folder, one that is off.
    async fn reload(&self, id: &str) -> Result<FolderRead, String>;
}

/// Why every call of [`NoFolderSources`] is refused.
pub const NO_FOLDER_SOURCES: &str = "plugin sources are not available here";

/// No sources at all (an engine not wired to a server, most tests): every call is refused.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoFolderSources;

#[async_trait]
impl FolderSources for NoFolderSources {
    async fn canonical(&self, _path: &Path) -> Result<Option<FoundPath>, String> {
        Err(NO_FOLDER_SOURCES.into())
    }

    async fn manifest_text(&self, _folder: &Path) -> Result<Option<String>, String> {
        Err(NO_FOLDER_SOURCES.into())
    }

    async fn sources(&self) -> Result<Vec<SourceEntry>, String> {
        Err(NO_FOLDER_SOURCES.into())
    }

    async fn add_folder(
        &self,
        _name: &str,
        _folder: &Path,
    ) -> Result<(String, FolderRead), String> {
        Err(NO_FOLDER_SOURCES.into())
    }

    async fn reload(&self, _id: &str) -> Result<FolderRead, String> {
        Err(NO_FOLDER_SOURCES.into())
    }
}

#[cfg(any(test, feature = "fakes"))]
pub use fake::FakeFolderSources;

#[cfg(any(test, feature = "fakes"))]
mod fake {
    use super::{FolderRead, FolderSources, FoundPath, SourceEntry};
    use crate::plugin::offers::{OfferedPlugin, PluginOffers};
    use crate::plugin::reload::PluginReload;
    use crate::plugin::sources::SourceId;
    use async_trait::async_trait;
    use std::collections::BTreeMap;
    use std::path::{Component, Path, PathBuf};
    use std::sync::{Mutex, MutexGuard};

    /// What a fake disk holds at a path.
    #[derive(Debug, Clone)]
    enum Entry {
        /// A folder, with the text of its `plugin.json` if it has one.
        Folder(Option<String>),
        /// A file.
        File,
        /// A link to another path, followed by `canonical`.
        Link(PathBuf),
    }

    #[derive(Debug, Default)]
    struct State {
        disk: BTreeMap<PathBuf, Entry>,
        sources: Vec<SourceEntry>,
        /// The plugins each local folder source put in the catalogue, by source id.
        read: BTreeMap<String, FolderRead>,
        /// A reason every read refuses the folder's plugin with, when set.
        refuse_reads: Option<String>,
        /// The folders `add_folder` was given, in order.
        added: Vec<(String, PathBuf)>,
        /// The ids `reload` was given, in order.
        reloads: Vec<String>,
    }

    /// An in-memory disk and source list for tests. Paths are taken lexically (`.` and `..`
    /// folded) and links followed; [`FakeFolderSources::folder`] puts a folder, with or without
    /// a `plugin.json`, and its parents. `add_folder` and `reload` parse the folder's
    /// `plugin.json` and record its plugin, with no ungranted permissions.
    ///
    /// It is also a [`PluginOffers`]: each plugin a source read is offered by that source, so
    /// `papote.search_plugins` lists it once it is added (give the same `Arc` to
    /// [`crate::engine::Engine::with_plugin_offers`]).
    #[derive(Debug, Default)]
    pub struct FakeFolderSources {
        state: Mutex<State>,
    }

    /// `path` with `.` and `..` folded, as the disk would resolve it without links.
    fn lexical(path: &Path) -> PathBuf {
        let mut out = PathBuf::new();
        for c in path.components() {
            match c {
                Component::CurDir => {}
                Component::ParentDir => {
                    out.pop();
                }
                other => out.push(other),
            }
        }
        out
    }

    impl FakeFolderSources {
        /// An empty disk with no source.
        pub fn new() -> Self {
            Self::default()
        }

        fn lock(&self) -> MutexGuard<'_, State> {
            self.state.lock().unwrap_or_else(|p| p.into_inner())
        }

        /// Puts the folder `path` (and its parents), its `plugin.json` holding `manifest` when
        /// given; an existing folder's manifest is replaced (a rebuilt plugin).
        pub fn folder(&self, path: impl AsRef<Path>, manifest: Option<&str>) -> &Self {
            let path = lexical(path.as_ref());
            let mut state = self.lock();
            for parent in path.ancestors().skip(1) {
                if parent.as_os_str().is_empty() {
                    continue;
                }
                state
                    .disk
                    .entry(parent.to_path_buf())
                    .or_insert(Entry::Folder(None));
            }
            state
                .disk
                .insert(path, Entry::Folder(manifest.map(str::to_owned)));
            self
        }

        /// Puts a file at `path`.
        pub fn file(&self, path: impl AsRef<Path>) -> &Self {
            self.lock().disk.insert(lexical(path.as_ref()), Entry::File);
            self
        }

        /// Puts a link at `path` to `target`.
        pub fn link(&self, path: impl AsRef<Path>, target: impl AsRef<Path>) -> &Self {
            let target = lexical(target.as_ref());
            self.lock()
                .disk
                .insert(lexical(path.as_ref()), Entry::Link(target));
            self
        }

        /// Adds a source as it is, saved or `derived`, local folder or not.
        pub fn source(&self, entry: SourceEntry) -> &Self {
            self.lock().sources.push(entry);
            self
        }

        /// Turns the source `id` on or off.
        pub fn set_enabled(&self, id: &str, enabled: bool) {
            if let Some(s) = self.lock().sources.iter_mut().find(|s| s.id == id) {
                s.enabled = enabled;
            }
        }

        /// Makes every read refuse the folder's plugin with `reason` (`None`: reads again).
        pub fn refuse_reads(&self, reason: Option<&str>) {
            self.lock().refuse_reads = reason.map(str::to_owned);
        }

        /// The sources now, saved and derived.
        pub fn listed(&self) -> Vec<SourceEntry> {
            self.lock().sources.clone()
        }

        /// The `(name, folder)` of each `add_folder` call, in order.
        pub fn added(&self) -> Vec<(String, PathBuf)> {
            self.lock().added.clone()
        }

        /// The source ids `reload` was called with, in order.
        pub fn reloads(&self) -> Vec<String> {
            self.lock().reloads.clone()
        }

        /// The path `path` names once its links are followed, and what is there.
        fn resolve(state: &State, path: &Path) -> Option<(PathBuf, Entry)> {
            let mut now = lexical(path);
            for _ in 0..16 {
                // A link anywhere on the path: the longest prefix that is one.
                let link = now.ancestors().find_map(|a| match state.disk.get(a) {
                    Some(Entry::Link(target)) => Some((a.to_path_buf(), target.clone())),
                    _ => None,
                });
                let Some((at, target)) = link else {
                    let entry = state.disk.get(&now)?.clone();
                    return Some((now, entry));
                };
                let rest = now.strip_prefix(&at).map(Path::to_path_buf).ok()?;
                now = lexical(&target.join(rest));
            }
            None
        }

        /// The plugin of `folder` as a read finds it.
        fn read_folder(state: &State, folder: &Path) -> FolderRead {
            let manifest = match Self::resolve(state, folder) {
                Some((_, Entry::Folder(Some(text)))) => text,
                _ => {
                    return FolderRead {
                        plugins: Vec::new(),
                        refused: vec![format!("{}: there is no plugin.json", folder.display())],
                    };
                }
            };
            if let Some(reason) = &state.refuse_reads {
                return FolderRead {
                    plugins: Vec::new(),
                    refused: vec![reason.clone()],
                };
            }
            match crate::plugin::manifest::parse(&manifest) {
                Ok(m) => FolderRead {
                    plugins: vec![PluginReload {
                        plugin: m.id,
                        version: m.version,
                        ungranted: Vec::new(),
                        held_back: Vec::new(),
                    }],
                    refused: Vec::new(),
                },
                Err(e) => FolderRead {
                    plugins: Vec::new(),
                    refused: vec![format!("{}: {e}", folder.display())],
                },
            }
        }
    }

    #[async_trait]
    impl FolderSources for FakeFolderSources {
        async fn canonical(&self, path: &Path) -> Result<Option<FoundPath>, String> {
            if crate::plugin::granted_roots::is_network_path(&path.to_string_lossy()) {
                return Err(format!(
                    "{} is a network (UNC) or verbatim path, which is not read",
                    path.display()
                ));
            }
            let state = self.lock();
            Ok(Self::resolve(&state, path).map(|(path, entry)| FoundPath {
                path,
                is_dir: matches!(entry, Entry::Folder(_)),
            }))
        }

        async fn manifest_text(&self, folder: &Path) -> Result<Option<String>, String> {
            let state = self.lock();
            Ok(match Self::resolve(&state, folder) {
                Some((_, Entry::Folder(text))) => text,
                _ => None,
            })
        }

        async fn sources(&self) -> Result<Vec<SourceEntry>, String> {
            Ok(self.lock().sources.clone())
        }

        async fn add_folder(
            &self,
            name: &str,
            folder: &Path,
        ) -> Result<(String, FolderRead), String> {
            let mut state = self.lock();
            let address = folder.display().to_string();
            if let Some(taken) = state
                .sources
                .iter()
                .find(|s| s.address.as_deref() == Some(address.as_str()))
            {
                return Err(format!(
                    "the source {:?} already reads this address",
                    taken.id
                ));
            }
            let order: Vec<SourceId> = state
                .sources
                .iter()
                .filter(|s| !s.derived)
                .filter_map(|s| SourceId::parse(&s.id).ok())
                .collect();
            let id = SourceId::for_name(name, &order)
                .map_err(|e| e.to_string())?
                .to_string();
            state.added.push((name.to_owned(), folder.to_path_buf()));
            // A local folder goes first, as `SourcesFile::add` puts it.
            state.sources.insert(
                0,
                SourceEntry {
                    id: id.clone(),
                    name: name.to_owned(),
                    address: Some(address),
                    local_folder: true,
                    enabled: true,
                    derived: false,
                },
            );
            let read = Self::read_folder(&state, folder);
            state.read.insert(id.clone(), read.clone());
            Ok((id, read))
        }

        async fn reload(&self, id: &str) -> Result<FolderRead, String> {
            let mut state = self.lock();
            state.reloads.push(id.to_owned());
            let source = state
                .sources
                .iter()
                .find(|s| s.id == id)
                .cloned()
                .ok_or_else(|| format!("there is no source {id:?}"))?;
            if !source.local_folder {
                return Err(format!("source {id} is not a local folder"));
            }
            if !source.enabled {
                return Err(format!("source {id} is off"));
            }
            let folder = PathBuf::from(source.address.unwrap_or_default());
            let read = Self::read_folder(&state, &folder);
            state.read.insert(id.to_owned(), read.clone());
            Ok(read)
        }
    }

    #[async_trait]
    impl PluginOffers for FakeFolderSources {
        async fn offered(&self) -> Result<Vec<OfferedPlugin>, String> {
            let state = self.lock();
            let mut out = Vec::new();
            for source in state.sources.iter().filter(|s| s.enabled) {
                let Some(read) = state.read.get(&source.id) else {
                    continue;
                };
                for p in &read.plugins {
                    let mut offered = OfferedPlugin::fake(p.plugin.as_str(), "", "", &source.name);
                    offered.plugin.card.name = None;
                    offered.plugin.card.description = None;
                    offered.plugin.version = p.version.clone();
                    if let Ok(id) = SourceId::parse(&source.id) {
                        offered.plugin.source = id;
                    }
                    out.push(offered);
                }
            }
            Ok(out)
        }
    }
}
