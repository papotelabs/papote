//! The settings service's absolute folder settings ([`super::folder`]): saving one checks the
//! folder, then asks for its grant. The value is saved only once the plugin's Granted list
//! reaches the folder: when it does not, the save is refused ([`SettingsError::NeedsGrant`],
//! naming the item) and nothing is written; the shell shows the person the item on a card and
//! sends the value again with `grant: true`, which grants the item, saves the value and
//! restarts the plugin when it runs (a file root is opened at start).

use super::folder::{GrantState, grant_item, grant_state, is_absolute, judge};
use super::service::{FolderPorts, SettingsService};
use super::{SettingsError, SettingsPage, SettingsRefusal};
use crate::ids::WorkspaceSlug;
use crate::plugin::gateway::{GatewayError, PluginGateway};
use crate::plugin::grant_items::GrantOrigin;
use serde_json::Value;
use std::path::Path;

impl From<GatewayError> for SettingsError {
    fn from(e: GatewayError) -> Self {
        match e {
            GatewayError::Plugin(e) => SettingsError::Plugin(e),
            GatewayError::Store(e) => SettingsError::Store(e),
            GatewayError::Busy => SettingsError::Busy,
            GatewayError::Refused(e) => SettingsError::Invalid(e.to_string()),
        }
    }
}

impl SettingsService {
    /// `plugin.settings.set` as the shell sends it: [`SettingsService::set`] for every setting
    /// but an absolute folder one, which is checked (absolute, an existing folder, not too
    /// wide), then saved in this computer's store only when the plugin's grant reaches it, or
    /// when `grant` is true, which adds the item to its Granted list first (the person accepted
    /// it on a card). `grant` changes nothing for another setting.
    ///
    /// Refused, nothing saved or granted: a value that fails ([`SettingsError::Invalid`]), a
    /// grant not given yet ([`SettingsError::NeedsGrant`]), a folder the Blocked list covers
    /// ([`SettingsRefusal::Blocked`]). `None` clears the value; the grant stays (the person
    /// revokes it on the plugin's page).
    pub async fn set_granting(
        &self,
        gateway: &PluginGateway,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: Option<Value>,
        grant: bool,
    ) -> Result<SettingsPage, SettingsError> {
        self.check(workspace).await?;
        let page = self.host.settings(workspace, plugin)?;
        let Some(schema) = page.schema.get(key).filter(|s| is_absolute(s)) else {
            return self.set(workspace, plugin, key, value).await;
        };
        let Some(value) = value else {
            return self.clear_folder(workspace, plugin, key).await;
        };
        let ports = self.ports()?;
        let invalid = |why: String| SettingsError::Invalid(format!("{key}: {why}"));
        schema
            .check_labeled(key, &value)
            .map_err(SettingsError::Invalid)?;
        let (Some(text), Some(access)) = (value.as_str(), schema.path_access) else {
            return Err(invalid("not a folder path".into()));
        };
        let folder = ports.probe.folder(text).await.map_err(invalid)?;
        let place = self.host.place(Some(workspace));
        judge(Path::new(&folder), &place).map_err(invalid)?;
        let item = grant_item(access, &folder, place.os).map_err(invalid)?;
        let granted_now = match grant_state(&gateway.grant_of(workspace, plugin).await?, &item) {
            GrantState::Granted => false,
            GrantState::Blocked => {
                return Err(SettingsError::refused(
                    SettingsRefusal::Blocked,
                    format!(
                        "{item} is in this plugin's Blocked list: unblock it on the plugin's \
                         page, then choose the folder again"
                    ),
                ));
            }
            GrantState::NotListed if !grant => {
                return Err(SettingsError::NeedsGrant {
                    message: format!(
                        "{folder} needs {item}, which this plugin has not been granted: nothing \
                         was saved"
                    ),
                    item: item.to_string(),
                });
            }
            GrantState::NotListed => {
                gateway
                    .allow_item(workspace, plugin, &item, GrantOrigin::Person)
                    .await?
            }
        };
        self.save_local(ports, workspace, plugin, key, Some(Value::String(folder)))
            .await?;
        if granted_now {
            // A file root is opened when the plugin starts: a running one starts again.
            gateway.restart_if_running(workspace, plugin).await;
        }
        Ok(self.host.settings(workspace, plugin)?)
    }

    /// Clears the absolute folder setting `key` (**Reset to default**): its value leaves this
    /// computer's store; the grant stays.
    pub(super) async fn clear_folder(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
    ) -> Result<SettingsPage, SettingsError> {
        let ports = self.ports()?;
        self.save_local(ports, workspace, plugin, key, None).await?;
        Ok(self.host.settings(workspace, plugin)?)
    }

    /// Writes `key` in this computer's store, then gives the host the workspace's list again.
    async fn save_local(
        &self,
        ports: &FolderPorts,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: Option<Value>,
    ) -> Result<(), SettingsError> {
        ports
            .local
            .set_local_setting(workspace, plugin, key, value)
            .await?;
        let list = ports.local.local_settings(workspace).await?;
        self.host.set_local_settings(workspace, list);
        Ok(())
    }

    fn ports(&self) -> Result<&FolderPorts, SettingsError> {
        self.folders.as_ref().ok_or_else(|| {
            SettingsError::Invalid(
                "this Papote keeps no folder settings outside a workspace".into(),
            )
        })
    }
}
