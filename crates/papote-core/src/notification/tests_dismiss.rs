//! [`Notifications::dismiss`]: entries removed for good, and every window told.

use super::fake::MemoryNotificationStore;
use super::*;
use crate::card::{Card, CardBody, CardStatus, PluginCard};
use crate::fakes::{CountingIds, FakeClock, RecordingSink, block_on};
use crate::ids::{CardId, ConversationId, RunId};
use crate::time::Timestamp;
use std::sync::Arc;

fn bell() -> (
    Arc<MemoryNotificationStore>,
    Arc<RecordingSink>,
    Notifications,
) {
    let store = Arc::new(MemoryNotificationStore::default());
    let sink = Arc::new(RecordingSink::default());
    let bell = Notifications::new(
        store.clone(),
        sink.clone(),
        Arc::new(FakeClock::default()),
        Arc::new(CountingIds::default()),
    );
    (store, sink, bell)
}

fn conversation(n: u32) -> ConversationId {
    ConversationId::parse(&format!("c_{n:026}")).unwrap()
}

fn in_conversation(n: u32, kind: NotificationKind) -> NewNotification {
    NewNotification {
        conversation: Some(conversation(n)),
        ..NewNotification::new(kind, "t")
    }
}

#[test]
fn dismissing_ids_removes_them_and_tells_every_window() {
    let (store, sink, bell) = bell();
    let one = block_on(bell.raise(in_conversation(1, NotificationKind::TurnFinished))).unwrap();
    let two = block_on(bell.raise(in_conversation(1, NotificationKind::NeedsYou))).unwrap();
    let three = block_on(bell.raise(in_conversation(2, NotificationKind::NeedsYou))).unwrap();
    let unknown = NotificationId::parse(&format!("n_{:026}", 99)).unwrap();
    let scope = DismissScope::Ids(vec![two.id.clone(), unknown, one.id.clone()]);
    let gone = block_on(bell.dismiss(&scope)).unwrap();
    assert_eq!(gone.ids, vec![one.id, two.id]);
    assert_eq!((gone.unread, gone.needs_you), (1, 1));
    assert_eq!(sink.dismissals(), vec![gone]);
    assert_eq!(store.all(), vec![three]);
}

#[test]
fn dismissing_a_conversation_takes_its_read_entries_too_and_no_other() {
    let (store, sink, bell) = bell();
    let read = block_on(bell.raise(in_conversation(1, NotificationKind::TurnFinished))).unwrap();
    let unread = block_on(bell.raise(in_conversation(1, NotificationKind::Notify))).unwrap();
    let other = block_on(bell.raise(in_conversation(2, NotificationKind::Notify))).unwrap();
    let loose = block_on(bell.raise(NewNotification::new(NotificationKind::Notice, "n"))).unwrap();
    block_on(bell.mark_read(std::slice::from_ref(&read.id))).unwrap();
    let gone = block_on(bell.dismiss(&DismissScope::Conversation(conversation(1)))).unwrap();
    assert_eq!(gone.ids, vec![read.id, unread.id]);
    assert_eq!((gone.unread, gone.needs_you), (2, 0));
    assert_eq!(sink.dismissals().len(), 1);
    assert_eq!(store.all(), vec![other, loose]);
}

#[test]
fn nothing_is_sent_when_nothing_was_removed() {
    let (_, sink, bell) = bell();
    block_on(bell.raise(in_conversation(1, NotificationKind::Notify))).unwrap();
    let gone = block_on(bell.dismiss(&DismissScope::Conversation(conversation(2)))).unwrap();
    assert!(gone.ids.is_empty());
    assert_eq!(gone.unread, 1);
    assert!(
        block_on(bell.dismiss(&DismissScope::Ids(vec![])))
            .unwrap()
            .ids
            .is_empty()
    );
    assert!(sink.dismissals().is_empty());
}

#[test]
fn nothing_is_sent_when_the_removal_fails() {
    let (store, sink, bell) = bell();
    block_on(bell.raise(in_conversation(1, NotificationKind::Notify))).unwrap();
    store.fail_writes(true);
    assert!(block_on(bell.dismiss(&DismissScope::Conversation(conversation(1)))).is_err());
    assert!(sink.dismissals().is_empty());
    assert_eq!(store.all().len(), 1);
}

#[test]
fn a_card_settling_after_its_entry_was_dismissed_changes_nothing() {
    let (store, sink, bell) = bell();
    let mut card = Card {
        id: CardId::parse(&format!("k_{:026}", 1)).unwrap(),
        conversation_id: conversation(1),
        owner: "papote".into(),
        tool_call_id: None,
        turn_id: RunId::parse(&format!("r_{:026}", 1)).unwrap(),
        created_at: Timestamp(1),
        settled_at: Some(Timestamp(2)),
        body: CardBody::Plugin(PluginCard {
            kind: "x".into(),
            data: serde_json::json!({}),
        }),
        fallback: "Which?".into(),
        status: Some(CardStatus::Pending),
        outcome: None,
    };
    let entry = NewNotification {
        card: Some(card.id.clone()),
        ..in_conversation(1, NotificationKind::NeedsYou)
    };
    let entry = block_on(bell.raise(entry)).unwrap();
    block_on(bell.dismiss(&DismissScope::Ids(vec![entry.id]))).unwrap();
    card.status = Some(CardStatus::Answered);
    assert_eq!(block_on(bell.settle(&card)).unwrap(), None);
    assert!(sink.settles().is_empty());
    assert!(store.all().is_empty());
}

#[test]
fn the_dismissed_params_serialize_as_the_shell_reads_them() {
    let told = NotificationsDismissed {
        ids: vec![NotificationId::parse(&format!("n_{:026}", 1)).unwrap()],
        unread: 2,
        needs_you: 1,
    };
    assert_eq!(
        serde_json::to_value(&told).unwrap(),
        serde_json::json!({ "ids": [format!("n_{:026}", 1)], "unread": 2, "needsYou": 1 })
    );
}
