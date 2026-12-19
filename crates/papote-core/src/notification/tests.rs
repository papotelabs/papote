use super::fake::MemoryNotificationStore;
use super::*;
use crate::card::{
    Card, CardBody, CardOutcome, CardStatus, PluginCard, QuestionAnswer, QuestionOutcome,
};
use crate::confirm::{ConfirmDecision, ConfirmationOutcome};
use crate::fakes::{CountingIds, FakeClock, RecordingSink, block_on};
use crate::ids::{CardId, ConversationId, RunId};
use crate::time::Timestamp;
use std::sync::Arc;

struct Bell {
    store: Arc<MemoryNotificationStore>,
    sink: Arc<RecordingSink>,
    clock: Arc<FakeClock>,
    bell: Notifications,
}

fn bell() -> Bell {
    let store = Arc::new(MemoryNotificationStore::default());
    let sink = Arc::new(RecordingSink::default());
    let clock = Arc::new(FakeClock::default());
    let bell = Notifications::new(
        store.clone(),
        sink.clone(),
        clock.clone(),
        Arc::new(CountingIds::default()),
    );
    Bell {
        store,
        sink,
        clock,
        bell,
    }
}

fn in_workspace(slug: &str, title: &str) -> NewNotification {
    NewNotification {
        workspace: Some(WorkspaceSlug::parse(slug).unwrap()),
        ..NewNotification::new(NotificationKind::TurnFinished, title)
    }
}

#[test]
fn a_raised_notification_is_saved_unread_then_sent() {
    let b = bell();
    let n = block_on(b.bell.raise(in_workspace("dev", "Fix the build"))).unwrap();
    assert!(n.id.as_str().starts_with("n_"));
    assert!(!n.read);
    assert_eq!(b.store.all(), vec![n.clone()]);
    assert_eq!(b.sink.notifications(), vec![n]);
}

#[test]
fn nothing_is_sent_when_the_save_fails() {
    let b = bell();
    b.store.fail_writes(true);
    assert!(block_on(b.bell.raise(in_workspace("dev", "x"))).is_err());
    assert!(b.sink.notifications().is_empty());
}

#[test]
fn it_serializes_as_the_shell_reads_it() {
    let b = bell();
    let n = block_on(
        b.bell
            .raise(NewNotification::new(NotificationKind::NeedsYou, "Hi")),
    )
    .unwrap();
    let v = serde_json::to_value(&n).unwrap();
    assert_eq!(
        v,
        serde_json::json!({ "id": n.id.as_str(), "kind": "needs-you", "title": "Hi",
            "at": n.at.0, "read": false })
    );
}

#[test]
fn lists_newest_first_in_pages_with_the_unread_count() {
    let b = bell();
    let ids: Vec<_> = (0..5)
        .map(|i| {
            block_on(b.bell.raise(in_workspace("dev", &format!("n{i}"))))
                .unwrap()
                .id
        })
        .collect();
    let first = block_on(b.bell.list(None, Some(2))).unwrap();
    let titles: Vec<_> = first
        .notifications
        .iter()
        .map(|n| n.title.as_str())
        .collect();
    assert_eq!(titles, ["n4", "n3"]);
    assert!(first.more);
    assert_eq!(first.unread, 5);
    let last = block_on(b.bell.list(Some(&ids[1]), Some(2))).unwrap();
    assert_eq!(last.notifications.len(), 1);
    assert_eq!(last.notifications[0].id, ids[0]);
    assert!(!last.more);
    // The limit is held to 1..=LIST_MAX.
    assert_eq!(
        block_on(b.bell.list(None, Some(0)))
            .unwrap()
            .notifications
            .len(),
        1
    );
}

#[test]
fn marking_read_tells_every_window_what_changed() {
    let b = bell();
    let one = block_on(b.bell.raise(in_workspace("dev", "a"))).unwrap();
    let two = block_on(b.bell.raise(in_workspace("dev", "b"))).unwrap();
    let read = block_on(b.bell.mark_read(std::slice::from_ref(&one.id))).unwrap();
    assert_eq!(read.ids, vec![one.id.clone()]);
    assert_eq!(read.unread, 1);
    assert_eq!(b.sink.reads(), vec![read]);
    // Again: nothing changes, nothing is sent.
    let again = block_on(b.bell.mark_read(&[one.id])).unwrap();
    assert!(again.ids.is_empty());
    assert_eq!(b.sink.reads().len(), 1);
    assert!(!b.store.all().iter().any(|n| n.id == two.id && n.read));
}

#[test]
fn mark_all_read_takes_one_workspace_or_all() {
    let b = bell();
    let dev = block_on(b.bell.raise(in_workspace("dev", "a"))).unwrap();
    block_on(b.bell.raise(in_workspace("other", "b"))).unwrap();
    block_on(
        b.bell
            .raise(NewNotification::new(NotificationKind::Notify, "c")),
    )
    .unwrap();
    let scope = ReadScope {
        workspace: Some(WorkspaceSlug::parse("dev").unwrap()),
        ..ReadScope::default()
    };
    let read = block_on(b.bell.mark_all_read(&scope)).unwrap();
    assert_eq!((read.ids, read.unread), (vec![dev.id], 2));
    let all = block_on(b.bell.mark_all_read(&ReadScope::default())).unwrap();
    assert_eq!((all.ids.len(), all.unread), (2, 0));
}

fn in_conversation(n: u32, title: &str) -> NewNotification {
    NewNotification {
        conversation: Some(ConversationId::parse(&format!("c_{n:026}")).unwrap()),
        ..in_workspace("dev", title)
    }
}

#[test]
fn mark_all_read_of_a_conversation_takes_only_its_unread_entries() {
    let b = bell();
    let mine: Vec<_> = (0..3)
        .map(|i| block_on(b.bell.raise(in_conversation(1, &format!("mine {i}")))).unwrap())
        .collect();
    let other = block_on(b.bell.raise(in_conversation(2, "other"))).unwrap();
    block_on(b.bell.raise(in_workspace("dev", "no conversation"))).unwrap();
    block_on(b.bell.mark_read(&[mine[1].id.clone()])).unwrap();
    let scope = ReadScope {
        conversation: mine[0].conversation.clone(),
        ..ReadScope::default()
    };
    let read = block_on(b.bell.mark_all_read(&scope)).unwrap();
    assert_eq!(read.ids, vec![mine[0].id.clone(), mine[2].id.clone()]);
    assert_eq!((read.unread, read.needs_you), (2, 0));
    assert_eq!(b.sink.reads().last(), Some(&read));
    assert!(!b.store.all().iter().any(|n| n.id == other.id && n.read));
    // Again: nothing left to read, nothing sent.
    let sent = b.sink.reads().len();
    assert!(
        block_on(b.bell.mark_all_read(&scope))
            .unwrap()
            .ids
            .is_empty()
    );
    assert_eq!(b.sink.reads().len(), sent);
}

#[test]
fn a_scope_with_a_workspace_and_a_conversation_takes_entries_matching_both() {
    let b = bell();
    let here = block_on(b.bell.raise(in_conversation(1, "here"))).unwrap();
    let elsewhere = NewNotification {
        workspace: Some(WorkspaceSlug::parse("other").unwrap()),
        ..in_conversation(1, "moved")
    };
    block_on(b.bell.raise(elsewhere)).unwrap();
    let scope = ReadScope {
        workspace: Some(WorkspaceSlug::parse("dev").unwrap()),
        conversation: here.conversation.clone(),
    };
    let read = block_on(b.bell.mark_all_read(&scope)).unwrap();
    assert_eq!((read.ids, read.unread), (vec![here.id], 1));
}

#[test]
fn the_oldest_go_past_the_cap_or_the_age() {
    let b = bell();
    let old = block_on(b.bell.raise(in_workspace("dev", "old"))).unwrap();
    b.clock
        .advance(i64::from(KEEP_DAYS) * 24 * 60 * 60 * 1_000 + 1);
    block_on(b.bell.raise(in_workspace("dev", "new"))).unwrap();
    assert!(!b.store.all().iter().any(|n| n.id == old.id));
    for i in 0..KEEP_MAX {
        block_on(b.bell.raise(in_workspace("dev", &format!("n{i}")))).unwrap();
    }
    let kept = b.store.all();
    assert_eq!(kept.len(), KEEP_MAX as usize);
    assert_eq!(kept[0].title, "n0");
}

#[test]
fn clip_keeps_one_line_and_cuts_with_an_ellipsis() {
    assert_eq!(clip("  a\n b  ", 10, true).as_deref(), Some("a b"));
    assert_eq!(clip("abcdef", 4, true).as_deref(), Some("abc…"));
    assert_eq!(clip("a\nb", 10, false).as_deref(), Some("a\nb"));
    assert_eq!(clip("  \n", 10, true), None);
}

fn waiting_card(n: u32) -> Card {
    Card {
        id: CardId::parse(&format!("k_{n:026}")).unwrap(),
        conversation_id: ConversationId::parse(&format!("c_{n:026}")).unwrap(),
        owner: "papote".into(),
        tool_call_id: None,
        turn_id: RunId::parse(&format!("r_{n:026}")).unwrap(),
        created_at: Timestamp(1),
        settled_at: None,
        body: CardBody::Plugin(PluginCard {
            kind: "x".into(),
            data: serde_json::json!({}),
        }),
        fallback: "Which?".into(),
        status: Some(CardStatus::Pending),
        outcome: None,
    }
}

fn needs_you(card: &Card) -> NewNotification {
    NewNotification {
        card: Some(card.id.clone()),
        ..NewNotification::new(NotificationKind::NeedsYou, "Pick")
    }
}

fn declined(mut card: Card, reason: Option<&str>) -> Card {
    card.status = Some(CardStatus::Declined);
    card.settled_at = Some(Timestamp(7));
    card.outcome = Some(CardOutcome::Confirmation(ConfirmationOutcome::of(
        ConfirmDecision::Declined,
        reason.map(str::to_owned),
    )));
    card
}

#[test]
fn needs_you_counts_unread_entries_whose_card_still_waits() {
    let b = bell();
    let (one, two) = (waiting_card(1), waiting_card(2));
    let first = block_on(b.bell.raise(needs_you(&one))).unwrap();
    block_on(b.bell.raise(needs_you(&two))).unwrap();
    block_on(b.bell.raise(in_workspace("dev", "done"))).unwrap();
    let page = block_on(b.bell.list(None, None)).unwrap();
    assert_eq!((page.unread, page.needs_you), (3, 2));
    let read = block_on(b.bell.mark_read(&[first.id])).unwrap();
    assert_eq!((read.unread, read.needs_you), (2, 1));
    // Settling the other one's card drops it from `needsYou` though it stays unread.
    block_on(b.bell.settle(&declined(two, None))).unwrap();
    let page = block_on(b.bell.list(None, None)).unwrap();
    assert_eq!((page.unread, page.needs_you), (2, 0));
}

#[test]
fn a_settled_card_marks_its_entries_once_and_tells_every_window() {
    let b = bell();
    let card = waiting_card(1);
    let entry = block_on(b.bell.raise(needs_you(&card))).unwrap();
    // Still pending: nothing to settle.
    assert_eq!(block_on(b.bell.settle(&card)).unwrap(), None);
    let card = declined(card, Some("  not\nnow "));
    let told = block_on(b.bell.settle(&card)).unwrap().unwrap();
    assert_eq!(told.ids, vec![entry.id.clone()]);
    let settled = NotificationSettled {
        status: CardStatus::Declined,
        at: Timestamp(7),
        summary: Some("not now".into()),
    };
    assert_eq!(told.settled, settled);
    assert_eq!(told.needs_you, 0);
    assert_eq!(b.sink.settles(), vec![told]);
    assert_eq!(b.store.all()[0].settled, Some(settled));
    // Again: nothing changes, nothing is sent.
    assert_eq!(block_on(b.bell.settle(&card)).unwrap(), None);
    assert_eq!(b.sink.settles().len(), 1);
    let v = serde_json::to_value(&b.store.all()[0]).unwrap();
    assert_eq!(
        v["settled"],
        serde_json::json!({ "status": "declined", "at": 7, "summary": "not now" })
    );
}

#[test]
fn only_needs_you_entries_take_a_settled_card() {
    let b = bell();
    let card = waiting_card(1);
    let mut new = needs_you(&card);
    new.kind = NotificationKind::Notify;
    block_on(b.bell.raise(new)).unwrap();
    assert_eq!(
        block_on(b.bell.settle(&declined(card, None))).unwrap(),
        None
    );
    assert!(b.sink.settles().is_empty());
}

#[test]
fn a_question_settles_with_the_answers_and_skips_the_dismissed() {
    let mut card = waiting_card(1);
    card.status = Some(CardStatus::Answered);
    card.outcome = Some(CardOutcome::Question(QuestionOutcome {
        answers: vec![
            answer(0, &["SQLite", "WAL"], None, false),
            answer(1, &[], Some("later"), false),
            answer(2, &["x"], None, true),
        ],
    }));
    let settled = settled_of(&card, Timestamp(50)).unwrap();
    assert_eq!(settled.summary.as_deref(), Some("SQLite, WAL; later"));
    // No time on the card: now stands in, not its creation hours earlier.
    assert_eq!(settled.at, Timestamp(50));
    card.settled_at = Some(Timestamp(7));
    assert_eq!(settled_of(&card, Timestamp(50)).unwrap().at, Timestamp(7));
}

fn answer(index: u32, selected: &[&str], other: Option<&str>, dismissed: bool) -> QuestionAnswer {
    QuestionAnswer {
        index,
        selected: selected.iter().map(|s| (*s).to_owned()).collect(),
        other: other.map(str::to_owned),
        notes: None,
        dismissed,
        attachments: vec![],
    }
}
