//! Writing the search index: one message's text put in, changed or taken out.

use super::{SEQ_BITS, rows_of};
use crate::backend;
use papote_core::conversation_search::{fold, searchable};
use papote_core::store::{ChangeSet, StoreError};
use rusqlite::{Connection, OptionalExtension, params};

/// Brings the index in line with the messages `changes` removes and writes. Runs in the
/// set's transaction, after its messages are written: the index and the messages change
/// together or not at all.
pub(crate) fn apply(tx: &Connection, changes: &ChangeSet) -> Result<(), StoreError> {
    for (_, message) in &changes.messages_removed {
        put(tx, message.as_str(), "", None)?;
    }
    for m in &changes.messages {
        let text = searchable(m);
        put(
            tx,
            m.id.as_str(),
            m.conversation_id.as_str(),
            text.as_deref(),
        )?;
    }
    Ok(())
}

/// Sets what the index holds of message `message` of `conversation` to `text` (its searchable
/// text, not yet folded), or to nothing. A message without text and not in the index costs one
/// lookup: most messages are tool results.
pub(crate) fn put(
    tx: &Connection,
    message: &str,
    conversation: &str,
    text: Option<&str>,
) -> Result<(), StoreError> {
    let row: Option<i64> = tx
        .prepare_cached("SELECT row FROM search_messages WHERE message_id = ?1")
        .map_err(backend)?
        .query_row([message], |r| r.get(0))
        .optional()
        .map_err(backend)?;
    match (row, text) {
        (None, None) => Ok(()),
        (Some(row), None) => remove(tx, message, row),
        (Some(row), Some(text)) => change(tx, row, &fold(text)),
        (None, Some(text)) => insert(tx, message, conversation, &fold(text)),
    }
}

fn remove(tx: &Connection, message: &str, row: i64) -> Result<(), StoreError> {
    tx.prepare_cached("DELETE FROM search_fts WHERE rowid = ?1")
        .map_err(backend)?
        .execute([row])
        .map_err(backend)?;
    tx.prepare_cached("DELETE FROM search_messages WHERE message_id = ?1")
        .map_err(backend)?
        .execute([message])
        .map_err(backend)?;
    Ok(())
}

/// Replaces the text at `row`, unless it already holds `folded`: a message is often saved
/// again with the same words (its turn ended, a tool call got its start time).
fn change(tx: &Connection, row: i64, folded: &str) -> Result<(), StoreError> {
    let same = tx
        .prepare_cached("SELECT text = ?2 FROM search_fts WHERE rowid = ?1")
        .map_err(backend)?
        .query_row(params![row, folded], |r| r.get::<_, bool>(0))
        .optional()
        .map_err(backend)?;
    match same {
        Some(true) => {}
        Some(false) => {
            tx.prepare_cached("UPDATE search_fts SET text = ?2 WHERE rowid = ?1")
                .map_err(backend)?
                .execute(params![row, folded])
                .map_err(backend)?;
        }
        // Its row is gone from the table (never seen): put it back where it was.
        None => {
            tx.prepare_cached("INSERT INTO search_fts (rowid, text) VALUES (?1, ?2)")
                .map_err(backend)?
                .execute(params![row, folded])
                .map_err(backend)?;
        }
    }
    Ok(())
}

fn insert(
    tx: &Connection,
    message: &str,
    conversation: &str,
    folded: &str,
) -> Result<(), StoreError> {
    let known: Option<i64> = tx
        .prepare_cached("SELECT number FROM search_conversations WHERE id = ?1")
        .map_err(backend)?
        .query_row([conversation], |r| r.get(0))
        .optional()
        .map_err(backend)?;
    let number = match known {
        Some(number) => number,
        // Its first message with text: the next number, one never given before.
        None => tx
            .prepare_cached("INSERT INTO search_conversations (id) VALUES (?1) RETURNING number")
            .map_err(backend)?
            .query_row([conversation], |r| r.get(0))
            .map_err(backend)?,
    };
    let (first, last) = rows_of(number);
    let newest: Option<i64> = tx
        .prepare_cached("SELECT max(row) FROM search_messages WHERE row BETWEEN ?1 AND ?2")
        .map_err(backend)?
        .query_row(params![first, last], |r| r.get(0))
        .map_err(backend)?;
    let row = newest.map_or(first + 1, |row| row + 1);
    if row > last || number >= 1 << (62 - SEQ_BITS) {
        // Sixteen million messages with text in one conversation, or more conversations than
        // a rowid can number: neither happens; the message is then left out of the search.
        return Ok(());
    }
    tx.prepare_cached("INSERT INTO search_fts (rowid, text) VALUES (?1, ?2)")
        .map_err(backend)?
        .execute(params![row, folded])
        .map_err(backend)?;
    tx.prepare_cached("INSERT INTO search_messages (message_id, row) VALUES (?1, ?2)")
        .map_err(backend)?
        .execute(params![message, row])
        .map_err(backend)?;
    Ok(())
}
