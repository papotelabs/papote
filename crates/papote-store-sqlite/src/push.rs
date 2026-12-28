//! [`PushStore`] over SQLite (migration 38): `push_subscriptions`, one row per browser that
//! asked for Web Push, and `push_meta`, the fingerprint of the access key they were saved under.
//!
//! The endpoint and the keys are secrets: they leave this file only in a [`PushSubscription`],
//! whose `Debug` hides them, and no error here quotes them.

use super::{SqliteStore, backend};
use async_trait::async_trait;
use papote_core::ids::PushSubscriptionId;
use papote_core::push::{PushPrefs, PushStore, PushSubscription};
use papote_core::store::StoreError;
use papote_core::time::Timestamp;
use rusqlite::{OptionalExtension, Row, params};

/// Migration 38 (see [`crate::schema`]): one row per subscription, `endpoint` unique (a browser
/// has one), `p256dh` and `auth` its keys as bytes, `prefs` the JSON of its [`PushPrefs`],
/// `last_used` what the cap drops by; `push_meta` holds `key_fingerprint`.
pub(crate) const MIGRATION: &str = "CREATE TABLE push_subscriptions (
         id TEXT PRIMARY KEY,
         endpoint TEXT NOT NULL UNIQUE,
         p256dh BLOB NOT NULL,
         auth BLOB NOT NULL,
         prefs TEXT NOT NULL,
         last_used INTEGER NOT NULL
     );
     CREATE TABLE push_meta (
         name TEXT PRIMARY KEY,
         value TEXT NOT NULL
     ) WITHOUT ROWID;";

const COLUMNS: &str = "SELECT id, endpoint, p256dh, auth, prefs, last_used FROM push_subscriptions";

/// The row's subscription; `Err` with what did not read (never a value of it).
fn read_row(row: &Row<'_>) -> rusqlite::Result<Result<PushSubscription, String>> {
    let id: String = row.get(0)?;
    let prefs: String = row.get(4)?;
    let Ok(id) = PushSubscriptionId::parse(&id) else {
        return Ok(Err("an id that is not a push subscription's".into()));
    };
    let Ok(prefs) = serde_json::from_str::<PushPrefs>(&prefs) else {
        return Ok(Err(format!("the preferences of {id}")));
    };
    Ok(Ok(PushSubscription {
        id,
        endpoint: row.get(1)?,
        p256dh: row.get(2)?,
        auth: row.get(3)?,
        prefs,
        last_used: Timestamp(row.get(5)?),
    }))
}

fn prefs_json(prefs: &PushPrefs) -> Result<String, StoreError> {
    serde_json::to_string(prefs).map_err(|e| StoreError::Corrupt(e.to_string()))
}

#[async_trait]
impl PushStore for SqliteStore {
    async fn save_push_subscription(
        &self,
        subscription: &PushSubscription,
        replaces: Option<&PushSubscriptionId>,
        max: u32,
    ) -> Result<Vec<PushSubscriptionId>, StoreError> {
        let s = subscription.clone();
        let replaces = replaces.map(|r| r.as_str().to_owned());
        self.run(move |conn| {
            let prefs = prefs_json(&s.prefs)?;
            let tx = conn.transaction().map_err(backend)?;
            let mut removed: Vec<String> = Vec::new();
            {
                let mut gone = tx
                    .prepare_cached(
                        "DELETE FROM push_subscriptions WHERE id = ?1 OR endpoint = ?2 \
                         RETURNING id",
                    )
                    .map_err(backend)?;
                let rows = gone
                    .query_map(params![replaces, s.endpoint], |r| r.get::<_, String>(0))
                    .map_err(backend)?;
                for row in rows {
                    removed.push(row.map_err(backend)?);
                }
            }
            tx.execute(
                "INSERT INTO push_subscriptions (id, endpoint, p256dh, auth, prefs, last_used) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    s.id.as_str(),
                    s.endpoint,
                    s.p256dh,
                    s.auth,
                    prefs,
                    s.last_used.0
                ],
            )
            .map_err(backend)?;
            {
                // The new one is kept whatever its time: the others longest unused go first.
                let mut over = tx
                    .prepare_cached(
                        "DELETE FROM push_subscriptions WHERE id IN (SELECT id FROM \
                         push_subscriptions WHERE id <> ?1 ORDER BY last_used DESC, id DESC \
                         LIMIT -1 OFFSET ?2) RETURNING id",
                    )
                    .map_err(backend)?;
                let others = max.saturating_sub(1);
                let rows = over
                    .query_map(params![s.id.as_str(), others], |r| r.get::<_, String>(0))
                    .map_err(backend)?;
                for row in rows {
                    removed.push(row.map_err(backend)?);
                }
            }
            tx.commit().map_err(backend)?;
            Ok(removed
                .iter()
                .filter_map(|id| PushSubscriptionId::parse(id).ok())
                .collect())
        })
        .await
    }

    async fn push_subscriptions(&self) -> Result<Vec<PushSubscription>, StoreError> {
        self.run(|conn| {
            let sql = format!("{COLUMNS} ORDER BY id");
            let mut stmt = conn.prepare_cached(&sql).map_err(backend)?;
            let rows = stmt.query_map([], read_row).map_err(backend)?;
            let mut out = Vec::new();
            for row in rows {
                match row.map_err(backend)? {
                    Ok(s) => out.push(s),
                    Err(what) => eprintln!(
                        "papote-store-sqlite: a push subscription that no longer reads was \
                         skipped ({what})"
                    ),
                }
            }
            Ok(out)
        })
        .await
    }

    async fn push_subscription(
        &self,
        id: &PushSubscriptionId,
    ) -> Result<Option<PushSubscription>, StoreError> {
        let id = id.as_str().to_owned();
        self.run(move |conn| {
            let sql = format!("{COLUMNS} WHERE id = ?1");
            let mut stmt = conn.prepare_cached(&sql).map_err(backend)?;
            let read = stmt.query_row([id], read_row).optional().map_err(backend)?;
            match read {
                None => Ok(None),
                Some(Ok(s)) => Ok(Some(s)),
                Some(Err(what)) => Err(StoreError::Corrupt(what)),
            }
        })
        .await
    }

    async fn set_push_prefs(
        &self,
        id: &PushSubscriptionId,
        prefs: &PushPrefs,
        at: Timestamp,
    ) -> Result<bool, StoreError> {
        let (id, prefs) = (id.as_str().to_owned(), prefs_json(prefs)?);
        self.run(move |conn| {
            let changed = conn
                .execute(
                    "UPDATE push_subscriptions SET prefs = ?2, last_used = max(last_used, ?3) \
                     WHERE id = ?1",
                    params![id, prefs, at.0],
                )
                .map_err(backend)?;
            Ok(changed > 0)
        })
        .await
    }

    async fn touch_push_subscription(
        &self,
        id: &PushSubscriptionId,
        at: Timestamp,
    ) -> Result<(), StoreError> {
        let id = id.as_str().to_owned();
        self.run(move |conn| {
            conn.execute(
                "UPDATE push_subscriptions SET last_used = max(last_used, ?2) WHERE id = ?1",
                params![id, at.0],
            )
            .map_err(backend)?;
            Ok(())
        })
        .await
    }

    async fn delete_push_subscriptions(
        &self,
        ids: &[PushSubscriptionId],
    ) -> Result<usize, StoreError> {
        let ids: Vec<String> = ids.iter().map(|i| i.as_str().to_owned()).collect();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let mut removed = 0;
            for id in &ids {
                removed += tx
                    .execute("DELETE FROM push_subscriptions WHERE id = ?1", [id])
                    .map_err(backend)?;
            }
            tx.commit().map_err(backend)?;
            Ok(removed)
        })
        .await
    }

    async fn delete_push_subscription_at(
        &self,
        id: &PushSubscriptionId,
        endpoint: &str,
    ) -> Result<bool, StoreError> {
        let (id, endpoint) = (id.as_str().to_owned(), endpoint.to_owned());
        self.run(move |conn| {
            let removed = conn
                .execute(
                    "DELETE FROM push_subscriptions WHERE id = ?1 AND endpoint = ?2",
                    params![id, endpoint],
                )
                .map_err(backend)?;
            Ok(removed > 0)
        })
        .await
    }

    async fn delete_all_push_subscriptions(&self) -> Result<usize, StoreError> {
        self.run(|conn| {
            conn.execute("DELETE FROM push_subscriptions", [])
                .map_err(backend)
        })
        .await
    }

    async fn check_push_key(&self, fingerprint: &str) -> Result<bool, StoreError> {
        let fingerprint = fingerprint.to_owned();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let kept: Option<String> = tx
                .query_row(
                    "SELECT value FROM push_meta WHERE name = 'key_fingerprint'",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .map_err(backend)?;
            if kept.as_deref() == Some(fingerprint.as_str()) {
                return Ok(false);
            }
            let removed = tx
                .execute("DELETE FROM push_subscriptions", [])
                .map_err(backend)?;
            tx.execute(
                "INSERT INTO push_meta (name, value) VALUES ('key_fingerprint', ?1) \
                 ON CONFLICT (name) DO UPDATE SET value = excluded.value",
                [fingerprint],
            )
            .map_err(backend)?;
            tx.commit().map_err(backend)?;
            Ok(removed > 0)
        })
        .await
    }
}

#[cfg(test)]
#[path = "push_tests.rs"]
mod tests;
