//! `papote.call_agent` in mode `new` with `workingFolder: "caller"`: the prepared conversation
//! works in its caller's folder without owning it (none is made for it, it cannot end it), in
//! the workspace folder when the caller has none, and waits on a card once the owner ended the
//! folder. Every conversation `new` prepares says who prepared it.

use super::World;
use super::call_agent::{call, world_with_helper};
use super::confirm_notify::result_of;
use super::end::{calls_of, ending_manifest};
use super::working_folder::{add_plugins, answer, dice_tool, made, methods, plain_outcome};
use crate::card::{CardBody, WorkingFolderChoice};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::{
    Conversation, ConversationState, PreparedBy, SettingsPatch, TurnStatus, WorkingFolder,
};
use crate::engine::EngineError;
use crate::engine::working_folder::OWNER_LEFT;
use crate::fakes::block_on;
use crate::plugin::added::Found;
use crate::plugin::working_folder::join;
use crate::store::{ChangeSet, Store};
use serde_json::{Value, json};
use std::path::Path;

/// The agents of `world_with_helper`, the filler `wt` with its end actions, and a calling
/// conversation of the Assistant that never asks: with a folder of its own, `.papote/work/a`,
/// made on its first turn, when `own`.
pub(super) fn calling_world(own: bool) -> World {
    let mut w = world_with_helper(false);
    add_plugins(&w, &[("wt", true)]);
    w.plugins.set_found(Found {
        valid: vec![ending_manifest("wt")],
        refused: Default::default(),
    });
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    w.conv = block_on(
        w.engine
            .create_conversation_with(Some(&w.slug), &patch, Some(own)),
    )
    .unwrap()
    .id;
    w.plugins
        .answer_method("wt", "worktree.create", Ok(made(".papote/work/a")));
    w
}

fn in_callers_folder(agent: &str, task: &str) -> Value {
    json!({ "agent": agent, "task": task, "mode": "new", "workingFolder": "caller" })
}

/// The conversations prepared for `agent`, oldest first.
fn prepared_for(w: &World, agent: &str) -> Vec<Conversation> {
    let mut found: Vec<Conversation> = block_on(w.store.conversations(&w.slug))
        .unwrap()
        .into_iter()
        .filter(|c| c.prepared_by.is_some() && c.agent == agent)
        .collect();
    found.sort_by_key(|c| c.id.to_string());
    found
}

/// The caller's turn makes the call `input` as `id`: the conversation it prepared for `agent`
/// and the call's result.
pub(super) fn prepare(w: &World, id: &str, agent: &str, input: Value) -> (Conversation, String) {
    let before = prepared_for(w, agent);
    w.provider.push_tool_call(id, "papote__call_agent", input);
    w.provider.push_text("Prepared.");
    w.send("Get the change reviewed.");
    let (text, is_error) = result_of(w, id);
    assert!(!is_error, "{text}");
    let prepared = prepared_for(w, agent)
        .into_iter()
        .find(|c| !before.contains(c))
        .expect("a prepared conversation");
    (prepared, text)
}

fn invalid<T: std::fmt::Debug>(r: Result<T, EngineError>, says: &str) {
    match r {
        Err(EngineError::Invalid(why)) => assert!(why.contains(says), "{why}"),
        other => panic!("not invalid: {other:?}"),
    }
}

#[test]
fn new_in_the_callers_folder_shares_it_without_owning_it() {
    let mut w = calling_world(true);
    let input = in_callers_folder("helper", "Review the change.");
    let (prepared, text) = prepare(&w, "t1", "helper", input);
    let caller = w.conversation();
    assert!(caller.owns_working_folder());
    assert_eq!(
        caller.working_folder.as_deref().map(|f| f.path.as_str()),
        Some(".papote/work/a")
    );

    assert_eq!(prepared.working_folder, caller.working_folder, "a copy");
    assert!(!prepared.own_working_folder, "none of its own is made");
    assert!(!prepared.owns_working_folder());
    assert_eq!(
        prepared.prepared_by,
        Some(PreparedBy {
            conversation: w.conv.clone(),
            agent: "assistant".into(),
            shared_folder: true,
            started: false,
        })
    );
    assert_eq!(
        serde_json::to_value(&prepared).unwrap()["preparedBy"],
        json!({ "conversation": w.conv, "agent": "assistant", "sharedFolder": true })
    );
    assert_eq!(prepared.next_message.as_deref(), Some("Review the change."));
    assert!(
        text.contains("`.papote/work/a`") && text.contains("cannot end it"),
        "{text}"
    );

    // Its own turn: its tools run in the caller's folder, and the filler is asked nothing.
    w.conv = prepared.id.clone();
    w.plugins.set_tools(vec![dice_tool()]);
    w.plugins.push(Ok(plain_outcome()));
    w.provider
        .push_tool_call("toolu_1", "demo__roll_dice", json!({}));
    w.provider.push_text("Reviewed.");
    let run = w.send("Review the change.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(methods(&w), ["worktree.create"], "the caller's, once");
    let shared = join(Path::new("C:\\dev"), ".papote/work/a");
    assert_eq!(w.plugins.tool_folders(), [Some(shared)]);
    let after = w.conversation();
    assert_eq!(after.working_folder, caller.working_folder);
    assert!(!after.own_working_folder);
}

#[test]
fn a_caller_without_a_folder_of_its_own_gives_the_workspace_folder() {
    let w = calling_world(false);
    // Even where a new conversation gets a folder of its own by default.
    let by_default = SettingsPatch {
        own_working_folder_by_default: Some(true),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &by_default)).unwrap();

    let input = in_callers_folder("helper", "Review the change.");
    let (prepared, text) = prepare(&w, "t1", "helper", input);
    assert_eq!(w.conversation().working_folder, None);
    assert_eq!(prepared.working_folder, None);
    assert!(!prepared.own_working_folder, "it makes none either");
    let by = prepared.prepared_by.expect("prepared by the caller");
    assert_eq!(
        (by.conversation, by.agent.as_str()),
        (w.conv.clone(), "assistant")
    );
    assert!(!by.shared_folder, "no folder of the caller's to share");
    assert!(
        text.contains("no working folder of its own") && text.contains("workspace folder"),
        "{text}"
    );

    // Not asked for: as any new conversation, and still marked as prepared.
    let (plain, text) = prepare(
        &w,
        "t2",
        "helper",
        call("helper", "Review it again.", "new"),
    );
    assert!(plain.own_working_folder, "the workspace's default");
    assert_eq!(plain.working_folder, None, "made before its first turn");
    assert!(plain.prepared_by.is_some_and(|by| !by.shared_folder));
    assert!(!text.contains("working folder"), "{text}");
    assert!(methods(&w).is_empty(), "nothing asked of the filler");
}

#[test]
fn a_called_agent_prepares_in_the_folder_of_its_conversation() {
    let w = calling_world(true);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("helper", "Have the change reviewed.", "nested"),
    );
    w.provider.push_tool_call(
        "n1",
        "papote__call_agent",
        in_callers_folder("reviewer", "Review the change."),
    );
    w.provider.push_text("Prepared a review.");
    w.provider.push_text("The helper prepared a review.");
    let run = w.send("Get the change reviewed.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let (text, is_error) = result_of(&w, "n1");
    assert!(!is_error, "{text}");

    let prepared = prepared_for(&w, "reviewer").pop().expect("a conversation");
    assert_eq!(prepared.working_folder, w.conversation().working_folder);
    assert!(prepared.working_folder.is_some() && !prepared.own_working_folder);
    assert_eq!(
        prepared.prepared_by,
        Some(PreparedBy {
            conversation: w.conv.clone(),
            agent: "helper".into(),
            shared_folder: true,
            started: false,
        })
    );
}

#[test]
fn a_conversation_sharing_a_folder_cannot_end_it_and_ending_it_keeps_the_folder() {
    let w = calling_world(true);
    let input = in_callers_folder("helper", "Review the change.");
    let (prepared, _) = prepare(&w, "t1", "helper", input);

    // No end action: neither its plan nor the end reaches the filler.
    invalid(
        block_on(w.engine.end_plan(&prepared.id, "merge", None)),
        "does not own",
    );
    for action in ["merge", "discard"] {
        invalid(
            block_on(w.engine.end_conversation(&prepared.id, action, None)),
            "does not own",
        );
    }
    assert_eq!(methods(&w), ["worktree.create"]);
    let saved = block_on(w.store.conversation(&prepared.id))
        .unwrap()
        .unwrap();
    assert_eq!(saved, prepared, "as it was");

    // Ended as any conversation: the folder stays, for it and for its owner.
    block_on(w.engine.set_state(&prepared.id, ConversationState::Ended)).unwrap();
    let ended = block_on(w.store.conversation(&prepared.id))
        .unwrap()
        .unwrap();
    assert_eq!(ended.state, ConversationState::Ended);
    assert_eq!(ended.working_folder, prepared.working_folder);
    assert!(w.conversation().owns_working_folder());
    assert_eq!(methods(&w), ["worktree.create"]);

    // The owner still ends it with an action, its own conversation named to the filler.
    w.plugins.answer_method(
        "wt",
        "worktree.end",
        Ok(json!({ "ok": true, "removed": true })),
    );
    let (caller, _) = block_on(w.engine.end_conversation(&w.conv, "merge", None)).unwrap();
    assert_eq!(caller.state, ConversationState::Ended);
    assert_eq!(caller.working_folder, None);
    assert_eq!(
        calls_of(&w, "worktree.end"),
        [
            json!({ "conversation": w.conv, "path": ".papote/work/a", "action": "merge",
                 "options": {} })
        ]
    );
}

#[test]
fn a_folder_a_plugin_proposed_the_caller_in_is_copied_with_no_owner_to_wait_for() {
    let mut w = calling_world(false);
    // The caller works where a plugin proposed it: a folder made for no conversation.
    let mut caller = w.conversation();
    caller.working_folder = Some(Box::new(WorkingFolder {
        plugin: "ci".into(),
        path: "tools/release".into(),
        label: "release".into(),
        details: None,
    }));
    block_on(w.store.commit(ChangeSet {
        conversations: vec![caller.clone()],
        ..Default::default()
    }))
    .unwrap();

    let input = in_callers_folder("helper", "Review the change.");
    let (prepared, text) = prepare(&w, "t1", "helper", input);
    assert_eq!(prepared.working_folder, caller.working_folder, "a copy");
    assert!(!prepared.owns_working_folder());
    assert!(
        prepared
            .prepared_by
            .as_ref()
            .is_some_and(|by| !by.shared_folder),
        "no owner whose end of the folder it waits for"
    );
    assert!(text.contains("`tools/release`"), "{text}");
    invalid(
        block_on(w.engine.end_conversation(&prepared.id, "merge", None)),
        "does not own",
    );

    // Its turn runs there: no card about an owner that never was.
    w.conv = prepared.id.clone();
    w.plugins.set_tools(vec![dice_tool()]);
    w.plugins.push(Ok(plain_outcome()));
    w.provider
        .push_tool_call("toolu_1", "demo__roll_dice", json!({}));
    w.provider.push_text("Reviewed.");
    let run = w.send("Review the change.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let there = join(Path::new("C:\\dev"), "tools/release");
    assert_eq!(w.plugins.tool_folders(), [Some(there)]);
    assert!(methods(&w).is_empty(), "nothing asked of the filler");
}

#[test]
fn once_the_owner_ended_the_folder_the_next_turn_there_waits_on_a_card() {
    let mut w = calling_world(true);
    let input = in_callers_folder("helper", "Review the change.");
    let (prepared, _) = prepare(&w, "t1", "helper", input);
    w.plugins.answer_method(
        "wt",
        "worktree.end",
        Ok(json!({ "ok": true, "removed": true })),
    );
    block_on(w.engine.end_conversation(&w.conv, "discard", None)).unwrap();
    let asked = w.provider.requests().len();

    // The prepared conversation is untouched until it runs: then the turn does not start.
    w.conv = prepared.id.clone();
    assert_eq!(w.conversation(), prepared);
    let run = w.send("Review the change.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(w.provider.requests().len(), asked, "the turn did not start");
    let card = w.pending_card();
    let CardBody::WorkingFolderFailed(data) = &card.body else {
        panic!("{card:?}");
    };
    assert_eq!(
        (data.plugin.as_str(), data.message.as_str(), data.gone),
        ("wt", OWNER_LEFT, false)
    );

    // Retry asks again, and nobody owns it yet.
    let again = answer(&w, WorkingFolderChoice::Retry);
    block_on(w.engine.drive(&again)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(w.provider.requests().len(), asked);

    // Work in the workspace folder: the folder is left, and no longer said to be shared.
    w.plugins.set_tools(vec![dice_tool()]);
    w.plugins.push(Ok(plain_outcome()));
    w.provider
        .push_tool_call("toolu_1", "demo__roll_dice", json!({}));
    w.provider.push_text("Reviewed.");
    let again = answer(&w, WorkingFolderChoice::WorkspaceFolder);
    block_on(w.engine.drive(&again)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let conv = w.conversation();
    assert_eq!(conv.working_folder, None);
    assert!(conv.prepared_by.is_some_and(|by| !by.shared_folder));
    assert_eq!(
        w.plugins.tool_folders(),
        [Some(Path::new("C:\\dev").to_path_buf())]
    );
    assert_eq!(methods(&w), ["worktree.create", "worktree.end"]);
}
