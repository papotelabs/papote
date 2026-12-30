//! The code of migrations 34 and 35: *Never ask* stopped asking at all and *Only most
//! important* became what *Never ask* was. A workspace keeps every level whole (migration 30,
//! and each workspace made since), so a built-in level it never edited still holds the old
//! rows: each stored level, the template's and every workspace's, that is a former preset
//! ([`papote_core::permission_items::former::upgraded`]) is replaced with today's. An edited
//! copy is the person's and is kept as it is (step 40 then gives one that has no Ask row the
//! locked rows, [`crate::locked_rows_migration`]).
//!
//! 34 ran when only a copy equal word for word counted, so a level with a row **Always
//! allow** had put on top was kept and *Never ask* went on asking about hosts. 35 runs the
//! same step with those rows recognised; a level already current is not touched, so running
//! both on one database is the same as running the second.

use papote_core::permission_items::ApprovalLevel;
use papote_core::permission_items::former::upgraded;
use rusqlite::{Connection, params};

/// A value this step cannot read or write, as SQLite's error: the step fails and the database
/// stays at the version before it.
pub(crate) fn failed(e: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(e.into())
}

/// Every `(workspace, id, body)` row `sql` returns.
fn level_rows(conn: &Connection, sql: &str) -> rusqlite::Result<Vec<(String, String, String)>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    rows.collect()
}

/// Writes, in the template and in every workspace, the new body `change` gives a stored level
/// that `filter` (an SQL `WHERE`, written in code, or empty) selects. A level it gives `None`
/// for is not written, so its stored text stays byte for byte.
pub(crate) fn rewrite_levels(
    conn: &Connection,
    filter: &str,
    change: fn(&str) -> rusqlite::Result<Option<String>>,
) -> rusqlite::Result<()> {
    let template = level_rows(
        conn,
        &format!("SELECT '', id, body FROM approval_levels {filter}"),
    )?;
    for (_, id, body) in template {
        if let Some(body) = change(&body)? {
            conn.execute(
                "UPDATE approval_levels SET body = ?1 WHERE id = ?2",
                params![body, id],
            )?;
        }
    }
    let workspaces = level_rows(
        conn,
        &format!("SELECT workspace, id, body FROM workspace_levels {filter}"),
    )?;
    for (ws, id, body) in workspaces {
        if let Some(body) = change(&body)? {
            conn.execute(
                "UPDATE workspace_levels SET body = ?1 WHERE workspace = ?2 AND id = ?3",
                params![body, ws, id],
            )?;
        }
    }
    Ok(())
}

/// The step: see the module's documentation.
pub(crate) fn current_presets(conn: &Connection) -> rusqlite::Result<()> {
    rewrite_levels(conn, "WHERE id IN ('never', 'important-only')", replaced)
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

    /// The level as a workspace held it after step 34: the former *Never ask* with the two
    /// rows **Always allow** put on top of it from a refused-host card.
    const ANSWERED_NEVER: &str = r#"{
        "id": "never",
        "name": "Never ask",
        "description": "Never asks, except before giving a plugin a large permission or letting a command reach a host.",
        "rules": [
            { "item": "network:https://index.crates.io", "state": "allow" },
            { "item": "network:https://github.com", "state": "allow" },
            { "item": "network:*", "state": "ask" }
        ],
        "everythingElse": "allow"
    }"#;

    #[test]
    fn step_35_upgrades_a_former_preset_with_always_allow_rows_on_top() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        // A database step 34 already ran on: step 35 is `MIGRATIONS[34]`.
        let at = 34;
        run_steps(&mut conn, &MIGRATIONS[..at], 0).unwrap();
        let answered: ApprovalLevel = serde_json::from_str(ANSWERED_NEVER).unwrap();
        assert!(!answered.never_asks());
        let mut important = former_presets().remove(0);
        important
            .rules
            .splice(0..0, answered.rules[..2].iter().cloned());
        let mut edited = answered.clone();
        edited.rules[0].state = State::Deny;
        let insert = |ws: &str, level: &ApprovalLevel| {
            conn.execute(
                "INSERT INTO workspace_levels (workspace, id, position, body) \
                 VALUES (?1, ?2, 3, ?3)",
                params![ws, level.id, serde_json::to_string(level).unwrap()],
            )
            .unwrap();
        };
        insert("a", &answered);
        insert("a", &important);
        insert("b", &edited);
        // The template's copy, in the shape the person's workspace held, as stored text.
        conn.execute(
            "INSERT INTO approval_levels (id, position, body) VALUES ('never', 1, ?1)",
            params![ANSWERED_NEVER],
        )
        .unwrap();
        run_steps(&mut conn, MIGRATIONS, at).unwrap();
        let ws = "SELECT body FROM workspace_levels WHERE workspace = ?1 AND id = ?2";
        let never = read(&conn, ws, &["a", "never"]);
        assert_eq!(never, ApprovalLevel::preset(Preset::NeverAsk));
        assert!(never.never_asks());
        let mut kept_on_top = ApprovalLevel::preset(Preset::OnlyMostImportant);
        kept_on_top
            .rules
            .splice(0..0, answered.rules[..2].iter().cloned());
        assert_eq!(read(&conn, ws, &["a", "important-only"]), kept_on_top);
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
