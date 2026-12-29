//! `papote.restart_plugin` over [`FakePlugins`](crate::plugin::fake::FakePlugins): a plugin
//! added to the workspace is restarted through the host, and the result says how it stood
//! before; a plugin not added, one without a backend and bad params are refused before any card
//! and restart nothing; the conversation's level decides whether the person is asked first
//! (of Papote's four, only *Ask every* asks); outside a workspace the tool does not exist.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::approval_levels::{LevelStore, MemoryLevels};
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::ids::WorkspaceSlug;
use crate::permission_items::{ApprovalLevel, Item, Preset, Rule, SizeCondition, State};
use crate::plugin::PluginHost;
use crate::plugin::added::PluginGrant;
use crate::plugin::manifest::parse;
use crate::plugin::names::PluginId;
use crate::plugin::view::PluginsSnapshot;
use crate::restart_plugin::{RESTART_PLUGIN_ACT, no_process, not_added};
use crate::store::Store;
use crate::time::Timestamp;
use serde_json::{Value, json};
use std::sync::Arc;

const RESTART: &str = "papote__restart_plugin";

fn grant(id: &str) -> PluginGrant {
    let manifest = json!({ "id": id, "name": "Demo", "version": "1.0.0", "api": 1 });
    PluginGrant::of(&parse(&manifest.to_string()).unwrap(), Timestamp(0))
}

/// The host says `demo` is in `state`.
fn in_state(w: &World, state: &str) {
    let view = json!({
        "id": "demo", "name": "Demo", "version": "1.0.0", "description": "",
        "keywords": [], "warnings": [], "added": null, "host": [], "unusableHere": [],
        "requiredBy": [], "state": state, "error": null, "tabs": [], "status": [],
        "cards": [], "panes": [], "commands": [], "menus": [], "viewers": [], "search": [],
        "links": [], "workspaceHas": {}, "settings": null
    });
    let snapshot: PluginsSnapshot =
        serde_json::from_value(json!({ "plugins": { "demo": view } })).unwrap();
    w.plugins.set_snapshot(snapshot);
}

/// A world whose workspace has the plugins `demo` and `files` added, in the store and in the
/// host, `demo` being in `state`.
fn world_with(state: &str) -> World {
    let w = world();
    let added = vec![grant("demo"), grant("files")];
    block_on(w.store.set_added_plugins(&w.slug, added.clone())).unwrap();
    w.plugins.set_added(&w.slug, added);
    in_state(&w, state);
    w
}

fn mode(w: &World, approval_mode: ApprovalMode) {
    let patch = ChoicePatch {
        approval_mode: Some(approval_mode),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
}

/// A world as [`world_with`], on a level of the person's own: Papote's *Never ask* with one
/// more rule, the tool's act set to `state`.
fn world_on_custom(state: State) -> World {
    let mut w = world_with("running");
    let store = Arc::new(MemoryLevels::default());
    w.engine = w.restarted().with_levels(store.clone());
    let mut level = ApprovalLevel::preset(Preset::NeverAsk);
    level.id = "custom".into();
    level.name = "Custom".into();
    level.rules.insert(
        0,
        Rule {
            item: Item::parse(RESTART_PLUGIN_ACT).unwrap(),
            size: SizeCondition::Any,
            state,
            once_a_turn: false,
        },
    );
    block_on(store.save_level(&w.scope(), &level)).unwrap();
    mode(&w, ApprovalMode::new("custom").unwrap());
    w
}

/// The agent calls the tool with `input` as the call `id`, then says "Done.".
fn call(w: &World, id: &str, input: Value) -> crate::ids::RunId {
    w.provider.push_tool_call(id, RESTART, input);
    w.provider.push_text("Done.");
    w.send("Go.")
}

fn demo() -> Value {
    json!({ "plugin": "demo" })
}

fn confirmations(w: &World) -> usize {
    w.cards()
        .iter()
        .filter(|c| matches!(c.body, CardBody::Confirmation(_)))
        .count()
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

fn restarts_of_demo(slug: &WorkspaceSlug) -> Vec<(WorkspaceSlug, String)> {
    vec![(slug.clone(), "demo".to_owned())]
}

fn ids(list: &[&str]) -> Vec<PluginId> {
    list.iter().map(|id| PluginId::parse(id).unwrap()).collect()
}

// ---- The restart ----

#[test]
fn an_added_plugin_restarts_and_the_result_says_it_was_running() {
    let w = world_with("running");
    let run = call(&w, "toolu_1", demo());

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(confirmations(&w), 0, "the default level does not ask");
    assert_eq!(w.plugins.restarts(), restarts_of_demo(&w.slug));
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "Plugin demo restarted: it was running, its process was stopped and a new one \
             started. Work under way in it was cut. (Not asked: your approval level lets this \
             through.)"
                .into(),
            false
        )
    );
}

#[test]
fn a_plugin_that_was_not_running_is_started_and_a_failed_one_starts_again() {
    let w = world_with("stopped-idle");
    call(&w, "toolu_1", json!({ "plugin": " demo " }));
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error, "{text}");
    assert!(
        text.starts_with(
            "Plugin demo started: it was not running (stopped after being idle), so there was \
             no process to stop."
        ),
        "{text}"
    );

    in_state(&w, "failed");
    call(&w, "toolu_2", demo());
    let (text, is_error) = result_of(&w, "toolu_2");
    assert!(!is_error, "{text}");
    assert!(
        text.starts_with("Plugin demo restarted: it had failed, and it started again."),
        "{text}"
    );
    assert_eq!(w.plugins.restarts().len(), 2);
}

#[test]
fn a_start_that_fails_is_the_error_result() {
    // The store has the plugin and the host does not: its restart fails, as a start would.
    let w = world_with("running");
    w.plugins.set_added(&w.slug, Vec::new());
    call(&w, "toolu_1", demo());
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error, "{text}");
    assert!(
        text.starts_with("Plugin demo did not start again: it was running."),
        "{text}"
    );
    assert!(text.contains("not found: plugin demo"), "{text}");
    assert!(w.plugins.restarts().is_empty());
}

// ---- Refusals before any card ----

#[test]
fn a_plugin_not_added_to_the_workspace_is_refused() {
    let w = world_with("running");
    mode(&w, ApprovalMode::AskEvery);
    for (id, asked) in [
        ("toolu_1", "git"),
        ("toolu_2", "papote"),
        ("toolu_3", "../x"),
    ] {
        call(&w, id, json!({ "plugin": asked }));
        assert_eq!(
            result_of(&w, id),
            (not_added(asked, &ids(&["demo", "files"])), true),
            "{asked}"
        );
    }
    assert_eq!(confirmations(&w), 0, "refused before any card");
    assert!(w.plugins.restarts().is_empty());
}

#[test]
fn bad_params_are_refused() {
    let w = world_with("running");
    mode(&w, ApprovalMode::AskEvery);
    for (id, input) in [
        ("toolu_1", json!({})),
        ("toolu_2", json!({ "plugin": "" })),
        ("toolu_3", json!({ "plugin": "demo", "workspace": "other" })),
        ("toolu_4", json!({ "plugin": ["demo"] })),
    ] {
        call(&w, id, input);
        let (text, is_error) = result_of(&w, id);
        assert!(is_error, "{id}: {text}");
        assert!(text.starts_with("invalid params: "), "{id}: {text}");
    }
    assert_eq!(confirmations(&w), 0);
    assert!(w.plugins.restarts().is_empty());
}

#[test]
fn a_plugin_without_a_backend_is_refused() {
    let w = world_with("no-backend");
    call(&w, "toolu_1", demo());
    assert_eq!(
        result_of(&w, "toolu_1"),
        (no_process(&PluginId::parse("demo").unwrap()), true)
    );
    assert!(w.plugins.restarts().is_empty());
}

// ---- The approval level ----

#[test]
fn ask_every_asks_first_and_a_confirmed_card_restarts() {
    let w = world_with("running");
    mode(&w, ApprovalMode::AskEvery);
    let run = call(&w, "toolu_1", demo());

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(w.plugins.restarts().is_empty(), "nothing before the answer");
    let data = card_data(&w);
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.why, ConfirmWhy::ChangesWorkspace);
    assert_eq!(data.tool.as_deref(), Some("papote.restart_plugin"));
    assert_eq!(data.action, "Restart the plugin demo");
    assert!(
        data.details.contains("It is running now."),
        "{}",
        data.details
    );

    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(w.plugins.restarts(), restarts_of_demo(&w.slug));
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "Plugin demo restarted: it was running, its process was stopped and a new one \
             started. Work under way in it was cut."
                .into(),
            false
        )
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn a_decline_restarts_nothing() {
    let w = world_with("running");
    mode(&w, ApprovalMode::AskEvery);
    call(&w, "toolu_1", demo());
    answer(&w, ConfirmChoice::Decline, Some("Not now."));
    assert!(w.plugins.restarts().is_empty());
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "The person declined to run papote.restart_plugin. Reason: Not now.".into(),
            true
        )
    );
}

#[test]
fn a_plugin_removed_while_the_card_waited_is_not_restarted() {
    let w = world_with("running");
    mode(&w, ApprovalMode::AskEvery);
    call(&w, "toolu_1", demo());
    block_on(w.store.set_added_plugins(&w.slug, vec![grant("files")])).unwrap();
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(
        result_of(&w, "toolu_1"),
        (not_added("demo", &ids(&["files"])), true)
    );
    assert!(w.plugins.restarts().is_empty());
}

#[test]
fn the_three_other_levels_restart_without_a_card() {
    for level in [
        ApprovalMode::AskLarge,
        ApprovalMode::ImportantOnly,
        ApprovalMode::Never,
    ] {
        let w = world_with("running");
        mode(&w, level.clone());
        let run = call(&w, "toolu_1", demo());
        assert_eq!(w.turn(&run).status, TurnStatus::Completed, "{level}");
        assert_eq!(confirmations(&w), 0, "{level}");
        assert_eq!(w.plugins.restarts(), restarts_of_demo(&w.slug), "{level}");
        let (text, is_error) = result_of(&w, "toolu_1");
        assert!(!is_error, "{level}: {text}");
        assert!(text.ends_with("lets this through.)"), "{level}: {text}");
    }
}

#[test]
fn restarting_a_plugin_with_a_native_backend_is_large_and_asks_where_large_asks() {
    // Every level that asks at all: *Only most important* lets small and medium acts through,
    // not large ones.
    for level in [ApprovalMode::AskLarge, ApprovalMode::ImportantOnly] {
        let w = world_with("running");
        let mut native = grant("demo");
        native.backend = crate::plugin::manifest::BackendKind::Native;
        native.power = true;
        let added = vec![native, grant("files")];
        block_on(w.store.set_added_plugins(&w.slug, added.clone())).unwrap();
        w.plugins.set_added(&w.slug, added);
        mode(&w, level.clone());
        let run = call(&w, "toolu_1", demo());
        // The same call on a sandboxed plugin goes through at this level (see above): not here.
        assert_eq!(w.turn(&run).status, TurnStatus::Waiting, "{level}");
        assert!(w.plugins.restarts().is_empty(), "nothing before the answer");
        assert_eq!(card_data(&w).tool.as_deref(), Some("papote.restart_plugin"));
        answer(&w, ConfirmChoice::Confirm, None);
        assert_eq!(w.plugins.restarts(), restarts_of_demo(&w.slug), "{level}");
    }
}

#[test]
fn a_rule_naming_the_tool_makes_a_level_ask_or_deny() {
    let w = world_on_custom(State::Ask);
    let run = call(&w, "toolu_1", demo());
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(confirmations(&w), 1);
    assert!(w.plugins.restarts().is_empty());
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(w.plugins.restarts(), restarts_of_demo(&w.slug));

    let w = world_on_custom(State::Deny);
    let run = call(&w, "toolu_1", demo());
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(confirmations(&w), 0);
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "refused by the agent's approval level: it may not restart demo here".into(),
            true
        )
    );
    assert!(w.plugins.restarts().is_empty());

    let w = world_on_custom(State::Allow);
    call(&w, "toolu_1", demo());
    assert_eq!(confirmations(&w), 0);
    assert_eq!(w.plugins.restarts(), restarts_of_demo(&w.slug));
}

// ---- Where it is offered ----

#[test]
fn outside_a_workspace_the_tool_does_not_exist() {
    let w = world_with("running");
    let conv = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    let w = World { conv, ..w };
    w.provider.push_text("Hi.");
    w.send("Hello");
    let offered: Vec<String> = w
        .provider
        .requests()
        .pop()
        .unwrap()
        .tools
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert!(!offered.contains(&RESTART.to_owned()), "{offered:?}");

    call(&w, "toolu_1", demo());
    assert_eq!(
        result_of(&w, "toolu_1"),
        ("unknown tool: papote.restart_plugin".into(), true)
    );
    assert_eq!(confirmations(&w), 0);
    assert!(w.plugins.restarts().is_empty());
}

#[test]
fn in_a_workspace_the_tool_is_offered_with_its_one_parameter() {
    let w = world_with("running");
    w.provider.push_text("Hi.");
    w.send("Hello");
    let tools = w.provider.requests().pop().unwrap().tools;
    let tool = tools
        .iter()
        .find(|t| t.name == RESTART)
        .unwrap_or_else(|| panic!("not offered: {tools:?}"));
    assert_eq!(tool.input_schema["required"], json!(["plugin"]));
    assert_eq!(tool.input_schema["additionalProperties"], false);
    assert!(tool.description.contains("is cut"), "{}", tool.description);
}
