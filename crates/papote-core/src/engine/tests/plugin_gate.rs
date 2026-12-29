//! The confirmation gate on a plugin's tools: a tool its manifest marks in `confirm` is held on
//! a `confirmation` card (`source: "gate"`) and runs only once the person confirms; a decline
//! never runs it and gives the call an error with the reason. Any other tool of a plugin added
//! to the workspace is held on its first use there until the person allows it.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmSource, ConfirmWhy};
use crate::conversation::TurnStatus;
use crate::engine::core_tools::NEVER_ASKS_CONFIRMED;
use crate::engine::gate::FIRST_USE_NOTE;
use crate::fakes::block_on;
use crate::plugin::added::{Found, PluginGrant};
use crate::plugin::manifest::parse;
use crate::plugin::mcp::ToolOutcome;
use crate::store::Store;
use crate::time::Timestamp;
use serde_json::json;

/// A plugin `dash` with one removal, one reversible edit and one read.
pub(super) fn dash_found(w: &World) -> crate::plugin::manifest::Manifest {
    let m = parse(
        &json!({ "id": "dash", "name": "Dash", "version": "1.0.0", "api": 1,
            "tools": ["remove_todo", "add_todo", "list"],
            "confirm": { "remove_todo": "hard-to-undo", "add_todo": "changes-workspace" } })
        .to_string(),
    )
    .unwrap();
    w.plugins.set_found(Found {
        valid: vec![m.clone()],
        refused: Default::default(),
    });
    m
}

pub(super) fn ran(text: &str) -> ToolOutcome {
    ToolOutcome {
        content: text.into(),
        is_error: false,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }
}

pub(super) fn answer(w: &World, choice: ConfirmChoice, reason: Option<&str>) {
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

#[test]
fn a_marked_tool_waits_for_the_card_and_runs_once_confirmed() {
    let w = world();
    dash_found(&w);
    w.plugins.push(Ok(ran("Removed t_1.")));
    let input = json!({ "panel": "p_1", "todo": "t_1" });
    w.provider
        .push_tool_call("toolu_1", "dash__remove_todo", input.clone());
    w.provider.push_text("Removed.");
    let run = w.send("Remove that todo.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(
        w.plugins.calls().is_empty(),
        "nothing runs before the answer"
    );
    let card = w.pending_card();
    assert_eq!(card.kind(), "confirmation");
    assert_eq!(
        card.tool_call_id.as_ref().map(|t| t.0.as_str()),
        Some("toolu_1")
    );
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.tool.as_deref(), Some("dash.remove_todo"));
    assert_eq!(data.why, ConfirmWhy::HardToUndo);
    assert_eq!(data.action, "Dash: remove_todo");
    assert!(
        data.details.contains("\"todo\": \"t_1\""),
        "{}",
        data.details
    );
    assert_eq!(
        card.fallback,
        "Confirmation: Dash: remove_todo (hard-to-undo)"
    );

    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(
        w.plugins.calls(),
        [("dash".into(), "remove_todo".into(), input)]
    );
    assert_eq!(result_of(&w, "toolu_1"), ("Removed t_1.".into(), false));
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn a_decline_never_runs_the_tool_and_gives_the_reason() {
    let w = world();
    dash_found(&w);
    w.provider.push_tool_call(
        "toolu_1",
        "dash__remove_todo",
        json!({ "panel": "p_1", "todo": "t_1" }),
    );
    w.provider.push_text("Kept it.");
    let run = w.send("Remove that todo.");

    answer(&w, ConfirmChoice::Decline, Some("I still need it."));
    assert!(w.plugins.calls().is_empty());
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "The person declined to run dash.remove_todo. Reason: I still need it.".into(),
            true
        )
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn changes_workspace_asks_on_every_call_and_an_unmarked_tool_never() {
    let w = world();
    dash_found(&w);
    w.plugins.push(Ok(ran("[]")));
    w.plugins.push(Ok(ran("Added t_1.")));
    w.plugins.push(Ok(ran("Added t_2.")));
    w.provider
        .push_tool_call("toolu_1", "dash__list", json!({}));
    w.provider
        .push_tool_call("toolu_2", "dash__add_todo", json!({ "text": "a" }));
    w.provider
        .push_tool_call("toolu_3", "dash__add_todo", json!({ "text": "b" }));
    w.provider.push_text("Added both.");
    let run = w.send("Add two todos.");

    assert_eq!(w.plugins.calls().len(), 1, "the read ran without a card");
    let wire = serde_json::to_value(w.pending_card()).unwrap();
    assert_eq!(wire["data"]["why"], "changes-workspace");
    assert_eq!(wire["data"]["source"], "gate");
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(
        w.turn(&run).status,
        TurnStatus::Waiting,
        "the second call asks too"
    );
    assert_eq!(w.plugins.calls().len(), 2);
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(w.plugins.calls().len(), 3);
    assert_eq!(result_of(&w, "toolu_3"), ("Added t_2.".into(), false));
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let gates = w
        .cards()
        .into_iter()
        .filter(|c| c.kind() == "confirmation")
        .count();
    assert_eq!(gates, 2);
}

fn set_mode(w: &World, mode: ApprovalMode) {
    let patch = ChoicePatch {
        approval_mode: Some(mode),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
}

#[test]
fn important_only_still_asks_for_a_marked_tool() {
    let w = world();
    dash_found(&w);
    set_mode(&w, ApprovalMode::ImportantOnly);
    w.provider
        .push_tool_call("toolu_1", "dash__remove_todo", json!({ "todo": "t_1" }));
    w.provider.push_text("Asked.");
    let run = w.send("Remove it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(w.plugins.calls().is_empty());
    assert_eq!(w.pending_card().kind(), "confirmation");
}

#[test]
fn never_runs_a_marked_tool_and_confirm_without_a_card() {
    let w = world();
    dash_found(&w);
    set_mode(&w, ApprovalMode::Never);
    w.plugins.push(Ok(ran("Removed t_1.")));
    w.provider
        .push_tool_call("toolu_1", "dash__remove_todo", json!({ "todo": "t_1" }));
    w.provider.push_tool_call(
        "toolu_2",
        "papote__confirm",
        json!({ "action": "Delete the release", "details": "v1.2", "why": "hard-to-undo" }),
    );
    w.provider.push_text("Done.");
    let run = w.send("Remove it, then delete the release.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.plugins.calls().len(), 1);
    assert_eq!(result_of(&w, "toolu_1"), ("Removed t_1.".into(), false));
    assert_eq!(
        result_of(&w, "toolu_2"),
        (NEVER_ASKS_CONFIRMED.into(), false)
    );
    assert!(w.cards().iter().all(|c| c.kind() != "confirmation"));
}

/// `dash` found, as [`dash_found`], and added to the workspace with `allowed` tools allowed.
fn dash_added(w: &World, allowed: &[&str]) {
    let m = dash_found(w);
    let mut grant = PluginGrant::of(&m, Timestamp(0));
    grant.allowed_tools = allowed.iter().map(|t| (*t).to_owned()).collect();
    block_on(w.store.set_added_plugins(&w.slug, vec![grant])).unwrap();
}

fn allowed_tools(w: &World) -> Vec<String> {
    block_on(w.store.added_plugins(&w.slug)).unwrap()[0]
        .allowed_tools
        .iter()
        .cloned()
        .collect()
}

#[test]
fn an_unmarked_tool_asks_on_its_first_use_and_always_allow_records_it() {
    let w = world();
    dash_added(&w, &[]);
    w.plugins.push(Ok(ran("[]")));
    w.plugins.push(Ok(ran("[t_1]")));
    w.provider
        .push_tool_call("toolu_1", "dash__list", json!({}));
    w.provider.push_text("Listed.");
    let run = w.send("List the todos.");

    // The plugin did not mark it, yet it waits: the person decides, not the plugin.
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(w.plugins.calls().is_empty());
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.why, ConfirmWhy::FirstUse);
    assert!(data.first_use);
    assert_eq!(data.tool.as_deref(), Some("dash.list"));
    assert!(data.details.contains(FIRST_USE_NOTE), "{}", data.details);
    let wire = serde_json::to_value(&card).unwrap();
    assert_eq!(wire["data"]["firstUse"], true);
    assert_eq!(wire["data"]["why"], "first-use");

    answer(&w, ConfirmChoice::AlwaysAllow, None);
    assert_eq!(w.plugins.calls().len(), 1);
    assert_eq!(result_of(&w, "toolu_1"), ("[]".into(), false));
    assert_eq!(allowed_tools(&w), ["list"]);

    // From now on it runs without a card in this workspace.
    w.provider
        .push_tool_call("toolu_2", "dash__list", json!({}));
    w.provider.push_text("Again.");
    let again = w.send("And again.");
    assert_eq!(w.turn(&again).status, TurnStatus::Completed);
    assert_eq!(w.plugins.calls().len(), 2);
}

#[test]
fn allow_once_runs_the_call_and_the_next_asks_again() {
    let w = world();
    dash_added(&w, &[]);
    w.plugins.push(Ok(ran("[]")));
    w.provider
        .push_tool_call("toolu_1", "dash__list", json!({}));
    w.provider
        .push_tool_call("toolu_2", "dash__list", json!({}));
    w.provider.push_text("Listed twice.");
    let run = w.send("List twice.");
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(w.plugins.calls().len(), 1);
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting, "the second asks");
    assert!(allowed_tools(&w).is_empty());
}

#[test]
fn a_marked_tool_asks_every_time_even_once_allowed_and_offers_no_always_allow() {
    let w = world();
    dash_added(&w, &["remove_todo"]);
    w.provider
        .push_tool_call("toolu_1", "dash__remove_todo", json!({ "todo": "t_1" }));
    w.provider.push_text("Asked.");
    w.send("Remove it.");
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation")
    };
    assert_eq!(data.why, ConfirmWhy::HardToUndo);
    assert!(!data.first_use);
    let always = CardAnswer::Confirmation {
        choice: ConfirmChoice::AlwaysAllow,
        reason: None,
        typed: None,
        pick: None,
        options: None,
    };
    assert!(block_on(w.engine.answer_card(&card.id, &always)).is_err());
}

#[test]
fn an_allowed_tool_and_never_mode_ask_nothing() {
    let w = world();
    dash_added(&w, &["list"]);
    w.plugins.push(Ok(ran("[]")));
    w.provider
        .push_tool_call("toolu_1", "dash__list", json!({}));
    w.provider.push_text("Listed.");
    let run = w.send("List.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);

    let w = world();
    dash_added(&w, &[]);
    set_mode(&w, ApprovalMode::Never);
    w.plugins.push(Ok(ran("[]")));
    w.provider
        .push_tool_call("toolu_1", "dash__list", json!({}));
    w.provider.push_text("Listed.");
    let run = w.send("List.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().iter().all(|c| c.kind() != "confirmation"));
}

#[test]
fn a_call_with_no_arguments_says_so_on_the_card() {
    let w = world();
    dash_found(&w);
    w.provider
        .push_tool_call("toolu_1", "dash__remove_todo", json!({}));
    w.provider.push_text("Asked.");
    w.send("Remove it.");
    let CardBody::Confirmation(data) = w.pending_card().body else {
        panic!("not a confirmation")
    };
    assert_eq!(data.details, "No arguments.");
}

#[test]
fn hidden_characters_in_the_arguments_are_shown_as_escapes() {
    let w = world();
    dash_found(&w);
    let input = json!({ "todo": "t_1\u{202E}gnp.exe", "panel": "p\u{200B}1" });
    w.provider
        .push_tool_call("toolu_1", "dash__remove_todo", input);
    w.provider.push_text("Removed.");
    w.send("Remove that todo.");
    let CardBody::Confirmation(data) = w.pending_card().body else {
        panic!("not a confirmation")
    };
    assert!(
        data.details.contains("t_1\\u{202E}gnp.exe"),
        "{}",
        data.details
    );
    assert!(data.details.contains("p\\u{200B}1"), "{}", data.details);
    assert!(!data.details.contains(['\u{202E}', '\u{200B}']));
}

#[test]
fn an_allow_does_not_run_a_tool_denied_while_its_card_waited() {
    use crate::approval_levels::{LevelScope, MemoryLevels};
    use crate::permission_items::Item;
    use std::sync::Arc;
    let mut w = world();
    dash_added(&w, &[]);
    w.engine = w.restarted().with_levels(Arc::new(MemoryLevels::default()));
    set_mode(&w, ApprovalMode::AskEvery);
    w.provider
        .push_tool_call("toolu_1", "dash__remove_todo", json!({ "todo": "t_1" }));
    w.provider.push_text("Refused.");
    let run = w.send("Remove it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);

    let scope = LevelScope::Workspace(w.slug.clone());
    let deny = vec![Item::parse("tool:dash.remove_todo").unwrap()];
    block_on(w.engine.save_always_deny(&scope, deny)).unwrap();
    answer(&w, ConfirmChoice::Confirm, None);

    assert!(w.plugins.calls().is_empty(), "the denied tool never ran");
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error && text.contains("not allowed here"), "{text}");
}

#[test]
fn the_persons_risk_sizes_row_overrides_a_tool_size_the_manifest_understates() {
    use crate::approval_levels::MemoryLevels;
    use crate::permission_items::{Item, Size, SizeRow};
    use std::sync::Arc;
    // `dash` declares `list` small (it says nothing) and the person allowed it in the
    // workspace; their table says it is large, so "Ask for shells" asks before it runs.
    let mut w = world();
    dash_added(&w, &["list"]);
    w.engine = w.restarted().with_levels(Arc::new(MemoryLevels::default()));
    let row = SizeRow {
        item: Item::parse("tool:dash.list").unwrap(),
        size: Size::Large,
    };
    block_on(w.engine.save_risk_sizes(vec![row])).unwrap();
    set_mode(&w, ApprovalMode::AskLarge);
    w.provider
        .push_tool_call("toolu_1", "dash__list", json!({}));
    w.provider.push_text("Asked.");
    let run = w.send("List.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(
        w.plugins.calls().is_empty(),
        "nothing runs before the answer"
    );
    assert_eq!(w.pending_card().kind(), "confirmation");
}
