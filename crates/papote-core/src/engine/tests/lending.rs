//! What a plugin's runner is lent, and when ([`crate::engine`]'s `lending`): only while a call
//! of the turn (or never-ask conversation) that lent it runs, never another conversation's
//! call, and taken back when a Stop drops the call.

use super::refused::{answer, failed, fetched, never_asks, refusal_cards, refused, refusing_world};
use super::{World, ask_input, both};
use crate::card::{CardAnswer, QuestionAnswer};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::plugin::activity::ActivityInterface;
use crate::plugin::refused::PermissionChoice;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// `docker` is on the machine, and a first never-ask turn lent it to the conversation.
fn docker_lent() -> World {
    let w = refusing_world();
    w.plugins.set_programs(BTreeMap::from([(
        "docker".to_owned(),
        PathBuf::from("/usr/bin/docker"),
    )]));
    never_asks(&w);
    w.plugins
        .report_next(vec![refused(&w, ActivityInterface::Process, "docker")]);
    w.plugins.push(Ok(failed()));
    w.plugins.push(Ok(fetched()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider.push_text("Fetched.");
    w.send("Fetch it.");
    w
}

fn send_in(w: &World, conv: &ConversationId, text: &str) {
    let run = block_on(w.engine.send(conv, text)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
}

#[test]
fn a_stop_during_a_never_ask_call_takes_the_conversations_lend_back() {
    let w = docker_lent();
    w.plugins.hang_next();
    w.provider
        .push_tool_call("toolu_2", "demo__fetch", json!({}));
    let run = block_on(w.engine.send(&w.conv, "Again.")).unwrap();
    let (driven, stopped) = both(w.engine.drive(&run), w.engine.stop(&w.conv));
    driven.unwrap();
    assert_eq!(stopped.unwrap(), Some(run.clone()));
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    let during = w.plugins.lent_at_calls().pop().unwrap();
    assert!(during.programs.contains_key("docker"), "lent while it ran");
    let (_, _, after) = w.plugins.lent().pop().unwrap();
    assert!(after.is_empty(), "the runner keeps nothing: {after:?}");
}

#[test]
fn allow_once_reaches_only_the_calls_of_the_cards_turn() {
    let w = refusing_world();
    w.plugins.report_next(vec![refused(
        &w,
        ActivityInterface::Http,
        "https://h.org:443/",
    )]);
    w.plugins.push(Ok(failed()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider
        .push_tool_call("toolu_2", "papote__ask", ask_input());
    w.send("Fetch it.");
    let card = refusal_cards(&w).remove(0);
    assert_eq!(answer(&w, &card, PermissionChoice::AllowOnce), Ok(None));
    let question = w.pending_card();

    // Another conversation of the workspace calls the same plugin while that turn waits.
    let other = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap()
    .id;
    w.plugins.push(Ok(fetched()));
    w.provider
        .push_tool_call("toolu_9", "demo__fetch", json!({}));
    w.provider.push_text("Fetched.");
    send_in(&w, &other, "Fetch too.");
    let theirs = w.plugins.lent_at_calls().pop().unwrap();
    assert!(theirs.is_empty(), "not lent to another turn: {theirs:?}");

    // The card's turn goes on and retries: its call is lent the host.
    let reply = CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    let resumed = block_on(w.engine.answer_card(&question.id, &reply))
        .unwrap()
        .unwrap();
    w.plugins.push(Ok(fetched()));
    w.provider
        .push_tool_call("toolu_3", "demo__fetch", json!({}));
    w.provider.push_text("Done.");
    block_on(w.engine.drive(&resumed)).unwrap();
    let ours = w.plugins.lent_at_calls().pop().unwrap();
    assert_eq!(ours.network, ["https://h.org"]);
    let (_, _, after) = w.plugins.lent().pop().unwrap();
    assert!(after.is_empty(), "{after:?}");
}

#[test]
fn a_change_of_approval_mode_drops_what_never_ask_lent() {
    let w = docker_lent();
    let asks = ChoicePatch {
        approval_mode: Some(ApprovalMode::ImportantOnly),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &asks)).unwrap();
    never_asks(&w);
    w.plugins.push(Ok(fetched()));
    w.provider
        .push_tool_call("toolu_2", "demo__fetch", json!({}));
    w.provider.push_text("Again.");
    w.send("Again.");
    let lent = w.plugins.lent_at_calls().pop().unwrap();
    assert!(lent.is_empty(), "looked for again, not kept: {lent:?}");
}
