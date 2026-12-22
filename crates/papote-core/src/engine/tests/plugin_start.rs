//! A view's `conversation.start*` through the engine: a list checked and kept under a token,
//! then started on the go-ahead, each conversation running at once with its task sent, marked as
//! the plugin's, counted against the limit it shares with `conversation.propose`.

use super::agents::{Files, with_agents};
use super::call_start::Starter;
use super::plugin_asks::{ci, world_with_ci};
use super::working_folder::{add_plugins, made, set_folder};
use super::{World, world as bare_world};
use crate::agent_default::AgentDefault;
use crate::conversation::{Conversation, ConversationState};
use crate::fakes::block_on;
use crate::message::Block;
use crate::plugin::names::PluginId;
use crate::plugin::plugin_asks::{AskRefusal, PROPOSE_RATE, Proposal};
use crate::plugin::plugin_start::{PENDING_PER_PLUGIN, StartEntry, StartInput};
use crate::store::Store;
use serde_json::json;
use std::sync::Arc;

fn input(task: &str, title: Option<&str>) -> StartInput {
    StartInput::new("assistant".into(), task.into(), title.map(str::to_owned))
}

/// `world_with_ci` over an engine that hands the turns it starts to the returned starter.
fn world() -> (World, Arc<Starter>) {
    let mut w = world_with_ci();
    let starter = Arc::new(Starter::default());
    w.engine = w.restarted().with_turn_starter(starter.clone());
    (w, starter)
}

fn prepare(w: &World, list: Vec<StartInput>) -> Result<(String, Vec<StartEntry>), AskRefusal> {
    block_on(w.engine.prepare_starts(&w.slug, &ci(), list))
}

fn conversations(w: &World) -> Vec<Conversation> {
    block_on(w.store.conversations(&w.slug)).unwrap()
}

#[test]
fn a_prepare_checks_and_keeps_the_list_and_starts_nothing() {
    let (w, starter) = world();
    let before = conversations(&w).len();
    let (token, entries) = prepare(
        &w,
        vec![
            input("Fix CI.\nThe lint job fails.", None),
            input("Merge PR 12", Some("Merge it")),
        ],
    )
    .unwrap();
    assert!(!token.is_empty());
    let titles: Vec<&str> = entries.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, ["Fix CI", "Merge it"], "the final titles");
    assert_eq!(entries[0].task, "Fix CI.\nThe lint job fails.");
    assert_eq!(conversations(&w).len(), before, "nothing was made");
    assert!(starter.turns().is_empty());
    assert_eq!(w.provider.requests().len(), 0);

    // An unknown agent refuses the whole list, naming its index; so do a plugin not added and
    // an invalid entry.
    let nobody = StartInput::new("nobody".into(), "t".into(), None);
    let refused = prepare(&w, vec![input("t", None), nobody]).unwrap_err();
    assert!(refused.is_invalid(), "{refused}");
    assert!(
        refused.to_string().contains("conversations[1]"),
        "{refused}"
    );
    assert!(
        refused.to_string().contains("no agent `nobody`"),
        "{refused}"
    );
    let stranger = PluginId::parse("stranger").unwrap();
    let list = vec![input("t", None)];
    let refused = block_on(w.engine.prepare_starts(&w.slug, &stranger, list)).unwrap_err();
    assert!(refused.to_string().contains("not added"), "{refused}");
    assert!(
        prepare(&w, vec![input(" ", None)])
            .unwrap_err()
            .is_invalid()
    );
    assert_eq!(conversations(&w).len(), before);
}

#[test]
fn a_go_ahead_starts_exactly_the_prepared_list_running_at_once_as_the_plugins() {
    let (w, starter) = world();
    let (token, _) = prepare(
        &w,
        vec![
            input("First task", Some("One")),
            input("Second task\nmore", None),
        ],
    )
    .unwrap();
    let run = block_on(w.engine.start_prepared(&w.slug, &ci(), &token));
    assert!(run.failure.is_none(), "{:?}", run.failure);
    let titles: Vec<&str> = run.started.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["One", "Second task"]);
    assert_eq!(starter.turns().len(), 2, "both handed to be driven");

    for (started, task) in run.started.iter().zip(["First task", "Second task\nmore"]) {
        let conv = block_on(w.store.conversation(&started.id))
            .unwrap()
            .unwrap();
        assert_eq!(conv.agent, "assistant");
        assert_eq!(conv.state, ConversationState::Working);
        assert_eq!(conv.proposed_by, Some(ci()));
        assert_eq!(conv.next_message, None, "the task is sent, not waiting");
        assert_eq!(conv.workspace.as_ref(), Some(&w.slug));
        let messages = block_on(w.store.messages(&conv.id)).unwrap();
        let [message] = messages.as_slice() else {
            panic!("one message, got {}", messages.len());
        };
        assert!(matches!(&message.blocks[..], [Block::Text { text }] if text == task));
    }

    // The token was taken: a second go-ahead starts nothing.
    let again = block_on(w.engine.start_prepared(&w.slug, &ci(), &token));
    assert!(again.started.is_empty());
    assert!(matches!(again.failure, Some(AskRefusal::Refused(_))));
    assert_eq!(starter.turns().len(), 2);
}

#[test]
fn a_token_of_another_plugin_or_workspace_or_a_cancelled_one_starts_nothing() {
    let (w, starter) = world();
    let stranger = PluginId::parse("stranger").unwrap();
    let (token, _) = prepare(&w, vec![input("t", None)]).unwrap();
    let run = block_on(w.engine.start_prepared(&w.slug, &stranger, &token));
    assert!(run.started.is_empty() && run.failure.is_some());
    // That attempt spent the token, for its owner too.
    let run = block_on(w.engine.start_prepared(&w.slug, &ci(), &token));
    assert!(run.started.is_empty() && run.failure.is_some());

    let (token, _) = prepare(&w, vec![input("t", None)]).unwrap();
    block_on(async { w.engine.cancel_starts(&w.slug, &ci(), &token) });
    let run = block_on(w.engine.start_prepared(&w.slug, &ci(), &token));
    assert!(run.started.is_empty() && run.failure.is_some());

    let run = block_on(w.engine.start_prepared(&w.slug, &ci(), "never-issued"));
    assert!(run.started.is_empty());
    let said = run.failure.unwrap().to_string();
    assert!(!said.contains("never-issued"), "never the token: {said}");

    // Expired: past the token's time.
    let (token, _) = prepare(&w, vec![input("t", None)]).unwrap();
    w.clock.advance(crate::plugin::plugin_start::TOKEN_TTL_MS);
    let run = block_on(w.engine.start_prepared(&w.slug, &ci(), &token));
    assert!(run.started.is_empty() && run.failure.is_some());
    assert!(starter.turns().is_empty());
}

#[test]
fn started_conversations_count_against_the_limit_of_proposals_all_or_nothing() {
    let (w, starter) = world();
    let ok = Proposal::parse(&json!({ "agent": "assistant", "task": "t" })).unwrap();
    for _ in 0..PROPOSE_RATE - 2 {
        block_on(w.engine.propose_conversation(&w.slug, &ci(), &ok)).unwrap();
    }
    // Three do not fit in the two that are left: none starts, and none is counted.
    let (token, _) = prepare(
        &w,
        vec![input("a", None), input("b", None), input("c", None)],
    )
    .unwrap();
    let run = block_on(w.engine.start_prepared(&w.slug, &ci(), &token));
    assert!(run.started.is_empty());
    let said = run.failure.expect("refused").to_string();
    assert!(said.starts_with("rate limited"), "{said}");
    assert!(said.contains("confirm again"), "{said}");
    assert!(starter.turns().is_empty());

    // Two fit, and then a proposal is refused: they share the limit.
    let (token, _) = prepare(&w, vec![input("a", None), input("b", None)]).unwrap();
    let run = block_on(w.engine.start_prepared(&w.slug, &ci(), &token));
    assert_eq!(run.started.len(), 2, "{:?}", run.failure);
    let refused = block_on(w.engine.propose_conversation(&w.slug, &ci(), &ok)).unwrap_err();
    assert!(matches!(refused, AskRefusal::RateLimited(_)), "{refused}");
    // A minute on, they fit again.
    w.clock.advance(60_000);
    let (token, _) = prepare(&w, vec![input("a", None)]).unwrap();
    assert_eq!(
        block_on(w.engine.start_prepared(&w.slug, &ci(), &token))
            .started
            .len(),
        1
    );
}

/// The `with_agents` world (agent `reviewer`, plugin `git` added) with a turn starter.
fn agents_world() -> (World, Arc<Starter>, Arc<Files>) {
    let (mut w, files) = with_agents();
    let starter = Arc::new(Starter::default());
    w.engine = w
        .restarted()
        .with_agent_files(files.clone())
        .with_turn_starter(starter.clone());
    (w, starter, files)
}

fn git() -> PluginId {
    PluginId::parse("git").unwrap()
}

#[test]
fn a_started_conversation_takes_the_agents_default_approval_level() {
    let (w, _starter, _) = agents_world();
    let d: AgentDefault = serde_json::from_value(json!({
        "provider": "fake", "model": "fake-small", "effort": "low", "approvalMode": "ask-every"
    }))
    .unwrap();
    let mode = d.approval_mode.clone().unwrap();
    block_on(w.engine.set_agent_default(&w.slug, "reviewer", Some(d))).unwrap();
    let list = vec![StartInput::new("reviewer".into(), "Review".into(), None)];
    let (token, _) = block_on(w.engine.prepare_starts(&w.slug, &git(), list)).unwrap();
    let run = block_on(w.engine.start_prepared(&w.slug, &git(), &token));
    assert!(run.failure.is_none(), "{:?}", run.failure);
    let conv = block_on(w.store.conversation(&run.started[0].id))
        .unwrap()
        .unwrap();
    assert_eq!(conv.approval_mode, mode, "the agent's, not the workspace's");
}

#[test]
fn an_agent_removed_between_prepare_and_start_is_refused_and_nothing_starts() {
    let (w, starter, files) = agents_world();
    let list = vec![StartInput::new("reviewer".into(), "Review".into(), None)];
    let (token, _) = block_on(w.engine.prepare_starts(&w.slug, &git(), list)).unwrap();
    let before = conversations(&w).len();
    files.0.lock().unwrap().clear();
    let run = block_on(w.engine.start_prepared(&w.slug, &git(), &token));
    assert!(run.started.is_empty());
    let refused = run.failure.expect("refused");
    assert!(refused.is_invalid(), "{refused}");
    assert!(refused.to_string().contains("no agent `reviewer`"));
    assert_eq!(conversations(&w).len(), before);
    assert!(starter.turns().is_empty());
}

#[test]
fn a_started_conversation_gets_its_own_working_folder_when_a_plugin_fills_the_slot() {
    let mut w = bare_world();
    let starter = Arc::new(Starter::default());
    w.engine = w.restarted().with_turn_starter(starter.clone());
    set_folder(&w);
    add_plugins(&w, &[("wt", true)]);
    let wt = PluginId::parse("wt").unwrap();
    let list = vec![input("Fix it", None)];
    let (token, _) = block_on(w.engine.prepare_starts(&w.slug, &wt, list)).unwrap();
    w.plugins.push_handler(Ok(made(".papote/work/fix-it")));
    let run = block_on(w.engine.start_prepared(&w.slug, &wt, &token));
    assert!(run.failure.is_none(), "{:?}", run.failure);
    let conv = block_on(w.store.conversation(&run.started[0].id))
        .unwrap()
        .unwrap();
    assert!(conv.own_working_folder);
    // The folder is made when the turn the server drives begins.
    let turns = starter.turns();
    assert_eq!(turns.len(), 1);
    w.provider.push_text("done");
    block_on(w.engine.drive(&turns[0])).unwrap();
    let conv = block_on(w.store.conversation(&conv.id)).unwrap().unwrap();
    assert_eq!(conv.working_folder.expect("made").plugin, "wt");
}

#[test]
fn the_token_is_128_random_bits_and_never_shown_by_debug() {
    let (w, _) = world();
    let (a, _) = prepare(&w, vec![input("t", None)]).unwrap();
    let (b, _) = prepare(&w, vec![input("t", None)]).unwrap();
    let hex = a.strip_prefix("st_").expect("prefix");
    assert_eq!(hex.len(), 32);
    assert!(hex.bytes().all(|c| c.is_ascii_hexdigit()), "{a}");
    assert_ne!(a, b);
    let shown = format!("{:?}", w.engine.asks.starts);
    assert!(shown.contains("waiting"), "{shown}");
    assert!(!shown.contains(hex) && !shown.contains(&b), "{shown}");
}

#[test]
fn a_plugin_keeps_at_most_a_few_lists_waiting_and_answering_one_frees_a_place() {
    let (w, _) = world();
    let mut last = String::new();
    for _ in 0..PENDING_PER_PLUGIN {
        last = prepare(&w, vec![input("t", None)]).unwrap().0;
    }
    let refused = prepare(&w, vec![input("t", None)]).unwrap_err();
    assert!(matches!(refused, AskRefusal::Unavailable(_)), "{refused}");
    block_on(async { w.engine.cancel_starts(&w.slug, &ci(), &last) });
    assert!(prepare(&w, vec![input("t", None)]).is_ok());
}

#[test]
fn without_a_turn_starter_nothing_starts() {
    let w = world_with_ci();
    let (token, _) = prepare(&w, vec![input("t", None)]).unwrap();
    let before = conversations(&w).len();
    let run = block_on(w.engine.start_prepared(&w.slug, &ci(), &token));
    assert!(matches!(run.failure, Some(AskRefusal::Unavailable(_))));
    assert_eq!(conversations(&w).len(), before);
}
