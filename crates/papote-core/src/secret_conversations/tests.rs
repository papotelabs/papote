//! The store of secret conversations: they live in memory beside the persisted ones, and the
//! persisted store never sees them.

use super::SecretConversations;
use crate::conversation::{Conversation, Turn, TurnStatus};
use crate::fakes::{CountingIds, MemoryStore, block_on};
use crate::ids::{ConversationId, MessageId, RunId};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::store::{ChangeSet, Store};
use crate::time::Timestamp;
use serde_json::json;
use std::sync::Arc;

struct Rig {
    inner: Arc<MemoryStore>,
    store: SecretConversations,
    ids: CountingIds,
}

fn rig() -> Rig {
    let inner = Arc::new(MemoryStore::default());
    Rig {
        store: SecretConversations::new(inner.clone()),
        inner,
        ids: CountingIds::default(),
    }
}

impl Rig {
    fn conversation(&self, secret: bool, created: i64) -> Conversation {
        let mut conv: Conversation = serde_json::from_value(json!({
            "id": ConversationId::generate(&self.ids),
            "workspace": null,
            "title": "A title",
            "state": "your-turn",
            "provider": "fake",
            "model": "fake-model",
            "costMicros": 0,
            "createdAt": created,
            "updatedAt": created,
        }))
        .expect("a header");
        conv.secret = secret;
        conv
    }

    fn turn(&self, conv: &Conversation) -> Turn {
        Turn {
            id: RunId::generate(&self.ids),
            conversation_id: conv.id.clone(),
            status: TurnStatus::Running,
            steps: 0,
            step_allowance: 0,
            cost_micros: 0,
            cost_allowance_micros: 0,
            plan_micros: None,
            plan_mark: None,
            interrupted: false,
            started_at: Timestamp(1),
            ended_at: None,
            parent: None,
            handed_from: Vec::new(),
            unattended: false,
            pool: None,
        }
    }

    fn message(&self, conv: &Conversation, turn: &Turn, text: &str) -> Message {
        Message::new(
            MessageId::generate(&self.ids),
            conv.id.clone(),
            turn.id.clone(),
            Role::User,
            MessageStatus::Complete,
            Timestamp(2),
            vec![Block::Text { text: text.into() }],
        )
    }

    /// A secret conversation with a turn and a message, saved through the wrapper.
    fn saved_secret(&self, created: i64) -> (Conversation, Turn, Message) {
        let conv = self.conversation(true, created);
        let turn = self.turn(&conv);
        let message = self.message(&conv, &turn, "the message");
        block_on(self.store.commit(ChangeSet {
            conversations: vec![conv.clone()],
            turns: vec![turn.clone()],
            messages: vec![message.clone()],
            ..Default::default()
        }))
        .expect("saved");
        (conv, turn, message)
    }
}

#[test]
fn a_secret_conversation_is_kept_in_memory_and_never_given_to_the_store_behind() {
    let rig = rig();
    let (conv, turn, message) = rig.saved_secret(10);

    // Nothing was written behind: no transaction, no header, no message, no turn.
    assert_eq!(rig.inner.commits(), 0);
    assert_eq!(block_on(rig.inner.conversation(&conv.id)).unwrap(), None);
    assert!(block_on(rig.inner.all_conversations()).unwrap().is_empty());
    assert!(block_on(rig.inner.messages(&conv.id)).unwrap().is_empty());
    assert!(block_on(rig.inner.turns(&conv.id)).unwrap().is_empty());

    // Every read finds it through the wrapper.
    let read = block_on(rig.store.conversation(&conv.id)).unwrap().unwrap();
    assert!(read.secret);
    assert_eq!(read.message_count, 1, "counted as the stores on disk do");
    assert_eq!(block_on(rig.store.messages(&conv.id)).unwrap(), [message]);
    assert_eq!(
        block_on(rig.store.turns(&conv.id)).unwrap(),
        std::slice::from_ref(&turn)
    );
    assert_eq!(block_on(rig.store.turn(&turn.id)).unwrap(), Some(turn));
    assert!(rig.store.is_secret(&conv.id));
    assert!(!rig.inner.is_secret(&conv.id));
}

#[test]
fn lists_hold_both_sides_oldest_first() {
    let rig = rig();
    let plain = rig.conversation(false, 20);
    block_on(rig.store.commit(ChangeSet {
        conversations: vec![plain.clone()],
        ..Default::default()
    }))
    .unwrap();
    let (secret, _, _) = rig.saved_secret(10);

    let listed = block_on(rig.store.all_conversations()).unwrap();
    let ids: Vec<_> = listed.iter().map(|c| c.id.clone()).collect();
    assert_eq!(ids, [secret.id.clone(), plain.id.clone()]);
    // The plain one went to the store behind; the secret one never did.
    let behind = block_on(rig.inner.all_conversations()).unwrap();
    assert_eq!(behind.len(), 1);
    assert_eq!(behind[0].id, plain.id);
    assert!(!rig.store.is_secret(&plain.id));
}

#[test]
fn a_later_save_of_a_secret_header_stays_in_memory_whatever_its_flag() {
    let rig = rig();
    let (mut conv, turn, _) = rig.saved_secret(10);
    conv.secret = false;
    conv.title = "Renamed".into();
    let message = rig.message(&conv, &turn, "another");
    block_on(rig.store.commit(ChangeSet {
        conversations: vec![conv.clone()],
        messages: vec![message],
        ..Default::default()
    }))
    .unwrap();

    assert_eq!(rig.inner.commits(), 0);
    let read = block_on(rig.store.conversation(&conv.id)).unwrap().unwrap();
    assert!(read.secret);
    assert_eq!(read.title, "Renamed");
    assert_eq!(read.message_count, 2);
}

#[test]
fn deleting_a_secret_conversation_drops_it_at_once() {
    let rig = rig();
    let (conv, turn, _) = rig.saved_secret(10);

    block_on(rig.store.mark_deleted(&conv.id, Timestamp(5))).unwrap();

    assert_eq!(rig.store.held(), 0);
    assert_eq!(block_on(rig.store.conversation(&conv.id)).unwrap(), None);
    assert!(block_on(rig.store.messages(&conv.id)).unwrap().is_empty());
    assert_eq!(block_on(rig.store.turn(&turn.id)).unwrap(), None);
    assert!(
        block_on(rig.store.deleted_conversations())
            .unwrap()
            .is_empty()
    );
    assert_eq!(block_on(rig.store.unmark_deleted(&conv.id)).unwrap(), None);
}

#[test]
fn the_turns_in_a_status_come_from_both_sides() {
    let rig = rig();
    let (_, turn, _) = rig.saved_secret(10);
    let found = block_on(rig.store.turns_with_status(TurnStatus::Running)).unwrap();
    assert_eq!(found, [turn]);
}

#[test]
fn the_turns_in_a_status_are_listed_oldest_first_across_both_sides() {
    let rig = rig();
    let (_, older, _) = rig.saved_secret(10);
    let plain = rig.conversation(false, 20);
    let newer = rig.turn(&plain);
    block_on(rig.store.commit(ChangeSet {
        conversations: vec![plain],
        turns: vec![newer.clone()],
        ..Default::default()
    }))
    .unwrap();
    let found = block_on(rig.store.turns_with_status(TurnStatus::Running)).unwrap();
    assert_eq!(found, [older, newer]);
}

#[test]
fn a_late_write_for_a_wiped_secret_conversation_goes_nowhere() {
    let rig = rig();
    let (conv, turn, _) = rig.saved_secret(10);
    block_on(rig.store.mark_deleted(&conv.id, Timestamp(5))).unwrap();

    // A write that overlapped the wipe: dropped, never routed to the store behind.
    let late = rig.message(&conv, &turn, "too late");
    block_on(rig.store.commit(ChangeSet {
        messages: vec![late],
        turns: vec![turn],
        conversations: vec![conv.clone()],
        ..Default::default()
    }))
    .unwrap();

    assert_eq!(rig.inner.commits(), 0);
    assert_eq!(rig.store.held(), 0, "not brought back either");
    assert!(block_on(rig.inner.messages(&conv.id)).unwrap().is_empty());
    assert!(block_on(rig.inner.turns(&conv.id)).unwrap().is_empty());
    assert_eq!(block_on(rig.inner.conversation(&conv.id)).unwrap(), None);
}

#[test]
fn a_secret_conversation_keeps_no_instruction_text() {
    let rig = rig();
    let (conv, _, _) = rig.saved_secret(10);
    use crate::prompt_texts::PromptTextStore;
    assert_eq!(
        block_on(rig.store.prompt_text(&conv.id, "any-fingerprint")).unwrap(),
        None
    );
}

#[test]
fn a_secret_conversation_takes_no_attachment() {
    use crate::attachment::AttachmentTie;
    use crate::ids::AttachmentId;
    let rig = rig();
    let (conv, turn, _) = rig.saved_secret(10);
    let message = rig.message(&conv, &turn, "with a picture");
    let tie = AttachmentTie {
        attachment: AttachmentId::generate(&rig.ids),
        conversation: conv.id.clone(),
        message: message.id.clone(),
    };
    let refused = block_on(rig.store.commit(ChangeSet {
        messages: vec![message],
        attachments: vec![tie],
        ..Default::default()
    }));
    assert!(refused.is_err());
    assert_eq!(rig.inner.commits(), 0);
    assert_eq!(block_on(rig.store.messages(&conv.id)).unwrap().len(), 1);
}
