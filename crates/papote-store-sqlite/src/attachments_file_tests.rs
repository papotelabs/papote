//! Attached files against real SQLite: a record without bytes beside the images, never read
//! as one, tied by a commit, removed only while unsent, purged with the unsent images and
//! with their conversation; and migration 30 keeping the images of a database at 29.

use crate::SqliteStore;
use crate::schema::MIGRATIONS;
use crate::tests::records;
use papote_core::attachment::fixtures::png;
use papote_core::attachment::{
    Attachment, AttachmentInfo, AttachmentStore, AttachmentTie, FileAttachment, FileAttachmentInfo,
    ImageMime,
};
use papote_core::ids::{AttachmentId, ConversationId, MessageId};
use papote_core::store::{ChangeSet, Store};
use papote_core::time::Timestamp;
use rusqlite::Connection;

fn file(n: u32, conversation: &ConversationId, name: &str, at: i64) -> FileAttachment {
    FileAttachment {
        info: FileAttachmentInfo {
            id: AttachmentId::parse(&format!("a_{n:026}")).unwrap(),
            name: name.into(),
            size: 120_000,
            path: format!(".papote/attachments/{conversation}/{name}"),
        },
        conversation: conversation.clone(),
        message: None,
        created_at: Timestamp(at),
    }
}

fn image(n: u32, conversation: &ConversationId) -> Attachment {
    Attachment {
        info: AttachmentInfo {
            id: AttachmentId::parse(&format!("a_{n:026}")).unwrap(),
            mime: ImageMime::Png,
            width: 2,
            height: 2,
            size: 33,
        },
        conversation: conversation.clone(),
        message: None,
        created_at: Timestamp(10),
    }
}

fn tie(f: &FileAttachment, message: &MessageId) -> AttachmentTie {
    AttachmentTie {
        attachment: f.info.id.clone(),
        conversation: f.conversation.clone(),
        message: message.clone(),
    }
}

async fn saved() -> (SqliteStore, ConversationId, MessageId) {
    let store = SqliteStore::open_in_memory().unwrap();
    let changes = records();
    let conv = changes.conversations[0].id.clone();
    let msg = changes.messages[0].id.clone();
    store.commit(changes).await.unwrap();
    (store, conv, msg)
}

#[tokio::test]
async fn a_file_is_a_record_never_read_as_an_image() {
    let (store, conv, _) = saved().await;
    let f = file(1, &conv, "report.pdf", 10);
    store.add_file_attachment(f.clone()).await.unwrap();
    assert_eq!(
        store.file_attachment(&f.info.id).await.unwrap(),
        Some(f.clone())
    );
    assert_eq!(store.attachment(&f.info.id).await.unwrap(), None);
    assert_eq!(store.attachment_bytes(&f.info.id).await.unwrap(), None);
    let i = image(2, &conv);
    store.add_attachment(i.clone(), png(2, 2)).await.unwrap();
    assert_eq!(store.file_attachment(&i.info.id).await.unwrap(), None);
    let elsewhere = ConversationId::parse(&format!("c_{:026}", 77)).unwrap();
    let g = file(3, &elsewhere, "other.txt", 10);
    store.add_file_attachment(g).await.unwrap();
    assert_eq!(store.file_attachments(&conv).await.unwrap(), vec![f]);
}

#[tokio::test]
async fn a_file_is_tied_by_a_commit_and_then_stays() {
    let (store, conv, msg) = saved().await;
    let f = file(1, &conv, "a.txt", 10);
    store.add_file_attachment(f.clone()).await.unwrap();
    store
        .commit(ChangeSet {
            attachments: vec![tie(&f, &msg)],
            ..Default::default()
        })
        .await
        .unwrap();
    let sent = store.file_attachment(&f.info.id).await.unwrap().unwrap();
    assert_eq!(sent.message, Some(msg));
    assert!(!store.remove_unsent_attachment(&f.info.id).await.unwrap());
    assert_eq!(
        store
            .purge_unsent_attachments(Timestamp(1_000))
            .await
            .unwrap(),
        0
    );
    assert!(store.file_attachment(&f.info.id).await.unwrap().is_some());
}

#[tokio::test]
async fn an_unsent_file_is_removed_or_purged_and_goes_with_its_conversation() {
    let (store, conv, msg) = saved().await;
    let removed = file(1, &conv, "a.txt", 10);
    let old = file(2, &conv, "b.txt", 10);
    let fresh = file(3, &conv, "c.txt", 500);
    let sent = file(4, &conv, "d.txt", 10);
    for f in [&removed, &old, &fresh, &sent] {
        store.add_file_attachment(f.clone()).await.unwrap();
    }
    store
        .commit(ChangeSet {
            attachments: vec![tie(&sent, &msg)],
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(
        store
            .remove_unsent_attachment(&removed.info.id)
            .await
            .unwrap()
    );
    assert_eq!(
        store
            .purge_unsent_attachments(Timestamp(100))
            .await
            .unwrap(),
        1
    );
    let left: Vec<String> = store
        .file_attachments(&conv)
        .await
        .unwrap()
        .into_iter()
        .map(|f| f.info.name)
        .collect();
    assert_eq!(left, ["c.txt", "d.txt"]);
    store.mark_deleted(&conv, Timestamp(42)).await.unwrap();
    store.purge_conversation(&conv).await.unwrap();
    assert!(store.file_attachments(&conv).await.unwrap().is_empty());
}

#[tokio::test]
async fn migration_30_keeps_the_images_of_a_database_at_29() {
    let mut conn = Connection::open_in_memory().unwrap();
    let conv = ConversationId::parse(&format!("c_{:026}", 1)).unwrap();
    {
        let tx = conn.transaction().unwrap();
        for script in &MIGRATIONS[..29] {
            tx.execute_batch(script).unwrap();
        }
        tx.execute(
            "INSERT INTO attachments (id, conversation_id, message_id, mime, width, height, \
             size, created_at, bytes) VALUES (?1, ?2, NULL, 'image/png', 2, 2, 33, 10, X'00')",
            [format!("a_{:026}", 2), conv.to_string()],
        )
        .unwrap();
        tx.pragma_update(None, "user_version", 29).unwrap();
        tx.commit().unwrap();
    }
    let store = SqliteStore::with(conn).unwrap();
    assert_eq!(store.version(), MIGRATIONS.len());
    let kept = image(2, &conv);
    assert_eq!(
        store.attachment(&kept.info.id).await.unwrap(),
        Some(kept.clone())
    );
    assert_eq!(store.file_attachment(&kept.info.id).await.unwrap(), None);
}
