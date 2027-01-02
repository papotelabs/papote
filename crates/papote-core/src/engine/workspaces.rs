//! Creating, renaming and deleting workspaces (`workspace.create`, `.rename`, `.delete`), and
//! the `workspaces` topic that lists them, so every open window follows each change.
//!
//! A workspace's slug is set once, from its name ([`crate::slug`]); a rename changes the name
//! only. Deleting one keeps its conversations, moved to no workspace, and leaves its folder on
//! disk unless asked to move it to the system trash ([`crate::create_workspace::WorkspaceFolders`]).

use super::hold::Hold;
use super::{Engine, EngineError};
use crate::agent_default::AgentDefault;
use crate::conversation::{Conversation, ConversationState, Workspace, WorkspaceSettings};
use crate::delete_workspace::holds_other_workspaces;
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::path;
use crate::plugin::added::PluginGrant;
use crate::plugin::gateway::GatewayError;
use crate::plugin::permissions::HostOs;
use crate::plugin::root_paths::within;
use crate::slug::{numbered, slug_of};
use crate::store::ChangeSet;
use crate::view::{PatchOp, Topic, WorkspacesSnapshot};
use crate::workspace_entry::entry_of;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// How many times a creation reads the slugs again when another one took its slug meanwhile.
const CREATE_ATTEMPTS: u32 = 8;

/// A workspace name, trimmed; refused when nothing is left.
fn name_of(name: &str) -> Result<String, EngineError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(EngineError::Invalid("name must not be empty".into()));
    }
    Ok(name.to_owned())
}

impl Engine {
    /// The snapshot of `workspaces`: every workspace, keyed by slug.
    pub async fn workspaces_snapshot(&self) -> Result<WorkspacesSnapshot, EngineError> {
        let all = self.ports.store.workspaces().await?;
        let mut workspaces = std::collections::BTreeMap::new();
        for w in all {
            let slug = w.slug.clone();
            let entry = entry_of(&*self.ports.store, &*self.ports.plugins, w).await?;
            workspaces.insert(slug, Some(entry));
        }
        Ok(WorkspacesSnapshot { workspaces })
    }

    /// Creates a workspace named `name` (trimmed, not empty), with default settings and
    /// nothing added to it. Its slug comes from the name, with `-2`, `-3`, … when taken.
    ///
    /// A `folder` is taken as given: the caller (the server) has checked that it is an
    /// absolute path to an existing folder, which the core cannot. The plugin host is told
    /// the folder at once, as at start.
    pub async fn create_workspace(
        &self,
        name: &str,
        folder: Option<String>,
    ) -> Result<Workspace, EngineError> {
        let name = name_of(name)?;
        if folder.as_deref().is_some_and(|f| f.trim().is_empty()) {
            return Err(EngineError::Invalid("folder must be a path".into()));
        }
        for _ in 0..CREATE_ATTEMPTS {
            let slug = self.free_slug_for(&name).await?;
            // Held from the insert to the publish: a deletion of this slug still finishing (it
            // frees the slug before it removes the plugin files and publishes `null`) ends
            // first, so it never wipes the new workspace's files nor publishes over it. Nothing
            // below takes this hold; a slug taken meanwhile fails the insert and is tried anew.
            let _edit = self.edit_workspace(&slug).await;
            let ws = Workspace {
                slug,
                name: name.clone(),
                settings: WorkspaceSettings::default(),
                folder: folder.clone(),
                avatar: None,
            };
            if self.ports.store.insert_workspace(&ws).await? {
                // The slug was free, so whatever levels it has are left by a workspace deleted
                // before (its removal failed): cleared, never inherited. Done after the insert,
                // which holds the slug, so another creation's levels are never the ones cleared.
                // When it cannot be done the workspace is not kept.
                if let Err(e) = self.levels.delete_workspace(&ws.slug).await {
                    self.take_back(&ws.slug, "levels").await;
                    return Err(e.into());
                }
                // Likewise what the plugins kept on disk under the slug (a Terminal's ended tabs,
                // the Runner's approvals), left by a deletion that did not remove it.
                if let Err(why) = self.ports.plugins.forget_workspace_files(&ws.slug).await {
                    self.take_back(&ws.slug, "plugin files").await;
                    return Err(EngineError::Conflict(format!(
                        "the plugin files a deleted workspace {} left could not be removed: {why}",
                        ws.slug
                    )));
                }
                // The template's levels and Always deny list, the workspace's own from now on.
                // A store that seeds in the insert's transaction (SQLite) has done it already:
                // this copies nothing then. Not seeded, it reads Papote's four levels.
                if let Err(e) = self.levels.seed_workspace(&ws.slug).await {
                    eprintln!(
                        "papote-core: workspace {}: the template's approval levels could not be copied into it: {e}",
                        ws.slug
                    );
                }
                self.ports
                    .plugins
                    .set_workspace_folder(&ws.slug, ws.folder.as_ref().map(PathBuf::from));
                self.publish_workspace(&ws, true).await?;
                return Ok(ws);
            }
        }
        Err(EngineError::Busy)
    }

    /// Deletes the record of a workspace just created, whose leftover `what` failed to clear;
    /// a failure is only logged, the caller's error being the one to report.
    async fn take_back(&self, slug: &WorkspaceSlug, what: &str) {
        if let Err(undo) = self.delete_record(slug).await {
            eprintln!(
                "papote-core: workspace {slug}: it could not be taken back after its leftover {what} failed to clear: {undo}"
            );
        }
    }

    /// The slug a workspace named `name` would get now: derived from the name, with `-2`,
    /// `-3`, … when taken. Another creation may take it before this one is recorded.
    pub(super) async fn free_slug_for(&self, name: &str) -> Result<WorkspaceSlug, EngineError> {
        let base = slug_of(name).map_err(|e| EngineError::Invalid(e.to_string()))?;
        let taken: Vec<WorkspaceSlug> = self
            .ports
            .store
            .workspaces()
            .await?
            .into_iter()
            .map(|w| w.slug)
            .collect();
        free_slug(&base, &taken)
    }

    /// Gives a workspace a new display name (trimmed, not empty). The slug, and so every link
    /// to it, stays.
    pub async fn rename_workspace(
        &self,
        slug: &WorkspaceSlug,
        name: &str,
    ) -> Result<Workspace, EngineError> {
        let name = name_of(name)?;
        let _edit = self.edit_workspace(slug).await;
        let mut ws = self.workspace(slug).await?;
        ws.name = name;
        self.commit(crate::store::ChangeSet {
            workspaces: vec![ws.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_workspace(&ws, false).await?;
        Ok(ws)
    }

    /// Deletes a workspace. Its conversations move to no workspace, kept whole, as before a
    /// `conversation.move`; its added plugins, their grants, every row kept for it and its plugins'
    /// files ([`crate::plugin::PluginHost::forget_workspace_files`]) go; its plugin processes
    /// stop. Its folder on disk is left unless `delete_folder`: then it is
    /// moved to the system trash, never deleted for good.
    ///
    /// Refused with [`EngineError::WorkspaceRunning`] while a conversation in it has a turn
    /// running or waiting for a card, or is held by another action; [`EngineError::Busy`]
    /// while a change of its plugins is under way. Its conversations are held meanwhile, so
    /// no turn starts in one before it has moved. Every refusal comes before the folder is
    /// touched. With `delete_folder`, its plugin processes stop before the folder is trashed
    /// (they may hold files in it); when the trash refuses, they are added back and the call
    /// fails with [`EngineError::FolderNotTrashed`], the workspace kept whole. When the store
    /// then fails to delete it, its plugins are added back too (the log says its folder is in
    /// the trash). A workspace without a folder, or whose folder is gone, is deleted.
    ///
    /// It holds the workspace's record ([`Engine::edit_workspace`]) throughout, so a rename or
    /// a settings change waits, then finds it gone, rather than saving or publishing it again
    /// after its `null`.
    pub async fn delete_workspace(
        &self,
        slug: &WorkspaceSlug,
        delete_folder: bool,
    ) -> Result<(), EngineError> {
        let _edit = self.edit_workspace(slug).await;
        let ws = self.workspace(slug).await?;
        if let Some(folder) = ws.folder.as_deref().filter(|_| delete_folder) {
            self.refuse_others_inside(&ws, folder).await?;
        }
        let conversations = self.ports.store.conversations(slug).await?;
        let mut holds: Vec<Hold<'_>> = Vec::with_capacity(conversations.len());
        let mut running: Vec<ConversationId> = Vec::new();
        for conv in &conversations {
            let idle = matches!(
                conv.state,
                ConversationState::YourTurn | ConversationState::Done | ConversationState::Ended
            );
            match self.hold(&conv.id) {
                Ok(hold) if idle => holds.push(hold),
                _ => running.push(conv.id.clone()),
            }
        }
        // An automation's run going there is a turn in progress too, in a conversation no
        // listing shows.
        running.extend(self.unattended_going_in(slug));
        if !running.is_empty() {
            return Err(EngineError::WorkspaceRunning {
                workspace: slug.clone(),
                conversations: running,
            });
        }
        let _plugins = self.gateway.hold_for_deletion(slug).map_err(|e| match e {
            GatewayError::Busy => EngineError::Busy,
            other => EngineError::Conflict(other.to_string()),
        })?;
        let trashed = match ws.folder.as_deref().filter(|_| delete_folder) {
            Some(folder) => Some((folder, self.trash_folder(slug, folder).await?)),
            None => None,
        };
        let deleted = self.delete_record(slug).await;
        if let (Err(e), Some((folder, added))) = (&deleted, trashed) {
            // Still recorded: its plugins run again, and the log says where its folder went.
            eprintln!(
                "papote-core: workspace {slug}: its folder {folder} was moved to the trash, but  the workspace could not be deleted: {e}"
            );
            self.ports.plugins.set_added(slug, added);
        }
        let (defaults, mut moved) = deleted?;
        // A moved conversation leaves its working folder (a worktree of the workspace's
        // folder): kept, it would run in a folder of a workspace that is gone.
        let mut left = Vec::new();
        for conv in moved.iter_mut().filter(|c| c.working_folder.is_some()) {
            conv.leave_working_folder();
            self.forget_folder(&conv.id);
            left.push(conv.clone());
        }
        if !left.is_empty()
            && let Err(e) = self
                .commit(ChangeSet {
                    conversations: left,
                    ..Default::default()
                })
                .await
        {
            eprintln!(
                "papote-core: workspace {slug}: the working folders of its moved conversations could not be cleared: {e}"
            );
        }
        // Its levels and Always deny list go with it (a SQLite store removed them with its
        // rows already). Left behind, a new workspace of the same slug would find them.
        if let Err(e) = self.levels.delete_workspace(slug).await {
            eprintln!(
                "papote-core: workspace {slug}: its approval levels could not be removed: {e}"
            );
        }
        self.ports.plugins.set_added(slug, Vec::new());
        self.ports.plugins.set_workspace_folder(slug, None);
        // Its browser tabs close, with their shares: no view shows them any more, and a
        // workspace made again under the slug starts with none.
        for tab in self.browser.close_workspace(slug).await {
            self.origins.tabs.forget_tab(tab);
        }
        // Its plugins are stopped: what they kept on disk goes too (a Terminal's tabs, the
        // Runner's history and approvals). What fails to go, a creation of the slug removes.
        if let Err(why) = self.ports.plugins.forget_workspace_files(slug).await {
            eprintln!(
                "papote-core: workspace {slug}: its plugin files could not be removed: {why}"
            );
        }
        self.publish_deletion(slug, &moved, defaults.keys());
        Ok(())
    }

    /// Deletes the record of workspace `slug`: its agent defaults as they were, for the views,
    /// and its conversations, moved to no workspace.
    async fn delete_record(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<(BTreeMap<String, AgentDefault>, Vec<Conversation>), EngineError> {
        let defaults = self.ports.store.agent_defaults(slug).await?;
        let now = self.ports.clock.now();
        let moved = self
            .ports
            .store
            .delete_workspace(slug, now)
            .await?
            .ok_or_else(|| {
                EngineError::not_found(
                    crate::not_found::NotFoundReason::UnknownWorkspace,
                    format!("workspace {slug}"),
                )
            })?;
        Ok((defaults, moved))
    }

    /// Refuses to trash `folder`, the folder of `ws`, when another workspace's folder is it or
    /// lies inside it (a parent folder, the home folder): the trash would take that
    /// workspace's files too. Lexical, on Windows regardless of letter case.
    pub(super) async fn refuse_others_inside(
        &self,
        ws: &Workspace,
        folder: &str,
    ) -> Result<(), EngineError> {
        let others: Vec<String> = self
            .ports
            .store
            .workspaces()
            .await?
            .into_iter()
            .filter(|w| w.slug != ws.slug)
            .filter(|w| {
                w.folder
                    .as_deref()
                    .is_some_and(|f| within(Path::new(f), Path::new(folder), HostOs::current()))
            })
            .map(|w| w.name)
            .collect();
        if others.is_empty() {
            return Ok(());
        }
        Err(EngineError::Conflict(holds_other_workspaces(
            &ws.name, &others,
        )))
    }

    /// Stops the workspace's plugin processes, which may hold files in `folder`, then moves
    /// `folder` to the trash. When the trash refuses, the plugins are added back as they were.
    /// Returns them, to add back if the deletion fails after the trash.
    async fn trash_folder(
        &self,
        slug: &WorkspaceSlug,
        folder: &str,
    ) -> Result<Vec<PluginGrant>, EngineError> {
        let added = self.ports.store.added_plugins(slug).await?;
        self.ports.plugins.set_added(slug, Vec::new());
        if let Err(e) = self.folders.trash(folder).await {
            self.ports.plugins.set_added(slug, added);
            return Err(EngineError::FolderNotTrashed {
                workspace: slug.clone(),
                message: e.to_string(),
            });
        }
        Ok(added)
    }

    /// Publishes a deleted workspace: each moved header on its own topic and on
    /// `conversations`; on the workspace's topic, each conversation and agent default gone
    /// (`null`), so a copy the server still holds of it is empty; `null` on `workspaces`.
    fn publish_deletion<'a>(
        &self,
        slug: &WorkspaceSlug,
        moved: &[Conversation],
        agents: impl Iterator<Item = &'a String>,
    ) {
        for conv in moved {
            self.publish_conversation(conv);
        }
        let none = Option::<()>::None;
        let mut ops: Vec<PatchOp> = moved
            .iter()
            .map(|c| PatchOp::set(path!["conversations", c.id.to_string()], &none))
            .collect();
        ops.extend(agents.map(|a| PatchOp::set(path!["agentDefaults", a.clone()], &none)));
        if !ops.is_empty() {
            self.ports
                .sink
                .publish(&Topic::Workspace(slug.clone()), ops);
        }
        self.ports.sink.publish(
            &Topic::Workspaces,
            vec![PatchOp::set(path!["workspaces", slug.to_string()], &none)],
        );
    }

    /// Publishes a workspace's record on `workspaces` and its name on its own topic; `all`
    /// adds its settings, folder and avatar there too (a creation, whose slug may have had a
    /// topic before).
    pub(super) async fn publish_workspace(
        &self,
        ws: &Workspace,
        all: bool,
    ) -> Result<(), EngineError> {
        let mut ops = vec![PatchOp::set(path!["workspace", "name"], &ws.name)];
        if all {
            ops.push(PatchOp::set(path!["workspace", "settings"], &ws.settings));
            ops.push(PatchOp::set(path!["workspace", "folder"], &ws.folder));
            ops.push(PatchOp::set(path!["workspace", "avatar"], &ws.avatar));
        }
        self.ports
            .sink
            .publish(&Topic::Workspace(ws.slug.clone()), ops);
        self.publish_in_list(ws).await
    }

    /// Publishes a workspace's whole entry (its record and its plugins) on `workspaces`.
    pub(super) async fn publish_in_list(&self, ws: &Workspace) -> Result<(), EngineError> {
        let entry = entry_of(&*self.ports.store, &*self.ports.plugins, ws.clone()).await?;
        self.ports.sink.publish(
            &Topic::Workspaces,
            vec![PatchOp::set(
                path!["workspaces", ws.slug.to_string()],
                &entry,
            )],
        );
        Ok(())
    }
}

/// The first of `base`, `base-2`, `base-3`, … not in `taken`.
fn free_slug(base: &WorkspaceSlug, taken: &[WorkspaceSlug]) -> Result<WorkspaceSlug, EngineError> {
    // One more than there are workspaces always leaves a free one.
    let last = u32::try_from(taken.len())
        .unwrap_or(u32::MAX)
        .saturating_add(1);
    for n in 1..=last {
        let slug = numbered(base, n).map_err(|e| EngineError::Invalid(e.to_string()))?;
        if !taken.contains(&slug) {
            return Ok(slug);
        }
    }
    Err(EngineError::Busy)
}
