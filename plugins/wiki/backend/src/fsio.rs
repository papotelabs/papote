//! The wiki's file operations, with `std::fs`
//! (a component is synchronous, one message at a time): a read that tells a missing file apart, a
//! write through a temporary file renamed over the file, the removal of a page with the folders it
//! leaves empty, and the walk of the pages' folder. Each failure is a sentence naming the file
//! relative to the workspace.

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::layout::Layout;

/// The file's content, or `None` if there is no such file.
pub fn read_bytes(layout: &Layout, file: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("failed to read {}: {error}", layout.shown(file))),
    }
}

/// The text of the page file `path`, or `None` when it is not there.
pub fn read_page_text(layout: &Layout, path: &Path) -> Result<Option<String>, String> {
    let Some(bytes) = read_bytes(layout, path)? else {
        return Ok(None);
    };
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| format!("{} is not UTF-8 text", layout.shown(path)))
}

/// Whether the file is there and holds more than blanks, without reading more than it must: a
/// page's `written` in a listing (wiki: Wiki plugin › Backend, "written from the file's size").
pub fn has_text(path: &Path) -> bool {
    match std::fs::metadata(path) {
        Ok(metadata) if metadata.len() == 0 => false,
        // A small file is read: blanks alone are not a page written.
        Ok(metadata) if metadata.len() <= 64 => std::fs::read(path).is_ok_and(|bytes| bytes.iter().any(|b| !b.is_ascii_whitespace())),
        Ok(_) => true,
        Err(_) => false,
    }
}

/// Writes `contents` beside `file` and renames it over it: a write cut off part-way then leaves
/// the previous file intact. Creates the folders the file is in.
pub fn replace_file(layout: &Layout, file: &Path, contents: &[u8]) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|error| format!("failed to create {}: {error}", layout.shown(dir)))?;
    }
    let (staging, mut staged) = create_staging(layout, file)?;
    if let Err(error) = staged.write_all(contents).and_then(|()| staged.flush()) {
        drop(staged);
        let _ = std::fs::remove_file(&staging);
        return Err(format!("failed to write {}: {error}", layout.shown(&staging)));
    }
    drop(staged);
    std::fs::rename(&staging, file).map_err(|error| {
        let _ = std::fs::remove_file(&staging);
        format!("failed to replace {}: {error}", layout.shown(file))
    })
}

/// How many random names are tried for a staging file before giving up.
const STAGING_TRIES: usize = 16;

/// A new, empty staging file beside `file`, named `<file>.<random>.tmp` and created with
/// `create_new`: never a file that is already there (another writer's staging file, or a link
/// left in the way).
fn create_staging(layout: &Layout, file: &Path) -> Result<(PathBuf, std::fs::File), String> {
    for _ in 0..STAGING_TRIES {
        let mut name = file.as_os_str().to_owned();
        name.push(format!(".{:016x}.tmp", random_suffix()));
        let staging = PathBuf::from(name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&staging) {
            Ok(opened) => return Ok((staging, opened)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("failed to write {}: {error}", layout.shown(&staging))),
        }
    }
    Err(format!("failed to write {}: no free temporary name", layout.shown(file)))
}

/// A number that differs from one call to the next and from one process to another: `RandomState`
/// is seeded by the system's random source.
fn random_suffix() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u64(CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    hasher.finish()
}

/// Removes a page, and the folders it leaves empty. Best effort: the index no longer lists it, so
/// a page that stays is only a file left behind, which is logged.
pub fn remove_page(layout: &Layout, page: &str) {
    let file = layout.page_file(page);
    match std::fs::remove_file(&file) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            eprintln!("wiki: failed to remove {}, a page no doc lists: {error}", layout.shown(&file));
            return;
        }
        _ => {}
    }
    remove_empty_folders(layout, &file);
}

/// Removes the folders above `file`, up to the pages' folder (kept), while they are empty.
pub fn remove_empty_folders(layout: &Layout, file: &Path) {
    let root = layout.pages_dir();
    let mut dir = file.parent();
    while let Some(folder) = dir.filter(|folder| folder.starts_with(&root) && *folder != root) {
        // Fails, as it should, while the folder holds anything else.
        if std::fs::remove_dir(folder).is_err() {
            break;
        }
        dir = folder.parent();
    }
}

/// Every page under the pages' folder, in path order: each `.md` file, in folders at any depth,
/// `/`-separated and relative to the folder that holds the pages' folder, as the index names pages.
pub fn pages_on_disk(layout: &Layout) -> Result<Vec<String>, String> {
    let mut pages = Vec::new();
    let mut folders = vec![(layout.pages_dir(), layout.pages_name().to_owned())];
    while let Some((folder, relative)) = folders.pop() {
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("failed to list {}: {error}", layout.shown(&folder))),
        };
        for entry in entries {
            let entry = entry.map_err(|error| format!("failed to list {}: {error}", layout.shown(&folder)))?;
            let path = format!("{relative}/{}", entry.file_name().to_string_lossy());
            let kind = entry
                .file_type()
                .map_err(|error| format!("failed to read {}: {error}", layout.shown(&entry.path())))?;
            if kind.is_dir() {
                folders.push((entry.path(), path));
            } else if kind.is_file() && layout.page_path(&path).is_ok() {
                pages.push(path);
            }
        }
    }
    pages.sort();
    Ok(pages)
}
