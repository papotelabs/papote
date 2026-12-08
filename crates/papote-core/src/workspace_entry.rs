//! What the `workspaces` topic publishes per workspace: the workspace record plus a small
//! summary Home's cards draw (the plugins added to it).
//!
//! The record stays [`Workspace`] everywhere else (`workspace.list`, `workspace.create`, the
//! store); only the topic carries the entry, so a field of the summary is never persisted.
//! The summary is rebuilt from the store's added plugins and the host's catalogue each time
//! the entry is published; the engine publishes it when a workspace is created, renamed or
//! changed, and the plugin gateway when a plugin is added or removed.

use crate::conversation::Workspace;
use crate::ids::WorkspaceSlug;
use crate::path;
use crate::plugin::PluginHost;
use crate::plugin::added::PluginGrant;
use crate::plugin::mark::PluginMark;
use crate::store::{Store, StoreError};
use crate::view::{EventSink, PatchOp, Topic};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One plugin added to a workspace, as a card shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkspacePlugin {
    /// The plugin's id.
    pub id: String,
    /// Its display name; its id when the plugin is no longer found in the plugin folders.
    pub name: String,
    /// The manifest's logo path, to read with `plugin.asset`; absent when it declares none or
    /// the plugin is no longer found. The shell draws a default icon then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub logo: Option<String>,
    /// The manifest's `icon` (a Lucide name or `.svg` path); absent when it declares none or
    /// the plugin is no longer found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// The manifest's `mark` (the shell draws it after `logo`, before `icon`); absent when it
    /// declares none, it was dropped, or the plugin is no longer found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub mark: Option<PluginMark>,
}

/// A workspace as the `workspaces` topic holds it: its record, flattened, and the summary of
/// what Home's card shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkspaceEntry {
    /// The workspace's own record.
    #[serde(flatten)]
    #[ts(flatten)]
    pub workspace: Workspace,
    /// The plugins added to it, in the order they were added (a requirement before what needs
    /// it). Empty for a workspace with none.
    pub plugins: Vec<WorkspacePlugin>,
}

/// The plugins of `grants` as cards show them, named from what `host` finds now.
fn plugins_of(host: &dyn PluginHost, grants: &[PluginGrant]) -> Vec<WorkspacePlugin> {
    let found = host.found();
    grants
        .iter()
        .map(|g| {
            let manifest = found.get(g.plugin.as_str());
            WorkspacePlugin {
                id: g.plugin.to_string(),
                name: manifest.map_or_else(|| g.plugin.to_string(), |m| m.name.clone()),
                logo: manifest.and_then(|m| m.logo.clone()),
                icon: manifest.and_then(|m| m.icon.clone()),
                mark: manifest.and_then(|m| m.mark.clone()),
            }
        })
        .collect()
}

/// The entry of `workspace`, with the plugins the store says are added to it.
pub async fn entry_of(
    store: &dyn Store,
    host: &dyn PluginHost,
    workspace: Workspace,
) -> Result<WorkspaceEntry, StoreError> {
    let grants = store.added_plugins(&workspace.slug).await?;
    Ok(WorkspaceEntry {
        plugins: plugins_of(host, &grants),
        workspace,
    })
}

/// Publishes the entry of `workspace` on `workspaces` (`set ["workspaces", slug]`). Nothing is
/// published for a workspace the store no longer has: its deletion publishes `null` itself.
///
/// The caller holds the workspace against its deletion until this returns (the gateway calls
/// it under its hold of the workspace's plugins, which `workspace.delete` takes too): the read
/// and the publish are separate steps, and a deletion between them would see its `null`
/// overwritten by the stale entry.
pub async fn publish_entry(
    store: &dyn Store,
    host: &dyn PluginHost,
    sink: &dyn EventSink,
    workspace: &WorkspaceSlug,
) -> Result<(), StoreError> {
    let Some(ws) = store.workspace(workspace).await? else {
        return Ok(());
    };
    let entry = entry_of(store, host, ws).await?;
    sink.publish(
        &Topic::Workspaces,
        vec![PatchOp::set(
            path!["workspaces", workspace.to_string()],
            &entry,
        )],
    );
    Ok(())
}
