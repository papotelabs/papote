//! Migration 34's code: *Never ask* stopped asking at all and *Only most important* became
//! what *Never ask* was. A workspace keeps every level whole (migration 30, and each workspace
//! made since), so a built-in level it never edited still holds the old rows: each stored
//! level, the template's and every workspace's, that is a former preset word for word
//! ([`papote_core::permission_items::former::upgraded`]) is replaced with today's. An edited
//! copy is the person's and is kept as it is.

use papote_core::permission_items::ApprovalLevel;
use papote_core::permission_items::former::upgraded;
use rusqlite::{Connection, params};

/// A value this step cannot read or write, as SQLite's error: the step fails and the database
/// stays at 33.
fn failed(e: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(e.into())
}

/// Every `(workspace, id, body)` row `sql` returns: the levels of Papote's that changed.
fn built_in_rows(conn: &Connection, sql: &str) -> rusqlite::Result<Vec<(String, String, String)>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    rows.collect()
}

/// The step: see the module's documentation.
pub(crate) fn current_presets(conn: &Connection) -> rusqlite::Result<()> {
    let template = built_in_rows(
        conn,
        "SELECT '', id, body FROM approval_levels WHERE id IN ('never', 'important-only')",
    )?;
    for (_, id, body) in template {
        if let Some(body) = replaced(&body)? {
            conn.execute(
                "UPDATE approval_levels SET body = ?1 WHERE id = ?2",
                params![body, id],
            )?;
        }
    }
    let workspaces = built_in_rows(
        conn,
        "SELECT workspace, id, body FROM workspace_levels WHERE id IN ('never', 'important-only')",
    )?;
    for (ws, id, body) in workspaces {
        if let Some(body) = replaced(&body)? {
            conn.execute(
                "UPDATE workspace_levels SET body = ?1 WHERE workspace = ?2 AND id = ?3",
                params![body, ws, id],
            )?;
        }
    }
    Ok(())
}

/// Today's preset as a body, when `body` is a former preset; `None` to keep it. A body that is
/// no level fails the step, as a read of it would fail later.
fn replaced(body: &str) -> rusqlite::Result<Option<String>> {
    let level: ApprovalLevel = serde_json::from_str(body).map_err(failed)?;
    upgraded(&level)
        .map(|today| serde_json::to_string(&today).map_err(failed))
        .transpose()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use crate::schema::{MIGRATIONS, run_steps};
    use papote_core::permission_items::former::former_presets;
    use papote_core::permission_items::{ApprovalLevel, Preset, State};
    use rusqlite::params;

    fn read(conn: &rusqlite::Connection, sql: &str, p: &[&str]) -> ApprovalLevel {
        let body: String = conn
            .query_row(sql, rusqlite::params_from_iter(p), |r| r.get(0))
            .unwrap();
        serde_json::from_str(&body).unwrap()
    }

    #[test]
    fn an_unedited_former_preset_becomes_todays_and_an_edited_one_is_kept() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        // Step 34 is `MIGRATIONS[33]`: stop right before it.
        let at = 33;
        run_steps(&mut conn, &MIGRATIONS[..at], 0).unwrap();
        let [important, never] = <[ApprovalLevel; 2]>::try_from(former_presets()).unwrap();
        let mut edited = never.clone();
        edited.everything_else = State::Deny;
        let insert = |ws: &str, level: &ApprovalLevel, at: i64| {
            conn.execute(
                "INSERT INTO workspace_levels (workspace, id, position, body) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![ws, level.id, at, serde_json::to_string(level).unwrap()],
            )
            .unwrap();
        };
        insert("a", &important, 2);
        insert("a", &never, 3);
        insert("b", &edited, 3);
        conn.execute(
            "INSERT INTO approval_levels (id, position, body) VALUES (?1, 1, ?2)",
            params![never.id, serde_json::to_string(&never).unwrap()],
        )
        .unwrap();
        run_steps(&mut conn, MIGRATIONS, at).unwrap();
        let ws = "SELECT body FROM workspace_levels WHERE workspace = ?1 AND id = ?2";
        assert_eq!(
            read(&conn, ws, &["a", "important-only"]),
            ApprovalLevel::preset(Preset::OnlyMostImportant)
        );
        assert_eq!(
            read(&conn, ws, &["a", "never"]),
            ApprovalLevel::preset(Preset::NeverAsk)
        );
        assert_eq!(read(&conn, ws, &["b", "never"]), edited);
        assert_eq!(
            read(
                &conn,
                "SELECT body FROM approval_levels WHERE id = ?1",
                &["never"]
            ),
            ApprovalLevel::preset(Preset::NeverAsk)
        );
    }
}
