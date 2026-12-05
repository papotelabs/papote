//! The core's command tool over SQLite (migration 12): [`CoreGrantStore`] on `core_grants`,
//! [`OutputStore`] on `command_outputs`.

use super::{SqliteStore, backend, decode};
use async_trait::async_trait;
use papote_core::command::grant::{CoreGrant, CoreGrantStore};
use papote_core::command::output::{NewOutput, OutputId, OutputStore, SavedOutput};
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::store::StoreError;
use papote_core::time::Timestamp;
use rusqlite::{OptionalExtension, params};

#[async_trait]
impl CoreGrantStore for SqliteStore {
    async fn core_grant(&self, workspace: &WorkspaceSlug) -> Result<CoreGrant, StoreError> {
        let ws = workspace.as_str().to_owned();
        let body: Option<String> = self
            .run(move |conn| {
                conn.query_row(
                    "SELECT body FROM core_grants WHERE workspace = ?1",
                    [ws],
                    |row| row.get(0),
                )
                .optional()
                .map_err(backend)
            })
            .await?;
        match body {
            None => Ok(CoreGrant::default()),
            Some(body) => serde_json::from_str(&body).map_err(|e| {
                StoreError::Corrupt(format!(
                    "the core's grant of {workspace} is unreadable: {e}"
                ))
            }),
        }
    }

    async fn set_core_grant(
        &self,
        workspace: &WorkspaceSlug,
        grant: &CoreGrant,
    ) -> Result<(), StoreError> {
        let ws = workspace.as_str().to_owned();
        let body = serde_json::to_string(grant).map_err(backend)?;
        self.run(move |conn| {
            conn.execute(
                "INSERT INTO core_grants (workspace, body) VALUES (?1, ?2) \
                 ON CONFLICT (workspace) DO UPDATE SET body = excluded.body",
                params![ws, body],
            )
            .map_err(backend)?;
            Ok(())
        })
        .await
    }
}

#[async_trait]
impl OutputStore for SqliteStore {
    async fn save_output(&self, output: NewOutput) -> Result<OutputId, StoreError> {
        let argv = serde_json::to_string(&output.argv).map_err(backend)?;
        let conv = output.conversation.as_str().to_owned();
        let n: i64 = self
            .run(move |conn| {
                let tx = conn.transaction().map_err(backend)?;
                let n: i64 = tx
                    .query_row(
                        "SELECT COALESCE(MAX(number), 0) + 1 FROM command_outputs \
                         WHERE conversation = ?1",
                        [&conv],
                        |row| row.get(0),
                    )
                    .map_err(backend)?;
                tx.execute(
                    "INSERT INTO command_outputs (conversation, number, argv, exit_code, text, \
                     created_at) VALUES (?1, ?2, ?3, ?4, ?5, \
                     CAST(strftime('%s', 'now') AS INTEGER) * 1000)",
                    params![conv, n, argv, output.exit_code, output.text],
                )
                .map_err(backend)?;
                tx.commit().map_err(backend)?;
                Ok(n)
            })
            .await?;
        Ok(OutputId::numbered(n.max(1) as u64))
    }

    async fn output(
        &self,
        conversation: &ConversationId,
        id: &OutputId,
    ) -> Result<Option<SavedOutput>, StoreError> {
        let conv = conversation.as_str().to_owned();
        let number = i64::try_from(id.number()).map_err(backend)?;
        let row: Option<(String, Option<i32>, String, bool)> = self
            .run(move |conn| {
                conn.query_row(
                    "SELECT argv, exit_code, text, removed FROM command_outputs \
                     WHERE conversation = ?1 AND number = ?2",
                    params![conv, number],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .optional()
                .map_err(backend)
            })
            .await?;
        let Some((argv, exit_code, text, removed)) = row else {
            return Ok(None);
        };
        let argv = decode(&argv)?;
        Ok(Some(SavedOutput {
            id: id.clone(),
            conversation: conversation.clone(),
            argv,
            exit_code,
            text,
            removed,
        }))
    }

    async fn prune_outputs(
        &self,
        workspace: &WorkspaceSlug,
        before: Timestamp,
        max_bytes: u64,
    ) -> Result<u64, StoreError> {
        let ws = workspace.as_str().to_owned();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let mine = "conversation IN (SELECT id FROM conversations WHERE workspace = ?1)";
            let mut gone = tx
                .execute(
                    &format!(
                        "UPDATE command_outputs SET text = '', removed = 1 \
                         WHERE removed = 0 AND created_at < ?2 AND {mine}"
                    ),
                    params![ws, before.0],
                )
                .map_err(backend)?;
            // The rest, newest first, until the bound is passed: from there on all go.
            let rows: Vec<(i64, i64)> = {
                let mut stmt = tx
                    .prepare(&format!(
                        "SELECT rowid, length(CAST(text AS BLOB)) FROM command_outputs \
                         WHERE removed = 0 AND {mine} ORDER BY created_at DESC, rowid DESC"
                    ))
                    .map_err(backend)?;
                stmt.query_map([&ws], |row| Ok((row.get(0)?, row.get(1)?)))
                    .map_err(backend)?
                    .collect::<Result<_, _>>()
                    .map_err(backend)?
            };
            let mut kept = 0u64;
            // The newest output stays whole even when it alone passes the bound, so the run
            // that just saved it can be read back.
            for (i, (rowid, bytes)) in rows.into_iter().enumerate() {
                kept = kept.saturating_add(u64::try_from(bytes).unwrap_or(0));
                if i > 0 && kept > max_bytes {
                    gone += tx
                        .execute(
                            "UPDATE command_outputs SET text = '', removed = 1 WHERE rowid = ?1",
                            [rowid],
                        )
                        .map_err(backend)?;
                }
            }
            tx.commit().map_err(backend)?;
            Ok(gone as u64)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_core_grant_is_kept_per_workspace() {
        let store = SqliteStore::open_in_memory().unwrap();
        let dev = WorkspaceSlug::parse("dev").unwrap();
        let other = WorkspaceSlug::parse("other").unwrap();
        assert_eq!(store.core_grant(&dev).await.unwrap(), CoreGrant::default());
        let mut g = CoreGrant::default();
        g.add_program("cargo", Some("/bin/cargo".into())).unwrap();
        g.add_host("https://crates.io").unwrap();
        store.set_core_grant(&dev, &g).await.unwrap();
        g.add_program("pnpm", None).unwrap();
        store.set_core_grant(&dev, &g).await.unwrap();
        assert_eq!(store.core_grant(&dev).await.unwrap(), g);
        assert_eq!(
            store.core_grant(&other).await.unwrap(),
            CoreGrant::default()
        );
        // Not a plugin: the added plugins stay empty.
        use papote_core::store::Store;
        assert!(store.added_plugins(&dev).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_unreadable_core_grant_is_corrupt_not_a_backend_failure() {
        let store = SqliteStore::open_in_memory().unwrap();
        let dev = WorkspaceSlug::parse("dev").unwrap();
        store
            .run(|conn| {
                conn.execute(
                    "INSERT INTO core_grants (workspace, body) VALUES ('dev', 'not json')",
                    [],
                )
                .map_err(backend)?;
                Ok(())
            })
            .await
            .unwrap();
        let err = store.core_grant(&dev).await.unwrap_err();
        assert!(matches!(err, StoreError::Corrupt(_)), "{err:?}");
    }

    #[tokio::test]
    async fn outputs_are_numbered_per_conversation_and_read_only_there() {
        let store = SqliteStore::open_in_memory().unwrap();
        let a = ConversationId::parse(&format!("c_{:026}", 1)).unwrap();
        let b = ConversationId::parse(&format!("c_{:026}", 2)).unwrap();
        let out = |conversation: &ConversationId, code, text: &str| NewOutput {
            conversation: conversation.clone(),
            argv: vec!["cargo".into(), "test".into()],
            exit_code: code,
            text: text.into(),
        };
        let a1 = store.save_output(out(&a, Some(1), "x\ny")).await.unwrap();
        let a2 = store.save_output(out(&a, None, "")).await.unwrap();
        let b1 = store.save_output(out(&b, Some(0), "z")).await.unwrap();
        assert_eq!(
            (a1.as_str(), a2.as_str(), b1.as_str()),
            ("out_1", "out_2", "out_1")
        );
        let read = store.output(&a, &a1).await.unwrap().unwrap();
        assert_eq!((read.exit_code, read.text.as_str()), (Some(1), "x\ny"));
        assert_eq!(read.argv, ["cargo", "test"]);
        assert_eq!(
            store.output(&a, &a2).await.unwrap().unwrap().exit_code,
            None
        );
        assert_eq!(store.output(&b, &b1).await.unwrap().unwrap().text, "z");
        let missing = OutputId::numbered(9);
        assert!(store.output(&a, &missing).await.unwrap().is_none());
    }

    async fn conversation_in(store: &SqliteStore, n: u128, workspace: &str) -> ConversationId {
        let id = ConversationId::parse(&format!("c_{n:026}")).unwrap();
        let (c, w) = (id.as_str().to_owned(), workspace.to_owned());
        store
            .run(move |conn| {
                conn.execute(
                    "INSERT INTO conversations (id, workspace, body) VALUES (?1, ?2, '{}')",
                    params![c, w],
                )
                .map_err(backend)?;
                Ok(())
            })
            .await
            .unwrap();
        id
    }

    async fn save(store: &SqliteStore, c: &ConversationId, text: &str) -> OutputId {
        let output = NewOutput {
            conversation: c.clone(),
            argv: vec!["cargo".into()],
            exit_code: Some(0),
            text: text.into(),
        };
        store.save_output(output).await.unwrap()
    }

    async fn age(store: &SqliteStore, c: &ConversationId, id: &OutputId, at: i64) {
        let (c, n) = (c.as_str().to_owned(), id.number() as i64);
        store
            .run(move |conn| {
                conn.execute(
                    "UPDATE command_outputs SET created_at = ?3 \
                     WHERE conversation = ?1 AND number = ?2",
                    params![c, n, at],
                )
                .map_err(backend)?;
                Ok(())
            })
            .await
            .unwrap();
    }

    async fn removed(store: &SqliteStore, c: &ConversationId, id: &OutputId) -> bool {
        store.output(c, id).await.unwrap().unwrap().removed
    }

    #[tokio::test]
    async fn retention_removes_old_outputs_of_its_workspace_only() {
        let store = SqliteStore::open_in_memory().unwrap();
        let dev = WorkspaceSlug::parse("dev").unwrap();
        let a = conversation_in(&store, 1, "dev").await;
        let other = conversation_in(&store, 2, "other").await;
        let old = save(&store, &a, "old\n").await;
        let fresh = save(&store, &a, "fresh\n").await;
        let theirs = save(&store, &other, "theirs\n").await;
        age(&store, &a, &old, 1_000).await;
        age(&store, &other, &theirs, 1_000).await;

        let gone = store.prune_outputs(&dev, Timestamp(5_000), u64::MAX).await;
        assert_eq!(gone.unwrap(), 1);
        let read = store.output(&a, &old).await.unwrap().unwrap();
        assert!(read.removed && read.text.is_empty(), "{read:?}");
        assert_eq!(read.argv, ["cargo"], "what ran stays");
        assert!(!removed(&store, &a, &fresh).await);
        assert!(!removed(&store, &other, &theirs).await, "another workspace");
        // Nothing more to remove, and a number is never given twice.
        assert_eq!(
            store
                .prune_outputs(&dev, Timestamp(5_000), u64::MAX)
                .await
                .unwrap(),
            0
        );
        assert_eq!(save(&store, &a, "next").await.as_str(), "out_3");
    }

    #[tokio::test]
    async fn retention_by_size_removes_the_oldest_first_and_spares_the_newest() {
        let store = SqliteStore::open_in_memory().unwrap();
        let dev = WorkspaceSlug::parse("dev").unwrap();
        let a = conversation_in(&store, 1, "dev").await;
        let b = conversation_in(&store, 2, "dev").await;
        let first = save(&store, &a, "1111").await;
        let second = save(&store, &b, "2222").await;
        let third = save(&store, &a, "3333").await;
        for (c, id, at) in [(&a, &first, 10), (&b, &second, 20), (&a, &third, 30)] {
            age(&store, c, id, at).await;
        }
        // 8 bytes fit the newest two.
        assert_eq!(store.prune_outputs(&dev, Timestamp(0), 8).await.unwrap(), 1);
        assert!(removed(&store, &a, &first).await);
        assert!(!removed(&store, &b, &second).await && !removed(&store, &a, &third).await);
        // The newest stays even when it alone passes the bound.
        assert_eq!(store.prune_outputs(&dev, Timestamp(0), 1).await.unwrap(), 1);
        assert!(removed(&store, &b, &second).await);
        assert!(!removed(&store, &a, &third).await);
    }

    #[test]
    fn the_retention_migration_dates_and_keeps_the_outputs_already_saved() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        let before = &crate::schema::MIGRATIONS[..19];
        crate::schema::run_steps(&mut conn, before, 0).unwrap();
        conn.execute(
            "INSERT INTO command_outputs (conversation, number, argv, exit_code, text) \
             VALUES ('c', 1, '[]', 0, 'kept')",
            [],
        )
        .unwrap();
        crate::schema::run_steps(&mut conn, crate::schema::MIGRATIONS, 19).unwrap();
        let (at, removed, text): (i64, bool, String) = conn
            .query_row(
                "SELECT created_at, removed, text FROM command_outputs",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert!(at > 1_700_000_000_000, "dated at the migration: {at}");
        assert!(!removed);
        assert_eq!(text, "kept");
    }
}
