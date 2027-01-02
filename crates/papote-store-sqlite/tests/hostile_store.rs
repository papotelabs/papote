//! The SQLite store against hostile content and a damaged database: text of any shape round
//! trips byte for byte, commits from many tasks at once all land, a commit is whole or absent
//! (wiki: Backend design, Storage; Agent protocol, When the backend restarts), and a damaged
//! file or a damaged record read by its key is an error, never a panic or a silent wrong read;
//! a listing skips a damaged row and reports it, so the others stay readable.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::conversation::{
    Conversation, ConversationState, Turn, TurnStatus, Workspace, WorkspaceSettings,
};
use papote_core::ids::{ConversationId, MessageId, RunId, WorkspaceSlug};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::store::{ChangeSet, Store, StoreError};
use papote_core::time::Timestamp;
use papote_store_sqlite::SqliteStore;
use std::path::PathBuf;
use std::sync::Arc;

fn ulid(n: u32) -> String {
    format!("{n:026}")
}

fn slug() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn conv_id() -> ConversationId {
    ConversationId::parse(&format!("c_{}", ulid(1))).unwrap()
}

fn run_id() -> RunId {
    RunId::parse(&format!("r_{}", ulid(2))).unwrap()
}

fn base(title: &str) -> ChangeSet {
    ChangeSet {
        workspaces: vec![Workspace {
            slug: slug(),
            name: title.into(),
            settings: WorkspaceSettings::default(),
            folder: None,
            avatar: None,
        }],
        conversations: vec![Conversation {
            id: conv_id(),
            workspace: Some(slug()),
            title: title.into(),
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
            cost_micros: 0,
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
            updated_at: Timestamp(1),
        }],
        turns: vec![Turn {
            id: run_id(),
            conversation_id: conv_id(),
            status: TurnStatus::Running,
            steps: 0,
            step_allowance: 100,
            cost_micros: 0,
            cost_allowance_micros: 5_000_000,
            plan_micros: None,
            plan_mark: None,
            interrupted: false,
            started_at: Timestamp(1),
            ended_at: None,
            parent: None,
            handed_from: Vec::new(),
            unattended: false,
            pool: None,
        }],
        ..Default::default()
    }
}

fn message(n: u32, text: &str) -> Message {
    Message::new(
        MessageId::parse(&format!("m_{}", ulid(n))).unwrap(),
        conv_id(),
        run_id(),
        Role::User,
        MessageStatus::Complete,
        Timestamp(n.into()),
        vec![Block::Text { text: text.into() }],
    )
}

/// A fresh folder for one test's database file.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("papote-hostile-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const NASTY: [&str; 9] = [
    "'); DROP TABLE messages; --",
    "\" OR 1=1 --",
    "\u{0}nul inside\u{0}",
    "é🙂\u{202e}rtl\u{200b}",
    "\r\n\t\\\"}{][",
    "%s%n%x",
    "\u{feff}bom",
    "\u{10ffff}",
    "",
];

#[tokio::test]
async fn any_text_round_trips_byte_for_byte() {
    let store = SqliteStore::open_in_memory().unwrap();
    let title = NASTY.concat();
    let mut changes = base(&title);
    changes.messages = NASTY
        .iter()
        .enumerate()
        .map(|(i, t)| message(10 + i as u32, t))
        .collect();
    // 8 MiB in one message.
    changes
        .messages
        .push(message(99, &"long 🙂 ".repeat(1024 * 1024)));
    store.commit(changes.clone()).await.unwrap();

    assert_eq!(store.messages(&conv_id()).await.unwrap(), changes.messages);
    let conv = store.conversation(&conv_id()).await.unwrap().unwrap();
    assert_eq!(conv.title, title);
    assert_eq!(store.workspaces().await.unwrap()[0].name, title);
    // The tables are all still there.
    assert_eq!(
        store
            .turns_with_status(TurnStatus::Running)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn commits_from_many_tasks_at_once_all_land_in_id_order() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    store.commit(base("t")).await.unwrap();
    let mut tasks = Vec::new();
    for n in (100..300u32).rev() {
        let store = store.clone();
        tasks.push(tokio::spawn(async move {
            let changes = ChangeSet {
                messages: vec![message(n, &format!("m{n}"))],
                ..Default::default()
            };
            store.commit(changes).await
        }));
    }
    for t in tasks {
        t.await.unwrap().unwrap();
    }
    let ids: Vec<String> = store
        .messages(&conv_id())
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.id.as_str().to_owned())
        .collect();
    assert_eq!(ids.len(), 200);
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(ids, sorted, "oldest first, whatever the commit order");
}

#[tokio::test]
async fn two_stores_on_one_file_see_each_others_commits() {
    let dir = folder("two");
    let path = dir.join("papote.db");
    let a = Arc::new(SqliteStore::open(&path).unwrap());
    let b = Arc::new(SqliteStore::open(&path).unwrap());
    a.commit(base("t")).await.unwrap();
    let writes: Vec<_> = (0..50u32)
        .map(|n| {
            let store = if n % 2 == 0 { a.clone() } else { b.clone() };
            tokio::spawn(async move {
                let messages = vec![message(n + 10, "x")];
                store
                    .commit(ChangeSet {
                        messages,
                        ..Default::default()
                    })
                    .await
            })
        })
        .collect();
    for w in writes {
        w.await.unwrap().unwrap();
    }
    assert_eq!(a.messages(&conv_id()).await.unwrap().len(), 50);
    assert_eq!(b.messages(&conv_id()).await.unwrap().len(), 50);
    drop((a, b));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_commit_that_fails_midway_leaves_nothing_behind() {
    let dir = folder("atomic");
    let path = dir.join("papote.db");
    let store = SqliteStore::open(&path).unwrap();
    store.commit(base("before")).await.unwrap();
    // Break the last table a commit writes, from outside.
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("DROP TABLE cards; CREATE TABLE cards (id TEXT PRIMARY KEY CHECK (0), conversation_id TEXT, turn_id TEXT, body TEXT);")
            .unwrap();
    }
    let mut changes = base("after");
    changes.messages = vec![message(10, "half a step")];
    changes.turns[0].status = TurnStatus::Completed;
    let card = papote_core::card::Card {
        id: papote_core::ids::CardId::parse(&format!("k_{}", ulid(3))).unwrap(),
        conversation_id: conv_id(),
        owner: "demo".into(),
        tool_call_id: None,
        turn_id: run_id(),
        created_at: Timestamp(3),
        settled_at: None,
        body: papote_core::card::CardBody::Plugin(papote_core::card::PluginCard {
            kind: "x".into(),
            data: serde_json::json!({}),
        }),
        fallback: "x".into(),
        status: None,
        outcome: None,
    };
    changes.cards = vec![card];
    let err = store.commit(changes).await.unwrap_err();
    assert!(matches!(err, StoreError::Backend(_)), "{err:?}");

    assert!(
        store.messages(&conv_id()).await.unwrap().is_empty(),
        "no half step"
    );
    assert_eq!(
        store.conversation(&conv_id()).await.unwrap().unwrap().title,
        "before"
    );
    assert_eq!(
        store
            .turns_with_status(TurnStatus::Running)
            .await
            .unwrap()
            .len(),
        1
    );
    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_damaged_row_is_corrupt_when_read_and_skipped_from_a_listing() {
    let dir = folder("row");
    let path = dir.join("papote.db");
    let store = SqliteStore::open(&path).unwrap();
    let mut changes = base("t");
    changes.messages = vec![message(10, "fine")];
    store.commit(changes).await.unwrap();
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute(
            "INSERT INTO messages (id, conversation_id, body) VALUES (?1, ?2, '{\"id\": tru')",
            [format!("m_{}", ulid(11)), conv_id().to_string()],
        )
        .unwrap();
        conn.execute(
            "UPDATE conversations SET body = '{\"id\":\"c_x\"}' WHERE id = ?1",
            [conv_id().to_string()],
        )
        .unwrap();
    }
    let listed = store.messages(&conv_id()).await.unwrap();
    assert_eq!(listed, [message(10, "fine")], "the damaged one is skipped");
    assert!(matches!(
        store.conversation(&conv_id()).await,
        Err(StoreError::Corrupt(_))
    ));
    // Other records still read.
    assert_eq!(store.workspaces().await.unwrap().len(), 1);
    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_is_not_a_database_is_refused() {
    let dir = folder("garbage");
    for (name, bytes) in [
        (
            "garbage.db",
            b"this is not sqlite at all, just text\n".repeat(200),
        ),
        ("truncated.db", b"SQLite format 3\0".to_vec()),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, &bytes).unwrap();
        assert!(SqliteStore::open(&path).is_err(), "{name}");
    }
    // A folder that does not exist, and a folder where the file should be.
    assert!(SqliteStore::open(&dir.join("missing").join("papote.db")).is_err());
    let taken = dir.join("taken.db");
    std::fs::create_dir_all(&taken).unwrap();
    assert!(SqliteStore::open(&taken).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn an_unknown_or_empty_database_starts_clean() {
    let dir = folder("empty");
    let path = dir.join("papote.db");
    std::fs::write(&path, b"").unwrap();
    let store = SqliteStore::open(&path).unwrap();
    assert!(store.workspaces().await.unwrap().is_empty());
    assert!(store.messages(&conv_id()).await.unwrap().is_empty());
    assert_eq!(store.turn(&run_id()).await.unwrap(), None);
    // An empty commit writes nothing and succeeds.
    store.commit(ChangeSet::default()).await.unwrap();
    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_turn_moves_between_status_lists_when_replaced() {
    let store = SqliteStore::open_in_memory().unwrap();
    store.commit(base("t")).await.unwrap();
    for status in [
        TurnStatus::Waiting,
        TurnStatus::Stopped,
        TurnStatus::Completed,
    ] {
        let mut turn = base("t").turns.remove(0);
        turn.status = status;
        store
            .commit(ChangeSet {
                turns: vec![turn],
                ..Default::default()
            })
            .await
            .unwrap();
        for other in [
            TurnStatus::Running,
            TurnStatus::Waiting,
            TurnStatus::Stopped,
            TurnStatus::Completed,
        ] {
            let n = store.turns_with_status(other).await.unwrap().len();
            assert_eq!(
                n,
                usize::from(other == status),
                "{status:?} listed as {other:?}"
            );
        }
    }
}
