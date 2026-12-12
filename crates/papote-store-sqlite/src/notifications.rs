//! [`NotificationStore`] over SQLite: the table `notifications` (migration 17), the bell.
//! `read` is kept twice, as a column for the unread lookups and in the JSON `body`; both
//! change together. A `needs-you`'s `settled` is only in `body` (no migration): the table
//! holds at most 500 rows, so reading it from the JSON is cheap.

use super::{SqliteStore, backend, bodies, encode};
use async_trait::async_trait;
use papote_core::ids::{CardId, NotificationId, WorkspaceSlug};
use papote_core::notification::{
    Notification, NotificationCounts, NotificationRetention, NotificationSettled,
    NotificationStore, ReadScope,
};
use papote_core::store::StoreError;
use rusqlite::{Transaction, params};

/// Marks one notification read, in its column and its body; changes nothing when it is read
/// or unknown.
const MARK_READ: &str = "UPDATE notifications SET read = 1, body = json_set(body, '$.read', \
     json('true')) WHERE id = ?1 AND read = 0";

/// A `needs-you` row whose card has not settled, in SQL over the JSON `body`.
const WAITING: &str = "json_extract(body, '$.kind') = 'needs-you' \
     AND json_extract(body, '$.settled') IS NULL";

#[async_trait]
impl NotificationStore for SqliteStore {
    async fn insert_notification(
        &self,
        notification: &Notification,
        keep: NotificationRetention,
    ) -> Result<(), StoreError> {
        let n = notification.clone();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            tx.execute(
                "INSERT OR REPLACE INTO notifications (id, workspace, conversation, at, read, body) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    n.id.as_str(),
                    n.workspace.as_ref().map(WorkspaceSlug::as_str),
                    n.conversation.as_ref().map(|c| c.as_str()),
                    n.at.0,
                    n.read,
                    encode(&n)?
                ],
            )
            .map_err(backend)?;
            tx.execute(
                "DELETE FROM notifications WHERE at < ?1",
                [keep.before.0],
            )
            .map_err(backend)?;
            tx.execute(
                "DELETE FROM notifications WHERE id NOT IN \
                 (SELECT id FROM notifications ORDER BY id DESC LIMIT ?1)",
                [keep.max],
            )
            .map_err(backend)?;
            tx.commit().map_err(backend)
        })
        .await
    }

    async fn list_notifications(
        &self,
        before: Option<&NotificationId>,
        limit: u32,
    ) -> Result<Vec<Notification>, StoreError> {
        let before = before.map(|b| b.as_str().to_owned());
        self.run(move |conn| match before {
            Some(b) => bodies(
                conn,
                "SELECT body FROM notifications WHERE id < ?1 ORDER BY id DESC LIMIT ?2",
                params![b, limit],
            ),
            None => bodies(
                conn,
                "SELECT body FROM notifications ORDER BY id DESC LIMIT ?1",
                [limit],
            ),
        })
        .await
    }

    async fn notification_counts(&self) -> Result<NotificationCounts, StoreError> {
        self.run(|conn| {
            conn.query_row(
                &format!(
                    "SELECT COUNT(*), COALESCE(SUM({WAITING}), 0) FROM notifications \
                     WHERE read = 0"
                ),
                [],
                |row| {
                    Ok(NotificationCounts {
                        unread: row.get(0)?,
                        needs_you: row.get(1)?,
                    })
                },
            )
            .map_err(backend)
        })
        .await
    }

    async fn settle_notifications(
        &self,
        card: &CardId,
        settled: &NotificationSettled,
    ) -> Result<Vec<NotificationId>, StoreError> {
        let (card, settled) = (card.as_str().to_owned(), encode(settled)?);
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let ids: Vec<String> = {
                let mut stmt = tx
                    .prepare_cached(&format!(
                        "SELECT id FROM notifications WHERE json_extract(body, '$.card') = ?1 \
                         AND {WAITING} ORDER BY id"
                    ))
                    .map_err(backend)?;
                let rows = stmt.query_map([&card], |row| row.get(0)).map_err(backend)?;
                rows.collect::<Result<_, _>>().map_err(backend)?
            };
            {
                let mut stmt = tx
                    .prepare_cached(
                        "UPDATE notifications SET body = json_set(body, '$.settled', json(?2)) \
                         WHERE id = ?1",
                    )
                    .map_err(backend)?;
                for id in &ids {
                    stmt.execute(params![id, settled]).map_err(backend)?;
                }
            }
            tx.commit().map_err(backend)?;
            parse_ids(&ids)
        })
        .await
    }

    async fn mark_notifications_read(
        &self,
        ids: &[NotificationId],
    ) -> Result<Vec<NotificationId>, StoreError> {
        let mut ids = ids.to_vec();
        ids.sort();
        ids.dedup();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let changed = mark(&tx, ids)?;
            tx.commit().map_err(backend)?;
            Ok(changed)
        })
        .await
    }

    async fn mark_all_notifications_read(
        &self,
        scope: &ReadScope,
    ) -> Result<Vec<NotificationId>, StoreError> {
        let workspace = scope.workspace.as_ref().map(|w| w.as_str().to_owned());
        let conversation = scope.conversation.as_ref().map(|c| c.as_str().to_owned());
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let ids: Vec<String> = {
                let mut stmt = tx
                    .prepare_cached(
                        "SELECT id FROM notifications WHERE read = 0 \
                         AND (?1 IS NULL OR workspace = ?1) \
                         AND (?2 IS NULL OR conversation = ?2) ORDER BY id",
                    )
                    .map_err(backend)?;
                let rows = stmt
                    .query_map([&workspace, &conversation], |row| row.get(0))
                    .map_err(backend)?;
                rows.collect::<Result<_, _>>().map_err(backend)?
            };
            let changed = mark(&tx, parse_ids(&ids)?)?;
            tx.commit().map_err(backend)?;
            Ok(changed)
        })
        .await
    }
}

/// Ids read back from the table.
fn parse_ids(ids: &[String]) -> Result<Vec<NotificationId>, StoreError> {
    ids.iter()
        .map(|id| NotificationId::parse(id).map_err(|e| StoreError::Corrupt(e.to_string())))
        .collect()
}

/// Marks `ids` read; returns those that were unread, in the order given.
fn mark(tx: &Transaction<'_>, ids: Vec<NotificationId>) -> Result<Vec<NotificationId>, StoreError> {
    let mut stmt = tx.prepare_cached(MARK_READ).map_err(backend)?;
    let mut changed = Vec::new();
    for id in ids {
        if stmt.execute([id.as_str()]).map_err(backend)? == 1 {
            changed.push(id);
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::card::CardStatus;
    use papote_core::ids::ConversationId;
    use papote_core::notification::NotificationKind;
    use papote_core::store::Store;
    use papote_core::time::Timestamp;

    fn note(n: u32, workspace: Option<&str>, at: i64) -> Notification {
        Notification {
            id: NotificationId::parse(&format!("n_{n:026}")).unwrap(),
            workspace: workspace.map(|w| WorkspaceSlug::parse(w).unwrap()),
            conversation: Some(ConversationId::parse(&format!("c_{n:026}")).unwrap()),
            card: None,
            kind: NotificationKind::TurnFinished,
            title: format!("t{n}"),
            body: None,
            action: None,
            refused: None,
            secret_store_locked: false,
            program_missing: None,
            plugin_updated: None,
            at: Timestamp(at),
            read: false,
            settled: None,
        }
    }

    const KEEP_ALL: NotificationRetention = NotificationRetention {
        before: Timestamp(0),
        max: 500,
    };

    async fn store_with(notes: &[Notification]) -> SqliteStore {
        let s = SqliteStore::open_in_memory().unwrap();
        for n in notes {
            s.insert_notification(n, KEEP_ALL).await.unwrap();
        }
        s
    }

    #[tokio::test]
    async fn lists_newest_first_and_pages_with_before() {
        let s = store_with(&[note(1, Some("dev"), 1), note(2, None, 2), note(3, None, 3)]).await;
        let all = s.list_notifications(None, 10).await.unwrap();
        let titles: Vec<_> = all.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["t3", "t2", "t1"]);
        assert_eq!(all[2], note(1, Some("dev"), 1));
        let older = s.list_notifications(Some(&all[1].id), 10).await.unwrap();
        assert_eq!(older, vec![note(1, Some("dev"), 1)]);
        assert_eq!(s.list_notifications(None, 1).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn marks_read_once_in_the_column_and_the_body() {
        let s = store_with(&[note(1, Some("dev"), 1), note(2, None, 2)]).await;
        let one = note(1, None, 1).id;
        let unknown = note(9, None, 9).id;
        let changed = s
            .mark_notifications_read(&[one.clone(), one.clone(), unknown])
            .await
            .unwrap();
        assert_eq!(changed, vec![one.clone()]);
        assert_eq!(s.notification_counts().await.unwrap().unread, 1);
        let listed = s.list_notifications(None, 10).await.unwrap();
        assert!(listed.iter().find(|n| n.id == one).unwrap().read);
        assert!(s.mark_notifications_read(&[one]).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn mark_all_read_takes_a_workspace_or_every_one() {
        let s = store_with(&[
            note(1, Some("dev"), 1),
            note(2, Some("other"), 2),
            note(3, None, 3),
        ])
        .await;
        let dev = ReadScope {
            workspace: Some(WorkspaceSlug::parse("dev").unwrap()),
            ..ReadScope::default()
        };
        let changed = s.mark_all_notifications_read(&dev).await.unwrap();
        assert_eq!(changed, vec![note(1, None, 1).id]);
        let rest = s
            .mark_all_notifications_read(&ReadScope::default())
            .await
            .unwrap();
        assert_eq!(rest, vec![note(2, None, 2).id, note(3, None, 3).id]);
        assert_eq!(s.notification_counts().await.unwrap().unread, 0);
    }

    #[tokio::test]
    async fn mark_all_read_takes_a_conversation_and_both_scopes_together() {
        let mut second = note(4, Some("dev"), 4);
        second.conversation = note(1, None, 1).conversation;
        let s = store_with(&[note(1, Some("dev"), 1), note(2, Some("dev"), 2), second]).await;
        let scope = |workspace: &str| ReadScope {
            workspace: Some(WorkspaceSlug::parse(workspace).unwrap()),
            conversation: note(1, None, 1).conversation,
        };
        let elsewhere = s
            .mark_all_notifications_read(&scope("other"))
            .await
            .unwrap();
        assert!(elsewhere.is_empty());
        let changed = s.mark_all_notifications_read(&scope("dev")).await.unwrap();
        assert_eq!(changed, vec![note(1, None, 1).id, note(4, None, 4).id]);
        assert_eq!(s.notification_counts().await.unwrap().unread, 1);
        let listed = s.list_notifications(None, 10).await.unwrap();
        assert!(
            listed
                .iter()
                .filter(|n| n.id != note(2, None, 2).id)
                .all(|n| n.read)
        );
        let conversation_only = ReadScope {
            conversation: note(1, None, 1).conversation,
            ..ReadScope::default()
        };
        assert!(
            s.mark_all_notifications_read(&conversation_only)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn insert_drops_the_oldest_by_age_then_by_count() {
        let s = store_with(&[note(1, None, 10), note(2, None, 20), note(3, None, 30)]).await;
        let keep = NotificationRetention {
            before: Timestamp(15),
            max: 2,
        };
        s.insert_notification(&note(4, None, 40), keep)
            .await
            .unwrap();
        let ids: Vec<_> = s.list_notifications(None, 10).await.unwrap();
        let titles: Vec<_> = ids.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["t4", "t3"]);
    }

    #[tokio::test]
    async fn settles_the_waiting_needs_you_of_a_card_once_and_counts_them() {
        let card = CardId::parse(&format!("k_{:026}", 7)).unwrap();
        let waiting = |n| Notification {
            kind: NotificationKind::NeedsYou,
            card: Some(card.clone()),
            ..note(n, None, i64::from(n))
        };
        let s = store_with(&[waiting(1), waiting(2), note(3, None, 3)]).await;
        s.mark_notifications_read(&[note(2, None, 2).id])
            .await
            .unwrap();
        let counts = s.notification_counts().await.unwrap();
        assert_eq!((counts.unread, counts.needs_you), (2, 1));
        let settled = NotificationSettled {
            status: CardStatus::Answered,
            at: Timestamp(9),
            summary: Some("SQLite".into()),
        };
        let changed = s.settle_notifications(&card, &settled).await.unwrap();
        assert_eq!(changed, vec![note(1, None, 1).id, note(2, None, 2).id]);
        let counts = s.notification_counts().await.unwrap();
        assert_eq!((counts.unread, counts.needs_you), (2, 0));
        let listed = s.list_notifications(None, 10).await.unwrap();
        assert_eq!(listed[2].settled, Some(settled.clone()));
        assert!(listed[1].read && listed[1].settled.is_some());
        assert_eq!(listed[0].settled, None);
        assert!(
            s.settle_notifications(&card, &settled)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn a_purged_conversation_takes_its_notifications() {
        let s = store_with(&[note(1, None, 1), note(2, None, 2)]).await;
        s.purge_conversation(&ConversationId::parse(&format!("c_{:026}", 1)).unwrap())
            .await
            .unwrap();
        let left = s.list_notifications(None, 10).await.unwrap();
        assert_eq!(left, vec![note(2, None, 2)]);
    }

    #[tokio::test]
    async fn a_deleted_workspaces_entries_follow_its_conversations_out_or_go() {
        let s = SqliteStore::open_in_memory().unwrap();
        s.commit(crate::tests::records()).await.unwrap();
        let mut notice = note(2, Some("dev"), 2);
        notice.conversation = None;
        for n in [note(1, Some("dev"), 1), notice, note(3, Some("kept"), 3)] {
            s.insert_notification(&n, KEEP_ALL).await.unwrap();
        }
        let dev = WorkspaceSlug::parse("dev").unwrap();
        s.delete_workspace(&dev, Timestamp(9))
            .await
            .unwrap()
            .unwrap();

        let left = s.list_notifications(None, 10).await.unwrap();
        assert_eq!(left, vec![note(3, Some("kept"), 3), note(1, None, 1)]);
        let scope = ReadScope {
            workspace: Some(dev),
            conversation: None,
        };
        assert!(
            s.mark_all_notifications_read(&scope)
                .await
                .unwrap()
                .is_empty(),
            "a new workspace of the same slug inherits none"
        );
    }
}
