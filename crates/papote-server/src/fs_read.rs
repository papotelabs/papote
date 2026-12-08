//! The file selector's reads of the disk, blocking (the methods run them in `spawn_blocking`):
//! a folder's entries sorted and capped, one path checked, the drives, and the walk that
//! refuses links on a plugin's behalf (wiki: File selector › How a plugin's call is limited to
//! its grants).

use crate::fs_rpc::{FsEntry, FsErrorData, FsErrorReason, FsKind};
use papote_core::plugin::granted_roots::is_network_path;
use papote_core::time::Timestamp;
use std::collections::BTreeSet;
use std::fs::{FileType, Metadata};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Most links read one after another to see where a link leads before following it.
const MAX_HOPS: usize = 8;
/// How long the top of the shell's browser waits for the drives to answer.
const DRIVE_WAIT: Duration = Duration::from_secs(2);

/// How links are treated: followed in the shell's use; in a plugin's, never entered and
/// listed as `other`, as its runner refuses them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Links {
    /// The shell's use.
    Follow,
    /// A plugin's use.
    Refuse,
}

/// `path` in the form to show: separators and `.` parts made the OS's own, a trailing
/// separator dropped, and on Windows a verbatim drive (`\\?\C:\x`) shown as `C:\x`.
pub(crate) fn normalise(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Prefix(p) => match p.kind() {
                Prefix::VerbatimDisk(d) => out.push(format!("{}:", char::from(d))),
                _ => out.push(p.as_os_str()),
            },
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Refuses `path` when the walk from `root` to it, component by component, meets a link or a
/// junction (`outside-grant`), or when its resolved form leaves the resolved root. `path` lies
/// inside `root` lexically (checked before). The root itself may be a link: the runner opens
/// it as granted. A component that does not exist is `not-found`.
///
/// Answers the canonical path that was checked: read from it, not from `path` again, so a
/// link swapped in after the check is not followed by name ([`list_within`]).
pub(crate) fn walk(root: &Path, path: &Path) -> Result<PathBuf, FsErrorData> {
    let mut at = root.to_path_buf();
    for part in path.components().skip(root.components().count()) {
        at.push(part);
        let meta = std::fs::symlink_metadata(&at).map_err(|e| FsErrorData::io(&e))?;
        if is_link(&meta.file_type()) {
            return Err(FsErrorData::of(FsErrorReason::OutsideGrant));
        }
    }
    let real_root = root.canonicalize().map_err(|e| FsErrorData::io(&e))?;
    let real = path.canonicalize().map_err(|e| FsErrorData::io(&e))?;
    if real.starts_with(&real_root) {
        Ok(real)
    } else {
        Err(FsErrorData::of(FsErrorReason::OutsideGrant))
    }
}

/// A symbolic link or a junction: std reads both as links on Windows (name surrogates).
fn is_link(t: &FileType) -> bool {
    t.is_symlink()
}

/// What `path` is, with its size and date, links treated as `links` says.
pub(crate) fn stat(
    path: &Path,
    links: Links,
) -> Result<(FsKind, Option<u64>, Option<Timestamp>), FsErrorData> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| FsErrorData::io(&e))?;
    let (kind, meta) = describe(path, meta, links);
    let size = (kind == FsKind::File)
        .then(|| meta.as_ref().map(Metadata::len))
        .flatten();
    Ok((kind, size, meta.as_ref().and_then(modified)))
}

/// The kind of an entry from its own metadata (not followed), and the metadata its size and
/// date come from: the target's when a link is followed.
fn describe(path: &Path, own: Metadata, links: Links) -> (FsKind, Option<Metadata>) {
    let t = own.file_type();
    if is_link(&t) {
        return match links {
            Links::Refuse => (FsKind::Other, None),
            Links::Follow => match followed(path) {
                Some(m) => (kind_of(&m.file_type()), Some(m)),
                None => (FsKind::Other, None),
            },
        };
    }
    (kind_of(&t), Some(own))
}

/// The metadata of what the link `path` leads to, or `None` when it cannot be read or may lead
/// to a network share ([`reaches_network`]): following it would have Windows authenticate to
/// that host with the person's NTLM credentials (wiki: Threat model, UNC paths).
fn followed(path: &Path) -> Option<Metadata> {
    if reaches_network(path) {
        return None;
    }
    std::fs::metadata(path).ok()
}

/// Whether the link `path` leads, itself or through the links its target is (up to
/// [`MAX_HOPS`]), to a network path. The targets are only read, never followed; a chain too long
/// or unreadable counts as leading there. A folder link in the middle of a target's path is not
/// looked into.
pub(crate) fn reaches_network(path: &Path) -> bool {
    let mut at = path.to_path_buf();
    for _ in 0..MAX_HOPS {
        let Ok(target) = std::fs::read_link(&at) else {
            return true;
        };
        if is_network_target(&target) {
            return true;
        }
        // An absolute target replaces the folder; a relative one is read from the link's.
        at = match at.parent() {
            Some(dir) => dir.join(&target),
            None => target,
        };
        match std::fs::symlink_metadata(&at) {
            Ok(m) if is_link(&m.file_type()) => {}
            _ => return false,
        }
    }
    true
}

/// A link target naming a network share (`\\host\share`, `\\?\UNC\host\share`) or a device
/// (`\\.\pipe\x`). A verbatim disk (`\\?\C:\x`, as Windows reads an absolute link back) is local.
fn is_network_target(target: &Path) -> bool {
    match target.components().next() {
        Some(Component::Prefix(p)) => {
            !matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        }
        _ => is_network_path(&target.to_string_lossy()),
    }
}

fn kind_of(t: &FileType) -> FsKind {
    if t.is_dir() {
        FsKind::Folder
    } else if t.is_file() {
        FsKind::File
    } else {
        FsKind::Other
    }
}

fn modified(m: &Metadata) -> Option<Timestamp> {
    let ms = m
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis();
    i64::try_from(ms).ok().map(Timestamp)
}

/// One entry as read from the folder, before the cap.
struct Found {
    name: String,
    folder: bool,
    hidden: bool,
}

/// The entries of the folder `path`: hidden ones only when `hidden`, folders first then by
/// name, the first `cap` kept, with how many were left out. Only the kept ones are looked at
/// further (size, date, a link's target), so a huge folder costs one read of its names.
pub(crate) fn list(
    path: &Path,
    links: Links,
    hidden: bool,
    cap: usize,
) -> Result<(Vec<FsEntry>, u32), FsErrorData> {
    list_from(path, links, hidden, cap, false)
}

/// [`list`] for a plugin: `path` is walked from `root` ([`walk`]) and the folder read is the
/// canonical one the walk checked, never `path` by name again. A program with write access to
/// the grant could swap a checked subfolder for a junction between the walk and the read; the
/// folder is therefore resolved once more after `read_dir` has opened it, and refused
/// (`outside-grant`) if it no longer is the one checked.
pub(crate) fn list_within(
    root: &Path,
    path: &Path,
    hidden: bool,
    cap: usize,
) -> Result<(Vec<FsEntry>, u32), FsErrorData> {
    let real = walk(root, path)?;
    list_walked(&real, hidden, cap)
}

/// The listing of a folder [`walk`] checked, confirmed again once opened.
fn list_walked(real: &Path, hidden: bool, cap: usize) -> Result<(Vec<FsEntry>, u32), FsErrorData> {
    list_from(real, Links::Refuse, hidden, cap, true)
}

/// [`list`], with `confirm` having the folder resolved again after it is opened: it must
/// still be `path` itself (a canonical path), not a link to somewhere else.
fn list_from(
    path: &Path,
    links: Links,
    hidden: bool,
    cap: usize,
    confirm: bool,
) -> Result<(Vec<FsEntry>, u32), FsErrorData> {
    let meta = std::fs::metadata(path).map_err(|e| FsErrorData::io(&e))?;
    if !meta.is_dir() {
        return Err(FsErrorData::of(FsErrorReason::NotAFolder));
    }
    let opened = std::fs::read_dir(path).map_err(|e| FsErrorData::io(&e))?;
    if confirm {
        let still = path.canonicalize().map_err(|e| FsErrorData::io(&e))?;
        let linked = std::fs::symlink_metadata(path).map_err(|e| FsErrorData::io(&e))?;
        if still != path || is_link(&linked.file_type()) {
            return Err(FsErrorData::of(FsErrorReason::OutsideGrant));
        }
    }
    let mut found = Vec::new();
    for entry in opened {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        let own = entry.metadata().ok();
        let is_hidden = name.starts_with('.') || own.as_ref().is_some_and(hidden_attribute);
        if is_hidden && !hidden {
            continue;
        }
        let folder = match &own {
            Some(m) if is_link(&m.file_type()) => {
                links == Links::Follow && followed(&entry.path()).is_some_and(|m| m.is_dir())
            }
            Some(m) => m.is_dir(),
            None => false,
        };
        found.push(Found {
            name,
            folder,
            hidden: is_hidden,
        });
    }
    let more = sort_and_cap(&mut found, cap);
    let entries = found
        .into_iter()
        .map(|f| {
            let at = path.join(&f.name);
            let (kind, size, modified) = stat(&at, links).unwrap_or((FsKind::Other, None, None));
            FsEntry {
                link: std::fs::symlink_metadata(&at).is_ok_and(|m| is_link(&m.file_type())),
                name: f.name,
                kind,
                hidden: f.hidden,
                size,
                modified,
            }
        })
        .collect();
    Ok((entries, more))
}

/// Folders first, then by name on its Unicode lowercase form (no locale: the shell re-sorts
/// what it shows with its collator), then by the name itself; keeps `cap` and returns how
/// many went.
fn sort_and_cap(found: &mut Vec<Found>, cap: usize) -> u32 {
    found.sort_by_cached_key(|f| (!f.folder, f.name.to_lowercase(), f.name.clone()));
    let more = found.len().saturating_sub(cap);
    found.truncate(cap);
    u32::try_from(more).unwrap_or(u32::MAX)
}

#[cfg(windows)]
fn hidden_attribute(m: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    m.file_attributes() & (HIDDEN | SYSTEM) != 0
}

#[cfg(not(windows))]
fn hidden_attribute(_: &Metadata) -> bool {
    false
}

/// The top of the shell's browser: the drives that exist on Windows (`C:\`), `/` elsewhere.
pub(crate) fn top() -> Vec<FsEntry> {
    let roots: Vec<String> = if cfg!(windows) {
        let letters = ('A'..='Z').map(|d| format!("{d}:\\")).collect();
        answering(letters, |d| Path::new(d).is_dir(), DRIVE_WAIT)
    } else {
        vec!["/".to_owned()]
    };
    roots.into_iter().map(folder_entry).collect()
}

/// The `drives` that are folders, each looked at on a thread of its own and all waited for at
/// most `wait`: a disconnected network drive can take the SMB timeout (tens of seconds) to
/// answer, which would hold the person's file selector and a blocking thread. One that has not
/// answered is left out, and not looked at again until its look ends. In the order given.
fn answering(drives: Vec<String>, is_folder: fn(&str) -> bool, wait: Duration) -> Vec<String> {
    static LOOKING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let looking = || {
        LOOKING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    let (tell, told) = mpsc::channel();
    let mut asked = 0;
    for drive in &drives {
        if !looking().insert(drive.clone()) {
            continue;
        }
        let (tell, name) = (tell.clone(), drive.clone());
        let look = std::thread::Builder::new().spawn(move || {
            let there = is_folder(&name);
            looking().remove(&name);
            let _ = tell.send((name, there));
        });
        match look {
            Ok(_) => asked += 1,
            Err(_) => {
                looking().remove(drive);
            }
        }
    }
    let until = Instant::now() + wait;
    let mut there = BTreeSet::new();
    for _ in 0..asked {
        match told.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok((drive, true)) => {
                there.insert(drive);
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    drives.into_iter().filter(|d| there.contains(d)).collect()
}

/// A folder named by its whole path (an entry of a top list).
pub(crate) fn folder_entry(name: String) -> FsEntry {
    FsEntry {
        name,
        kind: FsKind::Folder,
        link: false,
        hidden: false,
        size: None,
        modified: None,
    }
}

#[cfg(test)]
#[path = "fs_read_tests.rs"]
pub(crate) mod tests;
