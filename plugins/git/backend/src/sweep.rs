//! Deletes a worktree's folder that `git worktree remove` could not, or left behind: on Windows,
//! a `node_modules` that pnpm built from directory junctions (many of them dangling) stops git's
//! recursive delete with "Directory not empty", after git has already unregistered the worktree.
//!
//! The walk never follows a link. A symbolic link or a junction is removed as a link: remove-file,
//! then remove-dir (a junction, or a directory symlink on Windows, is a folder entry). A folder is
//! first removed as it is, which takes an empty folder or a link and never what a link points to;
//! only a folder refused as **not empty**, and not readable as a link, is walked into. So a link
//! the runtime reports as a folder (a junction seen through `wasi:filesystem`) is still deleted as
//! a link, its target untouched.
//!
//! The same code runs in the component (`std::fs` over `wasi:filesystem`, on `/workspace/...`)
//! and natively in the tests (on the lab's folder).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Why a folder could not be deleted, with the entry that stopped it, relative to the folder
/// (`/`-separated; empty for the folder itself).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stuck {
    /// A program holds that file or folder open: a sharing violation, as a native error says it.
    Held(String),
    /// Access to it was refused. Through `wasi:filesystem` a sharing violation arrives so too
    /// (`access`, seen on Windows with Papote's runner), as does a read-only file the runtime
    /// cannot make writable: the component cannot tell them apart.
    Denied(String),
    /// Any other failure, said in words.
    Failed(String, String),
}

/// Windows' `ERROR_SHARING_VIOLATION` and `ERROR_LOCK_VIOLATION`, as a native error gives them.
const SHARING_VIOLATION: i32 = 32;
const LOCK_VIOLATION: i32 = 33;
/// How many times a folder still not empty after its listing was deleted is listed again: a
/// listing read while its entries are deleted may end early.
const PASSES: usize = 3;

fn held(error: &std::io::Error) -> bool {
    error.kind() == ErrorKind::ResourceBusy || (cfg!(windows) && matches!(error.raw_os_error(), Some(SHARING_VIOLATION | LOCK_VIOLATION)))
}

/// Deletes `root` and everything in it without following a link; Ok when it is gone, already
/// gone included.
pub fn remove_tree(root: &Path) -> Result<(), Stuck> {
    let walk = Walk { root: root.to_path_buf() };
    match std::fs::symlink_metadata(root) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        _ => walk.entry(root),
    }
}

/// Every link inside `root` (a symbolic link or a junction, or an entry that cannot be read, which
/// a dangling junction may be), relative to it and `/`-separated, never walked into. Git for
/// Windows walks a junction as a folder and deletes what it points to, so these go before git
/// deletes the folder.
pub fn links(root: &Path) -> Result<Vec<String>, Stuck> {
    let walk = Walk { root: root.to_path_buf() };
    let mut out = Vec::new();
    walk.collect(root, &mut out)?;
    Ok(out)
}

/// Removes the links `names` (as [`links`] gives them) inside `root`, as links: never what they
/// point to. A name already gone is removed.
pub fn remove_links(root: &Path, names: &[String]) -> Result<(), Stuck> {
    let walk = Walk { root: root.to_path_buf() };
    for name in names {
        let path = name.split('/').filter(|s| !s.is_empty() && *s != "." && *s != "..").fold(root.to_path_buf(), |p, s| p.join(s));
        if path == root {
            continue;
        }
        walk.link(&path).map_err(|e| walk.stuck(&path, &e))?;
    }
    Ok(())
}

struct Walk {
    root: PathBuf,
}

impl Walk {
    fn name(&self, path: &Path) -> String {
        let rest = path.strip_prefix(&self.root).unwrap_or(path);
        rest.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
    }

    fn stuck(&self, path: &Path, error: &std::io::Error) -> Stuck {
        let name = self.name(path);
        if held(error) {
            Stuck::Held(name)
        } else if error.kind() == ErrorKind::PermissionDenied {
            Stuck::Denied(name)
        } else {
            Stuck::Failed(name, error.to_string())
        }
    }

    /// Deletes one entry of any kind.
    fn entry(&self, path: &Path) -> Result<(), Stuck> {
        let meta = match std::fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            // An entry that cannot even be read (a dangling junction a runtime will not stat):
            // removed as a link, or reported.
            Err(e) => return self.link(path).map_err(|_| self.stuck(path, &e)),
        };
        if meta.file_type().is_symlink() {
            return self.link(path).map_err(|e| self.stuck(path, &e));
        }
        if !meta.is_dir() {
            return self.file(path);
        }
        // Takes an empty folder, a junction or a directory link, never what a link points to.
        match std::fs::remove_dir(path) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) if e.kind() == ErrorKind::DirectoryNotEmpty => {}
            Err(e) => return Err(self.stuck(path, &e)),
        }
        // A link reported as a folder is never walked into.
        if std::fs::read_link(path).is_ok() {
            return Err(Stuck::Failed(self.name(path), "it is a link that could not be removed".to_owned()));
        }
        // The whole listing is read before anything in it is deleted; listed again while the
        // folder is still not empty.
        for pass in 1..=PASSES {
            for child in self.listing(path)? {
                self.entry(&child)?;
            }
            match std::fs::remove_dir(path).or_else(gone) {
                Ok(()) => return Ok(()),
                Err(e) if e.kind() == ErrorKind::DirectoryNotEmpty && pass < PASSES => {}
                Err(e) => return Err(self.stuck(path, &e)),
            }
        }
        Ok(())
    }

    /// The entries of the folder `path`, read to the end before the caller changes any.
    fn listing(&self, path: &Path) -> Result<Vec<PathBuf>, Stuck> {
        let entries = std::fs::read_dir(path).map_err(|e| self.stuck(path, &e))?;
        entries.map(|entry| entry.map(|e| e.path()).map_err(|e| self.stuck(path, &e))).collect()
    }

    /// Adds the links under the folder `path` to `out`.
    fn collect(&self, path: &Path, out: &mut Vec<String>) -> Result<(), Stuck> {
        for child in self.listing(path)? {
            match std::fs::symlink_metadata(&child) {
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() && std::fs::read_link(&child).is_err() => self.collect(&child, out)?,
                Ok(meta) if !meta.is_dir() && !meta.file_type().is_symlink() => {}
                // A link, a folder that reads as a link, or an entry that cannot be read.
                _ => out.push(self.name(&child)),
            }
        }
        Ok(())
    }

    /// Removes a link as a link: a file link, else a folder one (a junction).
    fn link(&self, path: &Path) -> std::io::Result<()> {
        std::fs::remove_file(path).or_else(gone).or_else(|_| std::fs::remove_dir(path).or_else(gone))
    }

    /// Removes a file; on Windows, a read-only one is made writable first.
    fn file(&self, path: &Path) -> Result<(), Stuck> {
        let Err(first) = std::fs::remove_file(path).or_else(gone) else { return Ok(()) };
        if first.kind() == ErrorKind::PermissionDenied && clear_read_only(path) {
            return std::fs::remove_file(path).or_else(gone).map_err(|e| self.stuck(path, &e));
        }
        Err(self.stuck(path, &first))
    }
}

/// Clears Windows' read-only attribute of a file about to be deleted; true when it was set and is
/// now cleared. Windows only: there it is an attribute that stops a delete, and clearing it grants
/// no one anything. A Unix system deletes a read-only file as it is (its folder's mode decides),
/// and `wasi:filesystem` has no way to change a mode, so nothing is widened there.
#[cfg(windows)]
fn clear_read_only(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return false };
    let mut permissions = meta.permissions();
    if !permissions.readonly() {
        return false;
    }
    #[allow(clippy::permissions_set_readonly_false, reason = "Windows' read-only attribute of a file about to be deleted")]
    permissions.set_readonly(false); // NOSONAR: Windows only, on a file deleted next; no mode bits are widened
    std::fs::set_permissions(path, permissions).is_ok()
}

#[cfg(not(windows))]
fn clear_read_only(_path: &Path) -> bool {
    false
}

/// An entry already gone is removed.
fn gone(error: std::io::Error) -> std::io::Result<()> {
    if error.kind() == ErrorKind::NotFound { Ok(()) } else { Err(error) }
}
