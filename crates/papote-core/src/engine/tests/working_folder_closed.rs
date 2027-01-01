//! A conversation that ends is forgotten for the session ([`Engine::forget_folder`]): after a
//! reopen a `resolve` that fails raises the `working-folder-failed` card, never lets provider
//! work go on in a folder that may be gone. One test per way to end: `end_conversation` (the
//! folder kept), a turn that closes its conversation, `papote.close_conversation` on a started one.
//! The helpers are [`super::working_folder`]'s.

use super::World;
use super::call_start::{Starter, start_call, started, world_of};
use super::end::with_folder;
use super::working_folder::{add_plugins, card, failing, made, methods, with_filler};
use crate::approval_levels::MemoryLevels;
use crate::card::CardBody;
use crate::conversation::{ConversationState, SettingsPatch, TurnStatus};
use crate::fakes::block_on;
use crate::ids::RunId;
use serde_json::json;
use std::sync::Arc;

/// Reopens the conversation of `w`, makes `resolve` fail and sends a message: the pending card
/// is `working-folder-failed` (not gone), and the model was asked no more than `asked` times.
fn reopened_then_resolve_fails(w: &World, asked: usize) {
    block_on(w.engine.set_state(&w.conv, ConversationState::YourTurn)).unwrap();
    w.plugins.push_handler(failing("the plugin is busy"));
    w.plugins
        .answer_method("wt", "worktree.resolve", failing("the plugin is busy"));
    let run: RunId = w.send("Back.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let c = card(w);
    let CardBody::WorkingFolderFailed(data) = &c.body else {
        panic!("not working-folder-failed: {c:?}");
    };
    assert!(!data.gone);
    assert!(
        data.message.contains("the plugin is busy"),
        "{}",
        data.message
    );
    assert_eq!(w.provider.requests().len(), asked, "no model call");
}

#[test]
fn an_end_that_keeps_the_folder_forgets_it_so_a_reopen_checks_it_again() {
    let w = with_folder();
    w.plugins.answer_method(
        "wt",
        "worktree.end",
        Ok(json!({ "ok": true, "removed": false, "message": "Pushed" })),
    );
    // The folder was found in this session (the first turn made it).
    assert!(w.engine.folder_known(&w.conv));
    let (conv, done) = block_on(w.engine.end_conversation(&w.conv, "merge", None)).unwrap();
    assert!(!done.removed);
    assert_eq!(conv.state, ConversationState::Ended);
    assert!(!w.engine.folder_known(&w.conv), "forgotten");
    let saved = w.conversation().working_folder.expect("kept");
    assert_eq!(saved.path, ".papote/work/a");
    let asked = w.provider.requests().len();
    reopened_then_resolve_fails(&w, asked);
    assert_eq!(
        w.conversation().working_folder.map(|f| f.path),
        Some(".papote/work/a".into())
    );
}

#[test]
fn an_end_that_removed_the_folder_forgets_it_even_when_the_save_fails() {
    let w = with_folder();
    w.plugins.answer_method(
        "wt",
        "worktree.end",
        Ok(json!({ "ok": true, "removed": true, "message": "Removed" })),
    );
    w.store.fail_commits(true);
    assert!(block_on(w.engine.end_conversation(&w.conv, "discard", None)).is_err());
    w.store.fail_commits(false);
    // Still open with the old folder saved, but the folder is gone: a failing `resolve` stops
    // the next turn.
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
    assert!(!w.engine.folder_known(&w.conv), "forgotten");
    let asked = w.provider.requests().len();
    w.plugins
        .answer_method("wt", "worktree.resolve", failing("the plugin is busy"));
    let run: RunId = w.send("Again.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(matches!(card(&w).body, CardBody::WorkingFolderFailed(_)));
    assert_eq!(w.provider.requests().len(), asked, "no model call");
}

#[test]
fn a_turn_that_closes_its_conversation_forgets_the_folder() {
    let w = with_filler();
    w.plugins.push_handler(Ok(made(".papote/work/a")));
    w.provider.push_text("one");
    w.send("Go.");
    w.plugins.push_handler(Ok(json!({
        "path": ".papote/work/a", "label": "worktree .papote/work/a"
    })));
    w.provider
        .push_tool_call("toolu_1", "papote__close", json!({}));
    w.provider.push_text("Closing.");
    let run = w.send("Finish up.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.conversation().state, ConversationState::Ended);
    assert_eq!(methods(&w), ["worktree.create", "worktree.resolve"]);
    let asked = w.provider.requests().len();
    reopened_then_resolve_fails(&w, asked);
}

#[test]
fn papote_close_conversation_on_a_started_one_forgets_its_folder() {
    let (mut w, starter) = world_of(
        "assistant",
        "never",
        Arc::new(MemoryLevels::default()),
        false,
    );
    // The agents world's workspace has its folder already (`C:\dev`).
    add_plugins(&w, &[("wt", true)]);
    let patch = SettingsPatch {
        own_working_folder_by_default: Some(true),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &patch)).unwrap();
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_text("Started it.");
    let boss = w.send("Get the docs built in the background.");
    let child = started(&w).pop().expect("a started conversation").id;
    finish_child_turn(&w, &starter);

    // The caller closes it.
    w.provider.push_tool_call(
        "c1",
        "papote__close_conversation",
        json!({ "conversation": child.to_string() }),
    );
    w.provider.push_text("Closed.");
    let closing = w.send("Close it.");
    assert_ne!(boss, closing);
    assert_eq!(w.turn(&closing).status, TurnStatus::Completed);

    w.conv = child;
    assert_eq!(w.conversation().state, ConversationState::Ended);
    assert!(w.conversation().working_folder.is_some(), "it had a folder");
    let asked = w.provider.requests().len();
    reopened_then_resolve_fails(&w, asked);
}

/// Drives the started conversation's first turn (its folder is made) and the caller's wake-up.
fn finish_child_turn(w: &World, starter: &Starter) {
    w.plugins.push_handler(Ok(made(".papote/work/docs")));
    w.provider.push_text("Docs built.");
    block_on(w.engine.drive(&starter.turns()[0])).unwrap();
    for wake in starter.take_from(1) {
        w.provider.push_text("Noted.");
        block_on(w.engine.drive(&wake)).unwrap();
    }
}
