//! [`AutomationStore`] over SQLite: the tables `automation_approvals`, `automation_runs` and
//! `automation_schedule` (migration 28). All three go with the workspace
//! (`ROWS_OF_A_WORKSPACE`) and with a plugin that leaves the added list (`drop_unlisted`);
//! every write that removes run rows first copies them to `automation_cleanup` (migration 29),
//! so the core disposes of their conversations until it is done ([`mark_for_cleanup`]).

use super::{SqliteStore, backend};
use async_trait::async_trait;
use papote_core::automation::{
    AutomationRef, AutomationRun, AutomationSchedule, AutomationStore, CLOSED_DURING_RUN, RunEnd,
};
use papote_core::ids::{ConversationId, RunId, WorkspaceSlug};
use papote_core::plugin::names::PluginId;
use papote_core::store::StoreError;
use papote_core::time::Timestamp;
use rusqlite::{Connection, Row, params};
use std::collections::BTreeMap;

/// Migration 29 (see [`crate::schema`]): `automation_cleanup`, the runs removed whose hidden
/// conversations are not yet known gone, with the columns of `automation_runs`.
pub(crate) const CLEANUP_MIGRATION: &str = "CREATE TABLE automation_cleanup (
         run TEXT PRIMARY KEY,
         workspace TEXT NOT NULL,
         plugin TEXT NOT NULL,
         key TEXT NOT NULL,
         conversation TEXT NOT NULL,
         started_at INTEGER NOT NULL,
         ended_at INTEGER,
         ok INTEGER,
         error TEXT
     );";

/// A run's columns, in the order [`run_of`] reads them.
const RUN: &str = "workspace, plugin, key, run, conversation, started_at, ended_at, ok, error";
/// The rows of one automation, by `?1` workspace, `?2` plugin and `?3` key.
const OF_ONE: &str = "workspace = ?1 AND plugin = ?2 AND key = ?3";

fn corrupt(e: impl std::fmt::Display) -> StoreError {
    StoreError::Corrupt(e.to_string())
}

/// The three texts an automation's rows are kept by.
fn address(a: &AutomationRef) -> (String, String, String) {
    (
        a.workspace.as_str().to_owned(),
        a.plugin.as_str().to_owned(),
        a.key.clone(),
    )
}

/// One row of `automation_runs`, as text and numbers.
type RawRun = (
    (String, String, String),
    (String, String, i64),
    (Option<i64>, Option<bool>, Option<String>),
);

fn raw_run(row: &Row<'_>) -> rusqlite::Result<RawRun> {
    Ok((
        (row.get(0)?, row.get(1)?, row.get(2)?),
        (row.get(3)?, row.get(4)?, row.get(5)?),
        (row.get(6)?, row.get(7)?, row.get(8)?),
    ))
}

/// The run of a row; a row whose ids no longer parse is corrupt, never skipped: a run left
/// out could let a second one start.
fn run_of(raw: RawRun) -> Result<AutomationRun, StoreError> {
    let ((workspace, plugin, key), (run, conversation, started_at), (ended_at, ok, error)) = raw;
    Ok(AutomationRun {
        automation: AutomationRef {
            workspace: WorkspaceSlug::parse(&workspace).map_err(corrupt)?,
            plugin: PluginId::parse(&plugin).map_err(corrupt)?,
            key,
        },
        run: RunId::parse(&run).map_err(corrupt)?,
        conversation: ConversationId::parse(&conversation).map_err(corrupt)?,
        started_at: Timestamp(started_at),
        end: ended_at.map(|at| RunEnd {
            at: Timestamp(at),
            ok: ok.unwrap_or(false),
            error,
        }),
    })
}

/// The runs `sql` selects (its columns [`RUN`]), in its order.
fn runs(
    conn: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<AutomationRun>, StoreError> {
    let mut stmt = conn.prepare_cached(sql).map_err(backend)?;
    let rows = stmt.query_map(params, raw_run).map_err(backend)?;
    rows.map(|row| run_of(row.map_err(backend)?)).collect()
}

/// The runs of one automation, newest first.
fn runs_of(
    conn: &Connection,
    at: &(String, String, String),
) -> Result<Vec<AutomationRun>, StoreError> {
    let sql = format!(
        "SELECT {RUN} FROM automation_runs WHERE {OF_ONE} ORDER BY started_at DESC, run DESC"
    );
    runs(conn, &sql, params![at.0, at.1, at.2])
}

/// Marks for cleanup, in `tx`, the conversations of the `automation_runs` rows `filter` (an
/// SQL condition over that table) selects, before the caller removes those rows: their
/// removal and the marks are one write.
pub(crate) fn mark_for_cleanup(
    tx: &Connection,
    filter: &str,
    params: impl rusqlite::Params,
) -> Result<(), StoreError> {
    let sql = format!(
        "INSERT OR IGNORE INTO automation_cleanup ({RUN}) \
         SELECT {RUN} FROM automation_runs WHERE {filter}"
    );
    tx.execute(&sql, params).map_err(backend)?;
    Ok(())
}

/// What `sql` keeps for each key of one plugin (`?2`) of one workspace (`?1`): its first
/// column is the key, `value` reads the rest.
fn per_key<T>(
    conn: &Connection,
    sql: &str,
    (workspace, plugin): (&str, &str),
    value: impl Fn(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<BTreeMap<String, T>, StoreError> {
    let mut stmt = conn.prepare_cached(sql).map_err(backend)?;
    let rows = stmt
        .query_map([workspace, plugin], |row| Ok((row.get(0)?, value(row)?)))
        .map_err(backend)?;
    rows.collect::<Result<_, _>>().map_err(backend)
}

#[async_trait]
impl AutomationStore for SqliteStore {
    async fn automation_approvals(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
    ) -> Result<BTreeMap<String, String>, StoreError> {
        let (ws, plugin) = (workspace.as_str().to_owned(), plugin.as_str().to_owned());
        self.run(move |conn| {
            let sql = "SELECT key, hash FROM automation_approvals \
                       WHERE workspace = ?1 AND plugin = ?2";
            per_key(conn, sql, (ws.as_str(), plugin.as_str()), |row| row.get(1))
        })
        .await
    }

    async fn approve_automation(
        &self,
        automation: &AutomationRef,
        shown: &str,
        current: &str,
    ) -> Result<bool, StoreError> {
        // A stale panel approves nothing: what it showed is not what would run.
        if shown != current {
            return Ok(false);
        }
        let (at, hash) = (address(automation), current.to_owned());
        self.run(move |conn| {
            conn.execute(
                "INSERT INTO automation_approvals (workspace, plugin, key, hash) \
                 VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (workspace, plugin, key) DO UPDATE SET hash = excluded.hash",
                params![at.0, at.1, at.2, hash],
            )
            .map_err(backend)?;
            Ok(true)
        })
        .await
    }

    async fn revoke_automation(
        &self,
        automation: &AutomationRef,
    ) -> Result<Vec<AutomationRun>, StoreError> {
        let at = address(automation);
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let removed = runs_of(&tx, &at)?;
            mark_for_cleanup(&tx, OF_ONE, params![at.0, at.1, at.2])?;
            for table in [
                "automation_approvals",
                "automation_runs",
                "automation_schedule",
            ] {
                // Names from the list above, never from input.
                tx.execute(
                    &format!("DELETE FROM {table} WHERE {OF_ONE}"),
                    params![at.0, at.1, at.2],
                )
                .map_err(backend)?;
            }
            tx.commit().map_err(backend)?;
            Ok(removed)
        })
        .await
    }

    async fn start_automation_run(
        &self,
        run: &AutomationRun,
        approved: &str,
    ) -> Result<bool, StoreError> {
        let at = address(&run.automation);
        let (id, conversation) = (run.run.to_string(), run.conversation.to_string());
        let (started, approved) = (run.started_at.0, approved.to_owned());
        self.run(move |conn| {
            // One statement: a revoke is written wholly before or after it, never between
            // the check of the approval and the run's row.
            let added = conn
                .execute(
                    &format!(
                        "INSERT INTO automation_runs \
                         (workspace, plugin, key, run, conversation, started_at) \
                         SELECT ?1, ?2, ?3, ?4, ?5, ?6 WHERE NOT EXISTS \
                         (SELECT 1 FROM automation_runs WHERE {OF_ONE} AND ended_at IS NULL) \
                         AND EXISTS \
                         (SELECT 1 FROM automation_approvals WHERE {OF_ONE} AND hash = ?7)"
                    ),
                    params![at.0, at.1, at.2, id, conversation, started, approved],
                )
                .map_err(backend)?;
            Ok(added == 1)
        })
        .await
    }

    async fn end_automation_run(&self, run: &RunId, end: RunEnd) -> Result<bool, StoreError> {
        let id = run.to_string();
        self.run(move |conn| {
            let ended = conn
                .execute(
                    "UPDATE automation_runs SET ended_at = ?2, ok = ?3, error = ?4 \
                     WHERE run = ?1 AND ended_at IS NULL",
                    params![id, end.at.0, end.ok, end.error],
                )
                .map_err(backend)?;
            Ok(ended == 1)
        })
        .await
    }

    async fn automation_runs(
        &self,
        automation: &AutomationRef,
    ) -> Result<Vec<AutomationRun>, StoreError> {
        let at = address(automation);
        self.run(move |conn| runs_of(conn, &at)).await
    }

    async fn purge_automation_runs(
        &self,
        automation: &AutomationRef,
        keep: usize,
    ) -> Result<Vec<AutomationRun>, StoreError> {
        let at = address(automation);
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let removed: Vec<AutomationRun> = runs_of(&tx, &at)?
                .into_iter()
                .skip(keep)
                .filter(|run| run.end.is_some())
                .collect();
            for run in &removed {
                mark_for_cleanup(&tx, "run = ?1", [run.run.as_str()])?;
                tx.execute(
                    "DELETE FROM automation_runs WHERE run = ?1",
                    [run.run.as_str()],
                )
                .map_err(backend)?;
            }
            tx.commit().map_err(backend)?;
            Ok(removed)
        })
        .await
    }

    async fn fail_open_automation_runs(
        &self,
        at: Timestamp,
    ) -> Result<Vec<AutomationRun>, StoreError> {
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            let sql = format!(
                "SELECT {RUN} FROM automation_runs WHERE ended_at IS NULL \
                 ORDER BY started_at, run"
            );
            let mut open = runs(&tx, &sql, [])?;
            for run in &mut open {
                // A clock set back since the run started never ends it before its start.
                let end = RunEnd {
                    at: at.max(run.started_at),
                    ok: false,
                    error: Some(CLOSED_DURING_RUN.to_owned()),
                };
                tx.execute(
                    "UPDATE automation_runs SET ended_at = ?2, ok = 0, error = ?3 \
                     WHERE run = ?1 AND ended_at IS NULL",
                    params![run.run.as_str(), end.at.0, end.error],
                )
                .map_err(backend)?;
                run.end = Some(end);
            }
            tx.commit().map_err(backend)?;
            Ok(open)
        })
        .await
    }

    async fn automation_schedules(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
    ) -> Result<BTreeMap<String, AutomationSchedule>, StoreError> {
        let (ws, plugin) = (workspace.as_str().to_owned(), plugin.as_str().to_owned());
        self.run(move |conn| {
            let sql = "SELECT key, next_due, last_skipped FROM automation_schedule \
                       WHERE workspace = ?1 AND plugin = ?2";
            per_key(conn, sql, (ws.as_str(), plugin.as_str()), |row| {
                Ok(AutomationSchedule {
                    next_due: row.get::<_, Option<i64>>(1)?.map(Timestamp),
                    last_skipped: row.get::<_, Option<i64>>(2)?.map(Timestamp),
                })
            })
        })
        .await
    }

    async fn set_automation_schedule(
        &self,
        automation: &AutomationRef,
        schedule: AutomationSchedule,
    ) -> Result<(), StoreError> {
        let at = address(automation);
        let (next_due, last_skipped) = (
            schedule.next_due.map(|t| t.0),
            schedule.last_skipped.map(|t| t.0),
        );
        self.run(move |conn| {
            conn.execute(
                "INSERT INTO automation_schedule \
                 (workspace, plugin, key, next_due, last_skipped) VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT (workspace, plugin, key) DO UPDATE SET \
                 next_due = excluded.next_due, last_skipped = excluded.last_skipped",
                params![at.0, at.1, at.2, next_due, last_skipped],
            )
            .map_err(backend)?;
            Ok(())
        })
        .await
    }

    async fn automation_cleanups(&self) -> Result<Vec<AutomationRun>, StoreError> {
        self.run(move |conn| {
            let sql = format!("SELECT {RUN} FROM automation_cleanup ORDER BY started_at, run");
            runs(conn, &sql, [])
        })
        .await
    }

    async fn mark_automation_cleanup(&self, run: &AutomationRun) -> Result<(), StoreError> {
        let at = address(&run.automation);
        let (id, conversation) = (run.run.to_string(), run.conversation.to_string());
        let started_at = run.started_at.0;
        self.run(move |conn| {
            conn.execute(
                &format!(
                    "INSERT OR IGNORE INTO automation_cleanup ({RUN}) \
                          VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, NULL, NULL)"
                ),
                params![at.0, at.1, at.2, id, conversation, started_at],
            )
            .map_err(backend)?;
            Ok(())
        })
        .await
    }

    async fn automation_cleaned(&self, conversations: &[ConversationId]) -> Result<(), StoreError> {
        let gone: Vec<String> = conversations.iter().map(ToString::to_string).collect();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            for conversation in &gone {
                tx.execute(
                    "DELETE FROM automation_cleanup WHERE conversation = ?1",
                    [conversation],
                )
                .map_err(backend)?;
            }
            tx.commit().map_err(backend)?;
            Ok(())
        })
        .await
    }
}

#[cfg(test)]
#[path = "automations_tests.rs"]
mod tests;
