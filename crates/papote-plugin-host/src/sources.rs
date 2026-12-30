//! The saved sources on disk (wiki: Updates and distribution › Sources and the remote
//! catalogue › On disk):
//!
//! ```text
//! <app data>/plugins/sources.json      the saved sources and the update settings
//! <app data>/plugin-sources/<id>/      one source's trust state (its root, TUF metadata)
//! ```
//!
//! `sources.json` sits beside `installed.json` and is written the same way: whole to
//! `sources.json.tmp`, then renamed over, so a reader never sees half of it. The installer's
//! sweep of `plugins/` removes folders only, so the file is safe there; a source's state is a
//! folder, so it lives in `plugin-sources/`, outside that sweep.
//!
//! **Reading** never fails: a missing file is the default (the Papote catalogue alone, on); a
//! file that does not parse or breaks its invariants is kept as `sources.json.bad` (or the
//! first free `sources.json.bad.<n>`) and the default is used, with a warning. A file that
//! cannot be read now (locked, a lost permission) is left as it is: a read serves the default
//! with a warning, and a change is refused. **Changes** take the store's lock, read the file,
//! change it and write it whole, one at a time.

use papote_core::plugin::sources::{SavedSource, SourceId, SourcesFile};
use papote_core::plugin::sources_edit::{NewSource, SourceRefusal};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// The saved sources, in the installed plugins' folder (`plugins/`).
pub const SOURCES_FILE: &str = "sources.json";
const SOURCES_TMP: &str = "sources.json.tmp";
const SOURCES_BAD: &str = "sources.json.bad";
/// The folder of the sources' trust state, under the app data folder: one folder per source,
/// named by its id.
pub const SOURCES_STATE_FOLDER: &str = "plugin-sources";
/// The root the person confirmed for a source, in its state folder: what its metadata is
/// verified against.
pub const ROOT_FILE: &str = "root.json";

/// Why a change to the sources failed. Nothing was changed.
#[derive(Debug, thiserror::Error)]
pub enum SourcesError {
    /// A rule refused it.
    #[error(transparent)]
    Refused(#[from] SourceRefusal),
    /// The file could not be written.
    #[error("cannot write the sources: {0}")]
    Disk(#[from] std::io::Error),
}

/// The file as read, and what reading it had to repair or could not clean.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SourcesRead {
    /// The saved sources.
    pub file: SourcesFile,
    /// One line each: a file set aside, a state folder that could not be removed.
    pub warnings: Vec<String>,
}

/// The saved sources of one app data folder. Share one per folder (an `Arc`): its lock is what
/// keeps two changes from interleaving.
#[derive(Debug)]
pub struct SourcesStore {
    file_dir: PathBuf,
    state_root: PathBuf,
    change: Mutex<()>,
}

impl SourcesStore {
    /// The store under `app_data`. Touches nothing.
    pub fn new(app_data: &Path) -> Self {
        Self {
            file_dir: app_data.join(crate::installed::INSTALLED_FOLDER),
            state_root: app_data.join(SOURCES_STATE_FOLDER),
            change: Mutex::new(()),
        }
    }

    /// `<app data>/plugins/sources.json`.
    pub fn path(&self) -> PathBuf {
        self.file_dir.join(SOURCES_FILE)
    }

    /// The folder of `id`'s trust state, `<app data>/plugin-sources/<id>/`.
    pub fn state_dir(&self, id: &SourceId) -> PathBuf {
        self.state_root.join(id.as_str())
    }

    /// Reads the file (set aside and defaulted when it does not parse; defaulted when it cannot
    /// be read now), then removes the state folders of sources it does not name: a removal
    /// whose folder was held. Nothing is swept when the file was not read clean, so a repair never deletes a state. For the server's
    /// start. Blocking.
    pub fn load(&self) -> SourcesRead {
        let _hold = self.hold();
        let (mut read, repaired) = match self.read_or_default() {
            Ok(read) => read,
            Err(e) => return self.unreadable(&e),
        };
        if !repaired {
            self.sweep(&read.file, &mut read.warnings);
        }
        read
    }

    /// Reads the file as it is now: set aside and defaulted when it does not parse, defaulted
    /// and left alone when it cannot be read. Blocking.
    pub fn read(&self) -> SourcesRead {
        let _hold = self.hold();
        match self.read_or_default() {
            Ok((read, _)) => read,
            Err(e) => self.unreadable(&e),
        }
    }

    /// Changes the file with `edit` and writes it, or changes nothing when `edit` refuses or
    /// the write fails. Answers what `edit` gave, the file as written and the warnings of the
    /// read. Blocking.
    pub fn change<T>(
        &self,
        edit: impl FnOnce(&mut SourcesFile) -> Result<T, SourceRefusal>,
    ) -> Result<(T, SourcesRead), SourcesError> {
        let _hold = self.hold();
        let (mut read, _) = self.read_or_default().map_err(|e| self.not_read(e))?;
        let out = edit(&mut read.file)?;
        self.write(&read.file)?;
        Ok((out, read))
    }

    /// Removes the source `id` from the file, then its state folder. A folder that cannot be
    /// removed now is a warning: the next start sweeps it. Blocking.
    pub fn remove(&self, id: &str) -> Result<(SavedSource, SourcesRead), SourcesError> {
        let (removed, mut read) = self.change(|file| file.remove(id))?;
        let dir = self.state_dir(&removed.id);
        if let Err(e) = remove_dir(&dir) {
            read.warnings.push(format!(
                "cannot remove {}: {e}; the next start tries again",
                dir.display()
            ));
        }
        Ok((removed, read))
    }

    /// Adds `new` ([`SourcesFile::add`]) and keeps `root`, the `root.json` the person
    /// confirmed, as `plugin-sources/<id>/root.json`, in a state folder emptied first (a
    /// removed source of the same id may have left one). The root is written before the file,
    /// so a saved source always has its root; when the file cannot be written the folder is
    /// removed again. Answers the new id. Blocking.
    pub fn add(
        &self,
        new: NewSource,
        root: Option<&[u8]>,
    ) -> Result<(SourceId, SourcesRead), SourcesError> {
        self.add_avoiding(new, root, &[])
    }

    /// [`SourcesStore::add`], the new id none of `avoid` ([`SourcesFile::add_avoiding`]).
    pub fn add_avoiding(
        &self,
        new: NewSource,
        root: Option<&[u8]>,
        avoid: &[SourceId],
    ) -> Result<(SourceId, SourcesRead), SourcesError> {
        let _hold = self.hold();
        let (mut read, _) = self.read_or_default().map_err(|e| self.not_read(e))?;
        let id = read.file.add_avoiding(new, avoid)?;
        let dir = self.state_dir(&id);
        let saved = remove_dir(&dir)
            .and_then(|()| root.map_or(Ok(()), |root| write_root(&dir, root)))
            .and_then(|()| self.write(&read.file));
        if let Err(e) = saved {
            // What is left is swept at the next start: no saved source names it.
            let _ = remove_dir(&dir);
            return Err(e.into());
        }
        Ok((id, read))
    }

    fn hold(&self) -> MutexGuard<'_, ()> {
        // A panic while holding it leaves nothing half done: every write is a rename.
        self.change.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A change refused because the file cannot be read now: writing the default would replace
    /// the person's sources.
    fn not_read(&self, e: std::io::Error) -> SourcesError {
        SourcesError::Disk(std::io::Error::new(
            e.kind(),
            format!(
                "{} cannot be read ({e}): nothing was changed",
                self.path().display()
            ),
        ))
    }

    /// What `read` and `load` serve when the file cannot be read now: the default, with a
    /// warning, and the file left as it is.
    fn unreadable(&self, e: &std::io::Error) -> SourcesRead {
        SourcesRead {
            file: SourcesFile::default(),
            warnings: vec![format!(
                "{} cannot be read now ({e}): the Papote catalogue alone is used until it can; \
                 the file is left as it is",
                self.path().display()
            )],
        }
    }

    /// The file, or the default; `true` when a file that did not parse or check was set
    /// aside. An error reading it (a sharing violation while an antivirus scans it, a lost
    /// permission) is answered as it is, and nothing is set aside or written: it may pass,
    /// and the person's sources are still in the file. The caller holds the lock.
    fn read_or_default(&self) -> std::io::Result<(SourcesRead, bool)> {
        let path = self.path();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok((read_clean(SourcesFile::default()), false));
            }
            Err(e) => return Err(e),
        };
        let fault = match serde_json::from_str::<SourcesFile>(&text) {
            Ok(file) => {
                let file = file.normalized();
                match file.check() {
                    Ok(()) => return Ok((read_clean(file), false)),
                    Err(e) => e,
                }
            }
            Err(e) => e.to_string(),
        };
        let aside = self.aside_name();
        let mut warnings = vec![format!(
            "{} could not be read ({fault}): the Papote catalogue alone is used; the file is \
             kept as {}",
            path.display(),
            aside.file_name().unwrap_or_default().to_string_lossy()
        )];
        if let Err(e) = std::fs::rename(&path, &aside) {
            warnings.push(format!("cannot set aside {}: {e}", path.display()));
        }
        let read = SourcesRead {
            file: SourcesFile::default(),
            warnings,
        };
        Ok((read, true))
    }

    /// The first free name to set a bad file aside under: `sources.json.bad`, then
    /// `sources.json.bad.2`, …, so a second bad file never replaces the first.
    fn aside_name(&self) -> PathBuf {
        let free = |p: &PathBuf| std::fs::symlink_metadata(p).is_err();
        let first = self.file_dir.join(SOURCES_BAD);
        if free(&first) {
            return first;
        }
        (2..1000)
            .map(|n| self.file_dir.join(format!("{SOURCES_BAD}.{n}")))
            .find(free)
            .unwrap_or(first)
    }

    /// Writes the file whole beside it, then renames it over. The caller holds the lock.
    fn write(&self, file: &SourcesFile) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.file_dir)?;
        let text = serde_json::to_vec_pretty(file).map_err(std::io::Error::other)?;
        let tmp = self.file_dir.join(SOURCES_TMP);
        {
            let mut out = std::fs::File::create(&tmp)?;
            out.write_all(&text)?;
            out.sync_all()?;
        }
        std::fs::rename(&tmp, self.path())
    }

    /// Removes what is in `plugin-sources/` that `file` does not name. The caller holds the
    /// lock.
    fn sweep(&self, file: &SourcesFile, warnings: &mut Vec<String>) {
        let Ok(list) = std::fs::read_dir(&self.state_root) else {
            return;
        };
        for item in list.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            if file.get(&name).is_some() {
                continue;
            }
            let path = item.path();
            let gone = match item.file_type().is_ok_and(|t| t.is_dir()) {
                true => std::fs::remove_dir_all(&path),
                false => std::fs::remove_file(&path),
            };
            if let Err(e) = gone {
                warnings.push(format!(
                    "cannot remove {}: {e}; the next start tries again",
                    path.display()
                ));
            }
        }
    }
}

fn read_clean(file: SourcesFile) -> SourcesRead {
    SourcesRead {
        file,
        warnings: Vec::new(),
    }
}

/// Writes `root` as `<dir>/root.json`, whole beside it, then renamed over.
fn write_root(dir: &Path, root: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{ROOT_FILE}.tmp"));
    {
        let mut out = std::fs::File::create(&tmp)?;
        out.write_all(root)?;
        out.sync_all()?;
    }
    std::fs::rename(&tmp, dir.join(ROOT_FILE))
}

/// Removes `dir` and what it holds; a folder already gone is no failure.
fn remove_dir(dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

#[cfg(test)]
#[path = "sources_tests.rs"]
mod tests;
