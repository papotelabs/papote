//! [`SettingApprovalStore`] over SQLite: the table `setting_approvals` (migration 11).

use super::{SqliteStore, backend};
use async_trait::async_trait;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::settings::{SettingApproval, SettingApprovalStore};
use papote_core::store::StoreError;
use rusqlite::params;

#[async_trait]
impl SettingApprovalStore for SqliteStore {
    async fn setting_approvals(
        &self,
        workspace: &WorkspaceSlug,
    ) -> Result<Vec<SettingApproval>, StoreError> {
        let ws = workspace.as_str().to_owned();
        self.run(move |conn| {
            let mut stmt = conn
                .prepare_cached(
                    "SELECT plugin, key, hash FROM setting_approvals WHERE workspace = ?1 \
                     ORDER BY plugin, key",
                )
                .map_err(backend)?;
            let rows = stmt
                .query_map([ws], |row| {
                    Ok(SettingApproval {
                        plugin: row.get(0)?,
                        key: row.get(1)?,
                        hash: row.get(2)?,
                    })
                })
                .map_err(backend)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(backend)
        })
        .await
    }

    async fn approve_setting(
        &self,
        workspace: &WorkspaceSlug,
        a: SettingApproval,
    ) -> Result<(), StoreError> {
        let ws = workspace.as_str().to_owned();
        self.run(move |conn| {
            conn.execute(
                "INSERT INTO setting_approvals (workspace, plugin, key, hash) \
                 VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (workspace, plugin, key) DO UPDATE SET hash = excluded.hash",
                params![ws, a.plugin, a.key, a.hash],
            )
            .map_err(backend)?;
            Ok(())
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approval(plugin: &str, key: &str, hash: &str) -> SettingApproval {
        SettingApproval {
            plugin: plugin.into(),
            key: key.into(),
            hash: hash.into(),
        }
    }

    #[tokio::test]
    async fn an_approval_is_kept_per_workspace_and_replaced_per_key() {
        let store = SqliteStore::open_in_memory().unwrap();
        let dev = WorkspaceSlug::parse("dev").unwrap();
        let other = WorkspaceSlug::parse("other").unwrap();
        store
            .approve_setting(&dev, approval("files", "formatter", "aa"))
            .await
            .unwrap();
        store
            .approve_setting(&dev, approval("files", "formatter", "bb"))
            .await
            .unwrap();
        store
            .approve_setting(&other, approval("files", "formatter", "cc"))
            .await
            .unwrap();
        assert_eq!(
            store.setting_approvals(&dev).await.unwrap(),
            [approval("files", "formatter", "bb")]
        );
    }
}
