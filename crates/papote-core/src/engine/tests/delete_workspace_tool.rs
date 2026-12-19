//! `papote.delete_workspace` over the fakes: the gate's card first, in every approval mode but
//! Never ask (where it runs at once, unless a Deny refuses it); the card read from the engine's state; a decline runs nothing; the calling
//! conversation's own workspace and an unknown one are refused before any card; each refusal
//! of `workspace.delete` comes back as an error result.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::conversation::{TurnStatus, WorkingFolder};
use crate::create_workspace::FolderError;
use crate::fakes::{FakeWorkspaceFolders, block_on};
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::store::{ChangeSet, Store};
use serde_json::json;
use std::sync::Arc;

const FOLDER: &str = "/home/me/Papote/site";

/// A world wired to `folders`, with a second workspace "Site" (slug `site`, folder [`FOLDER`])
/// holding two conversations, the first titled and with a working folder.
fn site_world(folders: &Arc<FakeWorkspaceFolders>) -> (World, WorkspaceSlug, Vec<ConversationId>) {
    let w = world();
    let engine = w.restarted().with_workspace_folders(folders.clone());
    let site = block_on(engine.create_workspace("Site", Some(FOLDER.into())))
        .unwrap()
        .slug;
    let mut ids = Vec::new();
    for _ in 0..2 {
        let c = block_on(engine.create_conversation(Some(&site), &Default::default())).unwrap();
        ids.push(c.id);
    }
    let mut first = block_on(w.store.conversation(&ids[0])).unwrap().unwrap();
    first.title = "Fix the header".into();
    first.working_folder = Some(Box::new(WorkingFolder {
        plugin: "git".into(),
        path: ".worktrees/header".into(),
        label: "header".into(),
        details: None,
    }));
    let set = ChangeSet {
        conversations: vec![first],
        ..Default::default()
    };
    block_on(w.store.commit(set)).unwrap();
    (World { engine, ..w }, site, ids)
}

fn mode(w: &World, approval_mode: ApprovalMode) {
    let patch = ChoicePatch {
        approval_mode: Some(approval_mode),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
}

/// The agent calls the tool with `input`, then says "Done.".
fn call(w: &World, input: serde_json::Value) {
    w.provider
        .push_tool_call("toolu_1", "papote__delete_workspace", input);
    w.provider.push_text("Done.");
    w.send("Delete the Site workspace.");
}

fn card_data(w: &World) -> ConfirmationData {
    let card = w.pending_card();
    let CardBody::Confirmation(data) = card.body else {
        panic!("not a confirmation: {card:?}")
    };
    data
}

fn answer(w: &World, choice: ConfirmChoice, reason: Option<&str>) {
    let card = w.pending_card();
    let answer = CardAnswer::Confirmation {
        choice,
        reason: reason.map(str::to_owned),
        typed: None,
        pick: None,
        options: None,
    };
    let run = block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
}

fn exists(w: &World, slug: &WorkspaceSlug) -> bool {
    block_on(w.store.workspace(slug)).unwrap().is_some()
}

#[test]
fn every_approval_mode_but_never_ask_asks_first_and_nothing_is_deleted_before_the_answer() {
    for m in [
        ApprovalMode::AskEvery,
        ApprovalMode::AskLarge,
        ApprovalMode::ImportantOnly,
    ] {
        let folders = Arc::new(FakeWorkspaceFolders::default());
        let (w, site, _) = site_world(&folders);
        mode(&w, m.clone());
        call(&w, json!({ "workspace": "site", "deleteFolder": true }));
        let data = card_data(&w);
        assert_eq!(data.source, ConfirmSource::Gate, "{m:?}");
        assert_eq!(data.why, ConfirmWhy::HardToUndo, "{m:?}");
        assert_eq!(data.tool.as_deref(), Some("papote.delete_workspace"));
        assert_eq!(data.action, "Delete the workspace \"Site\"");
        assert!(exists(&w, &site), "{m:?}: nothing before the answer");
        assert!(folders.trashed().is_empty(), "{m:?}");
    }
}

#[test]
fn never_ask_deletes_at_once_unless_the_always_deny_list_refuses_it() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let (w, site, _) = site_world(&folders);
    mode(&w, ApprovalMode::Never);
    call(&w, json!({ "workspace": "site" }));
    assert!(w.cards().is_empty(), "no card on Never ask");
    assert!(!exists(&w, &site));
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error, "{text}");
    assert!(text.ends_with(crate::engine::unasked::NOT_ASKED), "{text}");

    let folders = Arc::new(FakeWorkspaceFolders::default());
    let (w, site, _) = site_world(&folders);
    mode(&w, ApprovalMode::Never);
    let denied = vec![crate::permission_items::Item::parse("workspace.delete:*").unwrap()];
    block_on(w.engine.save_always_deny(&w.scope(), denied)).unwrap();
    call(&w, json!({ "workspace": "site" }));
    assert!(w.cards().is_empty());
    assert!(exists(&w, &site), "refused: nothing deleted");
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error, "{text}");
    assert!(
        text.contains("workspace.delete:site is not allowed here"),
        "{text}"
    );
}

#[test]
fn the_card_says_what_the_engine_holds() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let (w, _, _) = site_world(&folders);
    call(&w, json!({ "workspace": "site", "deleteFolder": true }));
    let details = card_data(&w).details;
    assert!(
        details.starts_with("2 conversations move to \"No workspace\""),
        "{details}"
    );
    assert!(
        details.contains(&format!("` {FOLDER} ` goes to the Recycle Bin")),
        "{details}"
    );
    let worktree = std::path::Path::new(FOLDER)
        .join(".worktrees")
        .join("header");
    assert!(
        details.contains(&worktree.display().to_string()),
        "the working folder inside it: {details}"
    );
}

#[test]
fn without_delete_folder_the_card_says_the_folder_is_kept() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let (w, _, _) = site_world(&folders);
    call(&w, json!({ "workspace": "site" }));
    let details = card_data(&w).details;
    assert!(
        details.contains(&format!("` {FOLDER} ` is kept")),
        "{details}"
    );
    assert!(!details.contains("Recycle Bin"), "{details}");
}

#[test]
fn a_decline_deletes_nothing() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let (w, site, _) = site_world(&folders);
    call(&w, json!({ "workspace": "site", "deleteFolder": true }));
    answer(&w, ConfirmChoice::Decline, Some("Not that one."));
    assert!(exists(&w, &site));
    assert!(folders.trashed().is_empty());
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "The person declined to run papote.delete_workspace. Reason: Not that one.".into(),
            true
        )
    );
}

#[test]
fn confirmed_it_deletes_the_workspace_and_keeps_the_folder() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let (w, site, ids) = site_world(&folders);
    call(&w, json!({ "workspace": "site" }));
    answer(&w, ConfirmChoice::Confirm, None);
    assert!(!exists(&w, &site));
    assert!(folders.trashed().is_empty());
    let moved = block_on(w.store.conversation(&ids[0])).unwrap().unwrap();
    assert_eq!(moved.workspace, None);
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "Deleted the workspace \"Site\"; 2 conversations moved to No workspace.".into(),
            false
        )
    );
    assert!(
        exists(&w, &w.slug),
        "the caller's own workspace is untouched"
    );
}

#[test]
fn confirmed_with_its_folder_the_folder_goes_to_the_recycle_bin() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let (w, site, _) = site_world(&folders);
    call(&w, json!({ "workspace": "site", "deleteFolder": true }));
    answer(&w, ConfirmChoice::Confirm, None);
    assert!(!exists(&w, &site));
    assert_eq!(folders.trashed(), vec![FOLDER.to_owned()]);
    assert_eq!(
        result_of(&w, "toolu_1").0,
        format!(
            "Deleted the workspace \"Site\"; 2 conversations moved to No workspace. Its folder \
             {FOLDER} was moved to the Recycle Bin."
        )
    );
}

#[test]
fn its_own_workspace_and_an_unknown_one_are_refused_before_any_card() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let (w, _, _) = site_world(&folders);
    mode(&w, ApprovalMode::Never);
    w.provider.push_tool_call(
        "toolu_1",
        "papote__delete_workspace",
        json!({ "workspace": w.slug.as_str() }),
    );
    w.provider.push_tool_call(
        "toolu_2",
        "papote__delete_workspace",
        json!({ "workspace": "nope" }),
    );
    w.provider.push_text("Done.");
    let run = w.send("Delete this workspace and nope.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "no card");
    let (own, is_error) = result_of(&w, "toolu_1");
    assert!(is_error);
    assert!(own.contains("Delete…"), "{own}");
    assert!(exists(&w, &w.slug));
    let (unknown, is_error) = result_of(&w, "toolu_2");
    assert!(is_error);
    assert!(
        unknown.contains("no workspace with the slug nope"),
        "{unknown}"
    );
}

#[test]
fn it_is_offered_outside_a_workspace_too() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let (w, site, _) = site_world(&folders);
    let conv = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    let w = World { conv, ..w };
    call(&w, json!({ "workspace": "site" }));
    let names: Vec<String> = w.provider.requests()[0]
        .tools
        .iter()
        .map(|t| t.name.clone())
        .collect();
    assert!(names.contains(&"papote__delete_workspace".to_owned()));
    answer(&w, ConfirmChoice::Confirm, None);
    assert!(!exists(&w, &site));
}

#[test]
fn a_running_conversation_refuses_by_title() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let (w, site, ids) = site_world(&folders);
    call(&w, json!({ "workspace": "site", "deleteFolder": true }));
    // Started after the card, so the check made on confirming sees it.
    block_on(w.engine.send(&ids[0], "Hi")).unwrap();
    answer(&w, ConfirmChoice::Confirm, None);
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error);
    assert!(text.contains("\"Fix the header\""), "{text}");
    assert!(exists(&w, &site));
    assert!(folders.trashed().is_empty());
}

#[test]
fn a_plugin_change_under_way_refuses() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let (w, site, _) = site_world(&folders);
    call(&w, json!({ "workspace": "site" }));
    let _changing = w.engine.gateway.hold_for_deletion(&site).unwrap();
    answer(&w, ConfirmChoice::Confirm, None);
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error);
    assert!(
        text.contains("a plugin is being added or removed"),
        "{text}"
    );
    assert!(exists(&w, &site));
}

#[test]
fn a_folder_the_recycle_bin_refuses_keeps_the_workspace() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    *folders.refuse.lock().unwrap() = Some(FolderError::Failed("no trash on this drive".into()));
    let (w, site, _) = site_world(&folders);
    call(&w, json!({ "workspace": "site", "deleteFolder": true }));
    answer(&w, ConfirmChoice::Confirm, None);
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error);
    assert!(text.contains("no trash on this drive"), "{text}");
    assert!(exists(&w, &site));
}

#[test]
fn a_folder_holding_another_workspaces_folder_is_not_trashed() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let (w, site, _) = site_world(&folders);
    let inner = format!("{FOLDER}/blog");
    block_on(w.engine.create_workspace("Blog", Some(inner))).unwrap();
    call(&w, json!({ "workspace": "site", "deleteFolder": true }));
    // Refused before any card: the person is never asked about a deletion that would fail.
    assert!(
        w.cards().iter().all(|c| c.kind() != "confirmation"),
        "{:?}",
        w.cards()
    );
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error);
    assert!(
        text.contains("is or holds the folder of the workspace \"Blog\""),
        "{text}"
    );
    assert!(exists(&w, &site));
    assert!(folders.trashed().is_empty());

    // The person's own `workspace.delete` is refused the same way, and keeping the folder is not.
    let refused = block_on(w.engine.delete_workspace(&site, true)).unwrap_err();
    assert!(refused.to_string().contains("\"Blog\""), "{refused}");
    assert!(folders.trashed().is_empty());
    block_on(w.engine.delete_workspace(&site, false)).unwrap();
    assert!(!exists(&w, &site));
}
