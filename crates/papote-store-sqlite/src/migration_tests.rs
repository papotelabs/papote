//! Migration 2 (nullable `conversations.workspace`) on a database made by migration 1, and
//! migration 4 (workspaces to seed with the plugins found) on one at version 3, and migration 5
//! (each conversation's agent and effort) on one at version 4, and migration 6 (agents'
//! defaults per workspace) on one at version 5, and migration 7 (now a no-op: each workspace's
//! folder defaults to none) on one at version 6, and migration 8 (no plugin added anywhere, no
//! seeding) on one at version 7.

use super::SqliteStore;
use super::schema::MIGRATIONS;
use papote_core::agent_default::AgentDefault;
use papote_core::conversation::{Conversation, ConversationState};
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::store::{ChangeSet, Store};
use papote_core::time::Timestamp;
use rusqlite::Connection;

fn conv(n: u32, workspace: Option<&str>) -> Conversation {
    Conversation {
        id: ConversationId::parse(&format!("c_{n:026}")).unwrap(),
        workspace: workspace.map(|w| WorkspaceSlug::parse(w).unwrap()),
        title: format!("Conversation {n}"),
        tags: Vec::new(),
        meta: Vec::new(),
        state: ConversationState::YourTurn,
        agent: "assistant".into(),
        provider: "anthropic".into(),
        model: "m".into(),
        effort: None,
        approval_mode: Default::default(),
        model_chosen: false,
        effort_chosen: false,
        cost_micros: 7,
        message_count: 0,
        outside_session: None,
        next_message: None,
        compactions: Vec::new(),
        context_tokens: None,
        context_window: None,
        learning_from: Vec::new(),
        tool_changes: Vec::new(),
        own_working_folder: false,
        working_folder: None,
        proposed_by: None,
        prepared_by: None,
        preset_title: None,
        tool_bound: Vec::new(),
        automation: None,
        secret: false,
        waiting_for_place_since: None,
        created_at: Timestamp(1),
        updated_at: Timestamp(2),
    }
}

/// A database at version 1 holding one conversation, its body written as version 1 wrote it
/// (`workspace` a string).
fn version_1_database() -> (Connection, Conversation) {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(MIGRATIONS[0]).unwrap();
    conn.pragma_update(None, "user_version", 1).unwrap();
    let old = conv(1, Some("dev"));
    let body = serde_json::to_string(&old).unwrap();
    conn.execute(
        "INSERT INTO conversations (id, workspace, body) VALUES (?1, 'dev', ?2)",
        [old.id.as_str(), body.as_str()],
    )
    .unwrap();
    (conn, old)
}

#[tokio::test]
async fn migration_2_keeps_old_conversations_and_allows_none() {
    let (conn, old) = version_1_database();
    let store = SqliteStore::with(conn).unwrap();
    assert_eq!(store.version(), MIGRATIONS.len());

    let dev = WorkspaceSlug::parse("dev").unwrap();
    assert_eq!(
        store.conversation(&old.id).await.unwrap(),
        Some(old.clone())
    );
    assert_eq!(
        store.conversations(&dev).await.unwrap(),
        std::slice::from_ref(&old)
    );

    let home = conv(2, None);
    store
        .commit(ChangeSet {
            conversations: vec![home.clone()],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        store.conversation(&home.id).await.unwrap(),
        Some(home.clone())
    );
    assert_eq!(
        store.conversations(&dev).await.unwrap(),
        std::slice::from_ref(&old)
    );
    assert_eq!(
        store.all_conversations().await.unwrap(),
        [old, home.clone()]
    );

    // Moved into `dev`: the indexed column follows the body.
    let moved = Conversation {
        workspace: Some(dev.clone()),
        ..home
    };
    store
        .commit(ChangeSet {
            conversations: vec![moved.clone()],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(store.conversations(&dev).await.unwrap().len(), 2);
    assert_eq!(store.all_conversations().await.unwrap()[1], moved);
}

#[tokio::test]
async fn migration_2_leaves_the_column_nullable_and_the_index_in_place() {
    let (conn, _) = version_1_database();
    let store = SqliteStore::with(conn).unwrap();
    let conn = store.conn.lock().unwrap();
    let not_null: i64 = conn
        .query_row(
            "SELECT \"notnull\" FROM pragma_table_info('conversations') WHERE name = 'workspace'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(not_null, 0);
    let index: String = conn
        .query_row(
            "SELECT tbl_name FROM sqlite_master WHERE type = 'index' \
             AND name = 'conversations_by_workspace'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(index, "conversations");
    let leftover: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name = 'conversations_v2'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(leftover, 0);
}

#[tokio::test]
async fn a_new_database_is_at_the_latest_version() {
    let store = SqliteStore::open_in_memory().unwrap();
    assert_eq!(store.version(), MIGRATIONS.len());
    assert!(store.all_conversations().await.unwrap().is_empty());
}

/// A database at version 3 (plugins per workspace, no seed marks) with two workspaces, one of
/// which already has a list.
#[tokio::test]
async fn migration_4_marked_only_the_workspaces_without_a_list() {
    let conn = Connection::open_in_memory().unwrap();
    for script in &MIGRATIONS[..3] {
        conn.execute_batch(script).unwrap();
    }
    conn.pragma_update(None, "user_version", 3).unwrap();
    for slug in ["dev", "old"] {
        let body = format!(
            r#"{{"slug":"{slug}","name":"{slug}","settings":{{"maxStepsPerTurn":100,"maxCostPerTurn":5.0}}}}"#
        );
        conn.execute(
            "INSERT INTO workspaces (slug, body) VALUES (?1, ?2)",
            [slug, body.as_str()],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO workspace_plugins (workspace, plugin, position, body) \
         VALUES ('dev', 'demo', 0, '{}')",
        [],
    )
    .unwrap();
    // Only up to 4: migration 8 drops the table again.
    conn.execute_batch(MIGRATIONS[3]).unwrap();
    let marked: Vec<String> = conn
        .prepare("SELECT workspace FROM workspace_plugins_unseeded")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(marked, ["old"]);
}

#[tokio::test]
async fn migration_5_gives_old_conversations_the_assistant_and_no_effort() {
    let conn = Connection::open_in_memory().unwrap();
    for script in &MIGRATIONS[..4] {
        conn.execute_batch(script).unwrap();
    }
    conn.pragma_update(None, "user_version", 4).unwrap();
    let id = format!("c_{:026}", 1);
    // As version 4 wrote it: no `agent`, no `effort`.
    let body = format!(
        r#"{{"id":"{id}","workspace":null,"title":"","state":"your-turn","provider":"anthropic","model":"m","costMicros":0,"createdAt":1,"updatedAt":2}}"#
    );
    conn.execute(
        "INSERT INTO conversations (id, workspace, body) VALUES (?1, NULL, ?2)",
        [id.as_str(), body.as_str()],
    )
    .unwrap();
    let store = SqliteStore::with(conn).unwrap();
    assert_eq!(store.version(), MIGRATIONS.len());
    let saved: String = store
        .conn
        .lock()
        .unwrap()
        .query_row("SELECT body FROM conversations", [], |row| row.get(0))
        .unwrap();
    let saved: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved["agent"], "assistant");
    assert!(saved["effort"].is_null() && saved.get("effort").is_some());
    let conv = store
        .conversation(&ConversationId::parse(&id).unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!((conv.agent.as_str(), conv.effort), ("assistant", None));
}

/// Whether the database has a table named `name`.
fn has_table(store: &SqliteStore, name: &str) -> bool {
    store
        .conn
        .lock()
        .unwrap()
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
        == 1
}

#[tokio::test]
async fn a_new_database_has_no_seeding_table() {
    let store = SqliteStore::open_in_memory().unwrap();
    assert!(!has_table(&store, "workspace_plugins_unseeded"));
    assert!(has_table(&store, "workspace_plugins"));
}

#[tokio::test]
async fn migration_6_adds_agent_defaults_to_a_database_at_version_5() {
    let conn = Connection::open_in_memory().unwrap();
    for script in &MIGRATIONS[..5] {
        conn.execute_batch(script).unwrap();
    }
    conn.pragma_update(None, "user_version", 5).unwrap();
    let store = SqliteStore::with(conn).unwrap();
    assert_eq!(store.version(), MIGRATIONS.len());
    let slug = WorkspaceSlug::parse("dev").unwrap();
    assert!(store.agent_defaults(&slug).await.unwrap().is_empty());
    let d: AgentDefault = serde_json::from_value(serde_json::json!({ "effort": "max" })).unwrap();
    store
        .set_agent_default(&slug, "assistant", Some(d.clone()))
        .await
        .unwrap();
    assert_eq!(store.agent_defaults(&slug).await.unwrap()["assistant"], d);
}

#[tokio::test]
async fn migration_7_gives_old_workspaces_no_folder() {
    let conn = Connection::open_in_memory().unwrap();
    for script in &MIGRATIONS[..6] {
        conn.execute_batch(script).unwrap();
    }
    conn.pragma_update(None, "user_version", 6).unwrap();
    // As version 6 wrote it: no `folder`.
    let body =
        r#"{"slug":"dev","name":"Dev","settings":{"maxStepsPerTurn":100,"maxCostPerTurn":5.0}}"#;
    conn.execute(
        "INSERT INTO workspaces (slug, body) VALUES ('dev', ?1)",
        [body],
    )
    .unwrap();
    let store = SqliteStore::with(conn).unwrap();
    assert_eq!(store.version(), MIGRATIONS.len());
    // Migration 7 is a no-op: the body is left as written, and `folder` defaults to none.
    let saved: String = store
        .conn
        .lock()
        .unwrap()
        .query_row("SELECT body FROM workspaces", [], |row| row.get(0))
        .unwrap();
    assert_eq!(saved, body);
    let dev = WorkspaceSlug::parse("dev").unwrap();
    let mut ws = store.workspace(&dev).await.unwrap().unwrap();
    assert_eq!(ws.folder, None);

    // A folder set is kept.
    ws.folder = Some("/work/dev".into());
    store
        .commit(ChangeSet {
            workspaces: vec![ws.clone()],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(store.workspace(&dev).await.unwrap(), Some(ws));
}

/// A database at version 7 with two workspaces: one with plugins added (bodies in an older
/// shape, without `backend` or `componentSha256`), one still marked for seeding.
#[tokio::test]
async fn migration_8_removes_every_added_plugin_and_the_seeding() {
    let conn = Connection::open_in_memory().unwrap();
    for script in &MIGRATIONS[..7] {
        conn.execute_batch(script).unwrap();
    }
    conn.pragma_update(None, "user_version", 7).unwrap();
    for slug in ["dev", "old"] {
        let body = format!(
            r#"{{"slug":"{slug}","name":"{slug}","settings":{{"maxStepsPerTurn":100,"maxCostPerTurn":5.0}},"folder":null}}"#
        );
        conn.execute(
            "INSERT INTO workspaces (slug, body) VALUES (?1, ?2)",
            [slug, body.as_str()],
        )
        .unwrap();
    }
    let old_grant = r#"{"plugin":"demo","version":"1.0.0","permissions":{},"addedAt":1}"#;
    for (position, plugin) in ["demo", "dice"].iter().enumerate() {
        conn.execute(
            "INSERT INTO workspace_plugins (workspace, plugin, position, body)              VALUES ('dev', ?1, ?2, ?3)",
            rusqlite::params![plugin, position as i64, old_grant],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO workspace_plugins_unseeded (workspace) VALUES ('old')",
        [],
    )
    .unwrap();

    let store = SqliteStore::with(conn).unwrap();
    assert_eq!(store.version(), MIGRATIONS.len());
    for slug in ["dev", "old"] {
        let slug = WorkspaceSlug::parse(slug).unwrap();
        assert!(
            store.added_plugins(&slug).await.unwrap().is_empty(),
            "{slug}"
        );
        assert!(store.workspace(&slug).await.unwrap().is_some(), "{slug}");
    }
    assert!(!has_table(&store, "workspace_plugins_unseeded"));
    // The list is written as before.
    let dev = WorkspaceSlug::parse("dev").unwrap();
    store.set_added_plugins(&dev, Vec::new()).await.unwrap();
    assert!(store.added_plugins(&dev).await.unwrap().is_empty());
}
