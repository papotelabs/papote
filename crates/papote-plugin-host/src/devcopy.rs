//! Dev copies (wiki: Updates and distribution › Local folders; Plugin runtime › Process
//! lifecycle): a plugin read from a local folder (every plugin today: `--plugins-dir` and, in a
//! debug build, the repository's `plugins/`) is never run from its folder. Each start (Reload
//! included) copies the files it runs into a folder of its own under the app data folder and
//! starts that copy, so rebuilding a plugin on Windows never hits a file the running one holds,
//! nor a folder held as its working folder.
//!
//! - **What is copied:** the files [`crate::named_files`] marks as run. `plugin.json`; a wasm
//!   backend's component (the runner reads it there; its compiled code is cached by content
//!   under `compiled/`, so a copy costs no compile); a native backend's program when the
//!   manifest names a file of the plugin (`./bin/tool`) and each argument naming a file of the
//!   plugin (`node main.mjs` copies `main.mjs`); and the views, which the shell is then served
//!   from the running copy. Nothing else: a native backend that loads more of its folder at
//!   run time (a `node_modules`) does not find it. An installed copy takes the same files and
//!   what the store page shows.
//! - **Where:** `<app data>/plugin-dev/<plugin id>/<pid>-<n>/`, named after the server's process
//!   as run folders are (`papote_process::run_folders`).
//! - **Pruned** once no process uses it: the copy is held by the task that reads its process's
//!   output, and removed when that ends (tried again for a moment, as a killed tree may hold
//!   files a few milliseconds on Windows). **Leftovers** of a server that crashed are removed
//!   when a host starts ([`sweep`]), sparing the copies of servers still running.
//!
//! - **Installed plugins too:** a plugin of `<app data>/plugins/<id>/<version>/` ([`crate::installed`])
//!   also starts from a dev copy, its read-only mark cleared on the copy. Its version folder is
//!   then never held by a process, so an Undo, a prune or a removal never meets a locked file.

use crate::named_files::run_files;
use papote_core::plugin::manifest::Manifest;
use papote_process::run_folders;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// The folder of the dev copies, under the app data folder.
pub(crate) const DEV_FOLDER: &str = "plugin-dev";

/// Numbers the copies this server makes.
static NEXT: AtomicU64 = AtomicU64::new(0);

/// One copy of a plugin's files, removed when dropped.
#[derive(Debug)]
pub(crate) struct DevCopy {
    dir: PathBuf,
}

impl DevCopy {
    /// The copy's folder: the plugin's folder for its process and views.
    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }
}

impl Drop for DevCopy {
    fn drop(&mut self) {
        let dir = std::mem::take(&mut self.dir);
        let remove = move || remove_folder(&dir);
        // Off the async threads when there are some; a failure is left for the next sweep.
        match tokio::runtime::Handle::try_current() {
            Ok(rt) => {
                rt.spawn_blocking(remove);
            }
            Err(_) => remove(),
        }
    }
}

/// Removes `dir`, trying again for two seconds; logs a folder it cannot remove.
fn remove_folder(dir: &Path) {
    for _ in 0..40 {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    eprintln!(
        "papote-server: cannot remove the plugin copy {}: left for the next start",
        dir.display()
    );
}

/// Copies the files of `m` a start runs from `source` into a new folder under `root`
/// (`<app data>/plugin-dev`). Blocking. A file that is missing, or leads outside `source`
/// (through a link), fails the copy: the plugin could not start from it either.
pub(crate) fn make(root: &Path, source: &Path, m: &Manifest) -> Result<DevCopy, String> {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = root
        .join(m.id.as_str())
        .join(run_folders::run_folder_name(n));
    let copy = DevCopy { dir };
    let fail = |what: &str, e: std::io::Error| format!("cannot copy {what} to run it: {e}");
    let source = source
        .canonicalize()
        .map_err(|e| fail("the plugin's folder", e))?;
    for file in run_files(&source, m) {
        let from = source
            .join(&file)
            .canonicalize()
            .map_err(|e| fail(&file, e))?;
        if !from.starts_with(&source) {
            return Err(format!("{file} leads outside the plugin's folder"));
        }
        let to = copy.dir.join(&file);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| fail(&file, e))?;
        }
        std::fs::copy(&from, &to).map_err(|e| fail(&file, e))?;
        // An installed version's files are read-only, and a copy keeps the mark: cleared, so
        // the copy can be removed when its process ends.
        crate::installed::set_writable(&to, true).map_err(|e| fail(&file, e))?;
    }
    std::fs::create_dir_all(&copy.dir).map_err(|e| fail("the plugin", e))?;
    Ok(copy)
}

/// Removes the copies under `root` left by servers no longer running (each plugin's folder
/// is swept as run folders are). Blocking.
pub(crate) fn sweep(root: &Path) {
    let Ok(plugins) = std::fs::read_dir(root) else {
        return;
    };
    for plugin in plugins.flatten() {
        let swept = run_folders::sweep(&plugin.path());
        for path in &swept.removed {
            eprintln!(
                "papote-server: removed the leftover plugin copy {}",
                path.display()
            );
        }
        for (path, e) in &swept.failed {
            eprintln!(
                "papote-server: cannot remove the leftover plugin copy {}: {e}",
                path.display()
            );
        }
    }
}

#[cfg(test)]
#[path = "devcopy_tests.rs"]
mod tests;

impl crate::host::Inner {
    /// The folder of the dev copies: `<app data>/plugin-dev/`, when the host knows the app data
    /// folder (it was given the sandbox); `None`: plugins run from their folders (a host in
    /// tests).
    pub(crate) fn dev_root(&self) -> Option<PathBuf> {
        Some(self.sandbox.as_ref()?.app_data.join(DEV_FOLDER))
    }

    /// A new dev copy of `slot`'s plugin to start, off the async threads; `None` without a
    /// [`crate::host::Inner::dev_root`].
    pub(crate) async fn dev_copy(
        &self,
        slot: &crate::host::Slot,
    ) -> Result<Option<std::sync::Arc<DevCopy>>, String> {
        let Some(root) = self.dev_root() else {
            return Ok(None);
        };
        let (source, manifest) = (slot.dir.clone(), slot.manifest.clone());
        tokio::task::spawn_blocking(move || make(&root, &source, &manifest))
            .await
            .map_err(|e| e.to_string())?
            .map(|copy| Some(std::sync::Arc::new(copy)))
    }

    /// Where `slot`'s views are read: its running process's copy, else its own folder.
    pub(crate) fn views_dir(&self, slot: &crate::host::Slot) -> PathBuf {
        let copy = crate::host::lock(&slot.state)
            .copy
            .as_ref()
            .and_then(std::sync::Weak::upgrade);
        copy.map_or_else(|| slot.dir.clone(), |c| c.dir().to_owned())
    }
}
