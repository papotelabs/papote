//! [`NoPlugins`]: the host of an engine without plugins.

use super::added::{Found, PluginGrant};
use super::details::PluginDetails;
use super::mcp::ToolOutcome;
use super::names::PluginId;
use super::view::{PluginsSnapshot, StatusValue};
use super::{Asset, PluginError, PluginHost, unknown};
use crate::ids::WorkspaceSlug;
use crate::provider::ToolSpec;
use async_trait::async_trait;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// No plugins at all: for an engine without a host.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoPlugins;

#[async_trait]
impl PluginHost for NoPlugins {
    async fn tools(&self, _workspace: &WorkspaceSlug) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn call_tool(
        &self,
        _workspace: &WorkspaceSlug,
        plugin: &PluginId,
        _tool: &str,
        _input: &Value,
    ) -> Result<ToolOutcome, PluginError> {
        Err(unknown(plugin.as_str()))
    }

    async fn call_handler(
        &self,
        _workspace: &WorkspaceSlug,
        plugin: &str,
        _handler: &str,
        _args: Value,
    ) -> Result<Value, PluginError> {
        Err(unknown(plugin))
    }

    async fn refresh_status(
        &self,
        _workspace: &WorkspaceSlug,
        plugin: &str,
        _item: &str,
    ) -> Result<StatusValue, PluginError> {
        Err(unknown(plugin))
    }

    async fn view_source(
        &self,
        _workspace: &WorkspaceSlug,
        plugin: &str,
        _path: &str,
    ) -> Result<String, PluginError> {
        Err(unknown(plugin))
    }

    async fn restart(&self, _workspace: &WorkspaceSlug, plugin: &str) -> Result<(), PluginError> {
        Err(unknown(plugin))
    }

    fn found(&self) -> Found {
        Found::default()
    }

    async fn locate_programs(&self, _names: &[String]) -> BTreeMap<String, PathBuf> {
        BTreeMap::new()
    }

    fn set_added(&self, _workspace: &WorkspaceSlug, _added: Vec<PluginGrant>) {}

    fn set_workspace_folder(&self, _workspace: &WorkspaceSlug, _folder: Option<PathBuf>) {}

    fn snapshot(&self, _workspace: &WorkspaceSlug) -> PluginsSnapshot {
        PluginsSnapshot::default()
    }

    fn warm(&self, _workspace: &WorkspaceSlug) {}

    async fn details(&self, plugin: &str) -> Result<PluginDetails, PluginError> {
        Err(unknown(plugin))
    }

    async fn asset(&self, plugin: &str, _path: &str) -> Result<Asset, PluginError> {
        Err(unknown(plugin))
    }
}
