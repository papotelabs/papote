//! The `plugin.settings*` methods: a plugin's settings in a workspace, for its settings page
//! (wiki: Plugin manifest, 8. Settings), through the core's
//! [`papote_core::plugin::settings::service::SettingsService`]. Each answers the plugin's
//! [`SettingsPage`] after it; the topic `workspace/<slug>/plugins` carries the same `settings`
//! in the plugin's view (`["plugins", id, "settings"]`), so an open page follows hand edits.
//!
//! A value that fails its schema is `-32602`; a write the core will not make now (an invalid
//! file, no folder, a folder gone, an approval of a value the file no longer holds) is `-32002`
//! with [`SettingsRefusalData`]; nothing is written in either case.
//!
//! An absolute folder setting (`"pathScope": "absolute"`) is kept on this computer, never in
//! the file, and saved only once its grant is given: `plugin.settings.set` without it is
//! `-32002` `needs-grant` with the `item` and its `size`; the shell shows them on a card and,
//! accepted, sends the same value again with `grant: true`. A folder the Blocked list covers
//! is `-32002` `blocked`. Agents never reach these methods (the shell's token only).

use crate::error_data::data;
use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::ids::WorkspaceSlug;
use papote_core::permission_items::{Item, Size};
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
    /// override. A `sensitive` value saved here applies at once. For an absolute folder
    /// setting (`"pathScope": "absolute"`), the folder: absolute, existing, not a root, the home
    /// folder or Papote's data; kept on this computer, never in the settings file.
    #[ts(type = "unknown")]
    pub value: Value,
    /// For an absolute folder setting: the person accepted the item a `needs-grant` refusal
    /// named, on a card; it is granted, then the value is saved. Ignored for other settings.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub grant: bool,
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SettingsRefusalData {
    /// Why.
    pub reason: SettingsRefusal,
    /// With `needs-grant`: the item the card shows and the person accepts,
    /// `files.read:<folder>` or `files.write:<folder>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub item: Option<String>,
    /// With `needs-grant`: the item's size by the person's Risk sizes table (`files.write`
    /// outside the workspace is large).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub size: Option<Size>,
}

impl From<SettingsError> for RpcError {
    fn from(e: SettingsError) -> Self {
        match e {
            SettingsError::Plugin(e) => e.into(),
            SettingsError::Invalid(_) => RpcError::new(codes::INVALID_PARAMS, e.to_string()),
            SettingsError::Refused { reason, message } => RpcError {
                code: codes::CONFLICT,
                message,
                data: data(&SettingsRefusalData {
                    reason,
                    item: None,
                    size: None,
                }),
            },
            // Sized by the caller, which has the Risk sizes table ([`App::settings_set`]).
            SettingsError::NeedsGrant { item, message } => RpcError {
                code: codes::CONFLICT,
                message,
                data: data(&SettingsRefusalData {
                    reason: SettingsRefusal::NeedsGrant,
                    item: Some(item),
                    size: None,
                }),
            },
            SettingsError::Busy => RpcError::new(codes::BUSY, e.to_string()),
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
        let saved = self
            .settings
            .set_granting(
                &self.plugins,
                &p.workspace,
                &p.plugin,
                &p.key,
                Some(p.value),
                p.grant,
            )
            .await;
        match saved {
            Ok(page) => Ok(page),
            Err(SettingsError::NeedsGrant { item, message }) => {
                // Sized by the person's Risk sizes table, as the add card's items are.
                let size = match Item::parse(&item) {
                    Ok(i) => Some(self.engine.risk_sizes().await.size_of(&i)),
                    Err(_) => None,
                };
                Err(RpcError {
                    code: codes::CONFLICT,
                    message,
                    data: data(&SettingsRefusalData {
                        reason: SettingsRefusal::NeedsGrant,
                        item: Some(item),
                        size,
                    }),
                })
            }
            Err(e) => Err(e.into()),
        }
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
