//! One change of the approval levels, the workspaces' changes of them or the Risk sizes table
//! at a time.
//!
//! `papote.set_security_settings` plans a confirmed change over the settings it reads, then
//! saves whole records built on that read: a level, a workspace's change of one, the whole
//! table. A change saved in between, by another conversation or by Settings, would be written
//! over. So the tool holds this lock from its read to its last write
//! ([`Engine::apply_security_settings_call`]), and every writer of those settings below takes
//! it too; a second one waits for the first rather than failing. Papote-wide, as the levels
//! and the table are; in memory.

use super::levels::{LevelEntry, RiskSizesView};
use super::{Engine, EngineError};
use crate::choice::ApprovalMode;
use crate::ids::WorkspaceSlug;
use crate::permission_items::{ApprovalLevel, LevelOverride, SizeRow};
use futures_util::lock::{Mutex as AsyncMutex, MutexGuard};

/// The lock of the security settings.
pub(super) type SecurityLock = AsyncMutex<()>;

/// Holds the security settings for one change; let go on drop.
pub(super) type SecurityEdit<'a> = MutexGuard<'a, ()>;

impl Engine {
    /// Holds the security settings for one change, waiting while another holds them.
    pub(super) async fn edit_security(&self) -> SecurityEdit<'_> {
        self.security_lock.lock().await
    }

    /// Saves `level` (an edit of a built-in level, or the person's own), as it is: its id
    /// well formed, its name and description of a sensible length, at most
    /// [`super::MAX_RULES`] rules. "Once a turn" is kept only on an Ask rule.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] when the level breaks one of those rules.
    pub async fn save_level(&self, level: ApprovalLevel) -> Result<LevelEntry, EngineError> {
        let _edit = self.edit_security().await;
        self.save_level_held(level).await
    }

    /// Takes a built-in level back to Papote's rows (**Reset to Papote's**). A custom level has
    /// nothing to go back to: [`EngineError::Invalid`].
    pub async fn reset_level(&self, id: &ApprovalMode) -> Result<LevelEntry, EngineError> {
        let _edit = self.edit_security().await;
        self.reset_level_held(id).await
    }

    /// Saves what `workspace` changes in a level: rows it adds and states it changes.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] for too many rows; [`EngineError::NotFound`] for a workspace or
    /// a level that is none.
    pub async fn save_level_override(
        &self,
        workspace: &WorkspaceSlug,
        change: LevelOverride,
    ) -> Result<LevelOverride, EngineError> {
        let _edit = self.edit_security().await;
        self.save_level_override_held(workspace, change).await
    }

    /// Takes `workspace`'s changes of the level `id` away (**Revert**); whether there were any.
    pub async fn delete_level_override(
        &self,
        workspace: &WorkspaceSlug,
        id: &ApprovalMode,
    ) -> Result<bool, EngineError> {
        let _edit = self.edit_security().await;
        self.delete_level_override_held(workspace, id).await
    }

    /// Keeps `rows` as the person's Risk sizes table, whole. A row sizes a value or a glob of
    /// a kind that a size can be set for, once: not a `plugin.grant`, which takes the size of
    /// what it wraps. A `tool` row overrides the size the tool's plugin declares (wiki:
    /// Permissions and approval levels › 3, Manifest).
    ///
    /// # Errors
    /// [`EngineError::Invalid`] for such a row, a repeated item or more than
    /// [`super::MAX_SIZE_ROWS`].
    pub async fn save_risk_sizes(&self, rows: Vec<SizeRow>) -> Result<RiskSizesView, EngineError> {
        let _edit = self.edit_security().await;
        self.save_risk_sizes_held(rows).await
    }

    /// Takes the whole table back to Papote's rows (**Reset**).
    pub async fn reset_risk_sizes(&self) -> Result<RiskSizesView, EngineError> {
        let _edit = self.edit_security().await;
        self.reset_risk_sizes_held().await
    }
}
