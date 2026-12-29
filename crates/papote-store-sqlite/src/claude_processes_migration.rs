//! Migration 37: `claudeMaxProcesses` has no limit by default (0), where it was 4.
//!
//! A workspace's record holds every setting, so each workspace made before holds the old
//! default as its own `4`, and the new default alone would never reach it. This step turns a
//! stored 4 into 0, once. Another value is one the person set and is kept; a record without
//! the key (written before the setting existed) loads the default and is not rewritten; a
//! body that is not JSON is left to its reader. A 4 the person sets afterwards stays: the
//! step never runs again. The settings are saved nowhere else (no file in the workspace's
//! folder, no template: a new workspace takes the code's defaults).

/// The step's script (see [`crate::schema`]). `CASE` reads the key only of a body that is
/// JSON, in that order, so no body fails the step.
pub(crate) const MIGRATION: &str = "UPDATE workspaces
     SET body = json_set(body, '$.settings.claudeMaxProcesses', 0)
     WHERE CASE WHEN json_valid(body)
                THEN json_extract(body, '$.settings.claudeMaxProcesses') = 4
                ELSE 0 END;";

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use crate::SqliteStore;
    use crate::schema::{MIGRATIONS, run_steps};
    use papote_core::ids::WorkspaceSlug;
    use papote_core::store::{ChangeSet, Store};
    use rusqlite::Connection;
    use serde_json::{Value, json};

    /// Step 37 is `MIGRATIONS[36]`: a database right before it has run this many.
    const BEFORE: usize = 36;

    /// A workspace's record as the store wrote it before the step, holding `limit` as its
    /// `claudeMaxProcesses`, or no such key.
    fn body(slug: &str, limit: Option<u32>) -> String {
        let mut record = json!({
            "slug": slug,
            "name": slug.to_uppercase(),
            "settings": {
                "maxStepsPerTurn": 100,
                "maxCostPerTurn": 5.25,
                "claudeStartSeconds": 60,
                "claudeIdleMinutes": 10,
                "claudeMaxMemoryMb": 4096,
            },
            "folder": "C:\\projects\\papote",
            "avatar": null,
        });
        if let Some(limit) = limit {
            record["settings"]["claudeMaxProcesses"] = json!(limit);
        }
        record.to_string()
    }

    fn insert(conn: &Connection, slug: &str, body: &str) {
        conn.execute(
            "INSERT INTO workspaces (slug, body) VALUES (?1, ?2)",
            [slug, body],
        )
        .unwrap();
    }

    fn stored(store: &SqliteStore, slug: &str) -> String {
        let conn = store.conn.lock().unwrap();
        conn.query_row("SELECT body FROM workspaces WHERE slug = ?1", [slug], |r| {
            r.get(0)
        })
        .unwrap()
    }

    async fn limit_of(store: &SqliteStore, slug: &str) -> u32 {
        let slug = WorkspaceSlug::parse(slug).unwrap();
        let workspace = store.workspace(&slug).await.unwrap().unwrap();
        workspace.settings.claude_max_processes
    }

    #[tokio::test]
    async fn a_stored_4_becomes_no_limit_and_every_other_record_is_left_as_it_is() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_steps(&mut conn, &MIGRATIONS[..BEFORE], 0).unwrap();
        insert(&conn, "four", &body("four", Some(4)));
        insert(&conn, "two", &body("two", Some(2)));
        insert(&conn, "sixteen", &body("sixteen", Some(16)));
        insert(&conn, "none", &body("none", None));
        insert(
            &conn,
            "broken",
            "not json, yet it says claudeMaxProcesses: 4",
        );
        insert(&conn, "bare", r#"{"slug":"bare"}"#);

        let store = SqliteStore::with(conn).unwrap();
        assert_eq!(store.version(), MIGRATIONS.len());

        assert_eq!(limit_of(&store, "four").await, 0);
        // Nothing else of the record moved: the same JSON with the one number changed.
        let now: Value = serde_json::from_str(&stored(&store, "four")).unwrap();
        let mut expected: Value = serde_json::from_str(&body("four", Some(4))).unwrap();
        expected["settings"]["claudeMaxProcesses"] = json!(0);
        assert_eq!(now, expected);

        assert_eq!(limit_of(&store, "two").await, 2);
        assert_eq!(limit_of(&store, "sixteen").await, 16);
        // No key: today's default, with the record not rewritten.
        assert_eq!(limit_of(&store, "none").await, 0);
        for (slug, limit) in [("two", Some(2)), ("sixteen", Some(16)), ("none", None)] {
            assert_eq!(stored(&store, slug), body(slug, limit), "{slug}");
        }
        assert_eq!(
            stored(&store, "broken"),
            "not json, yet it says claudeMaxProcesses: 4"
        );
        assert_eq!(stored(&store, "bare"), r#"{"slug":"bare"}"#);
    }

    #[tokio::test]
    async fn a_4_set_after_the_migration_stays_at_every_later_start() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("papote.db");
        {
            let mut conn = Connection::open(&db).unwrap();
            run_steps(&mut conn, &MIGRATIONS[..BEFORE], 0).unwrap();
            insert(&conn, "dev", &body("dev", Some(4)));
        }
        let slug = WorkspaceSlug::parse("dev").unwrap();
        {
            let store = SqliteStore::open(&db).unwrap();
            let mut workspace = store.workspace(&slug).await.unwrap().unwrap();
            assert_eq!(workspace.settings.claude_max_processes, 0);
            // The person sets a limit of 4 again, as `settings.set` saves it.
            workspace.settings.claude_max_processes = 4;
            let changes = ChangeSet {
                workspaces: vec![workspace],
                ..Default::default()
            };
            store.commit(changes).await.unwrap();
        }
        // The step is behind: no later start touches the person's 4.
        for _ in 0..2 {
            let store = SqliteStore::open(&db).unwrap();
            assert_eq!(store.version(), MIGRATIONS.len());
            assert_eq!(limit_of(&store, "dev").await, 4);
        }
    }
}
