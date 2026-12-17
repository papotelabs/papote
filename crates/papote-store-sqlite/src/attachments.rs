//! [`AttachmentStore`] on the `attachments` table (migrations 15 and 30), and the ties a
//! commit makes. Images and files share the table, `kind` telling them apart; a file's row
//! holds no bytes.

use super::{SqliteStore, backend};
use async_trait::async_trait;
use papote_core::attachment::{
    Attachment, AttachmentInfo, AttachmentStore, AttachmentTie, FileAttachment, FileAttachmentInfo,
    ImageMime,
};
use papote_core::ids::{AttachmentId, ConversationId, MessageId};
use papote_core::store::StoreError;
use papote_core::time::Timestamp;
use rusqlite::{OptionalExtension, Row, Transaction, params};

/// Ties each attachment to its message inside the commit's transaction. One that is not an
/// unsent attachment of its conversation (removed meanwhile, or sent) fails the whole commit.
pub(crate) fn tie(tx: &Transaction<'_>, ties: &[AttachmentTie]) -> Result<(), StoreError> {
    for t in ties {
        let changed = tx
            .execute(
                "UPDATE attachments SET message_id = ?3 \
                 WHERE id = ?1 AND conversation_id = ?2 AND message_id IS NULL",
                params![
                    t.attachment.as_str(),
                    t.conversation.as_str(),
                    t.message.as_str()
                ],
            )
            .map_err(backend)?;
        if changed != 1 {
            return Err(StoreError::Backend(format!(
                "attachment {} is not an unsent attachment of {}",
                t.attachment, t.conversation
            )));
        }
    }
    Ok(())
}

/// The columns [`read_row`] reads, in order.
const COLUMNS: &str = "id, conversation_id, message_id, mime, width, height, size, created_at";

/// The columns [`read_file_row`] reads, in order.
const FILE_COLUMNS: &str = "id, conversation_id, message_id, name, size, created_at";

/// The raw columns of a row; checked by [`decode`] off the connection's lock.
type RawRow = (String, String, Option<String>, String, i64, i64, i64, i64);

/// The raw columns of a file's row; checked by [`decode_file`].
type RawFileRow = (String, String, Option<String>, Option<String>, i64, i64);

fn read_row(row: &Row<'_>) -> rusqlite::Result<RawRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        row.get(7)?,
    ))
}

fn read_file_row(row: &Row<'_>) -> rusqlite::Result<RawFileRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
    ))
}

/// The ids of a row, checked.
fn ids(
    id: &str,
    conversation: &str,
    message: Option<String>,
) -> Result<(AttachmentId, ConversationId, Option<MessageId>), StoreError> {
    let corrupt = |what: String| StoreError::Corrupt(format!("attachment {id}: {what}"));
    Ok((
        AttachmentId::parse(id).map_err(|e| corrupt(e.to_string()))?,
        ConversationId::parse(conversation).map_err(|e| corrupt(e.to_string()))?,
        message
            .map(|m| MessageId::parse(&m))
            .transpose()
            .map_err(|e| corrupt(e.to_string()))?,
    ))
}

fn decode(raw: RawRow) -> Result<Attachment, StoreError> {
    let (id, conversation, message, mime, width, height, size, created_at) = raw;
    let corrupt = |what: &str| StoreError::Corrupt(format!("attachment {id}: {what}"));
    let mime: ImageMime = serde_json::from_value(serde_json::Value::String(mime))
        .map_err(|_| corrupt("unknown type"))?;
    let number = |v: i64| u32::try_from(v).map_err(|_| corrupt("size out of range"));
    let (attachment, conversation, message) = ids(&id, &conversation, message)?;
    Ok(Attachment {
        info: AttachmentInfo {
            id: attachment,
            mime,
            width: number(width)?,
            height: number(height)?,
            size: number(size)?,
        },
        conversation,
        message,
        created_at: Timestamp(created_at),
    })
}

fn decode_file(raw: RawFileRow) -> Result<FileAttachment, StoreError> {
    let (id, conversation, message, name, size, created_at) = raw;
    let corrupt = |what: &str| StoreError::Corrupt(format!("attachment {id}: {what}"));
    let name = name.ok_or_else(|| corrupt("a file without a name"))?;
    let size = u32::try_from(size).map_err(|_| corrupt("size out of range"))?;
    let (attachment, conversation, message) = ids(&id, &conversation, message)?;
    Ok(FileAttachment {
        info: FileAttachmentInfo {
            id: attachment,
            path: papote_core::attachment::file::placed_path(&conversation, &name),
            name,
            size,
        },
        conversation,
        message,
        created_at: Timestamp(created_at),
    })
}

#[async_trait]
impl AttachmentStore for SqliteStore {
    async fn add_attachment(
        &self,
        attachment: Attachment,
        bytes: Vec<u8>,
    ) -> Result<(), StoreError> {
        self.run(move |conn| {
            let a = &attachment;
            conn.execute(
                "INSERT INTO attachments (id, conversation_id, message_id, mime, width, height, \
                 size, created_at, bytes) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    a.info.id.as_str(),
                    a.conversation.as_str(),
                    a.message.as_ref().map(|m| m.as_str()),
                    a.info.mime.as_str(),
                    a.info.width,
                    a.info.height,
                    a.info.size,
                    a.created_at.0,
                    bytes
                ],
            )
            .map_err(backend)?;
            Ok(())
        })
        .await
    }

    async fn attachment(&self, id: &AttachmentId) -> Result<Option<Attachment>, StoreError> {
        let id = id.as_str().to_owned();
        let raw = self
            .run(move |conn| {
                conn.query_row(
                    &format!("SELECT {COLUMNS} FROM attachments WHERE id = ?1 AND kind = 'image'"),
                    [id],
                    read_row,
                )
                .optional()
                .map_err(backend)
            })
            .await?;
        raw.map(decode).transpose()
    }

    async fn attachment_bytes(&self, id: &AttachmentId) -> Result<Option<Vec<u8>>, StoreError> {
        let id = id.as_str().to_owned();
        self.run(move |conn| {
            conn.query_row(
                "SELECT bytes FROM attachments WHERE id = ?1 AND kind = 'image'",
                [id],
                |row| row.get(0),
            )
            .optional()
            .map_err(backend)
        })
        .await
    }

    async fn add_file_attachment(&self, attachment: FileAttachment) -> Result<(), StoreError> {
        self.run(move |conn| {
            let a = &attachment;
            conn.execute(
                "INSERT INTO attachments (id, conversation_id, message_id, mime, width, height, \
                 size, created_at, bytes, kind, name) \
                 VALUES (?1, ?2, ?3, '', 0, 0, ?4, ?5, X'', 'file', ?6)",
                params![
                    a.info.id.as_str(),
                    a.conversation.as_str(),
                    a.message.as_ref().map(|m| m.as_str()),
                    a.info.size,
                    a.created_at.0,
                    a.info.name
                ],
            )
            .map_err(backend)?;
            Ok(())
        })
        .await
    }

    async fn file_attachment(
        &self,
        id: &AttachmentId,
    ) -> Result<Option<FileAttachment>, StoreError> {
        let id = id.as_str().to_owned();
        let raw = self
            .run(move |conn| {
                conn.query_row(
                    &format!(
                        "SELECT {FILE_COLUMNS} FROM attachments WHERE id = ?1 AND kind = 'file'"
                    ),
                    [id],
                    read_file_row,
                )
                .optional()
                .map_err(backend)
            })
            .await?;
        raw.map(decode_file).transpose()
    }

    async fn file_attachments(
        &self,
        conversation: &ConversationId,
    ) -> Result<Vec<FileAttachment>, StoreError> {
        let conversation = conversation.as_str().to_owned();
        let rows = self
            .run(move |conn| {
                let mut stmt = conn
                    .prepare(&format!(
                        "SELECT {FILE_COLUMNS} FROM attachments \
                         WHERE conversation_id = ?1 AND kind = 'file' ORDER BY id"
                    ))
                    .map_err(backend)?;
                let rows = stmt
                    .query_map([conversation], read_file_row)
                    .map_err(backend)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(backend)?;
                Ok(rows)
            })
            .await?;
        rows.into_iter().map(decode_file).collect()
    }

    async fn remove_unsent_attachment(&self, id: &AttachmentId) -> Result<bool, StoreError> {
        let id = id.as_str().to_owned();
        self.run(move |conn| {
            let n = conn
                .execute(
                    "DELETE FROM attachments WHERE id = ?1 AND message_id IS NULL",
                    [id],
                )
                .map_err(backend)?;
            Ok(n > 0)
        })
        .await
    }

    async fn purge_unsent_attachments(&self, before: Timestamp) -> Result<usize, StoreError> {
        self.run(move |conn| {
            conn.execute(
                "DELETE FROM attachments WHERE message_id IS NULL AND created_at < ?1",
                [before.0],
            )
            .map_err(backend)
        })
        .await
    }
}

#[cfg(test)]
#[path = "attachments_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "attachments_file_tests.rs"]
mod file_tests;
