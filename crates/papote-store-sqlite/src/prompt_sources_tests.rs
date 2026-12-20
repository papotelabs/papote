//! The record of what a model call was given, kept in the assistant message's body: saved and
//! read back whole, and absent (never an error) on a message saved before it existed.

use super::SqliteStore;
use super::schema::MIGRATIONS;
use super::tests::records;
use papote_core::prompt_sources::{PromptSource, PromptSourceKind, PromptSources};
use papote_core::store::Store;
use rusqlite::Connection;

fn record() -> PromptSources {
    PromptSources::new(
        "Rules.\n\nBe brief.",
        vec![
            PromptSource::papote(
                PromptSourceKind::Rules,
                "crates/papote-core/src/rules.md",
                "Rules.\n",
            ),
            PromptSource::plugin(
                PromptSourceKind::Agent,
                "git",
                "agents/engineer.md",
                "Be brief.\n",
            ),
        ],
    )
}

#[tokio::test]
async fn an_answers_record_is_read_back_whole_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papote.db");
    let mut changes = records();
    changes.messages[1].prompt_sources = Some(record());
    let conv = changes.conversations[0].id.clone();
    let expected = changes.messages.clone();
    {
        let store = SqliteStore::open(&path).unwrap();
        store.commit(changes).await.unwrap();
    }
    let reopened = SqliteStore::open(&path).unwrap();
    let read = reopened.messages(&conv).await.unwrap();
    assert_eq!(read, expected);
    assert_eq!(read[1].prompt_sources, Some(record()));
    assert_eq!(read[0].prompt_sources, None);
}

/// A row written before the record existed has no `promptSources` key: it reads as none.
#[tokio::test]
async fn a_message_saved_before_the_record_reads_as_having_none() {
    // An older database: the messages table as it has long been, migrated on open.
    let conn = Connection::open_in_memory().unwrap();
    for script in &MIGRATIONS[..15] {
        conn.execute_batch(script).unwrap();
    }
    conn.pragma_update(None, "user_version", 15).unwrap();
    let changes = records();
    let conv = changes.conversations[0].id.clone();
    for m in &changes.messages {
        let mut body = serde_json::to_value(m).unwrap();
        assert!(body.get("promptSources").is_none(), "written as before");
        body.as_object_mut().unwrap().remove("promptSources");
        conn.execute(
            "INSERT INTO messages (id, conversation_id, body) VALUES (?1, ?2, ?3)",
            [m.id.as_str(), m.conversation_id.as_str(), &body.to_string()],
        )
        .unwrap();
    }
    let store = SqliteStore::with(conn).unwrap();
    let read = store.messages(&conv).await.unwrap();
    assert_eq!(read.len(), 2);
    assert!(read.iter().all(|m| m.prompt_sources.is_none()));
}
