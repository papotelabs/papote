//! One change of the approval levels, the Always deny lists or the Risk sizes table at a time.
//!
//! `papote.set_security_settings` plans a confirmed change over the settings it reads, then
//! saves whole records built on that read: a level, an Always deny list, the whole table. A
//! change saved in between, by another conversation or by Settings, would be written over. So
//! the tool holds this lock from its read to its last write
//! ([`Engine::apply_security_settings_call`]), and every writer of those settings below takes
//! it too; a second one waits for the first rather than failing. Papote-wide, for every
//! workspace and the template; in memory.

use super::levels::LevelEntry;
use super::risk_sizes::RiskSizesView;
use super::{Engine, EngineError};
use crate::approval_levels::LevelScope;
use crate::choice::ApprovalMode;
use crate::permission_items::{ApprovalLevel, Item, SizeRow};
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

    /// Saves `level` in `scope` (an edit of a built-in level, or the person's own), as it is:
    /// its id well formed, its name and description of a sensible length, at most
    /// [`super::MAX_RULES`] rules. "Once a turn" is kept only on an Ask rule.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] when the level breaks one of those rules;
    /// [`EngineError::NotFound`] for a workspace that is none.
    pub async fn save_level(
        &self,
        scope: &LevelScope,
        level: ApprovalLevel,
    ) -> Result<LevelEntry, EngineError> {
        let _edit = self.edit_security().await;
        self.save_level_held(scope, level).await
    }

    /// Takes a built-in level of `scope` back to Papote's own rows (**Reset**), never the
    /// template's. A custom level has nothing to go back to: [`EngineError::Invalid`].
    pub async fn reset_level(
        &self,
        scope: &LevelScope,
        id: &ApprovalMode,
    ) -> Result<LevelEntry, EngineError> {
        let _edit = self.edit_security().await;
        self.reset_level_held(scope, id).await
    }

    /// Keeps `items` as the Always deny list of `scope`, whole, each once: refused with no
    /// card whatever the level says, below the locked rows only. Answers the list as saved.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] for more than [`super::MAX_RULES`] items;
    /// [`EngineError::NotFound`] for a workspace that is none.
    pub async fn save_always_deny(
        &self,
        scope: &LevelScope,
        items: Vec<Item>,
    ) -> Result<Vec<Item>, EngineError> {
        let _edit = self.edit_security().await;
        self.save_always_deny_held(scope, items).await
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
