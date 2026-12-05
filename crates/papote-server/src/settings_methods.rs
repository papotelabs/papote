//! The `plugin.settings*` methods: a plugin's settings in a workspace, for its settings page
//! (wiki: Plugin manifest, 8. Settings), through the core's
//! [`papote_core::plugin::settings::service::SettingsService`]. Each answers the plugin's
//! [`SettingsPage`] after it; the topic `workspace/<slug>/plugins` carries the same `settings`
//! in the plugin's view (`["plugins", id, "settings"]`), so an open page follows hand edits.
//!
//! A value that fails its schema is `-32602`; a write the core will not make now (an invalid
//! file, no folder, a folder gone, an approval of a value the file no longer holds) is `-32002`
//! with [`SettingsRefusalData`]; nothing is written in either case.

use crate::error_data::data;
use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::settings::{SettingsError, SettingsPage, SettingsRefusal};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `plugin.settings` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginSettingsParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// The plugin's id; it must be added there.
    pub plugin: String,
}

/// `plugin.settings.set` params: one setting saved from the form.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginSettingsSetParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
    /// The setting's key (never a secret's).
    pub key: String,
    /// Its new value, checked against the schema; equal to the default, it removes the
    /// override. A `sensitive` value saved here applies at once.
    #[ts(type = "unknown")]
    pub value: Value,
}

/// `plugin.settings.reset` params: one setting back to its default (**Reset to default**).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginSettingsResetParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
    /// The setting's key.
    pub key: String,
}

/// `plugin.settings.approve` params: the person approves a `sensitive` value read from the
/// file (an issue of kind `needsApproval`), sent back as the issue showed it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginSettingsApproveParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
    /// The setting's key.
    pub key: String,
    /// The value approved: the issue's `value`.
    #[ts(type = "unknown")]
    pub value: Value,
}

/// `data` of a `-32002` from a `plugin.settings*` method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SettingsRefusalData {
    /// Why.
    pub reason: SettingsRefusal,
}

impl From<SettingsError> for RpcError {
    fn from(e: SettingsError) -> Self {
        match e {
            SettingsError::Plugin(e) => e.into(),
            SettingsError::Invalid(_) => RpcError::new(codes::INVALID_PARAMS, e.to_string()),
            SettingsError::Refused { reason, message } => RpcError {
                code: codes::CONFLICT,
                message,
                data: data(&SettingsRefusalData { reason }),
            },
            SettingsError::Io(_) | SettingsError::Store(_) => {
                RpcError::new(codes::INTERNAL, e.to_string())
            }
        }
    }
}

impl App {
    /// `plugin.settings*` methods; `None` for another method.
    pub(crate) async fn call_settings_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        let page = match method {
            "plugin.settings" => self.settings_get(params).await,
            "plugin.settings.set" => self.settings_set(params).await,
            "plugin.settings.reset" => self.settings_reset(params).await,
            "plugin.settings.approve" => self.settings_approve(params).await,
            _ => return None,
        };
        Some(page.and_then(to_json))
    }

    async fn settings_get(&self, params: Value) -> Result<SettingsPage, RpcError> {
        let p: PluginSettingsParams = parse_params(params)?;
        Ok(self.settings.get(&p.workspace, &p.plugin).await?)
    }

    async fn settings_set(&self, params: Value) -> Result<SettingsPage, RpcError> {
        let p: PluginSettingsSetParams = parse_params(params)?;
        let page = self
            .settings
            .set(&p.workspace, &p.plugin, &p.key, Some(p.value))
            .await?;
        Ok(page)
    }

    async fn settings_reset(&self, params: Value) -> Result<SettingsPage, RpcError> {
        let p: PluginSettingsResetParams = parse_params(params)?;
        Ok(self
            .settings
            .set(&p.workspace, &p.plugin, &p.key, None)
            .await?)
    }

    async fn settings_approve(&self, params: Value) -> Result<SettingsPage, RpcError> {
        let p: PluginSettingsApproveParams = parse_params(params)?;
        let page = self
            .settings
            .approve(&p.workspace, &p.plugin, &p.key, &p.value)
            .await?;
        Ok(page)
    }
}
