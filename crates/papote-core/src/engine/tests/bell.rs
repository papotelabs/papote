//! What turns and `papote.notify` raise in the person's bell: `notify`, `needs-you`,
//! `turn-finished`, and nothing on a stop by the person or on startup recovery; and how a
//! `needs-you` entry settles when its card is answered or expires.

use super::{ask_input, world};
use crate::card::{CardAnswer, CardStatus, QuestionAnswer};
use crate::fakes::block_on;
use crate::notification::NotificationKind;
use crate::notify::NotifyAction;
use serde_json::json;

#[test]
fn a_completed_turn_raises_turn_finished_with_the_answers_start() {
    let w = world();
    w.provider.push_text("All done:\nthe build is green.");
    w.send("Fix the build.");
    let bell = w.sink.notifications();
    assert_eq!(bell.len(), 1);
    let n = &bell[0];
    assert_eq!(n.kind, NotificationKind::TurnFinished);
    assert_eq!(n.workspace.as_ref(), Some(&w.slug));
    assert_eq!(n.conversation.as_ref(), Some(&w.conv));
    // The first message titles the conversation.
    assert_eq!(n.title, "Fix the build");
    assert_eq!(n.body.as_deref(), Some("All done: the build is green."));
    assert_eq!(n.card, None);
    assert!(!n.read);
}

#[test]
fn turn_finished_quotes_one_plain_sentence_of_the_last_answer() {
    let w = world();
    w.provider.push_text(
        "## Result\n\n**Fixed** the `title` in [the desk](crates/desk.rs). The tests pass.\n\n\
         ```json\n{ \"passed\": 12 }\n```",
    );
    w.send("Fix the title.");
    let bell = w.sink.notifications();
    assert_eq!(
        bell[0].body.as_deref(),
        Some("Fixed the title in the desk.")
    );
}

#[test]
fn turn_finished_has_no_body_when_the_last_answer_holds_no_prose() {
    let w = world();
    w.provider
        .push_text("```json\n{ \"id\": \"c_01MAT3PNG6A12FK3JYM62Z4VYN\" }\n```");
    w.send("Show the record.");
    let bell = w.sink.notifications();
    assert_eq!(bell.len(), 1);
    assert_eq!(bell[0].kind, NotificationKind::TurnFinished);
    assert_eq!(bell[0].body, None);
}

#[test]
fn a_question_raises_needs_you_with_its_card() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.send("Pick a database.");
    let card = w.pending_card();
    let bell = w.sink.notifications();
    assert_eq!(bell.len(), 1);
    assert_eq!(bell[0].kind, NotificationKind::NeedsYou);
    assert_eq!(bell[0].card.as_ref(), Some(&card.id));
    assert_eq!(bell[0].body.as_deref(), Some(card.fallback.as_str()));
}

#[test]
fn a_stop_by_the_person_raises_nothing_more() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.send("Pick a database.");
    block_on(w.engine.stop(&w.conv)).unwrap();
    let kinds: Vec<_> = w.sink.notifications().iter().map(|n| n.kind).collect();
    assert_eq!(kinds, [NotificationKind::NeedsYou]);
}

#[test]
fn a_turn_that_closes_the_conversation_raises_nothing() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__close", json!({}));
    w.provider.push_text("Closing.");
    w.send("We are done.");
    assert!(w.sink.notifications().is_empty());
}

#[test]
fn notify_raises_its_title_body_and_button_then_the_turn_finishes() {
    let w = world();
    w.provider.push_tool_call(
        "toolu_1",
        "papote__notify",
        json!({ "title": "Tests passed", "body": "All 12.",
            "action": { "label": "Open", "link": "/w/dev" } }),
    );
    w.provider.push_text("Told you.");
    w.send("Run the tests.");
    let card = w.cards().into_iter().next().unwrap();
    let bell = w.sink.notifications();
    let kinds: Vec<_> = bell.iter().map(|n| n.kind).collect();
    assert_eq!(
        kinds,
        [NotificationKind::Notify, NotificationKind::TurnFinished]
    );
    let n = &bell[0];
    assert_eq!(n.title, "Tests passed");
    assert_eq!(n.body.as_deref(), Some("All 12."));
    assert_eq!(n.card.as_ref(), Some(&card.id));
    assert_eq!(
        n.action,
        Some(NotifyAction::Link {
            label: "Open".into(),
            link: "/w/dev".into()
        })
    );
}

#[test]
fn a_turn_cut_by_a_restart_raises_nothing_on_recovery() {
    let w = world();
    block_on(w.engine.send(&w.conv, "Work.")).unwrap();
    let restarted = w.restarted();
    assert_eq!(block_on(restarted.recover()).unwrap(), 1);
    // The interrupted card is made, but the bell stays quiet.
    w.pending_card();
    assert!(w.sink.notifications().is_empty());
}

fn sqlite_answer() -> CardAnswer {
    CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: Some("with WAL".into()),
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    }
}

#[test]
fn answering_the_card_settles_its_needs_you_entry() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.send("Pick a database.");
    let card = w.pending_card();
    let entry = w.sink.notifications()[0].id.clone();
    w.provider.push_text("SQLite it is.");
    let run = block_on(w.engine.answer_card(&card.id, &sqlite_answer())).unwrap();
    assert!(run.is_some());
    let settles = w.sink.settles();
    assert_eq!(settles.len(), 1);
    assert_eq!(settles[0].ids, vec![entry]);
    assert_eq!(settles[0].settled.status, CardStatus::Answered);
    assert_eq!(
        settles[0].settled.summary.as_deref(),
        Some("SQLite, with WAL")
    );
    assert_eq!(settles[0].needs_you, 0);
}

#[test]
fn a_stop_settles_the_waiting_entry_as_expired() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.send("Pick a database.");
    block_on(w.engine.stop(&w.conv)).unwrap();
    let settles = w.sink.settles();
    assert_eq!(settles.len(), 1);
    assert_eq!(settles[0].settled.status, CardStatus::Expired);
    assert_eq!(settles[0].settled.summary, None);
}

#[test]
fn a_notify_card_pressed_settles_nothing() {
    let w = world();
    w.provider.push_tool_call(
        "toolu_1",
        "papote__notify",
        json!({ "title": "Done", "action": { "label": "Open", "link": "/w/dev" } }),
    );
    w.provider.push_text("Told you.");
    w.send("Run the tests.");
    let card = w.cards().into_iter().next().unwrap();
    block_on(w.engine.answer_card(&card.id, &CardAnswer::Notification {})).unwrap();
    assert!(w.sink.settles().is_empty());
}
