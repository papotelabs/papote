//! What the plugins keep on disk for a workspace, keyed by its slug: every plugin's data folder
//! (`<app data>/plugin-data/<ws>/`) and cache folder (`plugin-cache/<ws>/`), as
//! [`Sandbox::data_dir`] and [`Sandbox::cache_dir`] place them. Removed when the workspace is
//! deleted, and when a new workspace takes its slug
//! ([`papote_core::plugin::PluginHost::forget_workspace_files`]): left there, a workspace of the
//! same name would open the deleted one's Terminal tabs, Runner history and approvals.
//!
//! The removal first waits, at most [`STOP_WAIT`], for the processes of the plugins removed from
//! the workspace to be gone ([`Stopping`]): on Unix a stopped process is given its grace to end on
//! its own, and one still writing its data folder would leave files behind, or hold them open.

use crate::host::{Host, lock};
use crate::installed::tree::remove_tree;
use crate::sandbox::Sandbox;
use papote_core::ids::WorkspaceSlug;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::watch;

/// The longest the removal waits for the stopped processes: more than Unix's grace of 5 s.
pub(crate) const STOP_WAIT: Duration = Duration::from_secs(10);

/// The processes of plugins removed from each workspace ([`crate::added`]), each its
/// `Client::gone` signal, kept until it is gone.
#[derive(Default)]
pub(crate) struct Stopping(Mutex<HashMap<WorkspaceSlug, Vec<watch::Receiver<bool>>>>);

impl Stopping {
    /// Keeps `gone`, a process of `ws` being stopped; those of `ws` already gone are dropped.
    pub(crate) fn add(&self, ws: &WorkspaceSlug, gone: watch::Receiver<bool>) {
        let mut all = lock(&self.0);
        let list = all.entry(ws.clone()).or_default();
        list.retain(|g| !*g.borrow() && g.has_changed().is_ok());
        list.push(gone);
    }

    /// Takes the processes of `ws` still being stopped.
    fn take(&self, ws: &WorkspaceSlug) -> Vec<watch::Receiver<bool>> {
        lock(&self.0).remove(ws).unwrap_or_default()
    }
}

impl Sandbox {
    /// The folders of every plugin of `ws`: its data folders' parent, then its cache folders'.
    pub fn workspace_dirs(&self, ws: &WorkspaceSlug) -> [PathBuf; 2] {
        [
            self.app_data.join("plugin-data").join(ws.as_str()),
            self.app_data.join("plugin-cache").join(ws.as_str()),
        ]
    }
}

impl Host {
    /// Removes [`Sandbox::workspace_dirs`] of `ws` once its stopped plugin processes are gone
    /// (waited for [`STOP_WAIT`] at most, then removed all the same), off the async threads,
    /// each tried again for a second (a process just gone may still hold a file on Windows); a
    /// link is removed, never followed, and a folder not there is fine. Both are tried; the
    /// error names each that stays. A host without a sandbox keeps no such folder.
    pub(crate) async fn forget_files_of(&self, ws: &WorkspaceSlug) -> Result<(), String> {
        let stopping = self.inner.stopping.take(ws);
        let Some(sandbox) = self.inner.sandbox.as_ref() else {
            return Ok(());
        };
        let count = stopping.len();
        let all_gone = async move {
            for mut gone in stopping {
                // An error: its supervisor's task is gone, and the process with it.
                let _ = gone.wait_for(|gone| *gone).await;
            }
        };
        if tokio::time::timeout(STOP_WAIT, all_gone).await.is_err() {
            eprintln!(
                "papote-plugin-host: workspace {ws}: of its {count} stopped plugin processes, some were not gone after {} s: its plugin files are removed all the same",
                STOP_WAIT.as_secs()
            );
        }
        let dirs = sandbox.workspace_dirs(ws);
        tokio::task::spawn_blocking(move || {
            let failed: Vec<String> = dirs
                .iter()
                .filter_map(|dir| {
                    remove_tree(dir)
                        .err()
                        .map(|e| format!("{}: {e}", dir.display()))
                })
                .collect();
            match failed.is_empty() {
                true => Ok(()),
                false => Err(failed.join("; ")),
            }
        })
        .await
        .map_err(|e| format!("the removal stopped: {e}"))?
    }
}

#[cfg(test)]
#[path = "workspace_files_tests.rs"]
mod tests;
