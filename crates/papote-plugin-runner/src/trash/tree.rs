//! The file-tree work behind the trash and its undo: the check that an item lies inside its
//! pre-open by plain folders only, its size, and copying and moving it, never following a link.

use std::io;
use std::path::{Path, PathBuf};

use super::Failure;
use crate::preopen::Held;
use crate::workspace_folders::is_link;

/// `guest` as text for a message of `e`.
pub(super) fn io_failure(guest: &str, e: &io::Error) -> Failure {
    if e.kind() == io::ErrorKind::NotFound {
        Failure::NotFound(format!("{guest} is not there"))
    } else {
        Failure::Failed(format!("{guest}: {e}"))
    }
}

/// Removes `dir` and what is in it, as far as it can; the leftovers go at the next start.
pub(super) fn remove_dir(dir: &Path) {
    if let Err(e) = std::fs::remove_dir_all(dir)
        && e.kind() != io::ErrorKind::NotFound
    {
        eprintln!("runner: cannot remove {}: {e}", dir.display());
    }
}

/// Checks that `item` lies inside `preopen` by plain folders only: every folder between them is
/// a real folder, never a link or a junction (a link at the end is the item itself, and is
/// trashed, never followed). The pre-open itself is refused. With `must_exist` a missing folder
/// is [`Failure::NotFound`]; without, the check stops at the first missing one (the folders
/// below it do not exist, so none is a link).
pub(super) fn check_chain(
    guest: &str,
    preopen: &Path,
    item: &Path,
    must_exist: bool,
) -> Result<(), Failure> {
    let rel = item.strip_prefix(preopen).map_err(|_| {
        Failure::NotGranted(format!(
            "{guest} is not inside a folder that can be written"
        ))
    })?;
    let parts: Vec<_> = rel.components().collect();
    if parts.iter().any(|part| names_a_stream(part.as_os_str())) {
        return Err(Failure::NotGranted(format!(
            "{guest} names a stream of a file: only files and folders go to the trash"
        )));
    }
    let Some((_, dirs)) = parts.split_last() else {
        return Err(Failure::NotGranted(format!(
            "{guest} is the folder itself: it cannot be moved to the trash"
        )));
    };
    let mut at = preopen.to_path_buf();
    for part in dirs {
        at.push(part);
        match std::fs::symlink_metadata(&at) {
            Ok(meta) if is_link(&meta) => {
                return Err(Failure::NotGranted(format!(
                    "{guest} goes through a link: links are not followed"
                )));
            }
            Ok(meta) if !meta.is_dir() => {
                return Err(Failure::NotFound(format!("{guest} is not there")));
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound && !must_exist => return Ok(()),
            Err(e) => return Err(io_failure(guest, &e)),
        }
    }
    Ok(())
}

/// Whether a name holds a `:`, which on Windows names an NTFS stream (`a.txt::$DATA` is
/// `a.txt`, `a.txt:x` a hidden stream of it): a stream has no place in the Recycle Bin, so the
/// shell may delete it for good. Elsewhere `:` is a plain character of a name.
fn names_a_stream(name: &std::ffi::OsStr) -> bool {
    cfg!(windows) && name.to_string_lossy().contains(':')
}

/// The size of `path` (a file, or a folder walked without following links), or `None` when it
/// is over `cap`, holds a link or anything but plain files and folders, or cannot be read.
pub(super) fn measure(path: &Path, cap: u64) -> Option<u64> {
    let mut total = 0u64;
    let mut pending = vec![path.to_path_buf()];
    while let Some(at) = pending.pop() {
        let meta = std::fs::symlink_metadata(&at).ok()?;
        let kind = meta.file_type();
        if kind.is_file() {
            total = total.saturating_add(meta.len());
            if total > cap {
                return None;
            }
        } else if kind.is_dir() {
            for entry in std::fs::read_dir(&at).ok()? {
                pending.push(entry.ok()?.path());
            }
        } else {
            return None;
        }
    }
    Some(total)
}

/// Copies a file or a folder tree `src` to `dst`, which must not exist (see [`place_tree`]).
pub(super) fn copy_tree(src: &Path, dst: &Path) -> io::Result<()> {
    place_tree(src, dst, copy_file_new)
}

/// Moves `from` (an undo copy) to `to`, its original place, **never replacing anything there**:
/// the restore checked that nothing is there, and something that appears meanwhile (the
/// person's editor saving) makes the move fail with [`io::ErrorKind::AlreadyExists`] and stays
/// untouched. A plain rename would not do: it replaces a file on Windows, a file or an empty
/// folder on Unix. So the tree is placed anew under `to` (each file linked, or copied across
/// volumes, each created only where nothing is), then `from` is removed.
#[cfg(test)]
pub(super) fn move_tree(from: &Path, to: &Path) -> io::Result<()> {
    move_tree_verified(from, to, &|| true)
}

/// Holds open the folder `parent` an item is about to be put back into, and resolves it: its
/// real path, which must lie inside the real path of `preopen` and lead to the folder held. The
/// move then goes to that real path, so a link or junction swapped in on the way after
/// [`check_chain`] makes this refuse (and, on Windows, cannot be swapped in while the folder is
/// held). Blocking.
pub(super) fn hold_parent(
    guest: &str,
    preopen: &Path,
    parent: &Path,
) -> Result<(Held, PathBuf), Failure> {
    let through_a_link = || {
        Failure::NotGranted(format!(
            "{guest} goes through a link: links are not followed"
        ))
    };
    let held = Held::open(parent).map_err(|e| io_failure(guest, &e))?;
    let real = std::fs::canonicalize(parent).map_err(|e| io_failure(guest, &e))?;
    let root = std::fs::canonicalize(preopen).map_err(|e| io_failure(guest, &e))?;
    if !real.starts_with(&root) || !held.still_at(&real) {
        return Err(through_a_link());
    }
    Ok((held, real))
}

/// Moves `from` (an undo copy) to `to` as [`move_tree`] does, but removes `from` only once
/// `verify` says, after the item is placed, that the folder it went into is still the one held
/// ([`hold_parent`]): a failed check keeps the undo copy, and leaves what was placed alone (a
/// path that was redirected is not ours to clean).
pub(super) fn move_tree_verified(
    from: &Path,
    to: &Path,
    verify: &dyn Fn() -> bool,
) -> io::Result<()> {
    place_tree(from, to, link_or_copy)?;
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

/// Places the plain files and folders of `src` at `dst`, each file through `file`, which must
/// create it new. `dst` is claimed first (made, failing when anything is there); a failure
/// after that removes what was placed, which is only what this call made. Walks with a list,
/// not recursion: a tree made thousands of levels deep cannot overflow the blocking thread's
/// stack. A link or a special file fails the whole placing.
fn place_tree(src: &Path, dst: &Path, file: fn(&Path, &Path) -> io::Result<()>) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(src)?;
    if is_link(&meta) || !(meta.is_dir() || meta.is_file()) {
        return Err(io::Error::other("not a plain file or folder"));
    }
    if meta.is_file() {
        return file(src, dst);
    }
    std::fs::create_dir(dst)?;
    let placed = place_below(src, dst, file);
    if placed.is_err() {
        remove_dir(dst);
    }
    placed
}

/// The walk of [`place_tree`] below the claimed folder `dst`.
fn place_below(src: &Path, dst: &Path, file: fn(&Path, &Path) -> io::Result<()>) -> io::Result<()> {
    let mut pending = vec![(src.to_path_buf(), dst.to_path_buf())];
    while let Some((from, to)) = pending.pop() {
        for entry in std::fs::read_dir(&from)? {
            let entry = entry?;
            let (at, into) = (entry.path(), to.join(entry.file_name()));
            let meta = std::fs::symlink_metadata(&at)?;
            if is_link(&meta) {
                return Err(io::Error::other("not a plain file or folder"));
            } else if meta.is_dir() {
                std::fs::create_dir(&into)?;
                pending.push((at, into));
            } else if meta.is_file() {
                file(&at, &into)?;
            } else {
                return Err(io::Error::other("not a plain file or folder"));
            }
        }
    }
    Ok(())
}

/// Copies the file `from` to `to`, which it creates: nothing there is overwritten.
fn copy_file_new(from: &Path, to: &Path) -> io::Result<()> {
    let mut source = std::fs::File::open(from)?;
    let mut target = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    let copied = io::copy(&mut source, &mut target)
        .and_then(|_| target.set_permissions(source.metadata()?.permissions()));
    if copied.is_err() {
        drop(target);
        let _ = std::fs::remove_file(to);
    }
    copied
}

/// Gives the file `from` the second name `to` (a hard link, which fails when `to` is taken),
/// or, where that cannot be done (another volume, a file system without links), copies it
/// anew.
fn link_or_copy(from: &Path, to: &Path) -> io::Result<()> {
    match std::fs::hard_link(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        Err(_) => copy_file_new(from, to),
    }
}
