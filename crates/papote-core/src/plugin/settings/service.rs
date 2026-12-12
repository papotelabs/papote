//! The `plugin.settings*` methods' side in the core: checks the workspace, keeps the approvals of
//! `sensitive` values in the person's store and tells the host, which reads and writes the file
//! ([`PluginHost::settings`], [`PluginHost::write_setting`]).
//!
//! A value the person saves from the form needs no approval: saving a `sensitive` one records
//! its approval once the file holds it, and the host then applies it. The approval is never
//! recorded for a write that failed: it would replace the key's earlier approval, and let the
//! same value, brought later by a hand edit or a `git pull`, apply unasked.

use super::folder::{FolderProbe, is_absolute};
use super::{
    LocalSettingStore, SettingApproval, SettingApprovalStore, SettingIssueKind, SettingsError,
    SettingsPage, SettingsRefusal, value_hash,
};
use crate::ids::WorkspaceSlug;
use crate::not_found::NotFoundReason;
use crate::plugin::{PluginError, PluginHost};
use crate::store::Store;
use serde_json::Value;
use std::sync::Arc;

/// Plugin settings for the server. Cheap to clone.
#[derive(Clone)]
pub struct SettingsService {
    pub(super) store: Arc<dyn Store>,
    pub(super) host: Arc<dyn PluginHost>,
    approvals: Arc<dyn SettingApprovalStore>,
    /// Where absolute folder settings are kept, and how their folder is checked on disk
    /// ([`SettingsService::with_folders`]); `None`: such a setting cannot be saved.
    pub(super) folders: Option<FolderPorts>,
}

/// What absolute folder settings need beyond the file: this computer's store and the disk.
#[derive(Clone)]
pub(super) struct FolderPorts {
    pub(super) local: Arc<dyn LocalSettingStore>,
    pub(super) probe: Arc<dyn FolderProbe>,
}

impl SettingsService {
    /// Over the workspaces of `store`, the plugin `host` and the person's `approvals`.
    pub fn new(
        store: Arc<dyn Store>,
        host: Arc<dyn PluginHost>,
        approvals: Arc<dyn SettingApprovalStore>,
    ) -> Self {
        Self {
            store,
            host,
            approvals,
            folders: None,
        }
    }

    /// Lets absolute folder settings be saved: kept in `local`, checked on disk with `probe`
    /// ([`super::folder`]).
    #[must_use]
    pub fn with_folders(
        mut self,
        local: Arc<dyn LocalSettingStore>,
        probe: Arc<dyn FolderProbe>,
    ) -> Self {
        self.folders = Some(FolderPorts { local, probe });
        self
    }

    /// Tells the host every workspace's approvals and local settings. Called once at start,
    /// before plugins run, so an approved value or a chosen folder applies from the first start.
    pub async fn load(&self) -> Result<(), SettingsError> {
        for ws in self.store.workspaces().await? {
            let list = self.approvals.setting_approvals(&ws.slug).await?;
            self.host.set_setting_approvals(&ws.slug, list);
            if let Some(f) = &self.folders {
                let local = f.local.local_settings(&ws.slug).await?;
                self.host.set_local_settings(&ws.slug, local);
            }
        }
        Ok(())
    }

    /// `plugin.settings`: the schema and settings of `plugin`, added to `workspace`.
    pub async fn get(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<SettingsPage, SettingsError> {
        self.check(workspace).await?;
        Ok(self.host.settings(workspace, plugin)?)
    }

    /// `plugin.settings.set`: saves `value` for `key` (`None`: back to its default). A
    /// `sensitive` value saved here is approved once written; between the write and the
    /// approval the host holds it back, as it would a hand edit, for that moment only.
    ///
    /// An absolute folder setting is only cleared here (`None`); a folder is saved with
    /// [`SettingsService::set_granting`], which asks for its grant.
    pub async fn set(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: Option<Value>,
    ) -> Result<SettingsPage, SettingsError> {
        self.check(workspace).await?;
        let page = self.host.settings(workspace, plugin)?;
        let schema = page
            .schema
            .get(key)
            .ok_or_else(|| SettingsError::Invalid(format!("no setting {key:?}")))?;
        if is_absolute(schema) {
            return match value {
                None => self.clear_folder(workspace, plugin, key).await,
                Some(_) => Err(SettingsError::Invalid(format!(
                    "{key:?} is a folder outside the workspace: only the person chooses it, on \
                     the settings page"
                ))),
            };
        }
        let approve = value.clone().filter(|_| schema.sensitive);
        let written = self
            .host
            .write_setting(workspace, plugin, key, value)
            .await?;
        match approve {
            Some(v) => {
                self.record(workspace, plugin, key, &v).await?;
                Ok(self.host.settings(workspace, plugin)?)
            }
            None => Ok(written),
        }
    }

    /// `plugin.settings.approve`: the person approves the file's `sensitive` `value` of `key`,
    /// which then applies. Refused ([`SettingsRefusal::Changed`]) when the file no longer holds
    /// that value waiting for approval.
    pub async fn approve(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: &Value,
    ) -> Result<SettingsPage, SettingsError> {
        self.check(workspace).await?;
        let page = self.host.settings(workspace, plugin)?;
        let waiting = page.settings.issues.iter().any(|i| {
            i.key == key && i.kind == SettingIssueKind::NeedsApproval && i.value == *value
        });
        if !waiting {
            return Err(SettingsError::refused(
                SettingsRefusal::Changed,
                format!("the settings file holds no such value of {key:?} waiting for approval"),
            ));
        }
        self.record(workspace, plugin, key, value).await?;
        Ok(self.host.settings(workspace, plugin)?)
    }

    /// Stores the approval of `value`, then gives the host the workspace's approvals again.
    async fn record(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: &Value,
    ) -> Result<(), SettingsError> {
        let approval = SettingApproval {
            plugin: plugin.to_owned(),
            key: key.to_owned(),
            hash: value_hash(value),
        };
        self.approvals.approve_setting(workspace, approval).await?;
        let list = self.approvals.setting_approvals(workspace).await?;
        self.host.set_setting_approvals(workspace, list);
        Ok(())
    }

    pub(super) async fn check(&self, workspace: &WorkspaceSlug) -> Result<(), SettingsError> {
        match self.store.workspace(workspace).await? {
            Some(_) => Ok(()),
            None => Err(PluginError::not_found(
                NotFoundReason::UnknownWorkspace,
                format!("workspace {workspace}"),
            )
            .into()),
        }
    }
}
