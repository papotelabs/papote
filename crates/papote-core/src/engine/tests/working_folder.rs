//! `conversation.workingFolder`: the choice at the start, the folder made before the first
//! turn, the `working-folder-failed` card, `resolve` after a restart, and the path the tools
//! get. The filler is a fake plugin added to the workspace. After a restart and links:
//! [`super::working_folder_resolve`].

use super::{World, world};
use crate::card::{
    Card, CardAnswer, CardBody, CardOutcome, CardStatus, Choice, ChoiceOutcome, WorkingFolderChoice,
};
use crate::conversation::{
    ConversationState, SettingsPatch, TurnStatus, WorkingFolder, WorkspaceSettings,
};
use crate::fakes::block_on;
use crate::plugin::PluginError;
use crate::plugin::added::{Found, PluginGrant};
use crate::plugin::manifest::{BackendKind, Manifest, parse};
use crate::plugin::mcp::ToolOutcome;
use crate::plugin::names::PluginId;
use crate::plugin::permissions::Permissions;
use crate::provider::ToolSpec;
use crate::store::Store;
use crate::time::Timestamp;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

pub(super) fn root() -> PathBuf {
    std::env::temp_dir().join("papote-wf-workspace")
}

pub(super) fn manifest(id: &str, fills: bool) -> Manifest {
    let mut m = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "plugin.wasm" } });
    if fills {
        m["contribute"] = json!({ "conversation.workingFolder": [{ "handler": "worktree" }] });
    }
    parse(&m.to_string()).unwrap()
}

pub(super) fn grant(id: &str) -> PluginGrant {
    PluginGrant {
        plugin: PluginId::parse(id).unwrap(),
        version: "1.0.0".into(),
        permissions: Permissions::default(),
        program_paths: BTreeMap::new(),
        program_checks: Vec::new(),
        backend: BackendKind::Wasm,
        component_sha256: Some("00".into()),
        pins_updates: true,
        added_at: Timestamp(0),
        allowed_tools: Default::default(),
        items: Default::default(),
        power: false,
        place: None,
    }
}

/// `ids` found, in this order, each filling the slot or not, all added to `dev`.
pub(super) fn add_plugins(w: &World, plugins: &[(&str, bool)]) {
    let valid = plugins.iter().map(|(id, f)| manifest(id, *f)).collect();
    w.plugins.set_found(Found {
        valid,
        refused: Default::default(),
    });
    let grants = plugins.iter().map(|(id, _)| grant(id)).collect();
    block_on(w.store.set_added_plugins(&w.slug, grants)).unwrap();
}

pub(super) fn set_folder(w: &World) {
    let patch = SettingsPatch {
        folder: Some(Some(root().display().to_string())),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &patch)).unwrap();
}

/// A workspace with a folder and a filler `wt` added, and a new conversation in it that asked
/// for an own working folder (the workspace default is `false`).
pub(super) fn with_filler() -> World {
    let mut w = world();
    set_folder(&w);
    add_plugins(&w, &[("wt", true)]);
    w.conv = new_conversation(&w, Some(true));
    w
}

pub(super) fn new_conversation(w: &World, own: Option<bool>) -> crate::ids::ConversationId {
    block_on(
        w.engine
            .create_conversation_with(Some(&w.slug), &Default::default(), own),
    )
    .unwrap()
    .id
}

pub(super) fn made(path: &str) -> Value {
    json!({ "path": path, "label": format!("worktree {path}"), "details": "Based on **main**" })
}

pub(super) fn failing(message: &str) -> Result<Value, PluginError> {
    Err(PluginError::Remote {
        code: -32000,
        message: message.into(),
        data: None,
    })
}

pub(super) fn card(w: &World) -> Card {
    w.pending_card()
}

pub(super) fn answer(w: &World, choice: WorkingFolderChoice) -> crate::ids::RunId {
    let c = card(w);
    block_on(
        w.engine
            .answer_card(&c.id, &CardAnswer::WorkingFolderFailed { choice }),
    )
    .unwrap()
    .expect("the answer resumes the turn")
}

pub(super) fn methods(w: &World) -> Vec<String> {
    w.plugins
        .handler_calls()
        .into_iter()
        .map(|(_, handler, _)| handler)
        .collect()
}

pub(super) fn dice_tool() -> ToolSpec {
    ToolSpec {
        name: "demo__roll_dice".into(),
        description: "Rolls dice.".into(),
        input_schema: json!({ "type": "object" }),
    }
}

pub(super) fn plain_outcome() -> ToolOutcome {
    ToolOutcome {
        content: "Rolled.".into(),
        is_error: false,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }
}

#[test]
fn the_choice_is_the_asked_one_else_the_workspace_default_and_needs_a_filler() {
    let w = world();
    set_folder(&w);
    // No filler: nothing to make, whatever is asked.
    let conv = |own| {
        let id = new_conversation(&w, own);
        block_on(w.store.conversation(&id)).unwrap().unwrap()
    };
    assert!(!conv(None).own_working_folder);
    assert!(!conv(Some(true)).own_working_folder);

    add_plugins(&w, &[("wt", true)]);
    assert!(!WorkspaceSettings::default().own_working_folder_by_default);
    assert!(!conv(None).own_working_folder, "off by default");
    assert!(!conv(Some(false)).own_working_folder);
    assert!(conv(Some(true)).own_working_folder);

    let on = SettingsPatch {
        own_working_folder_by_default: Some(true),
        ..Default::default()
    };
    let settings = block_on(w.engine.set_settings(&w.slug, &on)).unwrap();
    assert!(settings.own_working_folder_by_default);
    assert!(conv(None).own_working_folder, "the setting is the default");
    assert!(
        !conv(Some(false)).own_working_folder,
        "the asked choice wins"
    );

    // A plugin added that does not fill the slot is no filler.
    add_plugins(&w, &[("other", false)]);
    assert!(!conv(Some(true)).own_working_folder);
}

#[test]
fn the_first_plugin_added_that_fills_the_slot_is_the_filler() {
    let mut w = world();
    set_folder(&w);
    add_plugins(&w, &[("plain", false), ("first", true), ("second", true)]);
    w.conv = new_conversation(&w, Some(true));
    w.plugins.push_handler(Ok(made(".papote/work/a")));
    w.provider.push_text("ok");
    w.send("hi");
    let calls = w.plugins.handler_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "first");
    assert_eq!(w.conversation().working_folder.unwrap().plugin, "first");
}

#[test]
fn the_folder_is_made_before_the_first_turn_and_kept_with_the_conversation() {
    let w = with_filler();
    w.plugins.push_handler(Ok(made(".papote/work/fix-it")));
    w.provider.push_text("done");
    let run = w.send("Fix it.\nMore.");

    let calls = w.plugins.handler_calls();
    assert_eq!(calls.len(), 1);
    let (plugin, handler, args) = &calls[0];
    assert_eq!(
        (plugin.as_str(), handler.as_str()),
        ("wt", "worktree.create")
    );
    assert_eq!(args["conversation"], json!(w.conv));
    // The title the first message gave: its first line, without the final full stop.
    assert_eq!(args["title"], "Fix it");
    assert_eq!(args["workspaceFolder"], root().display().to_string());
    // A slow call by nature: its own, longer timeout.
    assert_eq!(
        w.plugins.handler_timeouts(),
        [("worktree.create".to_owned(), Duration::from_secs(60))]
    );

    let saved = block_on(w.store.conversation(&w.conv)).unwrap().unwrap();
    assert_eq!(
        saved.working_folder,
        Some(Box::new(WorkingFolder {
            plugin: "wt".into(),
            path: ".papote/work/fix-it".into(),
            label: "worktree .papote/work/fix-it".into(),
            details: Some("Based on **main**".into()),
        }))
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.provider.requests().len(), 1, "the model was asked once");

    // The next turn finds it again: it may have been removed meanwhile.
    w.plugins.push_handler(Ok(made(".papote/work/fix-it")));
    w.provider.push_text("again");
    w.send("More.");
    assert_eq!(methods(&w), ["worktree.create", "worktree.resolve"]);
}

#[test]
fn without_the_choice_no_folder_is_made_and_tools_get_the_workspace_folder() {
    let mut w = with_filler();
    w.conv = new_conversation(&w, Some(false));
    w.plugins.set_tools(vec![dice_tool()]);
    w.plugins.push(Ok(plain_outcome()));
    w.provider
        .push_tool_call("toolu_1", "demo__roll_dice", json!({}));
    w.provider.push_text("ok");
    w.send("Roll.");
    assert!(w.plugins.handler_calls().is_empty());
    assert_eq!(w.conversation().working_folder, None);
    assert_eq!(w.plugins.tool_folders(), [Some(root())]);
}

#[test]
fn tools_get_the_conversations_own_folder_on_every_call() {
    let w = with_filler();
    w.plugins.set_tools(vec![dice_tool()]);
    w.plugins.push_handler(Ok(made(".papote/work/a")));
    w.plugins.push(Ok(plain_outcome()));
    w.plugins.push(Ok(plain_outcome()));
    w.provider
        .push_tool_call("toolu_1", "demo__roll_dice", json!({}));
    w.provider
        .push_tool_call("toolu_2", "demo__roll_dice", json!({}));
    w.provider.push_text("ok");
    w.send("Roll twice.");
    let own = root().join(".papote").join("work").join("a");
    assert_eq!(w.plugins.tool_folders(), [Some(own.clone()), Some(own)]);
}

#[test]
fn a_plugin_tool_call_is_told_the_conversations_title() {
    let w = with_filler();
    w.plugins.set_tools(vec![dice_tool()]);
    w.plugins.push_handler(Ok(made(".papote/work/a")));
    w.plugins.push(Ok(plain_outcome()));
    w.provider
        .push_tool_call("toolu_1", "demo__roll_dice", json!({}));
    w.provider.push_text("ok");
    w.send("Roll.");
    assert_eq!(w.plugins.tool_titles(), [w.conversation().title]);
}

#[test]
fn a_failed_create_stops_the_turn_on_a_card_and_retry_makes_the_folder() {
    let w = with_filler();
    w.plugins.push_handler(failing("not a git repository"));
    let run = w.send("Go.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);
    assert!(w.provider.requests().is_empty(), "the turn did not start");
    assert_eq!(w.conversation().working_folder, None);
    let c = card(&w);
    assert_eq!(c.kind(), "working-folder-failed");
    assert_eq!(c.owner, "papote");
    assert_eq!(
        c.fallback,
        "Could not create the working folder (wt): not a git repository"
    );
    let CardBody::WorkingFolderFailed(data) = &c.body else {
        panic!("{c:?}");
    };
    assert_eq!(
        (data.plugin.as_str(), data.message.as_str(), data.gone),
        ("wt", "not a git repository", false)
    );
    let wire = serde_json::to_value(&c).unwrap();
    assert_eq!(wire["kind"], "working-folder-failed");
    assert_eq!(
        wire["data"],
        json!({ "plugin": "wt", "message": "not a git repository" })
    );

    // Retry: `create` again, then the turn starts. A second failure raises a new card.
    w.plugins.push_handler(failing("disk full"));
    let again = answer(&w, WorkingFolderChoice::Retry);
    block_on(w.engine.drive(&again)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let second = card(&w);
    assert_ne!(second.id, c.id);
    assert!(second.fallback.ends_with("disk full"));

    w.plugins.push_handler(Ok(made(".papote/work/ok")));
    w.provider.push_text("done");
    let again = answer(&w, WorkingFolderChoice::Retry);
    block_on(w.engine.drive(&again)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(methods(&w), ["worktree.create"; 3]);
    assert_eq!(
        w.conversation().working_folder.map(|f| f.path),
        Some(".papote/work/ok".into())
    );
    let first = w.cards().into_iter().find(|k| k.id == c.id).unwrap();
    assert_eq!(first.status, Some(CardStatus::Answered));
    assert_eq!(
        first.outcome,
        Some(CardOutcome::Choice(ChoiceOutcome {
            choice: Choice::Retried,
            model: None,
        }))
    );
}

#[test]
fn work_in_the_workspace_folder_starts_the_turn_there_for_this_conversation_only() {
    let w = with_filler();
    w.plugins.set_tools(vec![dice_tool()]);
    w.plugins.push_handler(failing("no git"));
    let run = w.send("Go.");
    w.plugins.push(Ok(plain_outcome()));
    w.provider
        .push_tool_call("toolu_1", "demo__roll_dice", json!({}));
    w.provider.push_text("ok");
    let again = answer(&w, WorkingFolderChoice::WorkspaceFolder);
    block_on(w.engine.drive(&again)).unwrap();

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let conv = w.conversation();
    assert!(!conv.own_working_folder);
    assert_eq!(conv.working_folder, None);
    assert_eq!(methods(&w), ["worktree.create"], "no second try");
    assert_eq!(w.plugins.tool_folders(), [Some(root())]);
    let settled = w.cards().pop().unwrap();
    assert_eq!(
        settled.outcome,
        Some(CardOutcome::Choice(ChoiceOutcome {
            choice: Choice::WorkspaceFolder,
            model: None,
        }))
    );
    assert_eq!(
        serde_json::to_value(&settled.outcome).unwrap(),
        json!({ "choice": "workspace-folder" })
    );
    // Only this conversation: the next one that asks still gets one.
    let next = new_conversation(&w, Some(true));
    let next = block_on(w.store.conversation(&next)).unwrap().unwrap();
    assert!(next.own_working_folder);
}

#[test]
fn nothing_is_made_when_the_workspace_has_no_folder_to_make_it_in() {
    let mut w = world();
    add_plugins(&w, &[("wt", true)]);
    w.conv = new_conversation(&w, Some(true));
    let run = w.send("Go.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(w.plugins.handler_calls().is_empty());
    assert!(card(&w).fallback.contains("no folder"));
}

#[test]
fn a_path_the_core_refuses_is_a_failure() {
    for bad in ["/etc", "C:/x", "../up", "a/../../b", "a\\b", ""] {
        let w = with_filler();
        w.plugins.push_handler(Ok(made(bad)));
        let run = w.send("Go.");
        assert_eq!(w.turn(&run).status, TurnStatus::Waiting, "{bad:?}");
        assert_eq!(w.conversation().working_folder, None, "{bad:?}");
        assert!(card(&w).fallback.contains("path"), "{bad:?}");
    }
    // A missing label or path is one too.
    for body in [json!({ "path": "a" }), json!({ "label": "x" }), json!("a")] {
        let w = with_filler();
        w.plugins.push_handler(Ok(body.clone()));
        let run = w.send("Go.");
        assert_eq!(w.turn(&run).status, TurnStatus::Waiting, "{body}");
    }
}
