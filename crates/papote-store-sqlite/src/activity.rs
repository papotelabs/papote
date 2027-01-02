//! [`ActivityStore`] over SQLite: the tables `activity` and `activity_numbers` (migration 9).
//! Usage totals are summed in SQL over the stored bodies (`json_extract`): no column or
//! migration of their own.
//!
//! A batch is one transaction; each workspace's last number is raised in it, never lowered.
//! Pruning takes the oldest only: by date through `activity_by_time`, by count as every number
//! at or below `last - keep` through the primary key, so both are a range delete.

use super::{SqliteStore, backend, bodies, encode, tag};
use async_trait::async_trait;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity_log::{ActivityEntry, ActivityFilter};
use papote_core::plugin::activity_store::ActivityStore;
use papote_core::plugin::usage::{PluginUsage, Tally};
use papote_core::store::StoreError;
use papote_core::time::Timestamp;
use rusqlite::params;
use rusqlite::types::Value as SqlValue;
use std::collections::BTreeMap;

/// The usage totals ([`papote_core::plugin::usage`], whose table this follows and whose
/// `tally` the tests check it against), summed over the stored bodies' interface, count, bytes
/// and reason; the `WHERE` is completed by the caller. Pairs of columns: count, bytes.
const USAGE_SELECT: &str = "\
SELECT plugin,
  SUM(CASE WHEN outcome = 'allowed' AND iface IN ('http', 'sockets') THEN n END),
  SUM(CASE WHEN outcome = 'allowed' AND iface IN ('http', 'sockets') THEN b END),
  SUM(CASE WHEN outcome = 'allowed' AND iface = 'proxy' THEN n END),
  SUM(CASE WHEN outcome = 'allowed' AND iface = 'proxy' THEN b END),
  SUM(CASE WHEN outcome = 'allowed' AND iface = 'process' AND reason = 'started' THEN n END),
  SUM(CASE WHEN outcome = 'allowed' AND iface = 'process' THEN b END),
  SUM(CASE WHEN outcome = 'allowed' AND iface = 'secrets' THEN n END),
  SUM(CASE WHEN outcome = 'allowed' AND iface = 'secrets' THEN b END),
  SUM(CASE WHEN outcome = 'allowed' AND iface = 'filesystem' THEN n END),
  SUM(CASE WHEN outcome = 'allowed' AND iface = 'filesystem' THEN b END),
  SUM(CASE WHEN outcome = 'refused' THEN n END),
  SUM(CASE WHEN outcome = 'refused' THEN b END),
  SUM(CASE WHEN outcome = 'failed' THEN n END),
  SUM(CASE WHEN outcome = 'failed' THEN b END)
FROM (SELECT plugin, outcome, at, workspace,
    json_extract(body, '$.interface') AS iface,
    coalesce(json_extract(body, '$.count'), 1) AS n,
    coalesce(json_extract(body, '$.bytes'), 0) AS b,
    json_extract(body, '$.reason') AS reason
  FROM activity)
WHERE workspace = ?
  AND coalesce(iface, '') NOT IN ('grant', 'tool', 'request', 'user', 'event')";

/// One row of [`USAGE_SELECT`].
fn usage_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PluginUsage> {
    let tally = |i: usize| -> rusqlite::Result<Tally> {
        let count: Option<i64> = row.get(i)?;
        let bytes: Option<i64> = row.get(i + 1)?;
        Ok(Tally {
            count: count.and_then(|n| u64::try_from(n).ok()).unwrap_or(0),
            bytes: bytes.and_then(|n| u64::try_from(n).ok()).unwrap_or(0),
        })
    };
    Ok(PluginUsage {
        plugin: row.get(0)?,
        network: tally(1)?,
        proxy: tally(3)?,
        programs: tally(5)?,
        secrets: tally(7)?,
        files: tally(9)?,
        refusals: tally(11)?,
        failures: tally(13)?,
    })
}

fn int(n: u64) -> Result<i64, StoreError> {
    i64::try_from(n).map_err(backend)
}

#[async_trait]
impl ActivityStore for SqliteStore {
    async fn activity_last_numbers(&self) -> Result<BTreeMap<WorkspaceSlug, u64>, StoreError> {
        self.run(|conn| {
            let mut stmt = conn
                .prepare_cached("SELECT workspace, last FROM activity_numbers")
                .map_err(backend)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                })
                .map_err(backend)?;
            let mut out = BTreeMap::new();
            for row in rows {
                let (slug, last) = row.map_err(backend)?;
                let slug =
                    WorkspaceSlug::parse(&slug).map_err(|e| StoreError::Corrupt(e.to_string()))?;
                let last = u64::try_from(last).map_err(|e| StoreError::Corrupt(e.to_string()))?;
                out.insert(slug, last);
            }
            Ok(out)
        })
        .await
    }

    async fn append_activity(&self, entries: &[ActivityEntry]) -> Result<(), StoreError> {
        if entries.is_empty() {
            return Ok(());
        }
        let entries = entries.to_vec();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let mut last: BTreeMap<&str, u64> = BTreeMap::new();
            for e in &entries {
                let ws = e.activity.workspace.as_str();
                tx.execute(
                    "INSERT OR REPLACE INTO activity (workspace, number, at, plugin, outcome, body) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        ws,
                        int(e.number)?,
                        e.at.0,
                        e.activity.plugin.as_str(),
                        tag(&e.activity.outcome)?,
                        encode(e)?
                    ],
                )
                .map_err(backend)?;
                let top = last.entry(ws).or_default();
                *top = (*top).max(e.number);
            }
            for (ws, n) in last {
                tx.execute(
                    "INSERT INTO activity_numbers (workspace, last) VALUES (?1, ?2) \
                     ON CONFLICT (workspace) DO UPDATE SET last = max(last, excluded.last)",
                    params![ws, int(n)?],
                )
                .map_err(backend)?;
            }
            tx.commit().map_err(backend)
        })
        .await
    }

    async fn list_activity(
        &self,
        workspace: &WorkspaceSlug,
        filter: &ActivityFilter,
    ) -> Result<Vec<ActivityEntry>, StoreError> {
        // One statement per filter shape, so SQLite picks the index that serves it.
        let mut sql = String::from("SELECT body FROM activity WHERE workspace = ?");
        let mut args: Vec<SqlValue> = vec![SqlValue::Text(workspace.to_string())];
        if let Some(plugin) = &filter.plugin {
            sql.push_str(" AND plugin = ?");
            args.push(SqlValue::Text(plugin.clone()));
        }
        if let Some(outcome) = &filter.outcome {
            sql.push_str(" AND outcome = ?");
            args.push(SqlValue::Text(tag(outcome)?));
        }
        if let Some(before) = filter.before {
            sql.push_str(" AND number < ?");
            args.push(SqlValue::Integer(int(before)?));
        }
        if let Some(interface) = &filter.interface {
            sql.push_str(" AND json_extract(body, '$.interface') = ?");
            args.push(SqlValue::Text(tag(interface)?));
        }
        if let Some(kind) = &filter.kind {
            // A prefix, compared as text: `LIKE` would read `%` and `_` of a kind as wildcards.
            sql.push_str(" AND substr(json_extract(body, '$.kind'), 1, ?) = ?");
            args.push(SqlValue::Integer(kind.chars().count() as i64));
            args.push(SqlValue::Text(kind.clone()));
        }
        if let Some(conversation) = &filter.conversation {
            sql.push_str(" AND json_extract(body, '$.conversation') = ?");
            args.push(SqlValue::Text(conversation.clone()));
        }
        if let Some(since) = filter.since {
            sql.push_str(" AND at >= ?");
            args.push(SqlValue::Integer(since.0));
        }
        if let Some(until) = filter.until {
            sql.push_str(" AND at < ?");
            args.push(SqlValue::Integer(until.0));
        }
        sql.push_str(" ORDER BY number DESC LIMIT ?");
        args.push(SqlValue::Integer(int(filter.capped_limit() as u64)?));
        self.run(move |conn| bodies(conn, &sql, rusqlite::params_from_iter(args)))
            .await
    }

    async fn activity_usage(
        &self,
        workspace: &WorkspaceSlug,
        plugin: Option<&str>,
        since: Option<Timestamp>,
    ) -> Result<Vec<PluginUsage>, StoreError> {
        let mut sql = String::from(USAGE_SELECT);
        let mut args: Vec<SqlValue> = vec![SqlValue::Text(workspace.to_string())];
        if let Some(plugin) = plugin {
            sql.push_str(" AND plugin = ?");
            args.push(SqlValue::Text(plugin.to_owned()));
        }
        if let Some(since) = since {
            sql.push_str(" AND at >= ?");
            args.push(SqlValue::Integer(since.0));
        }
        sql.push_str(" GROUP BY plugin ORDER BY plugin");
        self.run(move |conn| {
            let mut stmt = conn.prepare_cached(&sql).map_err(backend)?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(args), usage_row)
                .map_err(backend)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(backend)
        })
        .await
    }

    async fn prune_activity(
        &self,
        workspace: &WorkspaceSlug,
        before: Timestamp,
        keep: u64,
    ) -> Result<u64, StoreError> {
        let ws = workspace.to_string();
        let keep = int(keep)?;
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let by_age = tx
                .execute(
                    "DELETE FROM activity WHERE workspace = ?1 AND at < ?2",
                    params![ws, before.0],
                )
                .map_err(backend)?;
            let by_count = tx
                .execute(
                    "DELETE FROM activity WHERE workspace = ?1 AND number <= \
                     (SELECT last FROM activity_numbers WHERE workspace = ?1) - ?2",
                    params![ws, keep],
                )
                .map_err(backend)?;
            tx.commit().map_err(backend)?;
            Ok((by_age + by_count) as u64)
        })
        .await
    }
}
