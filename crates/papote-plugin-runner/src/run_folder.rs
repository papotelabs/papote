//! The folders a program's run is given: its `cwd` and the folders in its `env`. Named by the
//! plugin as it sees them (`/workspace/src`), they are found in a pre-open by the text
//! ([`Broker::locate`]), then checked on disk: once links are followed they must still lie in
//! that pre-open. A symlink or junction under `/workspace` would otherwise take the run
//! outside the grant, while the Activity log records it as inside.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use papote_core::plugin::sandbox::Access;

use crate::broker::Broker;

/// What a run's folder must be on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    /// An existing folder: a `cwd`.
    Existing,
    /// A folder, or nothing yet below an existing folder: an `env` value such as a tool's
    /// cache (`CARGO_HOME=/cache/cargo`), which the tool makes on its first run.
    MayBeMade,
}

impl Broker {
    /// The host folder of `guest` for a program's run, `need` saying whether it must exist,
    /// with every link below the pre-open resolved; `None` when it is not in a pre-open with
    /// `access`, is not a folder, or leads outside its pre-open. The pre-open itself must
    /// still be the folder opened at start ([`Broker::check_pinned`]): the check below its
    /// root would pass against whatever a link put in its place.
    pub async fn host_folder(
        self: &Arc<Self>,
        guest: &str,
        access: Access,
        need: Folder,
    ) -> Option<PathBuf> {
        let (preopen, path) = self.locate(guest, access)?;
        let (root, name) = (preopen.host.clone(), preopen.guest.clone());
        let broker = self.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(why) = broker.check_pinned(&root, &name) {
                eprintln!("runner: {why}");
                return None;
            }
            folder_inside(&root, &path, need)
        })
        .await
        .ok()
        .flatten()
    }
}

/// `path`, under the pre-open `root` by its text, as `root` joined with the rest once links
/// are followed, when that stays under `root`. The part of `path` that exists, links
/// included, is resolved; below it only names that exist as nothing at all may follow (a
/// dangling link is refused), and only with [`Folder::MayBeMade`]. Blocking.
fn folder_inside(root: &Path, path: &Path, need: Folder) -> Option<PathBuf> {
    let real_root = std::fs::canonicalize(root).ok()?;
    let mut existing = path;
    let mut missing = Vec::new();
    loop {
        match std::fs::symlink_metadata(existing) {
            Ok(_) => break,
            Err(e) if e.kind() == ErrorKind::NotFound && need == Folder::MayBeMade => {
                missing.push(existing.file_name()?.to_owned());
                existing = existing.parent()?;
            }
            Err(_) => return None,
        }
    }
    let real = std::fs::canonicalize(existing).ok()?;
    let rest = real.strip_prefix(&real_root).ok()?;
    if !std::fs::metadata(&real).ok()?.is_dir() {
        return None;
    }
    let mut out = root.join(rest);
    out.extend(missing.iter().rev());
    Some(out)
}

#[cfg(test)]
#[path = "run_folder_tests.rs"]
mod tests;
