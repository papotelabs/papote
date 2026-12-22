//! The disk side of `papote.create_workspace` ([`WorkspaceFolders`]): the "New workspaces go
//! in" folder from [`General`], an empty folder made, an existing one checked as
//! `workspace.create` checks it, or a repository cloned ([`crate::git_clone`]).
//!
//! A new or cloned workspace's folder may exist only if it is empty. Whatever a failure leaves
//! (a folder made for it, a half-done clone) is removed before the error is answered; a folder
//! that was there, empty, is emptied again instead. `workspace.delete` moves a workspace's
//! folder to the system trash through it too ([`crate::folder_trash`]).

use crate::general::General;
use crate::git_clone::{self, CLONE_TIMEOUT};
use async_trait::async_trait;
use papote_core::background::{BackgroundBegin, BackgroundRegistry, PapotePart};
use papote_core::create_workspace::{
    Cleanup, FolderError, FolderPlan, MadeFolder, WorkspaceFolders,
};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Where git is looked for when a clone is asked.
#[derive(Debug, Clone, Default)]
pub enum GitSearch {
    /// This process's `PATH`, read at each clone (git installed meanwhile is found).
    #[default]
    ProcessPath,
    /// This `PATH` value (tests: an empty one has no git).
    Path(OsString),
}

/// [`WorkspaceFolders`] on this computer's disk.
pub struct DiskWorkspaceFolders {
    general: Arc<General>,
    git: GitSearch,
    clone_timeout: Duration,
    /// Where a clone shows while it runs.
    background: Arc<BackgroundRegistry>,
}

impl DiskWorkspaceFolders {
    /// Folders under `general`'s "New workspaces go in", git looked for as `git` says.
    pub fn new(general: Arc<General>, git: GitSearch) -> Self {
        Self {
            general,
            git,
            clone_timeout: CLONE_TIMEOUT,
            background: BackgroundRegistry::detached(),
        }
    }

    /// Shows each clone in `background`'s tray while it runs.
    pub fn with_background(mut self, background: Arc<BackgroundRegistry>) -> Self {
        self.background = background;
        self
    }

    async fn clone_into(&self, url: &str, path: &str) -> Result<MadeFolder, FolderError> {
        let search = match &self.git {
            GitSearch::ProcessPath => std::env::var_os("PATH"),
            GitSearch::Path(p) => Some(p.clone()),
        };
        let git = blocking(move || git_clone::locate_git(search.as_ref()))
            .await?
            .ok_or(FolderError::GitMissing)?;
        let target = PathBuf::from(path);
        let cleanup = blocking({
            let target = target.clone();
            move || prepare_target(&target, false)
        })
        .await??;
        let made = MadeFolder {
            path: path.to_owned(),
            cleanup,
        };
        // The folder's name, never the URL: an address may carry a credential.
        let name = target.file_name().unwrap_or_default().to_string_lossy();
        let shown =
            BackgroundBegin::papote(PapotePart::Server, "Cloning a repository").with_detail(name);
        let _shown = self.background.scope(shown);
        if let Err(e) = git_clone::clone(&git, url, &target, self.clone_timeout).await {
            self.discard(&made).await;
            return Err(FolderError::Failed(e.to_string()));
        }
        Ok(made)
    }
}

#[async_trait]
impl WorkspaceFolders for DiskWorkspaceFolders {
    async fn root(&self) -> Option<String> {
        self.general
            .view()
            .new_workspaces_folder_now()
            .map(str::to_owned)
    }

    async fn make(&self, plan: &FolderPlan) -> Result<MadeFolder, FolderError> {
        match plan {
            FolderPlan::Open { path } => match crate::workspace_folder::problem(path).await {
                Some(why) => Err(FolderError::Refused(why)),
                None => Ok(MadeFolder {
                    path: path.clone(),
                    cleanup: Cleanup::Keep,
                }),
            },
            FolderPlan::New { path } => {
                let target = PathBuf::from(path);
                let cleanup = blocking(move || prepare_target(&target, true)).await??;
                Ok(MadeFolder {
                    path: path.clone(),
                    cleanup,
                })
            }
            FolderPlan::Clone { url, path } => self.clone_into(url, path).await,
        }
    }

    async fn discard(&self, made: &MadeFolder) {
        let path = PathBuf::from(&made.path);
        let cleanup = made.cleanup;
        let done = blocking(move || match cleanup {
            Cleanup::Keep => Ok(()),
            Cleanup::Remove => remove_tree(&path),
            Cleanup::Empty => empty(&path),
        })
        .await;
        if let Err(e) | Ok(Err(e)) = done.map_err(|e| e.to_string()) {
            eprintln!("papote-server: {} could not be cleaned up: {e}", made.path);
        }
    }

    async fn trash(&self, path: &str) -> Result<(), FolderError> {
        let path = PathBuf::from(path);
        blocking(move || crate::folder_trash::trash_folder(&path)).await?
    }
}

/// Runs `f` off the async threads; a panic there is a failure.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, FolderError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| FolderError::Failed(format!("the folder could not be checked: {e}")))
}

/// Checks that `target` is free for a new or cloned workspace: absent, or an empty folder.
/// `make` creates it when absent (a clone lets git create it); its parents are made either
/// way. Answers how to undo it.
fn prepare_target(target: &Path, make: bool) -> Result<Cleanup, FolderError> {
    let shown = target.display();
    match std::fs::metadata(target) {
        Ok(m) if !m.is_dir() => Err(FolderError::Refused(format!(
            "{shown} already exists and is not a folder; choose another name or path"
        ))),
        Ok(_) => {
            let mut entries = std::fs::read_dir(target)
                .map_err(|e| FolderError::Refused(format!("{shown} cannot be read: {e}")))?;
            match entries.next() {
                None => Ok(Cleanup::Empty),
                Some(_) => Err(FolderError::Refused(format!(
                    "{shown} already exists and is not empty; choose another name or path, \
or open it as an existing folder"
                ))),
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let made = match (make, target.parent()) {
                (true, _) => std::fs::create_dir_all(target),
                (false, Some(parent)) => std::fs::create_dir_all(parent),
                (false, None) => Ok(()),
            };
            made.map_err(|e| FolderError::Failed(format!("{shown} could not be created: {e}")))?;
            Ok(Cleanup::Remove)
        }
        Err(e) => Err(FolderError::Refused(format!("{shown} cannot be read: {e}"))),
    }
}

/// Removes `path` and everything in it; absent is done. A few tries, since on Windows a killed
/// git may still hold a file for a moment, and git's objects are read-only.
fn remove_tree(path: &Path) -> Result<(), String> {
    let mut last = String::new();
    for attempt in 0..3 {
        match std::fs::remove_dir_all(path) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => last = e.to_string(),
        }
        clear_read_only(path);
        std::thread::sleep(Duration::from_millis(200 * (attempt + 1)));
    }
    Err(last)
}

/// Removes everything in `path`, keeping the folder.
fn empty(path: &Path) -> Result<(), String> {
    let entries = std::fs::read_dir(path).map_err(|e| e.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let p = entry.path();
        match entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            true => remove_tree(&p)?,
            false => std::fs::remove_file(&p).map_err(|e| e.to_string())?,
        }
    }
    Ok(())
}

/// Clears the read-only mark of every file under `path` (Windows only: there it is a flag,
/// not the Unix permission bits, which this would widen).
#[cfg(windows)]
fn clear_read_only(path: &Path) {
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        // Never through a link: a symbolic link or a junction (a reparse point) may lead out
        // of the folder being cleared. The link itself is left as it is.
        let Ok(meta) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if is_link(&meta) {
            continue;
        }
        if meta.is_dir() {
            clear_read_only(&p);
        } else {
            let mut perms = meta.permissions();
            if perms.readonly() {
                // A Windows attribute only (see the cfg): no permission bit is widened.
                #[allow(
                    clippy::permissions_set_readonly_false,
                    reason = "Windows' read-only attribute, not Unix mode bits"
                )]
                perms.set_readonly(false);
                let _ = std::fs::set_permissions(&p, perms);
            }
        }
    }
}

/// Whether `meta` is of a link: a symbolic link or any other reparse point (a junction).
#[cfg(windows)]
fn is_link(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    meta.file_type().is_symlink() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn clear_read_only(_path: &Path) {}

#[cfg(test)]
#[path = "workspace_folders_tests.rs"]
mod tests;
