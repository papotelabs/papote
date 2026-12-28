//! `papote.get_global_settings` and `papote.set_global_settings`: a change waits on the gate's
//! card and is applied through the port once confirmed; a decline changes nothing; a level
//! that allows the areas it touches applies it at once, one that denies an area refuses it; an
//! unknown name is refused with the valid ones and shows no card; a step the server refuses
//! says what was changed before it; outside any workspace the tools are served too.

use super::confirm_notify::result_of;
use super::request_tool::{custom, world_of};
use super::{World, world};
use crate::agent_file::Tier;
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmSource, ConfirmWhy};
use crate::conversation::TurnStatus;
use crate::experimental::ExperimentalFlags;
use crate::fakes::block_on;
use crate::global_settings::{FakeGlobalSettings, NO_GLOBAL_SETTINGS};
use crate::permission_items::State;
use serde_json::{Value, json};
use std::sync::Arc;

const SET: &str = "papote__set_global_settings";
const GET: &str = "papote__get_global_settings";

/// `w` with Papote's settings kept in memory, over its engine's providers.
fn with_settings(mut w: World) -> (World, Arc<FakeGlobalSettings>) {
    let settings = Arc::new(FakeGlobalSettings::new(w.engine.provider_set()));
    w.engine = w.engine.with_global_settings(settings.clone());
    (w, settings)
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

fn never_ask(w: &World) {
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
}

#[test]
fn a_change_waits_for_the_card_and_is_applied_through_the_port_once_confirmed() {
    let (w, settings) = with_settings(world());
    let input =
        json!({ "experimental": { "mcpServers": true }, "general": { "autoTitle": false } });
    w.provider.push_tool_call("toolu_1", SET, input);
    w.provider.push_text("Set.");
    let run = w.send("Turn MCP servers on and stop titling my conversations.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(settings.applied().is_empty(), "nothing before the answer");
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.why, ConfirmWhy::OutsideWorkspace);
    assert_eq!(data.tool.as_deref(), Some("papote.set_global_settings"));
    assert_eq!(data.action, "Change Papote's settings");
    for row in [
        "| experimental.mcpServers | off | on |",
        "| general.autoTitle | on | off |",
    ] {
        assert!(data.details.contains(row), "{row}: {}", data.details);
    }

    answer(&w, ConfirmChoice::Confirm, None);
    assert!(settings.flags().mcp_servers);
    assert_eq!(settings.general().auto_title, Some(false));
    // Through the port, one setting at a time: the server tells its windows of each.
    assert_eq!(settings.applied(), ["flag mcpServers on", "general"]);
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "Papote's settings changed: experimental.mcpServers off → on, general.autoTitle on \
             → off."
                .into(),
            false
        )
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn a_decline_changes_nothing() {
    let (w, settings) = with_settings(world());
    let input = json!({ "experimental": { "updates": false } });
    w.provider.push_tool_call("toolu_1", SET, input);
    w.provider.push_text("Left it.");
    w.send("Stop looking for updates.");
    answer(&w, ConfirmChoice::Decline, Some("Not now."));
    assert_eq!(settings.flags(), ExperimentalFlags::default());
    assert!(settings.applied().is_empty());
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "The person declined to run papote.set_global_settings. Reason: Not now.".into(),
            true
        )
    );
}

#[test]
fn an_unknown_name_is_refused_with_the_valid_ones_and_shows_no_card() {
    let (w, settings) = with_settings(world());
    let tier = |tier: &str, model: &str| {
        json!({ "providers": { "tiers": [
            { "provider": "fake", "tier": tier, "model": model } ] } })
    };
    for (id, input) in [
        ("t1", json!({ "experimental": { "teleport": true } })),
        ("t2", json!({ "providers": { "default": "openai" } })),
        ("t3", tier("best", "gpt-9")),
        ("t4", tier("smartest", "fake-small")),
        (
            "t5",
            json!({ "general": { "autoTitleModel": "fake/gpt-9" } }),
        ),
        (
            "t6",
            json!({ "general": { "newWorkspacesFolder": "\\\\host\\share" } }),
        ),
        ("t7", json!({})),
        ("t8", json!({ "appearance": { "theme": "dark" } })),
    ] {
        w.provider.push_tool_call(id, SET, input);
    }
    w.provider.push_text("Cannot.");
    let run = w.send("Change Papote's settings.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    assert!(settings.applied().is_empty());
    let refused = |id: &str| {
        let (text, is_error) = result_of(&w, id);
        assert!(is_error, "{id}: {text}");
        text
    };
    assert_eq!(
        refused("t1"),
        "unknown experimental feature \"teleport\"; the features: remoteMarketplace, updates, \
         experimentalPlugins, mcpServers, connectedAccounts, remoteBackend"
    );
    assert_eq!(
        refused("t2"),
        "unknown provider \"openai\"; the providers that can be the default now: fake"
    );
    assert_eq!(
        refused("t3"),
        "provider \"fake\" has no model \"gpt-9\"; its models: fake-model, fake-small"
    );
    assert_eq!(
        refused("t4"),
        "unknown tier \"smartest\"; the tiers: fast, balanced, best"
    );
    assert_eq!(
        refused("t5"),
        "provider \"fake\" has no model \"gpt-9\"; its models: fake-model, fake-small"
    );
    assert!(refused("t6").contains("network (UNC) path"));
    assert!(refused("t7").starts_with("invalid params: "));
    assert!(refused("t8").starts_with("invalid params: "));
}

#[test]
fn never_ask_applies_at_once_and_the_read_shows_it() {
    let (w, settings) = with_settings(world());
    never_ask(&w);
    let change = json!({ "providers": { "default": "fake", "tiers": [
        { "provider": "fake", "tier": "best", "model": "fake-small" } ] } });
    w.provider.push_tool_call("t1", SET, change.clone());
    w.provider.push_tool_call("t2", SET, change);
    w.provider.push_tool_call("t3", GET, json!({}));
    w.provider.push_text("Done.");
    let run = w.send("Make fake my default, and its best tier the small model.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    assert_eq!(
        result_of(&w, "t1"),
        (
            "Papote's settings changed: providers.default automatic (fake) → fake, \
             providers.tiers.fake.best Papote's default (unmapped) → fake-small. New \
             conversations start with the provider changes; those already started keep what \
             they run on. (Not asked: your approval level lets this through.)"
                .into(),
            false
        )
    );
    assert_eq!(
        result_of(&w, "t2"),
        (
            "Nothing to change: Papote's settings are already these.".into(),
            false
        )
    );
    assert_eq!(settings.saved_default().as_deref(), Some("fake"));
    assert_eq!(
        settings.applied(),
        ["default fake", "tier fake best fake-small"]
    );
    // The engine maps the tier from now on, as after `providers.setTier`.
    let tiers = w.engine.provider_set().tiers().provider("fake");
    assert_eq!(tiers.mapped(Tier::Best), Some("fake-small"));

    let (read, is_error) = result_of(&w, "t3");
    assert!(!is_error, "{read}");
    let read: Value = serde_json::from_str(&read).unwrap();
    assert_eq!(read["experimental"]["updates"], true);
    assert_eq!(read["experimental"]["mcpServers"], false);
    assert_eq!(read["providers"]["default"], "fake");
    assert_eq!(read["providers"]["savedDefault"], "fake");
    let fake = &read["providers"]["list"][0];
    assert_eq!(fake["models"][1]["id"], "fake-small");
    assert_eq!(
        fake["tiers"]["best"],
        json!({ "model": "fake-small", "from": "own" })
    );
    assert_eq!(read["general"]["autoTitle"], true);
    assert_eq!(read["general"]["autoTitleModel"], "fast");
}

#[test]
fn the_level_judges_each_area_the_change_touches() {
    let both = json!({ "experimental": { "mcpServers": true },
        "general": { "autoTitle": false } });
    // One area denied by name, while every other setting may change without asking.
    let deny = custom(&[("settings.change:experimental", State::Deny)]);
    let (w, settings) = with_settings(world_of("helper", "custom", &[deny]).0);
    w.provider.push_tool_call("t1", SET, both.clone());
    w.provider
        .push_tool_call("t2", SET, json!({ "general": { "autoTitle": false } }));
    w.provider.push_text("Half done.");
    let run = w.send("Turn MCP servers on and stop titling.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(
        result_of(&w, "t1"),
        (
            "refused by the agent's approval level: it may not change Papote's experimental \
             settings"
                .into(),
            true
        )
    );
    // The call that leaves the denied area out goes through, unasked.
    assert!(!result_of(&w, "t2").1);
    assert!(w.cards().is_empty());
    assert_eq!(settings.applied(), ["general"]);
    assert!(!settings.flags().mcp_servers);

    // One area asked about: the whole call is held on the card.
    let ask = custom(&[("settings.change:general", State::Ask)]);
    let (w, settings) = with_settings(world_of("helper", "custom", &[ask]).0);
    w.provider.push_tool_call("t1", SET, both);
    w.provider.push_text("Waiting.");
    let run = w.send("Turn MCP servers on and stop titling.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(settings.applied().is_empty());
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(settings.applied(), ["flag mcpServers on", "general"]);
}

#[test]
fn a_step_the_server_refuses_says_what_was_changed_before_it() {
    let (w, settings) = with_settings(world());
    never_ask(&w);
    settings.fail_general("general.json could not be written: the disk is full");
    let input = json!({ "experimental": { "mcpServers": true },
        "general": { "autoTitle": false, "autoTitleModel": "best" } });
    w.provider.push_tool_call("t1", SET, input);
    w.provider.push_text("Half done.");
    w.send("Turn MCP servers on and change the titles.");
    assert_eq!(
        result_of(&w, "t1"),
        (
            "general.autoTitle was not changed: general.json could not be written: the disk is \
             full. Changed before it: experimental.mcpServers off → on. Not tried: \
             general.autoTitleModel."
                .into(),
            true
        )
    );
    assert!(settings.flags().mcp_servers, "the first step stays applied");
}

#[test]
fn outside_any_workspace_the_tools_are_served_too() {
    let (mut w, settings) = with_settings(world());
    w.conv = block_on(w.engine.create_conversation(None, &ChoicePatch::default()))
        .unwrap()
        .id;
    w.provider.push_tool_call("t1", GET, json!({}));
    w.provider.push_tool_call(
        "t2",
        SET,
        json!({ "experimental": { "experimentalPlugins": true } }),
    );
    w.provider.push_text("Set.");
    let run = w.send("Show me the experimental plugins.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let (read, is_error) = result_of(&w, "t1");
    assert!(
        !is_error && read.contains("\"experimentalPlugins\": false"),
        "{read}"
    );
    answer(&w, ConfirmChoice::Confirm, None);
    assert!(settings.flags().experimental_plugins);
    assert!(!result_of(&w, "t2").1);
}

#[test]
fn an_engine_without_the_port_answers_that_the_settings_are_not_available() {
    let w = world();
    w.provider.push_tool_call("t1", GET, json!({}));
    w.provider
        .push_tool_call("t2", SET, json!({ "experimental": { "mcpServers": true } }));
    w.provider.push_text("Cannot.");
    let run = w.send("Turn MCP servers on.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty());
    assert_eq!(result_of(&w, "t1"), (NO_GLOBAL_SETTINGS.into(), true));
    assert_eq!(result_of(&w, "t2"), (NO_GLOBAL_SETTINGS.into(), true));
}
