//! Writing a [`ChangeSet`] in one transaction, and the message counts it keeps exact.

use crate::{attachments, backend, encode, prompt_texts, tag};
use papote_core::feedback::feedback_key;
use papote_core::store::{ChangeSet, StoreError};
use rusqlite::{Connection, TransactionBehavior, params};

/// Sets `messageCount` in the body of every conversation `changes` touches (by its header or
/// one of its messages) to the messages it now holds: the store, not the caller, keeps it
/// exact ([`Conversation::message_count`]). Runs after the messages are written.
///
/// [`Conversation::message_count`]: papote_core::conversation::Conversation::message_count
fn count_messages(tx: &rusqlite::Transaction<'_>, changes: &ChangeSet) -> Result<(), StoreError> {
    let touched: std::collections::BTreeSet<&str> = changes
        .conversations
        .iter()
        .map(|c| c.id.as_str())
        .chain(changes.messages.iter().map(|m| m.conversation_id.as_str()))
        .chain(changes.messages_removed.iter().map(|(c, _)| c.as_str()))
        .collect();
    for id in touched {
        tx.execute(
            "UPDATE conversations SET body = json_set(body, '$.messageCount', \
             (SELECT COUNT(*) FROM messages WHERE conversation_id = ?1)) WHERE id = ?1",
            [id],
        )
        .map_err(backend)?;
    }
    Ok(())
}

/// Writes every record of `changes` in one transaction: all of them or none.
pub(crate) fn write_all(conn: &mut Connection, changes: &ChangeSet) -> Result<(), StoreError> {
    // The write lock is taken at once: the set reads the rows it replaces before it writes
    // them (`prompt_texts::losing_a_record`), and a transaction that reads first is refused
    // (`SQLITE_BUSY`, with no wait) when another connection commits before its first write.
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(backend)?;
    for w in &changes.workspaces {
        tx.execute(
            "INSERT OR REPLACE INTO workspaces (slug, body) VALUES (?1, ?2)",
            params![w.slug.as_str(), encode(w)?],
        )
        .map_err(backend)?;
    }
    for c in &changes.conversations {
        tx.execute(
            "INSERT INTO conversations (id, workspace, body) VALUES (?1, ?2, ?3) \
             ON CONFLICT (id) DO UPDATE SET workspace = excluded.workspace, body = CASE \
               WHEN json_extract(conversations.body, '$.meta') IS NULL \
               THEN json_remove(excluded.body, '$.meta') \
               ELSE json_set(excluded.body, '$.meta', \
                             json(json_extract(conversations.body, '$.meta'))) END",
            params![
                c.id.as_str(),
                c.workspace.as_ref().map(|w| w.as_str()),
                encode(c)?
            ],
        )
        .map_err(backend)?;
    }
    // The items plugins attached: a header above never changes them, only this does.
    for (conversation, items) in &changes.conversation_meta {
        if items.is_empty() {
            tx.execute(
                "UPDATE conversations SET body = json_remove(body, '$.meta') WHERE id = ?1",
                [conversation.as_str()],
            )
        } else {
            tx.execute(
                "UPDATE conversations SET body = json_set(body, '$.meta', json(?2)) \
                 WHERE id = ?1",
                params![conversation.as_str(), encode(items)?],
            )
        }
        .map_err(backend)?;
    }
    let losing = prompt_texts::losing_a_record(&tx, changes)?;
    for (conversation, message) in &changes.messages_removed {
        // Its images are unsent again: the same set may tie them to another message.
        tx.execute(
            "UPDATE attachments SET message_id = NULL WHERE message_id = ?1",
            [message.as_str()],
        )
        .map_err(backend)?;
        tx.execute(
            "DELETE FROM messages WHERE id = ?1 AND conversation_id = ?2",
            params![message.as_str(), conversation.as_str()],
        )
        .map_err(backend)?;
    }
    for m in &changes.messages {
        tx.execute(
            "INSERT OR REPLACE INTO messages (id, conversation_id, body) VALUES (?1, ?2, ?3)",
            params![m.id.as_str(), m.conversation_id.as_str(), encode(m)?],
        )
        .map_err(backend)?;
    }
    count_messages(&tx, changes)?;
    crate::search::apply(&tx, changes)?;
    prompt_texts::write(&tx, changes, &losing)?;
    for t in &changes.turns {
        tx.execute(
            "INSERT OR REPLACE INTO turns (id, conversation_id, status, body) \
             VALUES (?1, ?2, ?3, ?4)",
            params![
                t.id.as_str(),
                t.conversation_id.as_str(),
                tag(&t.status)?,
                encode(t)?
            ],
        )
        .map_err(backend)?;
    }
    for k in &changes.cards {
        tx.execute(
            "INSERT OR REPLACE INTO cards (id, conversation_id, turn_id, body) \
             VALUES (?1, ?2, ?3, ?4)",
            params![
                k.id.as_str(),
                k.conversation_id.as_str(),
                k.turn_id.as_str(),
                encode(k)?
            ],
        )
        .map_err(backend)?;
    }
    for (conversation, message) in &changes.feedback_removed {
        tx.execute(
            "DELETE FROM feedback WHERE conversation_id = ?1 AND target = ?2",
            params![conversation.as_str(), feedback_key(message.as_ref())],
        )
        .map_err(backend)?;
    }
    for f in &changes.feedback {
        tx.execute(
            "INSERT OR REPLACE INTO feedback (conversation_id, target, body) VALUES (?1, ?2, ?3)",
            params![f.conversation_id.as_str(), f.key(), encode(f)?],
        )
        .map_err(backend)?;
    }
    attachments::tie(&tx, &changes.attachments)?;
    tx.commit().map_err(backend)
}
