//! Attachments against real SQLite: kept with their bytes, tied by a commit or refused with
//! all of it, removed only while unsent, and gone with their conversation.

use crate::SqliteStore;
use crate::schema::MIGRATIONS;
use crate::tests::records;
use papote_core::attachment::fixtures::png;
use papote_core::attachment::{
    Attachment, AttachmentInfo, AttachmentStore, AttachmentTie, ImageMime,
};
use papote_core::ids::{AttachmentId, ConversationId, MessageId};
use papote_core::store::{ChangeSet, Store};
use papote_core::time::Timestamp;
use rusqlite::Connection;

fn attachment(n: u32, conversation: &ConversationId, at: i64) -> Attachment {
    Attachment {
        info: AttachmentInfo {
            id: AttachmentId::parse(&format!("a_{n:026}")).unwrap(),
            mime: ImageMime::Png,
            width: 1280,
            height: 720,
            size: 33,
        },
        conversation: conversation.clone(),
        message: None,
        created_at: Timestamp(at),
    }
}

fn tie(a: &Attachment, message: &MessageId) -> AttachmentTie {
    AttachmentTie {
        attachment: a.info.id.clone(),
        conversation: a.conversation.clone(),
        message: message.clone(),
    }
}

/// The store with `records()` saved, its conversation and its first message.
async fn saved() -> (SqliteStore, ConversationId, MessageId) {
    let store = SqliteStore::open_in_memory().unwrap();
    let changes = records();
    let conv = changes.conversations[0].id.clone();
    let msg = changes.messages[0].id.clone();
    store.commit(changes).await.unwrap();
    (store, conv, msg)
}

#[tokio::test]
async fn an_attachment_is_kept_with_its_bytes() {
    let (store, conv, _) = saved().await;
    let a = attachment(1, &conv, 10);
    store
        .add_attachment(a.clone(), png(1280, 720))
        .await
        .unwrap();
    assert_eq!(store.attachment(&a.info.id).await.unwrap(), Some(a.clone()));
    assert_eq!(
        store.attachment_bytes(&a.info.id).await.unwrap(),
        Some(png(1280, 720))
    );
    let other = AttachmentId::parse(&format!("a_{:026}", 9)).unwrap();
    assert_eq!(store.attachment(&other).await.unwrap(), None);
    assert_eq!(store.attachment_bytes(&other).await.unwrap(), None);
}

#[tokio::test]
async fn a_commit_ties_an_unsent_attachment_to_its_message() {
    let (store, conv, msg) = saved().await;
    let a = attachment(1, &conv, 10);
    store.add_attachment(a.clone(), png(2, 2)).await.unwrap();
    store
        .commit(ChangeSet {
            attachments: vec![tie(&a, &msg)],
            ..Default::default()
        })
        .await
        .unwrap();
    let sent = store.attachment(&a.info.id).await.unwrap().unwrap();
    assert_eq!(sent.message, Some(msg.clone()));
    // Sent: it stays, and a second send of it is refused.
    assert!(!store.remove_unsent_attachment(&a.info.id).await.unwrap());
    assert!(
        store
            .commit(ChangeSet {
                attachments: vec![tie(&a, &msg)],
                ..Default::default()
            })
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_refused_tie_leaves_the_whole_commit_unsaved() {
    let (store, conv, _) = saved().await;
    let mut changes = records();
    let mut new_message = changes.messages[0].clone();
    new_message.id = MessageId::parse(&format!("m_{:026}", 40)).unwrap();
    changes.messages = vec![new_message.clone()];
    let free = attachment(1, &conv, 10);
    store.add_attachment(free.clone(), png(2, 2)).await.unwrap();
    // Another conversation's, then one never added.
    let elsewhere = ConversationId::parse(&format!("c_{:026}", 77)).unwrap();
    let foreign = attachment(2, &elsewhere, 10);
    store
        .add_attachment(foreign.clone(), png(2, 2))
        .await
        .unwrap();
    let missing = attachment(3, &conv, 10);
    for bad in [&foreign, &missing] {
        let mut wrong = tie(bad, &new_message.id);
        wrong.conversation = conv.clone();
        changes.attachments = vec![tie(&free, &new_message.id), wrong];
        assert!(store.commit(changes.clone()).await.is_err());
        let messages = store.messages(&conv).await.unwrap();
        assert!(messages.iter().all(|m| m.id != new_message.id));
        let kept = store.attachment(&free.info.id).await.unwrap().unwrap();
        assert_eq!(kept.message, None);
    }
}

#[tokio::test]
async fn a_message_removed_frees_its_images_for_the_copy_saved_in_the_same_commit() {
    let (store, conv, msg) = saved().await;
    let a = attachment(1, &conv, 10);
    store.add_attachment(a.clone(), png(2, 2)).await.unwrap();
    store
        .commit(ChangeSet {
            attachments: vec![tie(&a, &msg)],
            ..Default::default()
        })
        .await
        .unwrap();
    // A queued message read: removed, saved again under a later id, its image tied anew.
    let mut copy = records().messages[0].clone();
    copy.id = MessageId::parse(&format!("m_{:026}", 40)).unwrap();
    store
        .commit(ChangeSet {
            messages_removed: vec![(conv.clone(), msg.clone())],
            messages: vec![copy.clone()],
            attachments: vec![tie(&a, &copy.id)],
            ..Default::default()
        })
        .await
        .unwrap();
    let ids: Vec<MessageId> = store
        .messages(&conv)
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(ids.last(), Some(&copy.id), "last, by its id");
    assert!(!ids.contains(&msg));
    let tied = store.attachment(&a.info.id).await.unwrap().unwrap();
    assert_eq!(tied.message, Some(copy.id.clone()));
    let header = store.conversation(&conv).await.unwrap().unwrap();
    assert_eq!(header.message_count, 2);

    // Removed alone (taken back): its image is unsent again, and counted out.
    store
        .commit(ChangeSet {
            messages_removed: vec![(conv.clone(), copy.id.clone())],
            ..Default::default()
        })
        .await
        .unwrap();
    let free = store.attachment(&a.info.id).await.unwrap().unwrap();
    assert_eq!(free.message, None);
    let header = store.conversation(&conv).await.unwrap().unwrap();
    assert_eq!(header.message_count, 1);
}

#[tokio::test]
async fn only_old_unsent_attachments_are_purged_at_start() {
    let (store, conv, msg) = saved().await;
    let old_unsent = attachment(1, &conv, 10);
    let old_sent = attachment(2, &conv, 10);
    let new_unsent = attachment(3, &conv, 500);
    for a in [&old_unsent, &old_sent, &new_unsent] {
        store.add_attachment(a.clone(), png(2, 2)).await.unwrap();
    }
    store
        .commit(ChangeSet {
            attachments: vec![tie(&old_sent, &msg)],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        store
            .purge_unsent_attachments(Timestamp(100))
            .await
            .unwrap(),
        1
    );
    assert_eq!(store.attachment(&old_unsent.info.id).await.unwrap(), None);
    assert!(store.attachment(&old_sent.info.id).await.unwrap().is_some());
    assert!(
        store
            .attachment(&new_unsent.info.id)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        store
            .remove_unsent_attachment(&new_unsent.info.id)
            .await
            .unwrap()
    );
    assert_eq!(store.attachment(&new_unsent.info.id).await.unwrap(), None);
}

#[tokio::test]
async fn a_purged_conversation_takes_its_attachments_along() {
    let (store, conv, msg) = saved().await;
    let sent = attachment(1, &conv, 10);
    let unsent = attachment(2, &conv, 10);
    let elsewhere = ConversationId::parse(&format!("c_{:026}", 77)).unwrap();
    let other = attachment(3, &elsewhere, 10);
    for a in [&sent, &unsent, &other] {
        store.add_attachment(a.clone(), png(2, 2)).await.unwrap();
    }
    store
        .commit(ChangeSet {
            attachments: vec![tie(&sent, &msg)],
            ..Default::default()
        })
        .await
        .unwrap();
    store.mark_deleted(&conv, Timestamp(42)).await.unwrap();
    // Pending deletion keeps them, so a restore finds its images.
    assert!(store.attachment(&sent.info.id).await.unwrap().is_some());
    store.purge_conversation(&conv).await.unwrap();
    assert_eq!(store.attachment(&sent.info.id).await.unwrap(), None);
    assert_eq!(store.attachment_bytes(&unsent.info.id).await.unwrap(), None);
    assert!(store.attachment(&other.info.id).await.unwrap().is_some());
}

#[tokio::test]
async fn migration_15_adds_the_table_to_a_database_at_14() {
    let mut conn = Connection::open_in_memory().unwrap();
    {
        let tx = conn.transaction().unwrap();
        for script in &MIGRATIONS[..14] {
            tx.execute_batch(script).unwrap();
        }
        tx.pragma_update(None, "user_version", 14).unwrap();
        tx.commit().unwrap();
    }
    let has_table = |conn: &Connection| -> i64 {
        conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'attachments'",
            [],
            |row| row.get(0),
        )
        .unwrap()
    };
    assert_eq!(has_table(&conn), 0);
    let store = SqliteStore::with(conn).unwrap();
    // Every later migration runs too.
    assert_eq!(store.version(), MIGRATIONS.len());
    {
        let conn = store.conn.lock().unwrap();
        assert_eq!(has_table(&conn), 1);
        let nullable: i64 = conn
            .query_row(
                "SELECT \"notnull\" FROM pragma_table_info('attachments') \
                 WHERE name = 'message_id'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(nullable, 0);
    }
    let conv = ConversationId::parse(&format!("c_{:026}", 1)).unwrap();
    let a = attachment(1, &conv, 10);
    store.add_attachment(a.clone(), png(4, 4)).await.unwrap();
    assert_eq!(store.attachment(&a.info.id).await.unwrap(), Some(a));
}
