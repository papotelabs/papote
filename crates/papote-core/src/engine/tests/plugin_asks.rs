//! A plugin's asks through the engine: `conversation.propose` (a conversation for the agent
//! named, its task unsent, marked as the plugin's) and `notify` (a bell entry of kind `notify`,
//! signed with the plugin's name); and `turn.ended`, told when a turn completes or is stopped.

use super::{World, world};
use crate::conversation::{ConversationState, WorkingFolder};
use crate::fakes::block_on;
use crate::notification::NotificationKind;
use crate::notify::NotifyAction;
use crate::plugin::PluginHost;
use crate::plugin::added::{Found, PluginGrant};
use crate::plugin::manifest::parse;
use crate::plugin::names::PluginId;
use crate::plugin::plugin_asks::{AskRefusal, PROPOSE_RATE, PluginNote, Proposal};
use crate::store::{ChangeSet, Store};
use crate::time::Timestamp;
use crate::turn_ended::{TurnEnded, TurnOutcome};
use serde_json::{Value, json};

pub(super) fn ci() -> PluginId {
    PluginId::parse("ci").unwrap_or_else(|e| panic!("{e}"))
}

/// An absolute path on this OS below the workspace folder `C:\w\dev` or `/w/dev`.
fn abs(rest: &str) -> String {
    let (root, sep) = if cfg!(windows) {
        (r"C:\w\dev", "\\")
    } else {
        ("/w/dev", "/")
    };
    if rest.is_empty() {
        root.to_owned()
    } else {
        format!("{root}{sep}{}", rest.replace('/', sep))
    }
}

/// `ci` (named "CI Watch") added to the workspace, whose folder is [`abs`]'s root.
pub(super) fn world_with_ci() -> World {
    let w = world();
    let m =
        parse(&json!({ "id": "ci", "name": "CI Watch", "version": "1.0.0", "api": 1 }).to_string())
            .unwrap_or_else(|e| panic!("{e}"));
    let added = vec![PluginGrant::of(&m, Timestamp(0))];
    block_on(w.store.set_added_plugins(&w.slug, added.clone())).unwrap_or_else(|e| panic!("{e}"));
    w.plugins.set_added(&w.slug, added);
    w.plugins.set_found(Found {
        valid: vec![m],
        refused: Default::default(),
    });
    let mut ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    ws.folder = Some(abs(""));
    block_on(w.store.commit(ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    }))
    .unwrap();
    w
}

fn proposal(params: Value) -> Proposal {
    Proposal::parse(&params).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_proposed_conversation_waits_unsent_for_the_agent_named() {
    let w = world_with_ci();
    let asked = proposal(json!({ "agent": "assistant", "task": "Fix CI.\nThe lint job fails." }));
    let conv = block_on(w.engine.propose_conversation(&w.slug, &ci(), &asked)).unwrap();
    let saved = block_on(w.store.conversation(&conv.id)).unwrap().unwrap();
    assert_eq!(saved.agent, "assistant");
    assert_eq!(
        saved.next_message.as_deref(),
        Some("Fix CI.\nThe lint job fails.")
    );
    assert_eq!(saved.title, "Fix CI", "from the task's first line");
    assert_eq!(saved.proposed_by, Some(ci()));
    assert_eq!(saved.state, ConversationState::YourTurn);
    assert_eq!(saved.workspace.as_ref(), Some(&w.slug));
    assert_eq!(saved.message_count, 0, "nothing was sent");
    assert!(block_on(w.store.messages(&conv.id)).unwrap().is_empty());
    assert_eq!(w.provider.requests().len(), 0, "no model was called");

    let titled = proposal(json!({ "agent": "assistant", "task": "t", "title": "Merge PR 12" }));
    let conv = block_on(w.engine.propose_conversation(&w.slug, &ci(), &titled)).unwrap();
    assert_eq!(conv.title, "Merge PR 12");
}

#[test]
fn an_unknown_agent_workspace_or_plugin_is_refused() {
    let w = world_with_ci();
    let nobody = proposal(json!({ "agent": "nobody", "task": "t" }));
    let refused = block_on(w.engine.propose_conversation(&w.slug, &ci(), &nobody)).unwrap_err();
    assert!(refused.is_invalid(), "{refused}");
    assert!(
        refused.to_string().contains("no agent `nobody`")
            && refused.to_string().contains("assistant"),
        "{refused}"
    );
    let ok = proposal(json!({ "agent": "assistant", "task": "t" }));
    let other = crate::ids::WorkspaceSlug::parse("other").unwrap();
    let refused = block_on(w.engine.propose_conversation(&other, &ci(), &ok)).unwrap_err();
    assert!(matches!(refused, AskRefusal::Refused(_)), "{refused}");
    let stranger = PluginId::parse("stranger").unwrap();
    let refused = block_on(w.engine.propose_conversation(&w.slug, &stranger, &ok)).unwrap_err();
    assert!(refused.to_string().contains("not added"), "{refused}");
}

#[test]
fn a_working_folder_is_the_workspace_folder_a_known_one_or_one_inside() {
    let w = world_with_ci();
    // Another conversation works in a worktree its filler made.
    let mut other = w.conversation();
    other.working_folder = Some(Box::new(WorkingFolder {
        plugin: "worktrees".into(),
        path: ".papote/worktrees/fix-ci".into(),
        label: "fix-ci".into(),
        details: None,
    }));
    block_on(w.store.commit(ChangeSet {
        conversations: vec![other],
        ..Default::default()
    }))
    .unwrap();
    let ask = |folder: String| {
        let p = proposal(json!({ "agent": "assistant", "task": "t", "workingFolder": folder }));
        block_on(w.engine.propose_conversation(&w.slug, &ci(), &p))
    };
    let known = ask(abs(".papote/worktrees/fix-ci")).unwrap();
    let wf = known.working_folder.as_deref().unwrap();
    assert_eq!(
        (wf.plugin.as_str(), wf.label.as_str()),
        ("worktrees", "fix-ci")
    );
    assert!(!known.own_working_folder, "no folder of its own is made");
    let inside = ask(abs("tools/release")).unwrap();
    let wf = inside.working_folder.as_deref().unwrap();
    assert_eq!(
        (wf.plugin.as_str(), wf.path.as_str()),
        ("ci", "tools/release")
    );
    let root = ask(abs("")).unwrap();
    assert_eq!(root.working_folder, None);
    assert!(!root.own_working_folder);

    let outside = if cfg!(windows) {
        r"C:\elsewhere"
    } else {
        "/elsewhere"
    };
    let refused = ask(outside.to_owned()).unwrap_err();
    assert!(matches!(refused, AskRefusal::Refused(_)), "{refused}");
    assert!(refused.to_string().contains("not the workspace folder"));
}

#[test]
fn proposals_are_limited_per_plugin_and_workspace() {
    let w = world_with_ci();
    let ok = proposal(json!({ "agent": "assistant", "task": "t" }));
    for _ in 0..PROPOSE_RATE {
        block_on(w.engine.propose_conversation(&w.slug, &ci(), &ok)).unwrap();
    }
    let refused = block_on(w.engine.propose_conversation(&w.slug, &ci(), &ok)).unwrap_err();
    assert!(matches!(refused, AskRefusal::RateLimited(_)), "{refused}");
    // A refused one did not count: a minute on, one fits again.
    w.clock.advance(60_000);
    block_on(w.engine.propose_conversation(&w.slug, &ci(), &ok)).unwrap();
}

#[test]
fn a_plugins_note_is_a_notify_entry_signed_with_its_name_and_limited() {
    let w = world_with_ci();
    let note = PluginNote::parse(
        &w.slug,
        &json!({ "title": "CI failed", "body": "lint",
            "action": { "label": "Open", "link": "/w/dev?c=c_1" } }),
    )
    .unwrap();
    block_on(w.engine.plugin_notify(&w.slug, &ci(), &note)).unwrap();
    let bell = w.sink.notifications();
    let entry = bell.last().unwrap();
    assert_eq!(entry.kind, NotificationKind::Notify);
    assert_eq!(entry.title, "CI Watch: CI failed");
    assert_eq!(entry.body.as_deref(), Some("lint"));
    assert_eq!(entry.workspace.as_ref(), Some(&w.slug));
    assert_eq!(entry.conversation, None);
    assert!(
        matches!(&entry.action, Some(NotifyAction::Link { link, .. }) if link == "/w/dev?c=c_1")
    );

    for _ in 1..crate::notify::RATE_LIMIT {
        block_on(w.engine.plugin_notify(&w.slug, &ci(), &note)).unwrap();
    }
    let refused = block_on(w.engine.plugin_notify(&w.slug, &ci(), &note)).unwrap_err();
    assert!(matches!(refused, AskRefusal::RateLimited(_)), "{refused}");
    let stranger = PluginId::parse("stranger").unwrap();
    let refused = block_on(w.engine.plugin_notify(&w.slug, &stranger, &note)).unwrap_err();
    assert!(refused.to_string().contains("not added"), "{refused}");
}

#[test]
fn the_end_of_a_turn_is_told_to_the_workspace_once_with_its_outcome() {
    let w = world();
    w.provider.push_text("Done.");
    let run = w.send("Go.");
    let told = |outcome| TurnEnded {
        workspace: w.slug.clone(),
        conversation: w.conv.clone(),
        turn: run.clone(),
        outcome,
    };
    assert_eq!(w.sink.turns_ended(), vec![told(TurnOutcome::Completed)]);

    // A stop of a turn waiting on a card.
    w.provider
        .push_tool_call("toolu_1", "papote__ask", super::ask_input());
    let run = block_on(w.engine.send(&w.conv, "Ask me.")).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    assert_eq!(w.sink.turns_ended().len(), 1, "waiting is no end");
    block_on(w.engine.stop(&w.conv)).unwrap();
    let ended = w.sink.turns_ended();
    assert_eq!(ended.len(), 2);
    assert_eq!(
        (&ended[1].turn, ended[1].outcome),
        (&run, TurnOutcome::Stopped)
    );
}
