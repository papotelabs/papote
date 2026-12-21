//! The exact texts of the instructions model calls were given ([`papote_core::prompt_texts`]),
//! over SQLite (migration 36): `prompt_texts` keeps each text once, under its fingerprint, and
//! `prompt_text_refs` says which conversations have a message naming it.
//!
//! A commit writes them in its own transaction, after its messages: a text only when its
//! fingerprint is not kept yet, a ref only when the conversation has none for it, so a
//! conversation's calls after its first write nothing here. A text goes with the last ref to
//! it, in the transaction that removes that ref: the purge of a conversation
//! ([`forget_conversation`]) or a commit that takes a fingerprint away from a message, by
//! removing the message or by saving it again with another record ([`write`]).
//!
//! A ref is per conversation, not per message: a message saved again as each step of its call
//! ends keeps the record it was first saved with, so a commit only reads which fingerprints the
//! rows it replaces or removes named ([`losing_a_record`]) and looks at a whole conversation's
//! messages only when one of them is no longer named by its message.

use super::{SqliteStore, backend};
use async_trait::async_trait;
use papote_core::ids::ConversationId;
use papote_core::prompt_texts::PromptTextStore;
use papote_core::store::{ChangeSet, StoreError};
use rusqlite::{OptionalExtension, Transaction, params};
use std::collections::BTreeSet;

/// The pairs of conversation and fingerprint the saved messages' records name, as a `SELECT`
/// over `messages m` ending in a `WHERE` that `$more` adds a condition to: the fingerprint of
/// the whole prompt, then of each file. A body that is not JSON, or whose record is not shaped
/// as one, names nothing rather than failing the statement.
macro_rules! named_by_messages {
    ($more:literal) => {
        concat!(
            "SELECT m.conversation_id AS conversation_id, \
                    json_extract(CASE WHEN json_valid(m.body) THEN m.body END, \
                                 '$.promptSources.fingerprint') AS fingerprint \
               FROM messages m \
              WHERE instr(m.body, '\"promptSources\"') > 0",
            $more,
            " UNION \
             SELECT m.conversation_id, \
                    CASE WHEN s.type = 'object' THEN json_extract(s.value, '$.fingerprint') END \
               FROM messages m, \
                    json_each(CASE WHEN json_valid(m.body) THEN m.body ELSE '{}' END, \
                              '$.promptSources.sources') s \
              WHERE instr(m.body, '\"promptSources\"') > 0",
            $more
        )
    };
}

/// Migration 36 (see [`crate::schema`]): `prompt_texts`, one row per text, `fingerprint` its
/// git blob id (`papote_core::prompt_sources::fingerprint`); `prompt_text_refs`, one row per
/// conversation and fingerprint a message of it names, by which a text is read
/// (`conversation.promptText`) and without which it is dropped. The refs of the messages
/// already saved are written here, so a text kept from now on serves the older answers that
/// were given the same one, and outlives none of them; their own texts were never kept.
pub(crate) const MIGRATION: &str = concat!(
    "CREATE TABLE prompt_texts (
         fingerprint TEXT PRIMARY KEY,
         text TEXT NOT NULL
     );
     CREATE TABLE prompt_text_refs (
         conversation_id TEXT NOT NULL,
         fingerprint TEXT NOT NULL,
         PRIMARY KEY (conversation_id, fingerprint)
     ) WITHOUT ROWID;
     CREATE INDEX prompt_text_refs_by_fingerprint ON prompt_text_refs (fingerprint);
     INSERT OR IGNORE INTO prompt_text_refs (conversation_id, fingerprint)
     SELECT conversation_id, fingerprint FROM (",
    named_by_messages!(""),
    ") WHERE typeof(fingerprint) = 'text';"
);

/// Deletes the refs of conversation `?1` that none of its messages names any more.
const STALE_REFS: &str = concat!(
    "DELETE FROM prompt_text_refs WHERE conversation_id = ?1 AND fingerprint NOT IN \
     (SELECT fingerprint FROM (",
    named_by_messages!(" AND m.conversation_id = ?1"),
    ") WHERE typeof(fingerprint) = 'text') RETURNING fingerprint"
);

/// Writes what `changes` brings, once its messages are removed and written: a ref for each
/// fingerprint its messages' records name, then each of its texts that a ref names and that is
/// not kept yet (a text no saved message names is left out, so none is ever kept unnamed).
/// Last, the conversations of `losing` ([`losing_a_record`]) drop what they no longer name.
pub(crate) fn write(
    tx: &Transaction<'_>,
    changes: &ChangeSet,
    losing: &BTreeSet<String>,
) -> Result<(), StoreError> {
    refer_and_keep(tx, changes)?;
    for conversation in losing {
        drop_refs(tx, STALE_REFS, conversation)?;
    }
    Ok(())
}

/// The conversations of `changes` that may be left with a ref none of their messages names,
/// asked before the commit removes and writes its messages: those losing a message with a
/// record, and those where a message is saved again without a fingerprint its saved row names
/// (another record, none, or another conversation). Nothing else can leave a text unnamed.
///
/// A queued message, the one kind the engine removes, has no record, and an answer saved again
/// keeps its own: both read one row here and find nothing, so [`write`] scans no conversation.
pub(crate) fn losing_a_record(
    tx: &Transaction<'_>,
    changes: &ChangeSet,
) -> Result<BTreeSet<String>, StoreError> {
    let mut losing = BTreeSet::new();
    if !changes.messages_removed.is_empty() {
        let mut has_record = tx
            .prepare_cached(
                "SELECT instr(body, '\"promptSources\"') > 0 FROM messages \
                 WHERE id = ?1 AND conversation_id = ?2",
            )
            .map_err(backend)?;
        for (conversation, message) in &changes.messages_removed {
            let found: Option<bool> = has_record
                .query_row(params![message.as_str(), conversation.as_str()], |row| {
                    row.get(0)
                })
                .optional()
                .map_err(backend)?;
            if found == Some(true) {
                losing.insert(conversation.as_str().to_owned());
            }
        }
    }
    replaced_without(tx, changes, &mut losing)?;
    Ok(losing)
}

/// The fingerprints the saved message `?1` names, each with the conversation it is saved in.
const NAMED_BY_MESSAGE: &str = concat!(
    "SELECT conversation_id, fingerprint FROM (",
    named_by_messages!(" AND m.id = ?1"),
    ") WHERE typeof(fingerprint) = 'text'"
);

/// Adds to `losing` the conversation of each saved row that a message of `changes` replaces
/// without naming every fingerprint the row names.
fn replaced_without(
    tx: &Transaction<'_>,
    changes: &ChangeSet,
    losing: &mut BTreeSet<String>,
) -> Result<(), StoreError> {
    if changes.messages.is_empty() {
        return Ok(());
    }
    let mut named = tx.prepare_cached(NAMED_BY_MESSAGE).map_err(backend)?;
    for message in &changes.messages {
        let rows = named
            .query_map([message.id.as_str()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(backend)?;
        for row in rows {
            let (conversation, fingerprint) = row.map_err(backend)?;
            let still_named = conversation == message.conversation_id.as_str()
                && message
                    .prompt_sources
                    .as_ref()
                    .is_some_and(|record| record.fingerprints().any(|f| f == fingerprint));
            if !still_named {
                // One row per id: its other fingerprints belong to the same conversation.
                losing.insert(conversation);
                break;
            }
        }
    }
    Ok(())
}

fn refer_and_keep(tx: &Transaction<'_>, changes: &ChangeSet) -> Result<(), StoreError> {
    let mut refer = tx
        .prepare_cached(
            "INSERT OR IGNORE INTO prompt_text_refs (conversation_id, fingerprint) \
             VALUES (?1, ?2)",
        )
        .map_err(backend)?;
    for message in &changes.messages {
        let Some(record) = &message.prompt_sources else {
            continue;
        };
        for fingerprint in record.fingerprints() {
            refer
                .execute(params![message.conversation_id.as_str(), fingerprint])
                .map_err(backend)?;
        }
    }
    if changes.prompt_texts.is_empty() {
        return Ok(());
    }
    // Asked before the text is bound, so one already kept costs a key lookup and no copy.
    let mut wanted = tx
        .prepare_cached(
            "SELECT EXISTS (SELECT 1 FROM prompt_text_refs WHERE fingerprint = ?1) \
                AND NOT EXISTS (SELECT 1 FROM prompt_texts WHERE fingerprint = ?1)",
        )
        .map_err(backend)?;
    let mut keep = tx
        .prepare_cached("INSERT INTO prompt_texts (fingerprint, text) VALUES (?1, ?2)")
        .map_err(backend)?;
    for text in &changes.prompt_texts {
        let missing: bool = wanted
            .query_row([&text.fingerprint], |row| row.get(0))
            .map_err(backend)?;
        if missing {
            keep.execute(params![text.fingerprint, &*text.text])
                .map_err(backend)?;
        }
    }
    Ok(())
}

/// Drops every ref of `conversation`, purged, then the texts left without a ref.
pub(crate) fn forget_conversation(
    tx: &Transaction<'_>,
    conversation: &str,
) -> Result<(), StoreError> {
    let sql = "DELETE FROM prompt_text_refs WHERE conversation_id = ?1 RETURNING fingerprint";
    drop_refs(tx, sql, conversation)
}

/// Runs `sql`, which deletes refs of conversation `?1` and returns their fingerprints, then
/// drops each of those texts that no conversation refers to any more: only the fingerprints
/// that lost a ref are looked at, never the whole table.
fn drop_refs(tx: &Transaction<'_>, sql: &str, conversation: &str) -> Result<(), StoreError> {
    let gone: BTreeSet<String> = tx
        .prepare_cached(sql)
        .map_err(backend)?
        .query_map([conversation], |row| row.get(0))
        .map_err(backend)?
        .collect::<Result<_, _>>()
        .map_err(backend)?;
    let mut unkeep = tx
        .prepare_cached(
            "DELETE FROM prompt_texts WHERE fingerprint = ?1 AND NOT EXISTS \
             (SELECT 1 FROM prompt_text_refs WHERE fingerprint = ?1)",
        )
        .map_err(backend)?;
    for fingerprint in gone {
        unkeep.execute([fingerprint]).map_err(backend)?;
    }
    Ok(())
}

#[async_trait]
impl PromptTextStore for SqliteStore {
    async fn prompt_text(
        &self,
        conversation: &ConversationId,
        fingerprint: &str,
    ) -> Result<Option<String>, StoreError> {
        let conversation = conversation.as_str().to_owned();
        let fingerprint = fingerprint.to_owned();
        self.run(move |conn| {
            conn.prepare_cached(
                "SELECT text FROM prompt_texts WHERE fingerprint = ?2 AND EXISTS \
                 (SELECT 1 FROM prompt_text_refs \
                   WHERE conversation_id = ?1 AND fingerprint = ?2)",
            )
            .map_err(backend)?
            .query_row(params![conversation, fingerprint], |row| row.get(0))
            .optional()
            .map_err(backend)
        })
        .await
    }
}

#[cfg(test)]
#[path = "prompt_texts_tests.rs"]
mod tests;
