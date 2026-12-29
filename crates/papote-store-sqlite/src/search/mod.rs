//! The index `conversation.search` reads (migration 39), and the search itself.
//!
//! **Why an index.** A message's body is JSON holding its tool calls and results beside its
//! prose, so matching it in place would parse every body of the workspace at each key typed.
//! The index keeps only what is searched ([`papote_core::conversation_search::searchable`]),
//! already folded ([`fold`]), in an FTS5 table under the trigram tokenizer: a word of three
//! characters or more is found as a substring through the index, in every script.
//!
//! **Tables.** `search_fts` holds one row per message that has text; its `rowid` is the
//! conversation's number (`search_conversations`, never given twice) in its high bits and a
//! counter in its low [`SEQ_BITS`], so a match names its conversation without another read and
//! a conversation's rows are one range. `search_messages` ties a message's id to its row.
//! `search_state` says how far the messages written before the index existed have been read
//! ([`backfill`]) and which [`fold`] the rows were written with.
//!
//! **Kept right** in the transaction that writes or removes a message ([`index::apply`]) and
//! in the purge of a conversation ([`forget_conversation`]). A conversation's workspace, its
//! pending deletion and its title are read from `conversations` when searching, never copied.
//!
//! **Read** on a connection of its own when the database is a file ([`reader`]), so a search
//! waits on no write and holds none up (WAL).
//!
//! [`fold`]: papote_core::conversation_search::fold

/// `search_fts`: the folded text under trigrams, compared as written (the folding is ours).
macro_rules! fts_table {
    () => {
        "CREATE VIRTUAL TABLE search_fts USING fts5(text, tokenize = 'trigram case_sensitive 1');"
    };
}

mod backfill;
mod find;
mod index;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_backfill;
#[cfg(test)]
mod tests_budget;
#[cfg(test)]
mod timing;

pub(crate) use index::apply;

use crate::{SqliteStore, backend};
use papote_core::conversation_search::{ConversationSearchAnswer, SearchQuery};
use papote_core::ids::WorkspaceSlug;
use papote_core::store::StoreError;
use rusqlite::{Connection, OpenFlags, params};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// `search_messages`: a message's id and its row in `search_fts`.
macro_rules! messages_table {
    () => {
        "CREATE TABLE search_messages (
         message_id TEXT PRIMARY KEY,
         row INTEGER NOT NULL UNIQUE
     ) WITHOUT ROWID;"
    };
}

/// Migration 39. `search_state` has one row: `fold` the version of the folding its rows were
/// written with (0: none yet), `cursor` the id of the last message read by the backfill, `done`
/// 1 once every message written before the index existed is in it.
pub(crate) const MIGRATION: &str = concat!(
    "CREATE TABLE search_conversations (
         number INTEGER PRIMARY KEY AUTOINCREMENT,
         id TEXT NOT NULL UNIQUE
     );
     ",
    messages_table!(),
    fts_table!(),
    "CREATE TABLE search_state (
         id INTEGER PRIMARY KEY CHECK (id = 1),
         fold INTEGER NOT NULL,
         cursor TEXT,
         done INTEGER NOT NULL
     );
     INSERT INTO search_state (id, fold, cursor, done) VALUES (1, 0, NULL, 0);"
);

/// Empties the index of every message, to read them all again: the table is made anew, which
/// costs the same whatever it held (deleting its rows one by one would not).
pub(crate) const EMPTY_INDEX: &str = concat!(
    "DROP TABLE search_fts;",
    fts_table!(),
    "DELETE FROM search_messages;"
);

/// Sets the index's rows aside, to read every message again, under names the search never
/// reads: renaming a table costs the same whatever it holds, so this may run as the store
/// opens. The backfill drops them after ([`DROP_SET_ASIDE`]).
pub(crate) const SET_ASIDE: &str = concat!(
    "ALTER TABLE search_fts RENAME TO search_fts_stale;
     ALTER TABLE search_messages RENAME TO search_messages_stale;",
    fts_table!(),
    messages_table!()
);

/// Drops the rows [`SET_ASIDE`] left: as long as they are large, so in the backfill, once the
/// store is open.
pub(crate) const DROP_SET_ASIDE: &str =
    "DROP TABLE IF EXISTS search_fts_stale; DROP TABLE IF EXISTS search_messages_stale;";

/// Readies the index as the store opens, before it accepts a write: rows folded otherwise than
/// this build folds are set aside, and the backfill reads every message again
/// ([`backfill::refold`]). Never in the backfill, which runs while messages are written: a reset
/// there would drop the rows of those written since the start, and a failed batch tried again
/// later would drop them once more.
pub(crate) fn prepare(conn: &mut Connection) -> Result<(), StoreError> {
    let tx = conn.transaction().map_err(backend)?;
    if backfill::refold(&tx)? {
        tx.commit().map_err(backend)?;
    }
    Ok(())
}

/// The low bits of a `search_fts` rowid that count a conversation's rows: 16 million each.
pub(crate) const SEQ_BITS: u32 = 24;

/// The first and last rowid a conversation numbered `number` may have in `search_fts`.
pub(crate) fn rows_of(number: i64) -> (i64, i64) {
    let first = number << SEQ_BITS;
    (first, first | ((1 << SEQ_BITS) - 1))
}

/// How long the backfill leaves the connection to everything else between two batches.
const BACKFILL_PAUSE: Duration = Duration::from_millis(10);

/// How long a search waits on a lock before it fails: it runs at every pause in typing, so it
/// gives up soon (the next keystroke asks again) rather than queue behind a checkpoint.
pub(crate) const READER_BUSY_TIMEOUT: Duration = Duration::from_millis(200);

/// A second connection to the database at `path`, read only, for searches, waiting at most
/// [`READER_BUSY_TIMEOUT`] on a lock; `None` when it cannot be opened, and searches then share
/// the store's connection. Opened once the store's own connection has migrated the file.
pub(crate) fn reader(path: &Path) -> Option<Arc<Mutex<Connection>>> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let opened = Connection::open_with_flags(path, flags).and_then(|conn| {
        conn.busy_timeout(READER_BUSY_TIMEOUT)?;
        Ok(conn)
    });
    match opened {
        Ok(conn) => Some(Arc::new(Mutex::new(conn))),
        Err(e) => {
            eprintln!(
                "papote-store-sqlite: no connection of its own for searches ({e}); they share \
                 the store's"
            );
            None
        }
    }
}

/// Removes conversation `id` from the index: its rows and its number. Part of its purge.
pub(crate) fn forget_conversation(tx: &Connection, id: &str) -> Result<(), StoreError> {
    let number: Option<i64> = {
        use rusqlite::OptionalExtension;
        tx.query_row(
            "SELECT number FROM search_conversations WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()
        .map_err(backend)?
    };
    let Some(number) = number else {
        return Ok(());
    };
    let (first, last) = rows_of(number);
    tx.execute(
        "DELETE FROM search_fts WHERE rowid BETWEEN ?1 AND ?2",
        params![first, last],
    )
    .map_err(backend)?;
    tx.execute(
        "DELETE FROM search_messages WHERE row BETWEEN ?1 AND ?2",
        params![first, last],
    )
    .map_err(backend)?;
    tx.execute(
        "DELETE FROM search_conversations WHERE number = ?1",
        [number],
    )
    .map_err(backend)?;
    Ok(())
}

/// How far the index is with the messages written before it existed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchIndexing {
    /// Messages read by this batch (with or without text to index).
    pub read: usize,
    /// Whether every message is now in the index: nothing is left to read.
    pub done: bool,
}

impl SqliteStore {
    /// Runs `f` with the connection searches read on: their own when the database is a file,
    /// else the store's.
    async fn read<T, F>(&self, f: F) -> Result<T, StoreError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, StoreError> + Send + 'static,
    {
        let Some(reader) = self.reader.clone() else {
            return self.run(f).await;
        };
        tokio::task::spawn_blocking(move || {
            let mut guard = reader.lock().map_err(|_| {
                StoreError::Backend("the search connection lock is poisoned".into())
            })?;
            f(&mut guard)
        })
        .await
        .map_err(backend)?
    }

    pub(crate) async fn search_rows(
        &self,
        slug: &WorkspaceSlug,
        query: &SearchQuery,
        limit: u32,
    ) -> Result<ConversationSearchAnswer, StoreError> {
        let slug = slug.to_string();
        let query = query.clone();
        self.read(move |conn| find::search(conn, &slug, &query, limit))
            .await
    }

    /// Reads into the search index one batch of the messages written before it existed (or
    /// before the folding last changed), oldest first, in one short transaction. Safe to call
    /// at any time and again after the end: it then reads nothing.
    pub async fn index_search_batch(&self) -> Result<SearchIndexing, StoreError> {
        self.run(|conn| backfill::step(conn, backfill::BATCH_MESSAGES, backfill::BATCH_BYTES))
            .await
    }

    /// Brings the search index up to date with every message in the database, batch by batch,
    /// leaving the connection to the rest of Papote in between: meant for a task of its own
    /// right after the store opens. Until it ends, a search finds the titles of every
    /// conversation and the messages read so far (and every message written since the start).
    /// Returns how many messages it read.
    pub async fn finish_search_index(&self) -> Result<usize, StoreError> {
        let mut read = 0;
        loop {
            let batch = self.index_search_batch().await?;
            read += batch.read;
            if batch.done {
                return Ok(read);
            }
            tokio::time::sleep(BACKFILL_PAUSE).await;
        }
    }
}
