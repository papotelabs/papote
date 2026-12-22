//! Creating and deleting a workspace (`workspace.create`, `workspace.delete`). Every table keyed
//! by workspace names it in a `workspace` column. A workspace is given the template's approval
//! levels and Always deny list in the transaction that inserts it (migration 30).

use super::{SqliteStore, backend, decode, encode};
use papote_core::conversation::{Conversation, Workspace};
use papote_core::ids::WorkspaceSlug;
use papote_core::store::StoreError;
use papote_core::time::Timestamp;
use rusqlite::params;

/// The tables holding rows kept for a workspace, besides `workspaces` and `conversations`;
/// each names it in a `workspace` column. Every one goes with the workspace.
const ROWS_OF_A_WORKSPACE: [&str; 15] = [
    "automation_approvals",
    "automation_runs",
    "automation_schedule",
    "plugin_view_state",
    "plugin_local_settings",
    "workspace_levels",
    "workspace_always_deny",
    "workspace_mcp_links",
    "workspace_plugins",
    "agent_defaults",
    "general_agent_defaults",
    "prepared_presets",
    "setting_approvals",
    "activity",
    "activity_numbers",
];

impl SqliteStore {
    /// Inserts `workspace` unless its slug is taken, and gives it the template's levels and
    /// Always deny list in the same transaction; whether it was inserted.
    pub(crate) async fn insert_workspace_row(
        &self,
        workspace: &Workspace,
    ) -> Result<bool, StoreError> {
        let slug = workspace.slug.to_string();
        let body = encode(workspace)?;
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let added = tx
                .execute(
                    "INSERT INTO workspaces (slug, body) VALUES (?1, ?2) \
                     ON CONFLICT (slug) DO NOTHING",
                    params![slug, body],
                )
                .map_err(backend)?;
            if added == 1 {
                crate::levels::seed(&tx, &slug)?;
            }
            tx.commit().map_err(backend)?;
            Ok(added == 1)
        })
        .await
    }

    pub(crate) async fn delete_workspace_rows(
        &self,
        slug: &WorkspaceSlug,
        at: Timestamp,
    ) -> Result<Option<Vec<Conversation>>, StoreError> {
        let slug = slug.to_string();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let gone = tx
                .execute("DELETE FROM workspaces WHERE slug = ?1", [&slug])
                .map_err(backend)?;
            if gone == 0 {
                return Ok(None);
            }
            let rows: Vec<(String, String, bool)> = {
                let mut stmt = tx
                    .prepare(
                        "SELECT id, body, deleted_at IS NOT NULL FROM conversations \
                         WHERE workspace = ?1 ORDER BY id",
                    )
                    .map_err(backend)?;
                let found = stmt
                    .query_map([&slug], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
                    .map_err(backend)?;
                found.collect::<Result<_, _>>().map_err(backend)?
            };
            let mut moved = Vec::new();
            for (id, body, hidden) in rows {
                let mut conv: Conversation = match decode(&body) {
                    Ok(conv) => conv,
                    Err(e) => {
                        // One unreadable row must not keep the workspace from being deleted:
                        // it is moved out by its key, its body left as it is.
                        eprintln!("workspace delete: conversation {id} moved out unread: {e}");
                        tx.execute(
                            "UPDATE conversations SET workspace = NULL WHERE id = ?1",
                            [&id],
                        )
                        .map_err(backend)?;
                        continue;
                    }
                };
                conv.workspace = None;
                conv.updated_at = at;
                tx.execute(
                    "UPDATE conversations SET workspace = NULL, body = ?2 WHERE id = ?1",
                    params![conv.id.as_str(), encode(&conv)?],
                )
                .map_err(backend)?;
                if !hidden {
                    moved.push(conv);
                }
            }
            // Its automations' runs go below: their hidden conversations, moved out with the
            // others, are marked for the core to purge
            // ([`papote_core::automation::Automations::workspace_deleted`]).
            crate::automations::mark_for_cleanup(&tx, "workspace = ?1", [&slug])?;
            for table in ROWS_OF_A_WORKSPACE {
                // Names from the constant above, never from input.
                let sql = format!("DELETE FROM {table} WHERE workspace = ?1");
                tx.execute(&sql, [&slug]).map_err(backend)?;
            }
            move_notifications_out(&tx, &slug)?;
            tx.commit().map_err(backend)?;
            Ok(Some(moved))
        })
        .await
    }
}

/// The bell's entries of a deleted workspace: those about a conversation follow it out of the
/// workspace (no workspace, in the column and the body), as the conversations move; a plugin's
/// notice, about no conversation, goes with the workspace. So no entry names a gone slug, and a
/// new workspace of the same slug inherits none.
fn move_notifications_out(tx: &rusqlite::Transaction<'_>, slug: &str) -> Result<(), StoreError> {
    tx.execute(
        "DELETE FROM notifications WHERE workspace = ?1 AND conversation IS NULL",
        [slug],
    )
    .map_err(backend)?;
    tx.execute(
        "UPDATE notifications SET workspace = NULL, body = json_remove(body, '$.workspace') \
         WHERE workspace = ?1",
        [slug],
    )
    .map_err(backend)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    // Test setup panics on a broken fixture: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::ROWS_OF_A_WORKSPACE;
    use crate::SqliteStore;
    use crate::tests::records;
    use papote_core::agent_default::AgentDefault;
    use papote_core::conversation::Workspace;
    use papote_core::ids::WorkspaceSlug;
    use papote_core::plugin::settings::{SettingApproval, SettingApprovalStore};
    use papote_core::store::{ChangeSet, Store};
    use papote_core::time::Timestamp;

    /// Rows naming `slug` in every table kept per workspace.
    fn rows_of(store: &SqliteStore, slug: &str) -> i64 {
        let conn = store.conn.lock().unwrap();
        ROWS_OF_A_WORKSPACE
            .iter()
            .map(|t| {
                let sql = format!("SELECT count(*) FROM {t} WHERE workspace = ?1");
                conn.query_row(&sql, [slug], |r| r.get::<_, i64>(0))
                    .unwrap()
            })
            .sum()
    }

    fn other(store_ws: &Workspace, slug: &str) -> Workspace {
        Workspace {
            slug: WorkspaceSlug::parse(slug).unwrap(),
            name: slug.to_uppercase(),
            ..store_ws.clone()
        }
    }

    #[tokio::test]
    async fn an_avatar_round_trips_and_an_old_row_reads_without_one() {
        use papote_core::workspace_avatar::{
            AvatarColouring, AvatarFigure, AvatarImageMime, AvatarPlace, WorkspaceAvatar,
        };
        let store = SqliteStore::open_in_memory().unwrap();
        let mut ws = records().workspaces[0].clone();
        assert!(store.insert_workspace(&ws).await.unwrap());
        assert_eq!(
            store.workspace(&ws.slug).await.unwrap().unwrap().avatar,
            None
        );

        for avatar in [
            WorkspaceAvatar::Figure {
                figure: AvatarFigure::Fish,
                colouring: AvatarColouring::Iris,
            },
            // Coordinates as the shell's figures have them come back with the same bits.
            WorkspaceAvatar::Custom {
                colouring: AvatarColouring::Honey,
                places: [
                    9.3284,
                    3.6716,
                    0.8431,
                    12.1569,
                    6.5,
                    1.0 / 3.0,
                    13.999999999999998,
                ]
                .into_iter()
                .enumerate()
                .map(|(i, x)| AvatarPlace {
                    x,
                    y: 14.0 - x,
                    angle: 45.0 * i as f64 - 90.0,
                    mirrored: i == 6,
                })
                .collect(),
            },
            WorkspaceAvatar::Image {
                mime: AvatarImageMime::Png,
                data: "iVBORw0KGgo=".into(),
            },
        ] {
            ws.avatar = Some(avatar);
            store
                .commit(ChangeSet {
                    workspaces: vec![ws.clone()],
                    ..Default::default()
                })
                .await
                .unwrap();
            // `==` on `f64` is exact: the coordinates came back bit for bit.
            assert_eq!(store.workspace(&ws.slug).await.unwrap(), Some(ws.clone()));
        }

        // A body written before the avatar existed has no `avatar` key: it reads as none.
        let old = r#"{"slug":"old","name":"Old","settings":{"maxStepsPerTurn":100,"maxCostPerTurn":5.0},"folder":null}"#;
        store
            .conn
            .lock()
            .unwrap()
            .execute(
                "INSERT INTO workspaces (slug, body) VALUES ('old', ?1)",
                [old],
            )
            .unwrap();
        let slug = WorkspaceSlug::parse("old").unwrap();
        assert_eq!(store.workspace(&slug).await.unwrap().unwrap().avatar, None);
    }

    #[tokio::test]
    async fn insert_never_replaces_a_workspace() {
        let store = SqliteStore::open_in_memory().unwrap();
        let ws = records().workspaces[0].clone();
        assert!(store.insert_workspace(&ws).await.unwrap());
        let renamed = Workspace {
            name: "Other".into(),
            ..ws.clone()
        };
        assert!(!store.insert_workspace(&renamed).await.unwrap());
        assert_eq!(store.workspace(&ws.slug).await.unwrap(), Some(ws));
    }

    #[tokio::test]
    async fn delete_moves_conversations_out_and_removes_the_workspace_rows() {
        let store = SqliteStore::open_in_memory().unwrap();
        let set = records();
        let (ws, conv) = (set.workspaces[0].clone(), set.conversations[0].clone());
        let kept = other(&ws, "kept");
        let mut hidden = conv.clone();
        hidden.id =
            papote_core::ids::ConversationId::parse("c_01JD3X9A2K00000000000000ZZ").unwrap();
        store
            .commit(ChangeSet {
                workspaces: vec![ws.clone(), kept.clone()],
                conversations: vec![conv.clone(), hidden.clone()],
                ..Default::default()
            })
            .await
            .unwrap();
        store.mark_deleted(&hidden.id, Timestamp(5)).await.unwrap();
        let slug = &ws.slug;
        store
            .set_agent_default(slug, "assistant", Some(AgentDefault::default()))
            .await
            .unwrap();
        store
            .set_agent_default(&kept.slug, "assistant", Some(AgentDefault::default()))
            .await
            .unwrap();
        let approval = SettingApproval {
            plugin: "demo".into(),
            key: "key".into(),
            hash: "00".into(),
        };
        store.approve_setting(slug, approval).await.unwrap();
        let own = serde_json::from_value(
            serde_json::json!({ "place": "start", "title": "Plan", "prompt": "Plan" }),
        )
        .unwrap();
        let rows = papote_core::presets::PresetRows {
            add: vec![own],
            ..Default::default()
        };
        store.change_prepared_presets(slug, rows).await.unwrap();
        store
            .conn
            .lock()
            .unwrap()
            .execute(
                "INSERT INTO activity_numbers (workspace, last) VALUES ('dev', 3)",
                [],
            )
            .unwrap();
        assert_eq!(rows_of(&store, "dev"), 4);

        let moved = store
            .delete_workspace(slug, Timestamp(99))
            .await
            .unwrap()
            .unwrap();

        assert_eq!(moved.len(), 1, "the hidden one moves but is not returned");
        assert_eq!(moved[0].id, conv.id);
        assert_eq!(moved[0].workspace, None);
        assert_eq!(moved[0].updated_at, Timestamp(99));
        assert_eq!(store.workspace(slug).await.unwrap(), None);
        assert_eq!(
            store.conversation(&conv.id).await.unwrap(),
            Some(moved[0].clone())
        );
        assert!(store.conversations(slug).await.unwrap().is_empty());
        let restored = store.unmark_deleted(&hidden.id).await.unwrap().unwrap();
        assert_eq!(
            restored.workspace, None,
            "a restored one comes back outside"
        );
        assert!(store.agent_defaults(slug).await.unwrap().is_empty());
        assert!(store.prepared_presets(slug).await.unwrap().is_empty());
        assert_eq!(store.agent_defaults(&kept.slug).await.unwrap().len(), 1);
        assert!(store.added_plugins(slug).await.unwrap().is_empty());
        assert_eq!(rows_of(&store, "dev"), 0);
        assert_eq!(
            rows_of(&store, "kept"),
            1,
            "the other workspace keeps its default"
        );
        assert_eq!(store.workspace(&kept.slug).await.unwrap(), Some(kept));
    }

    #[tokio::test]
    async fn an_unreadable_conversation_does_not_block_the_delete() {
        let store = SqliteStore::open_in_memory().unwrap();
        let set = records();
        let (ws, conv) = (set.workspaces[0].clone(), set.conversations[0].clone());
        store
            .commit(ChangeSet {
                workspaces: vec![ws.clone()],
                conversations: vec![conv.clone()],
                ..Default::default()
            })
            .await
            .unwrap();
        store
            .conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE conversations SET body = 'not json' WHERE id = ?1",
                [conv.id.as_str()],
            )
            .unwrap();

        let moved = store
            .delete_workspace(&ws.slug, Timestamp(9))
            .await
            .unwrap()
            .unwrap();

        assert!(moved.is_empty(), "the unreadable one is not returned");
        assert_eq!(store.workspace(&ws.slug).await.unwrap(), None);
        let left: i64 = store
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT count(*) FROM conversations WHERE id = ?1 AND workspace IS NULL",
                [conv.id.as_str()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 1, "it is kept, outside any workspace");
    }

    #[tokio::test]
    async fn delete_of_an_unknown_workspace_changes_nothing() {
        let store = SqliteStore::open_in_memory().unwrap();
        let ws = records().workspaces[0].clone();
        let none = store
            .delete_workspace(&ws.slug, Timestamp(1))
            .await
            .unwrap();
        assert_eq!(none, None);
    }
}
