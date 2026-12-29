//! Migration 39 on a database that already holds messages, and the batches that index them.

use super::backfill;
use super::tests::{conv, said};
use crate::SqliteStore;
use crate::schema::{MIGRATIONS, run_steps};
use papote_core::conversation::Conversation;
use papote_core::conversation_search::SearchQuery;
use papote_core::ids::WorkspaceSlug;
use papote_core::message::{Block, Message, Role};
use papote_core::store::{ChangeSet, Store};
use rusqlite::Connection;

/// A database as version 38 left it, holding `conversations` and `messages`, opened by this
/// build: migrated, its index still empty.
fn upgraded(conversations: &[Conversation], messages: &[Message]) -> SqliteStore {
    let mut conn = Connection::open_in_memory().unwrap();
    run_steps(&mut conn, &MIGRATIONS[..38], 0).unwrap();
    for c in conversations {
        conn.execute(
            "INSERT INTO conversations (id, workspace, body) VALUES (?1, ?2, ?3)",
            [
                c.id.as_str(),
                c.workspace.as_ref().unwrap().as_str(),
                &serde_json::to_string(c).unwrap(),
            ],
        )
        .unwrap();
    }
    for m in messages {
        insert(
            &conn,
            m.id.as_str(),
            m.conversation_id.as_str(),
            &serde_json::to_string(m).unwrap(),
        );
    }
    let store = SqliteStore::with(conn).unwrap();
    assert_eq!(store.version(), MIGRATIONS.len());
    store
}

fn insert(conn: &Connection, id: &str, conversation: &str, body: &str) {
    conn.execute(
        "INSERT INTO messages (id, conversation_id, body) VALUES (?1, ?2, ?3)",
        [id, conversation, body],
    )
    .unwrap();
}

async fn found(store: &SqliteStore, typed: &str) -> Vec<String> {
    let query = SearchQuery::parse(typed).unwrap();
    let dev = WorkspaceSlug::parse("dev").unwrap();
    let answer = store.search_conversations(&dev, &query, 100).await.unwrap();
    answer.results.into_iter().map(|h| h.title).collect()
}

fn step(store: &SqliteStore, messages: usize, bytes: usize) -> super::SearchIndexing {
    let mut conn = store.conn.lock().unwrap();
    backfill::step(&mut conn, messages, bytes).unwrap()
}

fn older() -> (Vec<Conversation>, Vec<Message>) {
    let a = conv(1, "dev", "Alpha", 10);
    let b = conv(2, "dev", "Beta", 20);
    let mut tool = said(&a, 2, Role::Tool, "");
    tool.blocks = vec![Block::ToolResult {
        tool_call_id: papote_core::ids::ToolCallId("toolu_1".into()),
        content: "the walrus in a tool result".into(),
        is_error: false,
        command: None,
        failure: None,
        images: Vec::new(),
    }];
    let messages = vec![
        said(&a, 1, Role::User, "the walrus sings"),
        tool,
        said(&a, 3, Role::Assistant, "an otter answers"),
        said(&b, 4, Role::User, "a walrus again"),
        said(&b, 5, Role::Assistant, "the last heron"),
    ];
    (vec![a, b], messages)
}

#[tokio::test]
async fn messages_written_before_the_index_are_read_in_batches() {
    let (conversations, messages) = older();
    let store = upgraded(&conversations, &messages);
    // The migration itself indexed nothing: titles are found at once, messages not yet.
    assert_eq!(found(&store, "alpha").await, ["Alpha"]);
    assert_eq!(found(&store, "walrus").await, Vec::<String>::new());

    // Two messages a batch, oldest first; the tool result is read and holds no text.
    let first = step(&store, 2, usize::MAX);
    assert_eq!((first.read, first.done), (2, false));
    assert_eq!(found(&store, "walrus").await, ["Alpha"]);
    assert_eq!(found(&store, "otter").await, Vec::<String>::new());

    // A message written meanwhile is indexed by its own commit, ahead of the batches.
    let live = said(&conversations[1], 9, Role::User, "a live heron");
    store
        .commit(ChangeSet {
            messages: vec![live],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(found(&store, "live heron").await, ["Beta"]);

    assert_eq!(step(&store, 2, usize::MAX).read, 2);
    assert_eq!(found(&store, "walrus").await, ["Beta", "Alpha"]);
    // The rest, the live message included (read again, changed nothing), then the end.
    assert_eq!(step(&store, 2, usize::MAX).read, 2);
    let end = step(&store, 2, usize::MAX);
    assert_eq!((end.read, end.done), (0, true));
    assert_eq!(found(&store, "heron").await, ["Beta"]);
    assert_eq!(found(&store, "tool result").await, Vec::<String>::new());
    let rows: i64 = store
        .conn
        .lock()
        .unwrap()
        .query_row("SELECT count(*) FROM search_fts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 5);
    // The newest matching message gives the excerpt, though it was indexed before older ones.
    let query = SearchQuery::parse("heron").unwrap();
    let dev = WorkspaceSlug::parse("dev").unwrap();
    let answer = store.search_conversations(&dev, &query, 10).await.unwrap();
    assert_eq!(
        answer.results[0].snippet.as_ref().unwrap().text,
        "a live heron"
    );
}

#[tokio::test]
async fn the_whole_backfill_runs_to_its_end_once() {
    let (conversations, mut messages) = older();
    for n in 10..60 {
        messages.push(said(
            &conversations[0],
            n,
            Role::Assistant,
            &format!("filler {n} walrus"),
        ));
    }
    let store = upgraded(&conversations, &messages);
    // A body that is not JSON, and one that is no message: read past, never an error.
    {
        let conn = store.conn.lock().unwrap();
        let c = conversations[0].id.as_str();
        insert(&conn, "m_broken", c, "not json");
        insert(&conn, "m_other", c, r#"{"role":"user","blocks":"walrus"}"#);
    }
    assert_eq!(store.finish_search_index().await.unwrap(), 57);
    assert_eq!(found(&store, "filler 59").await, ["Alpha"]);
    assert_eq!(store.finish_search_index().await.unwrap(), 0);
    let again = store.index_search_batch().await.unwrap();
    assert_eq!((again.read, again.done), (0, true));
}

#[tokio::test]
async fn a_batch_stops_early_on_large_bodies_and_resumes_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papote.db");
    let (conversations, messages) = older();
    {
        let store = SqliteStore::open(&path).unwrap();
        store
            .commit(ChangeSet {
                conversations: conversations.clone(),
                messages: messages.clone(),
                ..Default::default()
            })
            .await
            .unwrap();
        // As if written before the index existed.
        let conn = store.conn.lock().unwrap();
        conn.execute_batch(super::EMPTY_INDEX).unwrap();
        drop(conn);
        // One byte allowed: the batch stops after its first message.
        let one = step(&store, 100, 1);
        assert_eq!((one.read, one.done), (1, false));
    }
    let store = SqliteStore::open(&path).unwrap();
    assert_eq!(found(&store, "walrus").await, ["Alpha"]);
    // It goes on after the message already read, not from the start.
    assert_eq!(store.finish_search_index().await.unwrap(), 4);
    assert_eq!(found(&store, "walrus").await, ["Beta", "Alpha"]);
}

/// A tool message of `conversation` holding a result of `size` characters.
fn large_result(conversation: &Conversation, n: u32, size: usize) -> Message {
    let mut tool = said(conversation, n, Role::Tool, "");
    tool.blocks = vec![Block::ToolResult {
        tool_call_id: papote_core::ids::ToolCallId(format!("toolu_{n}")),
        content: "x".repeat(size),
        is_error: false,
        command: None,
        failure: None,
        images: Vec::new(),
    }];
    tool
}

#[tokio::test]
async fn tool_results_count_toward_a_batch_s_bytes() {
    let a = conv(1, "dev", "Alpha", 10);
    let mut messages: Vec<Message> = (1..=4).map(|n| large_result(&a, n, 10_000)).collect();
    messages.push(said(&a, 5, Role::User, "the walrus after the results"));
    let store = upgraded(&[a], &messages);

    // No text in them, yet their bodies stop a batch of 15 000 bytes after the second.
    let first = step(&store, 100, 15_000);
    assert_eq!((first.read, first.done), (2, false));
    // One body over the cap alone: the batch reads it and moves past it.
    let one = step(&store, 100, 1_000);
    assert_eq!((one.read, one.done), (1, false));
    let next = step(&store, 100, 1_000);
    assert_eq!((next.read, next.done), (1, false));
    assert_eq!(found(&store, "walrus").await, Vec::<String>::new());
    let last = step(&store, 100, 1_000);
    assert_eq!((last.read, last.done), (1, false));
    assert_eq!(found(&store, "walrus").await, ["Alpha"]);
    let end = step(&store, 100, 1_000);
    assert_eq!((end.read, end.done), (0, true));
}

fn count(store: &SqliteStore, sql: &str) -> i64 {
    let conn = store.conn.lock().unwrap();
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[tokio::test]
async fn a_change_of_folding_rebuilds_the_index_and_keeps_what_is_written_meanwhile() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papote.db");
    let (conversations, messages) = older();
    {
        let store = SqliteStore::open(&path).unwrap();
        store
            .commit(ChangeSet {
                conversations: conversations.clone(),
                messages,
                ..Default::default()
            })
            .await
            .unwrap();
        store.finish_search_index().await.unwrap();
        // Rows as another folding would have left them, marked as such.
        let conn = store.conn.lock().unwrap();
        conn.execute_batch(
            "UPDATE search_fts SET text = 'stale words';
             UPDATE search_state SET fold = 0;",
        )
        .unwrap();
    }
    let store = SqliteStore::open(&path).unwrap();
    // Opening set the rows aside, to drop later: it deleted none of them.
    let stale = "SELECT count(*) FROM search_fts_stale";
    assert_eq!(count(&store, stale), 4);
    assert_eq!(found(&store, "stale").await, Vec::<String>::new());
    // A message written before the first batch stays found through every batch.
    let live = said(&conversations[1], 9, Role::User, "a live heron");
    store
        .commit(ChangeSet {
            messages: vec![live],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(found(&store, "live heron").await, ["Beta"]);
    let first = step(&store, 1, usize::MAX);
    assert_eq!((first.read, first.done), (1, false));
    assert_eq!(found(&store, "live heron").await, ["Beta"]);
    assert_eq!(store.finish_search_index().await.unwrap(), 5);
    assert_eq!(found(&store, "walrus").await, ["Beta", "Alpha"]);
    assert_eq!(found(&store, "heron").await, ["Beta"]);
    assert_eq!(found(&store, "stale").await, Vec::<String>::new());
    // Each message with text once (the tool result has none), and the old rows dropped.
    assert_eq!(count(&store, "SELECT count(*) FROM search_fts"), 5);
    assert_eq!(count(&store, "SELECT count(*) FROM search_messages"), 5);
    let left = "SELECT count(*) FROM sqlite_master WHERE name LIKE '%stale%'";
    assert_eq!(count(&store, left), 0);
}

#[tokio::test]
async fn folding_changed_twice_before_a_batch_reads_everything_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papote.db");
    let (conversations, messages) = older();
    for _ in 0..2 {
        let store = SqliteStore::open(&path).unwrap();
        store
            .commit(ChangeSet {
                conversations: conversations.clone(),
                messages: messages.clone(),
                ..Default::default()
            })
            .await
            .unwrap();
        let conn = store.conn.lock().unwrap();
        conn.execute("UPDATE search_state SET fold = 0", [])
            .unwrap();
    }
    let store = SqliteStore::open(&path).unwrap();
    assert_eq!(store.finish_search_index().await.unwrap(), 5);
    assert_eq!(found(&store, "walrus").await, ["Beta", "Alpha"]);
    assert_eq!(count(&store, "SELECT count(*) FROM search_fts"), 4);
}
