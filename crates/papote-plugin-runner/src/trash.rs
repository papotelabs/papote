//! `papote:trash` (wiki: Plugin sandbox › `papote:trash`, decisions 8 and 28 of the Files
//! plugin): moves a file or folder inside a read-write pre-open to the system trash, and puts it
//! back.
//!
//! A component cannot reach the trash through `wasi:filesystem` (it only unlinks), so the runner
//! does it, and **never deletes for good**: when the system trash fails the item stays where it
//! is and the error is answered.
//!
//! **Undo works on every OS** because the runner keeps its own copy (decision 28): before the
//! move, an item of at most [`UNDO_MAX_BYTES`] is copied under
//! `<app data>/undo/<workspace>/<plugin>/<token>/`, a folder no pre-open reaches (the start
//! refuses a root that contains the app data), and kept [`UNDO_LIFE`]. `restore` moves that copy
//! back, so it does not depend on the trash's own restore; the item is therefore **also left in
//! the OS trash**, which the person may empty. The tokens live in memory, for the runner's run:
//! the folder is removed at start ([`Undo::clear_leftovers`]), and an expired copy is removed on
//! the next call.
//!
//! The limits are constants (wiki: Plugin sandbox › `papote:trash`): an item's cap, the life
//! of a copy, and [`UNDO_TOTAL_BYTES`], what the copies of one runner may hold together.

mod calls;
mod place;
mod system;
#[cfg(test)]
mod tests;
mod tree;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

pub use calls::{restore_token, trash_guest};
use place::Folder;
use tree::{check_chain, copy_tree, hold_parent, io_failure, measure, remove_dir};

/// How long an undo copy is kept (10 minutes).
pub const UNDO_LIFE: Duration = Duration::from_secs(10 * 60);

/// The largest item an undo copy is kept for (256 MiB). Over it, the item is trashed with no
/// token.
pub const UNDO_MAX_BYTES: u64 = 256 * 1024 * 1024;

/// What the undo copies of one runner hold together at most (1 GiB): to keep a new copy, the
/// oldest are dropped first, so a plugin trashing large files again and again cannot fill the
/// disk with copies.
pub const UNDO_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;

/// Why a call failed; the WIT `trash-error`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Not inside a read-write pre-open, or the pre-open's root itself, or through a link.
    NotGranted(String),
    /// Nothing at the path.
    NotFound(String),
    /// A volume with no trash.
    Unsupported(String),
    /// `restore`: something is at the original place now.
    Exists(String),
    /// `restore`: the token is unknown or its copy expired.
    Expired,
    /// Anything else.
    Failed(String),
}

/// Moves `path` to the system trash; the real one is [`system_trash`], tests give their own.
pub type Mover<'a> = &'a dyn Fn(&Path) -> Result<(), Failure>;

/// An undo copy kept.
#[derive(Debug, Clone)]
struct Kept {
    /// The guest path, for messages.
    guest: String,
    /// The pre-open's host folder.
    preopen: PathBuf,
    /// Where the item was.
    original: PathBuf,
    /// The token's folder, removed with the copy.
    dir: PathBuf,
    /// The copy: the item inside `dir`.
    copy: PathBuf,
    /// Its size.
    bytes: u64,
    made: Instant,
}

/// The undo copies of one plugin in one workspace.
#[derive(Debug)]
pub struct Undo {
    root: PathBuf,
    life: Duration,
    max_bytes: u64,
    /// What the copies may hold together ([`UNDO_TOTAL_BYTES`]).
    total_bytes: u64,
    counter: AtomicU64,
    items: Mutex<HashMap<String, Kept>>,
}

impl Undo {
    /// Copies go under `root`. Touches nothing.
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            life: UNDO_LIFE,
            max_bytes: UNDO_MAX_BYTES,
            total_bytes: UNDO_TOTAL_BYTES,
            counter: AtomicU64::new(0),
            items: Mutex::default(),
        }
    }

    /// As [`Undo::new`], with other limits.
    #[cfg(test)]
    fn with_limits(root: PathBuf, life: Duration, max_bytes: u64) -> Self {
        Self {
            life,
            max_bytes,
            ..Self::new(root)
        }
    }

    /// Removes the whole undo folder of this plugin: the copies of a previous run, whose tokens
    /// are gone. Nothing there is not an error.
    pub fn clear_leftovers(&self) {
        if let Err(e) = std::fs::remove_dir_all(&self.root)
            && e.kind() != io::ErrorKind::NotFound
        {
            eprintln!("runner: cannot clear {}: {e}", self.root.display());
        }
    }

    fn items(&self) -> std::sync::MutexGuard<'_, HashMap<String, Kept>> {
        self.items.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Removes the copies past their life.
    fn sweep(&self) {
        let expired: Vec<Kept> = {
            let mut items = self.items();
            let tokens: Vec<String> = items
                .iter()
                .filter(|(_, k)| k.made.elapsed() >= self.life)
                .map(|(t, _)| t.clone())
                .collect();
            tokens.iter().filter_map(|t| items.remove(t)).collect()
        };
        for kept in expired {
            remove_dir(&kept.dir);
        }
    }

    /// Drops the oldest copies until `bytes` more fit in what the copies may hold together.
    fn make_room(&self, bytes: u64) {
        let dropped: Vec<Kept> = {
            let mut items = self.items();
            let mut held: u64 = items.values().map(|k| k.bytes).sum();
            let mut oldest: Vec<(Instant, String)> =
                items.iter().map(|(t, k)| (k.made, t.clone())).collect();
            oldest.sort();
            let mut dropped = Vec::new();
            for (_, token) in oldest {
                if held.saturating_add(bytes) <= self.total_bytes {
                    break;
                }
                if let Some(kept) = items.remove(&token) {
                    held = held.saturating_sub(kept.bytes);
                    dropped.push(kept);
                }
            }
            dropped
        };
        for kept in dropped {
            remove_dir(&kept.dir);
        }
    }

    fn new_token(&self) -> String {
        let n = self.counter.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let digest = Sha256::digest(format!(
            "{nanos}:{n}:{}:{}",
            std::process::id(),
            self.root.display()
        ));
        digest.iter().take(16).fold(String::new(), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        })
    }

    /// Copies `item` for an undo, or `None` when it is over the cap, holds anything but plain
    /// files and folders (a link is not copied), or cannot be copied: it is then trashed with
    /// no undo.
    fn keep(&self, guest: &str, preopen: &Path, item: &Path) -> Option<(String, Kept)> {
        let bytes = measure(item, self.max_bytes)?;
        self.make_room(bytes);
        let token = self.new_token();
        let dir = self.root.join(&token);
        let copy = dir.join(item.file_name()?);
        std::fs::create_dir_all(&dir).ok()?;
        if let Err(e) = copy_tree(item, &copy) {
            eprintln!("runner: no undo copy of {guest}: {e}");
            remove_dir(&dir);
            return None;
        }
        let kept = Kept {
            guest: guest.to_owned(),
            preopen: preopen.to_owned(),
            original: item.to_owned(),
            dir,
            copy,
            bytes,
            made: Instant::now(),
        };
        Some((token, kept))
    }

    /// Moves `item` (the host path of the guest path `guest`, inside the pre-open `preopen`) to
    /// the trash through `mover`, after an undo copy when it fits the cap. Answers the token of
    /// the copy, or none when no copy was kept.
    ///
    /// # Errors
    /// [`Failure::NotGranted`] for the pre-open itself or a path through a link,
    /// [`Failure::NotFound`] for no item, and what `mover` answers; then nothing is kept.
    pub fn trash(
        &self,
        guest: &str,
        preopen: &Path,
        item: &Path,
        mover: Mover<'_>,
    ) -> Result<Option<String>, Failure> {
        check_chain(guest, preopen, item, true)?;
        if let Err(e) = std::fs::symlink_metadata(item) {
            return Err(io_failure(guest, &e));
        }
        self.sweep();
        let kept = self.keep(guest, preopen, item);
        if let Err(e) = mover(item) {
            if let Some((_, kept)) = &kept {
                remove_dir(&kept.dir);
            }
            return Err(e);
        }
        Ok(kept.map(|(token, kept)| {
            self.items().insert(token.clone(), kept);
            token
        }))
    }

    /// The pre-open's host folder and the original host path of `token`, for the report.
    pub fn place(&self, token: &str) -> Option<(PathBuf, PathBuf)> {
        let items = self.items();
        let kept = items.get(token)?;
        Some((kept.preopen.clone(), kept.original.clone()))
    }

    /// Puts the item of `token` back where it was, from the copy, and drops the token.
    ///
    /// # Errors
    /// [`Failure::Expired`] for an unknown or expired token, [`Failure::Exists`] when anything
    /// is at the original place (nothing is overwritten; the token stays), [`Failure::NotGranted`]
    /// when a folder on the way became a link, [`Failure::Failed`] when the move fails.
    pub fn restore(&self, token: &str) -> Result<(), Failure> {
        self.sweep();
        let Some(kept) = self.items().get(token).cloned() else {
            return Err(Failure::Expired);
        };
        check_chain(&kept.guest, &kept.preopen, &kept.original, false)?;
        if std::fs::symlink_metadata(&kept.original).is_ok() {
            return Err(Failure::Exists(kept.guest));
        }
        let (parent, name) = (kept.original.parent(), kept.original.file_name());
        let (Some(parent), Some(name)) = (parent, name) else {
            return Err(Failure::NotGranted(format!(
                "{} is the folder itself: it cannot be put back",
                kept.guest
            )));
        };
        std::fs::create_dir_all(parent).map_err(|e| io_failure(&kept.guest, &e))?;
        // The folder it goes into is held open, checked to lie inside the pre-open, and every
        // name is made through it ([`place::move_into`]): a link swapped in after the check
        // above, or while the item is placed, cannot redirect it. One swapped in after the move
        // keeps the undo copy.
        let (held, real) = hold_parent(&kept.guest, &kept.preopen, parent)?;
        let into = held.file().map_err(|e| io_failure(&kept.guest, &e))?;
        let verify =
            || std::fs::canonicalize(parent).is_ok_and(|now| now == real) && held.still_at(&real);
        place::move_into(&kept.copy, Folder::root(into, &real), name, &verify).map_err(|e| {
            // Something came to the original place meanwhile: it is kept, and so is the token.
            if e.kind() == io::ErrorKind::AlreadyExists {
                Failure::Exists(kept.guest.clone())
            } else {
                io_failure(&kept.guest, &e)
            }
        })?;
        remove_dir(&kept.dir);
        self.items().remove(token);
        Ok(())
    }
}
