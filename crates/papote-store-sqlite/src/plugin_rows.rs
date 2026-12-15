//! What the person keeps of a plugin per workspace (migration 26): its views' state
//! ([`ViewStateStore`], table `plugin_view_state`) and its settings kept on this computer
//! ([`LocalSettingStore`], table `plugin_local_settings`). Both go with the workspace
//! (`ROWS_OF_A_WORKSPACE`), and a plugin's rows go when it leaves the workspace's added list
//! ([`drop_unlisted`], in `set_added_plugins`' transaction).

use super::{SqliteStore, backend, decode, encode};
use async_trait::async_trait;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::settings::{LocalSetting, LocalSettingStore};
use papote_core::plugin::view_state::ViewStateStore;
use papote_core::store::StoreError;
use rusqlite::{Transaction, params};
use serde_json::Value;
use std::collections::BTreeMap;

/// The tables naming a workspace and a plugin that a removed plugin's rows leave. Its
/// automations' approvals go too: added again, the plugin runs nothing until approved again.
const PER_PLUGIN: [&str; 5] = [
    "plugin_view_state",
    "plugin_local_settings",
    "automation_approvals",
    "automation_runs",
    "automation_schedule",
];

/// Deletes, in `tx`, the rows of `PER_PLUGIN` whose plugin is no longer added to `workspace`
/// (the `workspace_plugins` rows `tx` just wrote). Its automations' runs are marked for
/// cleanup first, in the same write: the core stops a run still going there and purges
/// their hidden conversations ([`papote_core::automation::Automations::plugin_removed`]).
pub(crate) fn drop_unlisted(tx: &Transaction<'_>, workspace: &str) -> Result<(), StoreError> {
    crate::automations::mark_for_cleanup(
        tx,
        "workspace = ?1 AND plugin NOT IN \
         (SELECT plugin FROM workspace_plugins WHERE workspace = ?1)",
        [workspace],
    )?;
    for table in PER_PLUGIN {
        let sql = format!(
            "DELETE FROM {table} WHERE workspace = ?1 AND plugin NOT IN \
             (SELECT plugin FROM workspace_plugins WHERE workspace = ?1)"
        );
        tx.execute(&sql, [workspace]).map_err(backend)?;
    }
    Ok(())
}

impl SqliteStore {
    /// Every `(key, value)` of `plugin` in `workspace` in `table`, by key.
    async fn plugin_rows(
        &self,
        table: &'static str,
        workspace: &WorkspaceSlug,
        plugin: Option<&str>,
    ) -> Result<Vec<(String, String, String)>, StoreError> {
        let ws = workspace.as_str().to_owned();
        let plugin = plugin.map(str::to_owned);
        self.run(move |conn| {
            let sql = format!(
                "SELECT plugin, key, value FROM {table} WHERE workspace = ?1 \
                 AND (?2 IS NULL OR plugin = ?2) ORDER BY plugin, key"
            );
            let mut stmt = conn.prepare_cached(&sql).map_err(backend)?;
            let rows = stmt
                .query_map(params![ws, plugin], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                })
                .map_err(backend)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(backend)
        })
        .await
    }

    /// Sets or deletes one row of `table`.
    async fn set_plugin_row(
        &self,
        table: &'static str,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: Option<String>,
    ) -> Result<(), StoreError> {
        let (ws, plugin, key) = (
            workspace.as_str().to_owned(),
            plugin.to_owned(),
            key.to_owned(),
        );
        self.run(move |conn| {
            match value {
                Some(v) => conn.execute(
                    &format!(
                        "INSERT INTO {table} (workspace, plugin, key, value) \
                         VALUES (?1, ?2, ?3, ?4) \
                         ON CONFLICT (workspace, plugin, key) DO UPDATE SET value = excluded.value"
                    ),
                    params![ws, plugin, key, v],
                ),
                None => conn.execute(
                    &format!(
                        "DELETE FROM {table} WHERE workspace = ?1 AND plugin = ?2 AND key = ?3"
                    ),
                    params![ws, plugin, key],
                ),
            }
            .map_err(backend)?;
            Ok(())
        })
        .await
    }
}

#[async_trait]
impl ViewStateStore for SqliteStore {
    async fn view_state(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<BTreeMap<String, String>, StoreError> {
        let rows = self
            .plugin_rows("plugin_view_state", workspace, Some(plugin))
            .await?;
        Ok(rows.into_iter().map(|(_, k, v)| (k, v)).collect())
    }

    async fn set_view_state(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: Option<String>,
    ) -> Result<(), StoreError> {
        self.set_plugin_row("plugin_view_state", workspace, plugin, key, value)
            .await
    }
}

#[async_trait]
impl LocalSettingStore for SqliteStore {
    async fn local_settings(
        &self,
        workspace: &WorkspaceSlug,
    ) -> Result<Vec<LocalSetting>, StoreError> {
        let rows = self
            .plugin_rows("plugin_local_settings", workspace, None)
            .await?;
        rows.into_iter()
            .map(|(plugin, key, value)| {
                Ok(LocalSetting {
                    plugin,
                    key,
                    value: decode::<Value>(&value)?,
                })
            })
            .collect()
    }

    async fn set_local_setting(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: Option<Value>,
    ) -> Result<(), StoreError> {
        let text = value.as_ref().map(encode).transpose()?;
        self.set_plugin_row("plugin_local_settings", workspace, plugin, key, text)
            .await
    }
}

#[cfg(test)]
#[path = "plugin_rows_tests.rs"]
mod tests;
