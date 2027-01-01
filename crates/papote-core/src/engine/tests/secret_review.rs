//! Secret conversations, more: a command is refused before its validation (so a refused
//! program is no Activity entry), and a compaction asks no title model.

use super::command::{cmd_world, row};
use super::confirm_notify::result_of;
use super::{World, world};
use crate::choice::ApprovalMode;
use crate::fakes::block_on;
use crate::permission_items::State;
use crate::store::{ChangeSet, Store};
use serde_json::json;

/// Marks the world's conversation secret, as its header would say.
fn make_secret(w: &World) {
    let mut conv = block_on(w.store.conversation(&w.conv)).unwrap().unwrap();
    conv.secret = true;
    block_on(w.store.commit(ChangeSet {
        conversations: vec![conv],
        ..Default::default()
    }))
    .unwrap();
}

#[test]
fn a_command_in_a_secret_conversation_is_refused_before_the_level_answers() {
    let c = cmd_world();
    c.on_path(&["docker"]);
    c.first_rule(
        &ApprovalMode::ImportantOnly,
        row("program:docker", State::Deny),
    );
    make_secret(&c.w);
    c.call("t1", json!({ "argv": ["docker", "ps"] }));
    c.w.provider.push_text("Refused.");
    c.w.send("List containers.");

    let (text, is_error) = result_of(&c.w, "t1");
    assert!(is_error);
    assert!(text.contains("secret conversation"), "{text}");
    assert!(
        !text.contains("approval level"),
        "the level was never asked: {text}"
    );
    assert!(c.fake.requests().is_empty(), "nothing ran");
    assert!(
        c.fake.activities().is_empty(),
        "the refused program is no Activity entry"
    );
}

#[test]
fn a_compaction_of_a_secret_conversation_asks_no_title_model() {
    let w = world();
    w.provider.push_text("One.");
    w.send("First question");
    w.provider.push_text("Two.");
    w.send("Second question");
    make_secret(&w);
    let title = w.conversation().title;
    let asked = w.provider.requests().len();
    w.provider.push_text("## Goals\nA summary.");
    w.provider.push_text("A new title");

    let conv = block_on(w.engine.compact(&w.conv, None)).unwrap();

    assert_eq!(conv.compactions.len(), 1);
    assert_eq!(conv.title, title, "no title model wrote a new one");
    assert_eq!(
        w.provider.requests().len(),
        asked + 1,
        "the summary's call only"
    );
}
