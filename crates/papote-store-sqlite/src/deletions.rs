//! Deleting a conversation with Undo (migration 14): a pending deletion sets
//! `conversations.deleted_at`, which hides the row from every reader; a purge removes the
//! conversation's rows in every table in one transaction.

use super::{SqliteStore, backend, decode, skipped};
use papote_core::conversation::Conversation;
use papote_core::ids::ConversationId;
use papote_core::store::{DeletedConversation, StoreError};
use papote_core::time::Timestamp;
use rusqlite::{OptionalExtension, params};

/// The tables holding a conversation's rows, with the column naming it.
const ROWS_OF_A_CONVERSATION: [(&str, &str); 7] = [
    ("messages", "conversation_id"),
    ("feedback", "conversation_id"),
    ("turns", "conversation_id"),
    ("cards", "conversation_id"),
    ("command_outputs", "conversation"),
    ("attachments", "conversation_id"),
    // The bell's entries about it: they quote it (its title, a question's text).
    ("notifications", "conversation"),
];

impl SqliteStore {
    pub(crate) async fn mark_deleted_row(
        &self,
        id: &ConversationId,
        at: Timestamp,
    ) -> Result<(), StoreError> {
        let id = id.to_string();
        self.run(move |conn| {
            conn.execute(
                "UPDATE conversations SET deleted_at = ?2 WHERE id = ?1",
                params![id, at.0],
            )
            .map_err(backend)?;
            Ok(())
        })
        .await
    }

    pub(crate) async fn unmark_deleted_row(
        &self,
        id: &ConversationId,
    ) -> Result<Option<Conversation>, StoreError> {
        let id = id.to_string();
        self.run(move |conn| {
            let body: Option<String> = conn
                .query_row(
                    "UPDATE conversations SET deleted_at = NULL \
                     WHERE id = ?1 AND deleted_at IS NOT NULL RETURNING body",
                    [id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(backend)?;
            body.map(|b| decode(&b)).transpose()
        })
        .await
    }

    pub(crate) async fn deleted_rows(&self) -> Result<Vec<DeletedConversation>, StoreError> {
        self.run(|conn| {
            let mut stmt = conn
                .prepare_cached(
                    "SELECT body, deleted_at FROM conversations \
                     WHERE deleted_at IS NOT NULL ORDER BY deleted_at, id",
                )
                .map_err(backend)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                })
                .map_err(backend)?;
            let mut out = Vec::new();
            for row in rows {
                let (body, at) = row.map_err(backend)?;
                // Skipped and reported, as the other listings do (`crate::bodies`).
                match decode(&body) {
                    Ok(conversation) => out.push(DeletedConversation {
                        conversation,
                        deleted_at: Timestamp(at),
                    }),
                    Err(e) => skipped("the deleted conversations", &e),
                }
            }
            Ok(out)
        })
        .await
    }

    pub(crate) async fn purge_rows(&self, id: &ConversationId) -> Result<(), StoreError> {
        let id = id.to_string();
        self.run(move |conn| {
            let tx = conn.transaction().map_err(backend)?;
            for (table, column) in ROWS_OF_A_CONVERSATION {
                // Names from the constant above, never from input.
                let sql = format!("DELETE FROM {table} WHERE {column} = ?1");
                tx.execute(&sql, [&id]).map_err(backend)?;
            }
            // The instruction texts only its messages named go with it.
            crate::prompt_texts::forget_conversation(&tx, &id)?;
            crate::search::forget_conversation(&tx, &id)?;
            tx.execute("DELETE FROM conversations WHERE id = ?1", [&id])
                .map_err(backend)?;
            tx.commit().map_err(backend)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use crate::SqliteStore;
    use crate::tests::records;
    use papote_core::command::output::{NewOutput, OutputStore};
    use papote_core::conversation::TurnStatus;
    use papote_core::store::Store;
    use papote_core::time::Timestamp;

    #[tokio::test]
    async fn a_deleted_conversation_is_hidden_kept_and_restored_whole() {
        let store = SqliteStore::open_in_memory().unwrap();
        let changes = records();
        let conv = changes.conversations[0].clone();
        let slug = conv.workspace.clone().unwrap();
        store.commit(changes).await.unwrap();

        store.mark_deleted(&conv.id, Timestamp(42)).await.unwrap();
        assert_eq!(store.conversation(&conv.id).await.unwrap(), None);
        assert!(store.conversations(&slug).await.unwrap().is_empty());
        assert!(store.all_conversations().await.unwrap().is_empty());
        assert!(
            store
                .turns_with_status(TurnStatus::Running)
                .await
                .unwrap()
                .is_empty()
        );
        let deleted = store.deleted_conversations().await.unwrap();
        assert_eq!(deleted.len(), 1);
        assert_eq!(deleted[0].conversation, conv);
        assert_eq!(deleted[0].deleted_at, Timestamp(42));

        // Saving its header while hidden keeps it hidden.
        store
            .commit(papote_core::store::ChangeSet {
                conversations: vec![conv.clone()],
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(store.conversation(&conv.id).await.unwrap(), None);

        assert_eq!(
            store.unmark_deleted(&conv.id).await.unwrap(),
            Some(conv.clone())
        );
        assert_eq!(
            store.conversation(&conv.id).await.unwrap(),
            Some(conv.clone())
        );
        assert_eq!(store.messages(&conv.id).await.unwrap().len(), 2);
        assert!(store.deleted_conversations().await.unwrap().is_empty());
        assert_eq!(store.unmark_deleted(&conv.id).await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_purge_removes_every_row_of_the_conversation() {
        let store = SqliteStore::open_in_memory().unwrap();
        let changes = records();
        let conv = changes.conversations[0].clone();
        let turn = changes.turns[0].clone();
        let card = changes.cards[0].clone();
        store.commit(changes).await.unwrap();
        let output = NewOutput {
            conversation: conv.id.clone(),
            argv: vec!["cargo".into()],
            exit_code: Some(0),
            text: "ok".into(),
            created_at: Timestamp(1),
        };
        let saved = store.save_output(output).await.unwrap();
        store.mark_deleted(&conv.id, Timestamp(42)).await.unwrap();

        store.purge_conversation(&conv.id).await.unwrap();
        assert!(store.output(&conv.id, &saved).await.unwrap().is_none());
        assert!(store.deleted_conversations().await.unwrap().is_empty());
        assert_eq!(store.unmark_deleted(&conv.id).await.unwrap(), None);
        assert!(store.messages(&conv.id).await.unwrap().is_empty());
        assert!(store.cards(&conv.id).await.unwrap().is_empty());
        assert_eq!(store.turn(&turn.id).await.unwrap(), None);
        assert_eq!(store.card(&card.id).await.unwrap(), None);
    }
}
