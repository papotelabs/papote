//! A recording's files on disk, written so a link planted at one of their names never leads the
//! writes elsewhere (a cloned repository may hold `docs/demo.webm.part` as a link to a file of
//! the person's).
//!
//! - The folder is the one the host checked: the host sends a canonical path and makes its
//!   folders, and nothing is made unless the folder's real path is still the path's own folder
//!   ([`open_part`]). No folder is made here: a link that came between two levels would lead the
//!   next one outside, and std reaches no folder by a handle to stop it.
//! - The `.part` beside the target is made new ([`fresh`]: a create-new open, which follows no
//!   link at the last name; whatever is at the name, a crash's leftover or a link, is removed
//!   first, which removes a link, never its target). The film writes through the handle opened
//!   then and never reopens the name, so a link put there meanwhile is never written through.
//! - One film at a time writes a path in this process ([`Claim`]): a second one would remove
//!   the first's `.part` and share its `.saving`.
//! - At the end the film is copied from that handle, its length set ([`copy_with_duration`]),
//!   into a `.saving` file made new the same way, which is renamed over the target: a rename
//!   replaces a link at the target, it does not follow it. The `.part` is then removed.
//! - The folder is checked at the end against what it was at the start (its real path): when a
//!   link replaced it or a folder on its way, nothing is made in it, and what was filmed stays
//!   in the `.part` where it was written. Where the system allows it (Windows, [`pin`]) the
//!   folder is held from before each check until its files are made, as at the start.

use crate::page::lock;
use crate::webm_duration::copy_with_duration;
use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tokio::io::AsyncWriteExt;

/// How many times a name is cleared for a new file before giving up: something keeps putting
/// an entry back.
const TRIES: u32 = 3;

/// The targets filmed now in this process, as [`Claim::key`] spells them.
static FILMING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// A target held by one film from its start to its end: a second film of the same file is
/// refused while it is held. Let go when dropped.
struct Claim(String);

impl Claim {
    /// The key of `path`: without Windows' `\\?\`, in lower case, since Windows and macOS
    /// name one file in any case (elsewhere two names differing in case are only refused
    /// together, which costs nothing).
    fn key(path: &Path) -> String {
        plain(path).to_string_lossy().to_lowercase()
    }

    fn take(path: &Path) -> Result<Self, String> {
        let key = Self::key(path);
        if !lock(&FILMING).insert(key.clone()) {
            return Err(format!(
                "{} is being recorded already, by another page: choose another path, or stop \
                 that recording first",
                path.display()
            ));
        }
        Ok(Self(key))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        lock(&FILMING).remove(&self.0);
    }
}

/// `path` without Windows' `\\?\` prefix, which `canonicalize` adds there and a path written by
/// hand lacks, so two spellings of one path compare equal. A path that is not Unicode is kept.
fn plain(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_path_buf();
    };
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(text))
}

/// `path` with `suffix` after its name.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(suffix);
    path.with_file_name(name)
}

/// Removes the entry at `path` itself, never what it leads to: a file, a link (to a file or a
/// folder, dangling or not, a junction) or an empty folder. Nothing there is done.
fn remove_entry(path: &Path) -> std::io::Result<()> {
    let meta = match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        meta => meta?,
    };
    if meta.is_dir() {
        return std::fs::remove_dir(path);
    }
    // A link to a folder and a junction are removed as a folder on Windows; elsewhere a link is
    // a file. Neither call follows the link.
    std::fs::remove_file(path).or_else(|e| std::fs::remove_dir(path).map_err(|_| e))
}

/// A new file at `path`, open to read and write. What was at the name is removed first.
fn fresh(path: &Path) -> std::io::Result<std::fs::File> {
    let open = || {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path)
    };
    for _ in 1..TRIES {
        match open() {
            // Windows answers a folder or a junction at the name with "access denied".
            Err(_) if std::fs::symlink_metadata(path).is_ok() => remove_entry(path)?,
            opened => return opened,
        }
    }
    open()
}

/// The real path of `path`'s folder.
fn folder_of(path: &Path) -> std::io::Result<PathBuf> {
    path.parent()
        .ok_or_else(|| std::io::Error::new(ErrorKind::InvalidInput, "no folder"))?
        .canonicalize()
}

/// A folder held in place by [`pin`] until dropped: on Windows an open handle of it, elsewhere
/// nothing (a value all the same, so every system binds and drops it alike).
#[must_use = "the folder is held only while this lives"]
struct Held {
    #[cfg(windows)]
    _folder: std::fs::File,
}

/// Holds `folder` in place until dropped: opened without sharing the right to delete, it can be
/// neither renamed nor removed, and no folder on its way can be renamed (Windows renames no
/// folder that holds an open file or folder). Files are still made, renamed and removed in it.
/// `FILE_FLAG_BACKUP_SEMANTICS` opens a folder.
#[cfg(windows)]
fn pin(folder: &Path) -> std::io::Result<Held> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 0x1;
    const FILE_SHARE_WRITE: u32 = 0x2;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    let folder = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(folder)?;
    Ok(Held { _folder: folder })
}

/// Nothing holds a folder in place here, only its being there is checked: the check after the
/// open catches a link that came.
#[cfg(not(windows))]
fn pin(folder: &Path) -> std::io::Result<Held> {
    std::fs::metadata(folder).map(|_| Held {})
}

/// A new `part` in `path`'s folder, with the folder's real path, when that folder is the one
/// the host checked: its real path is the path's own folder, so no link replaced it, nor a
/// folder on its way, since the check. Otherwise nothing is made in it.
fn open_part(path: &Path, part: &Path) -> Result<(PathBuf, std::fs::File), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| format!("{} names no folder to write in", path.display()))?;
    let unread =
        |e: std::io::Error| format!("the folder of {} cannot be read: {e}", path.display());
    // Held until the end, past the check after the open.
    let _held = pin(parent).map_err(unread)?;
    let real = parent.canonicalize().map_err(unread)?;
    let moved = || {
        format!(
            "the folder of {} is not the one that was checked (a link replaced it, or a folder on \
             its way): nothing was recorded",
            path.display()
        )
    };
    if plain(&real) != plain(parent) {
        return Err(moved());
    }
    let file = fresh(part).map_err(|e| format!("could not write {}: {e}", part.display()))?;
    // Where no pin held the folder, a link may have come between the check and the open.
    if !folder_of(path).is_ok_and(|now| now == real) {
        return Err(moved());
    }
    Ok((real, file))
}

/// A film's `.part`, open from the start to the end.
pub(crate) struct Part {
    path: PathBuf,
    part: PathBuf,
    /// The real path of the folder at the start, which it must still have at the end.
    folder: PathBuf,
    file: tokio::fs::File,
    bytes: u64,
    claim: Claim,
}

impl Part {
    /// A new `.part` beside `path`, a canonical file whose folder exists (the host made it).
    /// Refused while another film writes `path`, or when its folder is no longer where it was
    /// checked.
    pub(crate) async fn open(path: PathBuf) -> Result<Self, String> {
        let claim = Claim::take(&path)?;
        let part = beside(&path, ".part");
        let opened = {
            let (path, part) = (path.clone(), part.clone());
            tokio::task::spawn_blocking(move || open_part(&path, &part))
        };
        let (folder, file) = opened
            .await
            .map_err(|e| format!("could not write {}: {e}", part.display()))??;
        Ok(Self {
            path,
            part,
            folder,
            file: tokio::fs::File::from_std(file),
            bytes: 0,
            claim,
        })
    }

    /// The bytes appended so far.
    pub(crate) fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Appends `chunk`.
    pub(crate) async fn append(&mut self, chunk: &[u8]) -> Result<(), String> {
        self.file
            .write_all(chunk)
            .await
            .map_err(|e| format!("could not write {}: {e}", self.part.display()))?;
        self.bytes += chunk.len() as u64;
        Ok(())
    }

    /// Waits until what was appended is on disk.
    pub(crate) async fn flush(&mut self) -> Result<(), String> {
        self.file
            .flush()
            .await
            .map_err(|e| format!("could not write {}: {e}", self.part.display()))
    }

    /// Nothing worth keeping was filmed: the `.part` goes, when its folder is still the one it
    /// was written in.
    pub(crate) async fn discard(self) {
        let Self {
            path,
            part,
            folder,
            file,
            claim,
            ..
        } = self;
        drop(file.into_std().await);
        let _ = tokio::task::spawn_blocking(move || {
            if same_way(&path, &folder, &part).is_ok() {
                let _ = remove_entry(&part);
            }
            drop(claim);
        })
        .await;
    }

    /// Saves the film at its path with its length set to `duration_ms`, replacing what was
    /// there, and removes the `.part`: the size of the saved file. On a failure nothing is left
    /// but the `.part`, which the reason names.
    pub(crate) async fn save(self, duration_ms: u32) -> Result<u64, String> {
        let Self {
            path,
            part,
            folder,
            file,
            claim,
            ..
        } = self;
        let mut source = file.into_std().await;
        let saved = tokio::task::spawn_blocking(move || {
            // The path stays held until its files are done with.
            let _claim = claim;
            let kept = |e: std::io::Error| {
                format!(
                    "could not save {}: {e}; what was filmed stays in {}",
                    path.display(),
                    part.display()
                )
            };
            // The folder is held before it is checked, until the rename is done: what was
            // checked is where the `.saving` is made and renamed. A folder that is gone fails
            // the check, which says so.
            let held = pin(&folder);
            same_way(&path, &folder, &part)?;
            let _held = held.map_err(kept)?;
            let saving = beside(&path, ".saving");
            let mut out = fresh(&saving).map_err(kept)?;
            let copied = copy_with_duration(&mut source, &mut out, duration_ms)
                .and_then(|()| out.metadata().map(|m| m.len()));
            drop(out);
            let done = copied.and_then(|size| {
                // A link at the target is removed rather than renamed over: Windows renames
                // nothing over a link to a folder.
                if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_symlink()) {
                    remove_entry(&path)?;
                }
                std::fs::rename(&saving, &path).map(|()| size)
            });
            match done {
                Ok(size) => {
                    drop(source);
                    let _ = remove_entry(&part);
                    Ok(size)
                }
                Err(e) => {
                    let _ = remove_entry(&saving);
                    Err(kept(e))
                }
            }
        });
        saved.await.map_err(|e| format!("the save stopped: {e}"))?
    }
}

/// `path`'s folder still has the real path `folder` it had at the start: else why, naming where
/// the film stays.
fn same_way(path: &Path, folder: &Path, part: &Path) -> Result<(), String> {
    match folder_of(path) {
        Ok(now) if now == folder => Ok(()),
        _ => Err(format!(
            "the folder of {} changed while it was filmed (a link replaced it, or a folder on its \
             way): nothing was saved there, and what was filmed stays in its {} file, in the \
             folder that was {} at the start",
            path.display(),
            part.file_name().unwrap_or_default().to_string_lossy(),
            folder.display(),
        )),
    }
}

#[cfg(test)]
#[path = "record_file_tests.rs"]
mod tests;
