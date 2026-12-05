//! The file-tree work behind the trash and its undo: the check that an item lies inside its
//! pre-open by plain folders only, its size, and copying and moving it, never following a link.

use std::io;
use std::path::Path;

use super::Failure;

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
            Ok(meta) if meta.file_type().is_symlink() => {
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

/// Copies a file or a folder tree `src` to `dst`, which must not exist.
pub(super) fn copy_tree(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(src)?;
    if meta.is_dir() {
        std::fs::create_dir(dst)?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            copy_tree(&entry.path(), &dst.join(entry.file_name()))?;
        }
        Ok(())
    } else if meta.is_file() {
        std::fs::copy(src, dst).map(|_| ())
    } else {
        Err(io::Error::other("not a plain file or folder"))
    }
}

/// Moves `from` to `to`: a rename, or across volumes a copy then a removal.
pub(super) fn move_tree(from: &Path, to: &Path) -> io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_then_remove(from, to)
}

/// The move across volumes: a copy, then the removal of the original. A half copy is removed,
/// since it would pass for the item.
pub(super) fn copy_then_remove(from: &Path, to: &Path) -> io::Result<()> {
    if let Err(e) = copy_tree(from, to) {
        let _ = std::fs::remove_dir_all(to).or_else(|_| std::fs::remove_file(to));
        return Err(e);
    }
    if std::fs::symlink_metadata(from)?.is_dir() {
        std::fs::remove_dir_all(from)
    } else {
        std::fs::remove_file(from)
    }
}
