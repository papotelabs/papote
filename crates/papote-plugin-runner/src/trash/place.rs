//! Putting an undo copy back into the folder it came from without ever going through a link,
//! even one swapped in while the restore runs.
//!
//! The folder it goes into is held open ([`super::tree::hold_parent`]), and every folder the
//! restore makes is made through the one held above it, then held itself ([`Folder`]): on Unix
//! each name is made relative to the open folder (`mkdirat`, `openat` without following a link,
//! `linkat`), so a folder on the way renamed or replaced by a link changes nothing; on Windows a
//! folder held open, and every folder above it, cannot be renamed or replaced while it is held,
//! and a folder made is opened as itself, never through a junction. Nothing is ever replaced:
//! each name is made new, and the restore fails as [`io::ErrorKind::AlreadyExists`] when
//! something is there.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::workspace_folders::is_link;

#[cfg(unix)]
#[path = "place_unix.rs"]
mod os;
#[cfg(windows)]
#[path = "place_windows.rs"]
mod os;
pub(super) use os::Folder;

fn not_plain() -> io::Error {
    io::Error::other("not a plain file or folder")
}

/// Moves `from` (an undo copy, in the runner's own folder) to `name` in `into`, never replacing
/// anything there, then removes `from` once `verify` says, after the item is placed, that the
/// folder it went into is still where it was checked: a failed check keeps the undo copy, and
/// leaves what was placed in the folder held.
pub(super) fn move_into(
    from: &Path,
    into: Folder,
    name: &OsStr,
    verify: &dyn Fn() -> bool,
) -> io::Result<()> {
    let into = Rc::new(into);
    let mut claimed = false;
    if let Err(e) = place(from, &into, name, &mut claimed) {
        if claimed {
            remove_placed(from, &into, name);
        }
        return Err(e);
    }
    if !verify() {
        return Err(io::Error::other(
            "a folder on the way changed while the item was put back",
        ));
    }
    if std::fs::symlink_metadata(from)?.is_dir() {
        std::fs::remove_dir_all(from)
    } else {
        std::fs::remove_file(from)
    }
}

/// Places the plain files and folders of `src` as `name` in `into`. `claimed` turns true once
/// `name` was made, so a failure after it removes what was placed, and never what was there.
/// Walks with a list, not recursion (a tree thousands of levels deep cannot overflow the
/// blocking thread's stack), and makes each folder when its turn comes: a folder is held while
/// some of its entries wait, so a deep or wide tree holds few folders open at once.
fn place(src: &Path, into: &Rc<Folder>, name: &OsStr, claimed: &mut bool) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(src)?;
    if is_link(&meta) || !(meta.is_dir() || meta.is_file()) {
        return Err(not_plain());
    }
    if meta.is_file() {
        into.put_file(src, name)?;
        *claimed = true;
        return Ok(());
    }
    let mut pending: Vec<(PathBuf, Rc<Folder>, OsString)> =
        vec![(src.to_path_buf(), into.clone(), name.to_os_string())];
    while let Some((from, parent, name)) = pending.pop() {
        let folder = Rc::new(parent.make_dir(&name)?);
        *claimed = true;
        drop(parent);
        for entry in std::fs::read_dir(&from)? {
            let entry = entry?;
            let at = entry.path();
            let meta = std::fs::symlink_metadata(&at)?;
            if is_link(&meta) {
                return Err(not_plain());
            } else if meta.is_dir() {
                pending.push((at, folder.clone(), entry.file_name()));
            } else if meta.is_file() {
                folder.put_file(&at, &entry.file_name())?;
            } else {
                return Err(not_plain());
            }
        }
    }
    Ok(())
}

/// One folder of [`remove_placed`]'s walk: the folder held, its name in the one above, and its
/// subfolders still to empty, by their source.
struct Emptying {
    folder: Folder,
    name: OsString,
    subfolders: Vec<(PathBuf, OsString)>,
}

impl Emptying {
    /// Removes the files of `src` from `folder` and lists its subfolders. Best effort: a name
    /// not placed, or that cannot be removed, is left.
    fn new(src: &Path, folder: Folder, name: OsString) -> Self {
        let mut subfolders = Vec::new();
        for entry in std::fs::read_dir(src).into_iter().flatten().flatten() {
            let at = entry.path();
            let is_dir = std::fs::symlink_metadata(&at).is_ok_and(|m| m.is_dir() && !is_link(&m));
            if is_dir {
                subfolders.push((at, entry.file_name()));
            } else {
                let _ = folder.remove(&entry.file_name(), false);
            }
        }
        Self {
            folder,
            name,
            subfolders,
        }
    }
}

/// Removes what [`place`] made of `src` as `name` in `into`, after a failure: the names of
/// `src`, each through the folder held above it, so nothing outside is ever reached. Best
/// effort: what something else put there makes its folder stay, and is said.
fn remove_placed(src: &Path, into: &Folder, name: &OsStr) {
    let is_dir = std::fs::symlink_metadata(src).is_ok_and(|m| m.is_dir());
    if !is_dir {
        let _ = into.remove(name, false);
        return;
    }
    let Ok(top) = into.open_dir(name) else {
        return;
    };
    let mut stack = vec![Emptying::new(src, top, name.to_os_string())];
    while let Some(last) = stack.last_mut() {
        if let Some((sub, sub_name)) = last.subfolders.pop() {
            if let Ok(folder) = last.folder.open_dir(&sub_name) {
                stack.push(Emptying::new(&sub, folder, sub_name));
            }
            continue;
        }
        let Some(Emptying { folder, name, .. }) = stack.pop() else {
            break;
        };
        // Held no more, so it can go (on Windows a folder held cannot be removed).
        drop(folder);
        let parent = stack.last().map_or(into, |up| &up.folder);
        if let Err(e) = parent.remove(&name, true) {
            eprintln!("runner: a restore that failed left part of it behind: {e}");
        }
    }
}

/// Copies the file `from` into `to`, a file just made new; removes nothing on failure (the
/// caller removes the name through its folder).
fn copy_into(from: &Path, to: &mut File) -> io::Result<()> {
    let mut source = File::open(from)?;
    io::copy(&mut source, to)?;
    to.set_permissions(source.metadata()?.permissions())
}

impl Folder {
    /// Gives the file `from` the new name `name` here (a hard link, which fails when the name is
    /// taken), or, where that cannot be done (another volume, a file system without links),
    /// copies it into a file made new. A copy that fails is removed.
    pub(super) fn put_file(&self, from: &Path, name: &OsStr) -> io::Result<()> {
        match self.link(from, name) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
            Err(_) => {}
        }
        let mut to = self.make_file(name)?;
        let copied = copy_into(from, &mut to);
        if copied.is_err() {
            drop(to);
            let _ = self.remove(name, false);
        }
        copied
    }
}

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;
