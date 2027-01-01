//! The plugin files side of [`FakePlugins`]: each [`PluginHost::forget_workspace_files`] recorded,
//! and a failure a test turns on.
//!
//! [`PluginHost::forget_workspace_files`]: super::PluginHost::forget_workspace_files

use super::fake::FakePlugins;
use crate::ids::WorkspaceSlug;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

/// What the fake keeps of the workspaces whose plugin files were forgotten.
#[derive(Debug, Default)]
pub struct FakeWorkspaceFiles {
    forgotten: Mutex<Vec<WorkspaceSlug>>,
    fail: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl FakeWorkspaceFiles {
    /// Records `ws`; fails, recording nothing, while [`FakePlugins::fail_forgetting_files`] is on.
    pub(crate) fn forget(&self, ws: &WorkspaceSlug) -> Result<(), String> {
        if self.fail.load(Ordering::SeqCst) {
            return Err("forget_workspace_files: failing on purpose".into());
        }
        lock(&self.forgotten).push(ws.clone());
        Ok(())
    }
}

impl FakePlugins {
    /// Each workspace whose plugin files were forgotten, in order.
    pub fn forgotten_files(&self) -> Vec<WorkspaceSlug> {
        lock(&self.workspace_files.forgotten).clone()
    }

    /// Makes [`super::PluginHost::forget_workspace_files`] fail (`true`) or succeed (`false`).
    pub fn fail_forgetting_files(&self, on: bool) {
        self.workspace_files.fail.store(on, Ordering::SeqCst);
    }
}
