//! [`NotificationStore`] over SQLite: the table `notifications` (migration 17), the bell.
//! `read` is kept twice, as a column for the unread lookups and in the JSON `body`; both
//! change together. A `needs-you`'s `settled` is only in `body` (no migration): the table
//! holds at most 500 rows, so reading it from the JSON is cheap.

use super::{SqliteStore, backend, bodies, encode};
use async_trait::async_trait;
use papote_core::ids::{CardId, NotificationId, WorkspaceSlug};
use papote_core::notification::{
    DismissPlace, DismissScope, Notification, NotificationCounts, NotificationRetention,
    NotificationSettled, NotificationStore, ReadScope,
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

/// The ids a [`DismissScope::Through`] takes, oldest first: `?1` the newest the person saw
/// (ids sort by time, as `list_notifications`' `before` compares them), `?2` the place
/// (`everywhere`, `workspace` with `?3` its slug, or `outside`).
const THROUGH: &str = "SELECT id FROM notifications WHERE id <= ?1 AND (?2 = 'everywhere' \
     OR (?2 = 'workspace' AND workspace = ?3) OR (?2 = 'outside' AND workspace IS NULL)) \
     ORDER BY id";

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

    async fn dismiss_notifications(
        &self,
        scope: &DismissScope,
    ) -> Result<Vec<NotificationId>, StoreError> {
        let mut scope = scope.clone();
        if let DismissScope::Ids(ids) = &mut scope {
            // Oldest first, each once.
            ids.sort();
            ids.dedup();
        }
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let gone = match scope {
                DismissScope::Ids(ids) => remove(&tx, ids)?,
                DismissScope::Conversation(c) => {
                    let ids = select_ids(
                        &tx,
                        "SELECT id FROM notifications WHERE conversation = ?1 ORDER BY id",
                        params![c.as_str()],
                    )?;
                    remove(&tx, ids)?
                }
                DismissScope::Through { through, place } => {
                    let (place, workspace) = match &place {
                        DismissPlace::Everywhere => ("everywhere", None),
                        DismissPlace::Workspace(w) => ("workspace", Some(w.as_str())),
                        DismissPlace::OutsideWorkspaces => ("outside", None),
                    };
                    let ids =
                        select_ids(&tx, THROUGH, params![through.as_str(), place, workspace])?;
                    remove(&tx, ids)?
                }
            };
            tx.commit().map_err(backend)?;
            Ok(gone)
        })
        .await
    }
}

/// The ids `sql` selects (one column), as read back.
fn select_ids(
    tx: &Transaction<'_>,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<NotificationId>, StoreError> {
    let mut stmt = tx.prepare_cached(sql).map_err(backend)?;
    let rows = stmt.query_map(params, |row| row.get(0)).map_err(backend)?;
    let ids: Vec<String> = rows.collect::<Result<_, _>>().map_err(backend)?;
    parse_ids(&ids)
}

/// Deletes `ids`; returns those that were kept, in the order given.
fn remove(
    tx: &Transaction<'_>,
    ids: Vec<NotificationId>,
) -> Result<Vec<NotificationId>, StoreError> {
    let mut stmt = tx
        .prepare_cached("DELETE FROM notifications WHERE id = ?1")
        .map_err(backend)?;
    let mut gone = Vec::new();
    for id in ids {
        if stmt.execute([id.as_str()]).map_err(backend)? == 1 {
            gone.push(id);
        }
    }
    Ok(gone)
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
#[path = "notifications_tests.rs"]
mod tests;
