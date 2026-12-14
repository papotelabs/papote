//! Creating and deleting workspaces in [`super::MemoryStore`], as the SQLite store does, and
//! [`FakeWorkspaceFolders`], the folder trash `workspace.delete` asks for.

use super::{Tables, lock};
use crate::conversation::{Conversation, Workspace};
use crate::create_workspace::{
    FolderError, FolderPlan, MadeFolder, NoWorkspaceFolders, WorkspaceFolders,
};
use crate::ids::WorkspaceSlug;
use crate::store::StoreError;
use crate::time::Timestamp;
use async_trait::async_trait;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

impl Tables {
    /// Saves `workspace` unless its slug is taken; whether it was saved.
    pub(super) fn insert_workspace(&mut self, workspace: &Workspace) -> bool {
        if self.workspaces.contains_key(&workspace.slug) {
            return false;
        }
        self.workspaces
            .insert(workspace.slug.clone(), workspace.clone());
        true
    }

    /// Moves the workspace's conversations to none and removes it with what is kept for it;
    /// the moved headers not pending deletion, or `None` for an unknown workspace.
    pub(super) fn delete_workspace(
        &mut self,
        slug: &WorkspaceSlug,
        at: Timestamp,
    ) -> Option<Vec<Conversation>> {
        self.workspaces.remove(slug)?;
        self.added_plugins.remove(slug);
        self.agent_defaults.retain(|(s, _), _| s != slug);
        self.presets.retain(|(s, _), _| s != slug);
        let mut moved = Vec::new();
        for conv in self.conversations.values_mut() {
            if conv.workspace.as_ref() == Some(slug) {
                conv.workspace = None;
                conv.updated_at = at;
                if !self.deleted.contains_key(&conv.id) {
                    moved.push(conv.clone());
                }
            }
        }
        Some(moved)
    }
}

/// The server's folder work for `workspace.delete`: records each folder it is asked to trash,
/// and answers `refuse` when set. It makes no folder (`papote.create_workspace` refused, as
/// [`crate::create_workspace::NoWorkspaceFolders`] does).
#[derive(Debug, Default)]
pub struct FakeWorkspaceFolders {
    /// What `trash` answers, every time; `None`: the folder is trashed.
    pub refuse: Mutex<Option<FolderError>>,
    trashed: Mutex<Vec<String>>,
}

impl FakeWorkspaceFolders {
    /// The folders trashed so far, in order (a refused one is not among them).
    pub fn trashed(&self) -> Vec<String> {
        lock(&self.trashed).clone()
    }
}

#[async_trait]
impl WorkspaceFolders for FakeWorkspaceFolders {
    async fn root(&self) -> Option<String> {
        None
    }

    async fn make(&self, plan: &FolderPlan) -> Result<MadeFolder, FolderError> {
        NoWorkspaceFolders.make(plan).await
    }

    async fn discard(&self, _made: &MadeFolder) {}

    async fn trash(&self, path: &str) -> Result<(), FolderError> {
        if let Some(e) = lock(&self.refuse).clone() {
            return Err(e);
        }
        lock(&self.trashed).push(path.to_owned());
        Ok(())
    }
}

/// Test knobs of [`super::MemoryStore`] around workspaces.
#[derive(Debug, Default)]
pub(super) struct Knobs {
    fail_deletes: AtomicBool,
    pause_reads: AtomicBool,
    fail_purges: AtomicBool,
}

impl Knobs {
    /// A store error when purges are set to fail.
    pub(super) fn refuse_purge(&self) -> Result<(), StoreError> {
        if self.fail_purges.load(Ordering::SeqCst) {
            return Err(StoreError::Backend(
                "purge_conversation: failing on purpose".into(),
            ));
        }
        Ok(())
    }

    /// A store error when deletes are set to fail.
    pub(super) fn refuse_delete(&self) -> Result<(), StoreError> {
        if self.fail_deletes.load(Ordering::SeqCst) {
            return Err(StoreError::Backend(
                "delete_workspace: failing on purpose".into(),
            ));
        }
        Ok(())
    }

    /// Lets the other futures run once, when reads are set to pause: called after a read, so
    /// what was read may be stale by the time it is returned.
    pub(super) async fn pause(&self) {
        if !self.pause_reads.load(Ordering::SeqCst) {
            return;
        }
        let mut yielded = false;
        std::future::poll_fn(|cx| {
            if yielded {
                return std::task::Poll::Ready(());
            }
            yielded = true;
            cx.waker().wake_by_ref();
            std::task::Poll::Pending
        })
        .await;
    }
}

impl super::MemoryStore {
    /// Makes `delete_workspace` fail (`true`) or delete again (`false`).
    pub fn fail_workspace_deletes(&self, on: bool) {
        self.knobs.fail_deletes.store(on, Ordering::SeqCst);
    }

    /// Makes reads of a workspace record, of its presets and of its added plugins wait once for
    /// the other futures (`true`), so two changes run at once interleave between their read and
    /// their write.
    pub fn pause_reads(&self, on: bool) {
        self.knobs.pause_reads.store(on, Ordering::SeqCst);
    }

    /// Makes `purge_conversation` fail, removing nothing (`true`), or remove again (`false`).
    pub fn fail_purges(&self, on: bool) {
        self.knobs.fail_purges.store(on, Ordering::SeqCst);
    }
}
