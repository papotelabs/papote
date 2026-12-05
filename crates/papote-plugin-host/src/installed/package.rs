//! A package the person picked, read into a temporary candidate (wiki: Updates and distribution ›
//! Installing from a folder or a zip): a zip unpacked safely ([`super::unzip`]), or a folder
//! copied, its `plugin.json` read and checked. All blocking.
//!
//! ```text
//! <app data>/plugin-incoming/<pid>-<n>/package/...   one candidate, removed with its Package
//! ```
//!
//! The candidate lives outside `plugins/`, whose loads sweep what the record does not name, but
//! on the same volume, so an install moves it in with a rename. Its folder is removed when the
//! [`Package`] is dropped: an install moved what it needed out of it first. A failure removes
//! it at once; [`Incoming::sweep`] removes what a stopped server left.
//!
//! Only the files `plugin.json` names are taken ([`crate::named_files`]), from a folder and a
//! zip alike: a dev folder's `.git/`, `target/` or `node_modules/` stays behind, and a zip of
//! one installs the same files. A file it names that is missing refuses the package
//! ([`PackageRefusal::MissingFile`]). A folder is only read, never moved or written to, and a
//! file reached through a link that leads outside it is refused.

use super::apply::Candidate;
use super::tree::remove_tree;
use super::unzip::{file_sha256, unreadable, unzip};
use crate::assets::{agent_names, read as read_image};
use crate::catalog::{parse_manifest, read_manifest};
use crate::named_files::{Named, named_files};
use papote_core::plugin::Asset;
use papote_core::plugin::install::InstallOrigin;
use papote_core::plugin::install_package::{InstallFromMode, PackageRefusal, UnsafeEntry};
use papote_core::plugin::manifest::Manifest;
use papote_core::plugin::names::check_relative_path;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The folder of the candidates, under the app data folder.
pub const INCOMING_FOLDER: &str = "plugin-incoming";

/// Largest package taken, unpacked or copied: 512 MiB. A wasm plugin is a few MiB; a native one
/// with its runtime can be a few hundred.
pub const MAX_PACKAGE_BYTES: u64 = 512 * 1024 * 1024;
/// Most files and folders a package may hold: 20,000.
pub const MAX_PACKAGE_ENTRIES: u64 = 20_000;

/// The name a downloaded package is written under, in its candidate folder.
const DOWNLOADED_ZIP: &str = "package.zip";

/// Numbers the candidate folders of this process.
static NEXT: AtomicU64 = AtomicU64::new(0);

/// What a package may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of its files, all together.
    pub bytes: u64,
    /// Its files and folders (a zip's entries).
    pub entries: u64,
}

impl Default for Limits {
    /// [`MAX_PACKAGE_BYTES`] and [`MAX_PACKAGE_ENTRIES`].
    fn default() -> Self {
        Self {
            bytes: MAX_PACKAGE_BYTES,
            entries: MAX_PACKAGE_ENTRIES,
        }
    }
}

/// Where the candidates of one app data folder are made.
#[derive(Debug)]
pub struct Incoming {
    root: PathBuf,
    limits: Limits,
}

/// A package read into a candidate, with what its store page needs. Dropping it removes the
/// candidate's temporary folder (blocking: drop it off the async threads).
#[derive(Debug)]
pub struct Package {
    /// The candidate to plan and install: `plugin.json` at its `dir`'s root.
    pub candidate: Candidate,
    /// Its checked manifest.
    pub manifest: Manifest,
    /// The names of its agent files, for the store page.
    pub agents: Vec<String>,
    /// Its logo, read now: the shell cannot ask `plugin.asset` for a plugin not found.
    pub logo: Option<Asset>,
    staged: Staged,
}

impl Package {
    /// The temporary folder that holds the candidate.
    pub fn staged(&self) -> &Path {
        &self.staged.0
    }
}

/// A temporary folder, removed when dropped.
#[derive(Debug)]
struct Staged(PathBuf);

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = remove_tree(&self.0);
    }
}

impl Incoming {
    /// The candidates of `app_data`, under the default [`Limits`]. Touches nothing.
    pub fn new(app_data: &Path) -> Self {
        Self::with_limits(app_data, Limits::default())
    }

    /// [`Incoming::new`] under `limits` (tests use small ones).
    pub fn with_limits(app_data: &Path, limits: Limits) -> Self {
        Self {
            root: app_data.join(INCOMING_FOLDER),
            limits,
        }
    }

    /// `<app data>/plugin-incoming`.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Removes every candidate left by a server that stopped before applying or dropping it.
    /// Call it at start, before any is made. Returns what could not be removed.
    pub fn sweep(&self) -> Vec<String> {
        let Ok(list) = fs::read_dir(&self.root) else {
            return Vec::new();
        };
        list.flatten()
            .filter_map(|e| {
                let path = e.path();
                let gone = if path.is_dir() {
                    remove_tree(&path)
                } else {
                    fs::remove_file(&path)
                };
                gone.err()
                    .map(|err| format!("cannot remove {}: {err}", path.display()))
            })
            .collect()
    }

    /// Reads the folder or zip at `path` into a candidate, as `mode` asks. Nothing is left
    /// behind when it is refused. The origin recorded is `file`, with `path` made absolute.
    pub fn read(&self, path: &Path, mode: InstallFromMode) -> Result<Package, PackageRefusal> {
        if mode == InstallFromMode::Develop {
            return Err(PackageRefusal::NotBuilt { mode });
        }
        let shown = path.display().to_string();
        let path = std::path::absolute(path).map_err(unreadable)?;
        let meta = match fs::metadata(&path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(PackageRefusal::NotFound { path: shown });
            }
            Err(e) => return Err(unreadable(e)),
        };
        let origin = InstallOrigin::File {
            path: path.display().to_string(),
        };
        let staged = self.stage()?;
        if meta.is_dir() {
            self.take(staged, &path, None, origin)
        } else if meta.is_file() {
            self.unpack(staged, &path, origin)
        } else {
            Err(PackageRefusal::NotAPackage { path: shown })
        }
    }

    /// A new candidate folder for a package to be downloaded into
    /// ([`Download::zip_path`]), then read with [`Incoming::read_download`]. Removed when
    /// dropped.
    pub fn download(&self) -> Result<Download, PackageRefusal> {
        Ok(Download {
            staged: self.stage()?,
        })
    }

    /// Reads the zip downloaded into `download` as a candidate whose origin is `origin` (a
    /// source's): the zip path, with its checks and caps, as for a zip the person picked. The
    /// zip itself is removed once unpacked.
    pub fn read_download(
        &self,
        download: Download,
        origin: InstallOrigin,
    ) -> Result<Package, PackageRefusal> {
        let zip = download.zip_path();
        self.unpack(download.staged, &zip, origin)
    }

    /// The limits a package is read under: a download over `bytes` is refused unread.
    pub fn limits(&self) -> Limits {
        self.limits
    }

    fn stage(&self) -> Result<Staged, PackageRefusal> {
        fs::create_dir_all(&self.root).map_err(unreadable)?;
        let staged = Staged(self.root.join(unique()));
        fs::create_dir(&staged.0).map_err(unreadable)?;
        Ok(staged)
    }

    /// Unpacks the zip at `zip` into `staged`, then takes its plugin.
    fn unpack(
        &self,
        staged: Staged,
        zip: &Path,
        origin: InstallOrigin,
    ) -> Result<Package, PackageRefusal> {
        let sum = file_sha256(zip).map_err(unreadable)?;
        let unzipped = staged.0.join("unzipped");
        unzip(zip, &unzipped, self.limits)?;
        if zip.starts_with(&staged.0) {
            fs::remove_file(zip).map_err(unreadable)?;
        }
        let source = plugin_root(&unzipped)?;
        self.take(staged, &source, Some(sum), origin)
    }

    /// Takes the files `source`'s `plugin.json` names into `staged`'s candidate and reads it.
    fn take(
        &self,
        staged: Staged,
        source: &Path,
        package_sha256: Option<String>,
        origin: InstallOrigin,
    ) -> Result<Package, PackageRefusal> {
        if !source.join("plugin.json").is_file() {
            return Err(PackageRefusal::NoManifest);
        }
        let refused = |message| PackageRefusal::Manifest { message };
        let named = parse_manifest(source).map_err(refused)?;
        let dir = staged.0.join("package");
        take_named(source, &named_files(source, &named), &dir, self.limits)?;
        let manifest = read_manifest(&dir).map_err(refused)?;
        let agents = agent_names(&dir, &manifest.agents);
        let logo = manifest.logo.as_deref().and_then(|logo| {
            let kind = manifest.image_kind(logo)?;
            let bytes = read_image(&dir, logo, kind).ok()?;
            Some(Asset {
                mime: kind.mime(),
                bytes,
            })
        });
        let candidate = Candidate {
            dir,
            origin,
            package_sha256,
        };
        Ok(Package {
            candidate,
            manifest,
            agents,
            logo,
            staged,
        })
    }
}

/// A candidate folder a package is being downloaded into. Dropping it removes the folder
/// (blocking: drop it off the async threads).
#[derive(Debug)]
pub struct Download {
    staged: Staged,
}

impl Download {
    /// Where to write the zip: `<candidate>/package.zip`.
    pub fn zip_path(&self) -> PathBuf {
        self.staged.0.join(DOWNLOADED_ZIP)
    }
}

/// Where `plugin.json` is in an unpacked zip: its root, or its one top folder when that is all
/// it holds. Anything else holds no plugin.
fn plugin_root(unpacked: &Path) -> Result<PathBuf, PackageRefusal> {
    if unpacked.join("plugin.json").is_file() {
        return Ok(unpacked.to_owned());
    }
    let items: Vec<PathBuf> = fs::read_dir(unpacked)
        .map_err(unreadable)?
        .flatten()
        .map(|e| e.path())
        .collect();
    match items.as_slice() {
        [only] if only.is_dir() && only.join("plugin.json").is_file() => Ok(only.clone()),
        _ => Err(PackageRefusal::NoManifest),
    }
}

/// Copies `files` of `from` into `to` (absent), refused past `limits`; `from` is only
/// read. A required file missing is [`PackageRefusal::MissingFile`]; one that leads outside
/// `from` (a link) is refused as a link.
pub(crate) fn take_named(
    from: &Path,
    files: &BTreeMap<String, Named>,
    to: &Path,
    limits: Limits,
) -> Result<(), PackageRefusal> {
    if files.len() as u64 > limits.entries {
        return Err(PackageRefusal::TooManyEntries {
            limit: limits.entries,
        });
    }
    fs::create_dir(to).map_err(unreadable)?;
    let root = from.canonicalize().map_err(unreadable)?;
    let mut bytes = 0u64;
    for (file, named) in files {
        let unsafe_entry = |kind| PackageRefusal::UnsafeEntry {
            entry: file.clone(),
            kind,
        };
        check_relative_path(file).map_err(|_| unsafe_entry(UnsafeEntry::Outside))?;
        let real = match from.join(file).canonicalize() {
            Ok(real) if real.is_file() => real,
            Ok(_) => return Err(PackageRefusal::MissingFile { path: file.clone() }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if !named.required {
                    continue;
                }
                return Err(PackageRefusal::MissingFile { path: file.clone() });
            }
            Err(e) => return Err(unreadable(e)),
        };
        if !real.starts_with(&root) {
            return Err(unsafe_entry(UnsafeEntry::Link));
        }
        bytes += fs::metadata(&real).map_err(unreadable)?.len();
        if bytes > limits.bytes {
            return Err(PackageRefusal::TooLarge {
                limit: limits.bytes,
            });
        }
        let target = to.join(file);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(unreadable)?;
        }
        fs::copy(&real, &target).map_err(unreadable)?;
    }
    Ok(())
}

/// A folder name no other candidate of this server, nor of another, uses.
fn unique() -> String {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{}-{n}", std::process::id())
}
