//! The settings side of [`FakePlugins`]: schemas set by the test, files held in memory, resolved
//! with the core's own [`resolve_with`] and written with [`set_value`], as the real host does.

use super::fake::FakePlugins;
use super::settings::edit::set_value;
use super::settings::folder::FolderProbe;
use super::settings::resolve::resolve_with;
use super::settings::{
    LocalSetting, LocalSettingStore, SettingApproval, SettingApprovalStore, SettingSchema,
    SettingsError, SettingsPage,
};
use super::{PluginError, unknown};
use crate::ids::WorkspaceSlug;
use crate::store::StoreError;
use async_trait::async_trait;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

/// What the fake keeps of settings.
#[derive(Debug, Default)]
pub struct FakeSettings {
    schemas: Mutex<BTreeMap<String, BTreeMap<String, SettingSchema>>>,
    files: Mutex<BTreeMap<(WorkspaceSlug, String), String>>,
    approvals: Mutex<BTreeMap<WorkspaceSlug, Vec<SettingApproval>>>,
    local: Mutex<BTreeMap<WorkspaceSlug, Vec<LocalSetting>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl FakePlugins {
    /// Gives `plugin` these settings, in every workspace.
    pub fn set_settings_schema(&self, plugin: &str, schema: BTreeMap<String, SettingSchema>) {
        lock(&self.settings.schemas).insert(plugin.to_owned(), schema);
    }

    /// Puts `text` in `plugin`'s settings file in `workspace` (`None`: no file), as a hand
    /// edit would.
    pub fn set_settings_file(&self, workspace: &WorkspaceSlug, plugin: &str, text: Option<&str>) {
        let key = (workspace.clone(), plugin.to_owned());
        let mut files = lock(&self.settings.files);
        match text {
            Some(t) => files.insert(key, t.to_owned()),
            None => files.remove(&key),
        };
    }

    /// The settings file of `plugin` in `workspace`, if any.
    pub fn settings_file(&self, workspace: &WorkspaceSlug, plugin: &str) -> Option<String> {
        lock(&self.settings.files)
            .get(&(workspace.clone(), plugin.to_owned()))
            .cloned()
    }

    /// The approvals last given for `workspace`.
    pub fn setting_approvals(&self, workspace: &WorkspaceSlug) -> Vec<SettingApproval> {
        lock(&self.settings.approvals)
            .get(workspace)
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn fake_settings(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<SettingsPage, PluginError> {
        let schema = lock(&self.settings.schemas)
            .get(plugin)
            .cloned()
            .ok_or_else(|| unknown(plugin))?;
        let approved = self.approved_of(workspace, plugin);
        let local: BTreeMap<String, Value> = self
            .local_settings_given(workspace)
            .into_iter()
            .filter(|l| l.plugin == plugin)
            .map(|l| (l.key, l.value))
            .collect();
        let text = self.settings_file(workspace, plugin);
        let settings = resolve_with(plugin, &schema, text.as_deref(), &approved, &local);
        // The fake keeps no manifest order: the page lists its settings by key.
        Ok(SettingsPage::new(plugin, schema, &[], settings))
    }

    /// The hashes of the approved values of `plugin` in `workspace`, by key.
    fn approved_of(&self, workspace: &WorkspaceSlug, plugin: &str) -> BTreeMap<String, String> {
        self.setting_approvals(workspace)
            .into_iter()
            .filter(|a| a.plugin == plugin)
            .map(|a| (a.key, a.hash))
            .collect()
    }

    /// The local settings last given for `workspace`.
    pub fn local_settings_given(&self, workspace: &WorkspaceSlug) -> Vec<LocalSetting> {
        lock(&self.settings.local)
            .get(workspace)
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn fake_set_local(&self, workspace: &WorkspaceSlug, list: Vec<LocalSetting>) {
        lock(&self.settings.local).insert(workspace.clone(), list);
    }

    pub(crate) fn fake_write_setting(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: Option<Value>,
    ) -> Result<SettingsPage, SettingsError> {
        let page = self.fake_settings(workspace, plugin)?;
        let text = self.settings_file(workspace, plugin);
        let approved = self.approved_of(workspace, plugin);
        let new = set_value(&page.schema, text.as_deref(), key, value, &approved)?;
        self.set_settings_file(workspace, plugin, new.as_deref());
        Ok(self.fake_settings(workspace, plugin)?)
    }

    pub(crate) fn fake_set_approvals(&self, workspace: &WorkspaceSlug, list: Vec<SettingApproval>) {
        lock(&self.settings.approvals).insert(workspace.clone(), list);
    }
}

/// The person's approvals of `sensitive` settings, kept in memory: a
/// [`SettingApprovalStore`] for tests of the settings service and of what saves through it.
#[derive(Debug, Default)]
pub struct MemoryApprovals(Mutex<BTreeMap<(WorkspaceSlug, String, String), String>>);

#[async_trait]
impl SettingApprovalStore for MemoryApprovals {
    async fn setting_approvals(
        &self,
        workspace: &WorkspaceSlug,
    ) -> Result<Vec<SettingApproval>, StoreError> {
        Ok(lock(&self.0)
            .iter()
            .filter(|((w, _, _), _)| w == workspace)
            .map(|((_, plugin, key), hash)| SettingApproval {
                plugin: plugin.clone(),
                key: key.clone(),
                hash: hash.clone(),
            })
            .collect())
    }

    async fn approve_setting(
        &self,
        workspace: &WorkspaceSlug,
        a: SettingApproval,
    ) -> Result<(), StoreError> {
        lock(&self.0).insert((workspace.clone(), a.plugin, a.key), a.hash);
        Ok(())
    }
}

/// The settings kept on this computer, in memory: a [`LocalSettingStore`] for tests.
#[derive(Debug, Default)]
pub struct MemoryLocalSettings(Mutex<BTreeMap<(WorkspaceSlug, String, String), Value>>);

#[async_trait]
impl LocalSettingStore for MemoryLocalSettings {
    async fn local_settings(
        &self,
        workspace: &WorkspaceSlug,
    ) -> Result<Vec<LocalSetting>, StoreError> {
        Ok(lock(&self.0)
            .iter()
            .filter(|((w, _, _), _)| w == workspace)
            .map(|((_, plugin, key), value)| LocalSetting {
                plugin: plugin.clone(),
                key: key.clone(),
                value: value.clone(),
            })
            .collect())
    }

    async fn set_local_setting(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: Option<Value>,
    ) -> Result<(), StoreError> {
        let at = (workspace.clone(), plugin.to_owned(), key.to_owned());
        let mut map = lock(&self.0);
        match value {
            Some(v) => map.insert(at, v),
            None => map.remove(&at),
        };
        Ok(())
    }
}

/// A disk of folders for tests: each path given exists as a folder, answered as it is; any
/// other is missing.
#[derive(Debug, Default)]
pub struct FakeFolders(pub Mutex<std::collections::BTreeSet<String>>);

impl FakeFolders {
    /// A disk holding these folders.
    pub fn with(folders: &[&str]) -> Self {
        Self(Mutex::new(
            folders.iter().map(|f| (*f).to_owned()).collect(),
        ))
    }
}

#[async_trait]
impl FolderProbe for FakeFolders {
    async fn folder(&self, path: &str) -> Result<String, String> {
        if lock(&self.0).contains(path) {
            Ok(path.to_owned())
        } else {
            Err(format!("{path} does not exist"))
        }
    }
}
