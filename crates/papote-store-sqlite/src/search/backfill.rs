//! Reading into the index the messages written before it existed, a batch at a time.
//!
//! Migration 39 only creates the tables: indexing every message there would hold the start for
//! as long as the database is large. Instead the store reads them after the start, oldest
//! first, in short transactions ([`step`]), keeping in `search_state` the last message read,
//! so a stop in the middle goes on from there at the next start. A message written meanwhile
//! is indexed by its own commit; reading it again here changes nothing.
//!
//! The index is rebuilt when the folding changed
//! ([`papote_core::conversation_search::FOLD_VERSION`]): as the store opens, before it takes a
//! write, the rows are set aside ([`refold`]); this pass then drops them and reads every
//! message again.

use super::SearchIndexing;
use super::index::put;
use crate::backend;
use papote_core::conversation_search::{FOLD_VERSION, searchable};
use papote_core::message::Message;
use papote_core::store::StoreError;
use rusqlite::{Connection, TransactionBehavior, params};

/// The most messages one batch reads.
pub(crate) const BATCH_MESSAGES: usize = 400;
/// The bytes of message bodies after which a batch stops: a batch of large tool results is
/// cut short rather than hold the connection.
pub(crate) const BATCH_BYTES: usize = 2 * 1024 * 1024;

/// When the index's rows were folded otherwise than this build folds (or none yet), sets them
/// aside and starts the backfill over, in `tx`; whether it did. Costs the same whatever the
/// index holds: the rows are renamed, never deleted here. Rows already set aside and not yet
/// dropped mean no batch committed since: the index then holds only what was written in
/// between, and it is emptied rather than set aside a second time.
pub(crate) fn refold(tx: &Connection) -> Result<bool, StoreError> {
    let fold: i64 = tx
        .query_row("SELECT fold FROM search_state WHERE id = 1", [], |r| {
            r.get(0)
        })
        .map_err(backend)?;
    let current = i64::from(FOLD_VERSION);
    if fold == current {
        return Ok(false);
    }
    let reset = if set_aside_left(tx)? {
        super::EMPTY_INDEX
    } else {
        super::SET_ASIDE
    };
    tx.execute_batch(reset).map_err(backend)?;
    tx.execute(
        "UPDATE search_state SET fold = ?1, cursor = NULL, done = 0 WHERE id = 1",
        [current],
    )
    .map_err(backend)?;
    Ok(true)
}

/// Whether rows set aside by [`refold`] are still to drop.
fn set_aside_left(tx: &Connection) -> Result<bool, StoreError> {
    tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name IN \
         ('search_fts_stale', 'search_messages_stale'))",
        [],
        |r| r.get(0),
    )
    .map_err(backend)
}

/// One batch: at most `max_messages` messages after the last one read, fewer once their bodies
/// pass `max_bytes`. In one transaction with the cursor it moves; the first also drops the rows
/// [`refold`] set aside.
pub(crate) fn step(
    conn: &mut Connection,
    max_messages: usize,
    max_bytes: usize,
) -> Result<SearchIndexing, StoreError> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(backend)?;
    // Done as the store opened; again here only if another build folded the rows since.
    refold(&tx)?;
    if set_aside_left(&tx)? {
        tx.execute_batch(super::DROP_SET_ASIDE).map_err(backend)?;
    }
    let (mut cursor, done): (Option<String>, bool) = tx
        .query_row(
            "SELECT cursor, done FROM search_state WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(backend)?;
    if done {
        tx.commit().map_err(backend)?;
        return Ok(SearchIndexing {
            read: 0,
            done: true,
        });
    }
    let mut read = 0;
    let mut bytes = 0usize;
    {
        // A tool message has no text to search: its body, often the largest, is not read out.
        // SQLite still parses it to learn its role, so its length counts toward the batch's
        // bytes as any other body's does.
        let mut stmt = tx
            .prepare_cached(
                "SELECT id, conversation_id, CASE WHEN json_valid(body) \
                 AND json_extract(body, '$.role') IS NOT 'tool' THEN body END, \
                 length(CAST(body AS BLOB)) \
                 FROM messages WHERE id > ?1 ORDER BY id LIMIT ?2",
            )
            .map_err(backend)?;
        let limit = i64::try_from(max_messages).unwrap_or(i64::MAX);
        let mut rows = stmt
            .query(params![cursor.as_deref().unwrap_or(""), limit])
            .map_err(backend)?;
        while let Some(row) = rows.next().map_err(backend)? {
            let id: String = row.get(0).map_err(backend)?;
            let conversation: String = row.get(1).map_err(backend)?;
            let body: Option<String> = row.get(2).map_err(backend)?;
            let length: Option<i64> = row.get(3).map_err(backend)?;
            // A body that no longer decodes is in no listing either: it has no text here.
            let text = body
                .as_deref()
                .and_then(|b| serde_json::from_str::<Message>(b).ok())
                .and_then(|m| searchable(&m));
            put(&tx, &id, &conversation, text.as_deref())?;
            read += 1;
            let length = length.and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
            bytes = bytes.saturating_add(length);
            cursor = Some(id);
            // After the message is read, never before: a body larger than the cap alone still
            // moves the cursor past it.
            if bytes >= max_bytes {
                break;
            }
        }
    }
    let done = read == 0;
    tx.execute(
        "UPDATE search_state SET cursor = ?1, done = ?2 WHERE id = 1",
        params![cursor, done],
    )
    .map_err(backend)?;
    tx.commit().map_err(backend)?;
    Ok(SearchIndexing { read, done })
}
