//! What a conversation view reads besides its messages: the header's message count, kept by
//! the store and counted for older rows by migration 16, and a conversation's turns.

use super::SqliteStore;
use super::schema::MIGRATIONS;
use super::tests::records;
use papote_core::conversation::{Turn, TurnStatus};
use papote_core::ids::{ConversationId, MessageId, RunId};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::store::{ChangeSet, Store};
use papote_core::time::Timestamp;
use rusqlite::Connection;

fn id(n: u32) -> String {
    format!("{n:026}")
}

fn message(conv: &ConversationId, run: &RunId, n: u32) -> Message {
    Message {
        id: MessageId::parse(&format!("m_{}", id(n))).unwrap(),
        conversation_id: conv.clone(),
        turn_id: run.clone(),
        role: Role::Assistant,
        status: MessageStatus::Streaming,
        created_at: Timestamp(n.into()),
        blocks: Vec::new(),
        prompt_sources: None,
    }
}

#[tokio::test]
async fn a_commit_sets_the_count_from_the_messages_held() {
    let store = SqliteStore::open_in_memory().unwrap();
    let mut changes = records();
    // Whatever the header carries in, the store counts.
    changes.conversations[0].message_count = 99;
    let conv = changes.conversations[0].clone();
    let run = changes.turns[0].id.clone();
    store.commit(changes).await.unwrap();
    let count = |store: &SqliteStore| {
        let store = store.clone();
        let id = conv.id.clone();
        async move {
            store
                .conversation(&id)
                .await
                .unwrap()
                .unwrap()
                .message_count
        }
    };
    assert_eq!(count(&store).await, 2);

    // A message alone (no header in the set) is counted too; saving it again is not.
    let mut third = message(&conv.id, &run, 20);
    let alone = |m: &Message| ChangeSet {
        messages: vec![m.clone()],
        ..Default::default()
    };
    store.commit(alone(&third)).await.unwrap();
    assert_eq!(count(&store).await, 3);
    third.status = MessageStatus::Complete;
    third.blocks.push(Block::Text { text: "ok".into() });
    store.commit(alone(&third)).await.unwrap();
    assert_eq!(count(&store).await, 3);
    let listed = store.all_conversations().await.unwrap();
    assert_eq!(listed[0].message_count, 3);
}

#[tokio::test]
async fn turns_are_read_per_conversation_oldest_first() {
    let store = SqliteStore::open_in_memory().unwrap();
    let changes = records();
    let first = changes.turns[0].clone();
    let conv = first.conversation_id.clone();
    store.commit(changes).await.unwrap();
    let later = Turn {
        id: RunId::parse(&format!("r_{}", id(30))).unwrap(),
        status: TurnStatus::Completed,
        started_at: Timestamp(30),
        ended_at: Some(Timestamp(41_030)),
        ..first.clone()
    };
    let elsewhere = Turn {
        id: RunId::parse(&format!("r_{}", id(31))).unwrap(),
        conversation_id: ConversationId::parse(&format!("c_{}", id(32))).unwrap(),
        ..first.clone()
    };
    store
        .commit(ChangeSet {
            turns: vec![later.clone(), elsewhere],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(store.turns(&conv).await.unwrap(), vec![first, later]);
    let none = ConversationId::parse(&format!("c_{}", id(33))).unwrap();
    assert!(store.turns(&none).await.unwrap().is_empty());
}

/// A database at version 15 whose headers were written before `messageCount` existed.
#[tokio::test]
async fn migration_16_counts_the_messages_of_older_conversations() {
    let conn = Connection::open_in_memory().unwrap();
    for script in &MIGRATIONS[..15] {
        conn.execute_batch(script).unwrap();
    }
    conn.pragma_update(None, "user_version", 15).unwrap();
    let changes = records();
    let mut header = serde_json::to_value(&changes.conversations[0]).unwrap();
    header.as_object_mut().unwrap().remove("messageCount");
    let conv = changes.conversations[0].id.clone();
    conn.execute(
        "INSERT INTO conversations (id, workspace, body) VALUES (?1, 'dev', ?2)",
        [conv.as_str(), &header.to_string()],
    )
    .unwrap();
    let empty = ConversationId::parse(&format!("c_{}", id(40))).unwrap();
    header["id"] = empty.as_str().into();
    conn.execute(
        "INSERT INTO conversations (id, workspace, body) VALUES (?1, 'dev', ?2)",
        [empty.as_str(), &header.to_string()],
    )
    .unwrap();
    for m in &changes.messages {
        conn.execute(
            "INSERT INTO messages (id, conversation_id, body) VALUES (?1, ?2, ?3)",
            [
                m.id.as_str(),
                m.conversation_id.as_str(),
                &serde_json::to_string(m).unwrap(),
            ],
        )
        .unwrap();
    }

    let store = SqliteStore::with(conn).unwrap();
    assert_eq!(store.version(), MIGRATIONS.len());
    let read = |id: ConversationId| {
        let store = store.clone();
        async move { store.conversation(&id).await.unwrap().unwrap() }
    };
    assert_eq!(read(conv).await.message_count, 2);
    assert_eq!(read(empty).await.message_count, 0);
}
