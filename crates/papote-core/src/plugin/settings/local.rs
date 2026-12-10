//! Settings kept on this computer, in Papote's own store, never in the workspace's settings
//! file: today the absolute folder settings ([`super::folder`]), whose value is a path of this
//! disk that a clone must not bring and a teammate's machine would not have.
//!
//! The settings service writes them and tells the host ([`crate::plugin::PluginHost::set_local_settings`]),
//! which resolves them with the file's values ([`super::resolve::resolve_with`]).

use crate::ids::WorkspaceSlug;
use crate::store::StoreError;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One plugin setting kept on this computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalSetting {
    /// The plugin's id.
    pub plugin: String,
    /// The setting's key.
    pub key: String,
    /// Its value, as saved (checked against the schema when saved and again when resolved).
    pub value: Value,
}

/// Where the local settings are kept: the person's SQLite store, in memory in the fakes. Per
/// workspace. An implementation drops a plugin's entries when the plugin leaves the
/// workspace's added list ([`crate::store::Store::set_added_plugins`] without it) and when the
/// workspace is deleted, so a plugin added again starts without them.
#[async_trait]
pub trait LocalSettingStore: Send + Sync {
    /// Every local setting in `workspace`, by plugin then key.
    async fn local_settings(
        &self,
        workspace: &WorkspaceSlug,
    ) -> Result<Vec<LocalSetting>, StoreError>;

    /// Sets `key` of `plugin` in `workspace` to `value`, or removes it (`None`).
    async fn set_local_setting(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: Option<Value>,
    ) -> Result<(), StoreError>;
}
