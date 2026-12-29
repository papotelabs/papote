//! `papote.list_permissions` and `papote.request_permission`: a request is judged as the act
//! `plugin.grant:<plugin>:<item>` by the conversation's level (Allow adds it, Ask shows the gate's
//! card, Deny refuses), and is refused with no card when the plugin is not added, the item is
//! granted already or the person blocked it.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::approval_levels::{LevelStore, MemoryLevels};
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmSource, ConfirmWhy};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::permission_items::{ApprovalLevel, Decision, Item, Preset, Rule, SizeCondition, State};
use crate::plugin::added::PluginGrant;
use crate::plugin::grant_items::GrantOrigin;
use crate::plugin::manifest::BackendKind;
use crate::plugin::names::PluginId;
use crate::plugin::permissions::Permissions;
use crate::store::Store;
use crate::time::Timestamp;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

fn item(text: &str) -> Item {
    Item::parse(text).unwrap()
}

/// A world on the level `mode` whose plugin `demo` is added with `grant` applied to it.
fn world_with(mode: ApprovalMode, grant: impl FnOnce(&mut PluginGrant)) -> World {
    let w = world();
    block_on(w.engine.choose(
        &w.conv,
        &ChoicePatch {
            approval_mode: Some(mode),
            ..Default::default()
        },
    ))
    .unwrap();
    let mut demo = PluginGrant {
        plugin: PluginId::parse("demo").unwrap(),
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
    };
    grant(&mut demo);
    block_on(w.store.set_added_plugins(&w.slug, vec![demo])).unwrap();
    declare_network(&w, "demo", &["https://quay.io"]);
    w
}

/// Makes `plugin`'s manifest, as found, declare `hosts`: a request for a host the manifest
/// never declared is large, so the tests of the level's own size say what the plugin declares.
pub(super) fn declare_network(w: &World, plugin: &str, hosts: &[&str]) {
    let manifest = json!({ "id": plugin, "name": plugin, "version": "1.0.0", "api": 1,
        "permissions": { "network": hosts } });
    w.plugins.set_found(crate::plugin::added::Found {
        valid: vec![crate::plugin::manifest::parse(&manifest.to_string()).unwrap()],
        refused: Default::default(),
    });
}

fn stored(w: &World) -> PluginGrant {
    block_on(w.store.added_plugins(&w.slug)).unwrap().remove(0)
}

fn request(plugin: &str, item: &str) -> Value {
    json!({ "plugin": plugin, "item": item, "reason": "to pull an image" })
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

fn confirmation_cards(w: &World) -> usize {
    w.cards()
        .iter()
        .filter(|c| matches!(c.body, CardBody::Confirmation(_)))
        .count()
}

#[test]
fn an_asked_request_waits_for_the_card_and_is_granted_once_confirmed() {
    let w = world_with(ApprovalMode::ImportantOnly, |_| {});
    w.provider.push_tool_call(
        "toolu_1",
        "papote__request_permission",
        request("demo", "network:https://quay.io"),
    );
    w.provider.push_text("Asked.");
    let run = w.send("Get ready to pull.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(
        stored(&w).granted_items().is_empty(),
        "nothing before the answer"
    );
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.why, ConfirmWhy::GrantsReach);
    assert_eq!(data.tool.as_deref(), Some("papote.request_permission"));
    assert!(data.details.contains("quay.io"), "{}", data.details);
    assert!(
        data.details.contains("to pull an image"),
        "{}",
        data.details
    );

    answer(&w, ConfirmChoice::Confirm, None);
    let grant = stored(&w);
    assert_eq!(
        grant.decide(&crate::permission_items::Act::parse("network:https://quay.io").unwrap()),
        Decision::Granted
    );
    assert_eq!(
        grant.origin_of(&item("network:https://quay.io")),
        GrantOrigin::Person
    );
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error, "{text}");
    assert_eq!(text, "Granted: network:https://quay.io for demo.");
    assert!(!text.contains("Not asked"), "{text}");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn a_decline_adds_nothing() {
    let w = world_with(ApprovalMode::ImportantOnly, |_| {});
    w.provider.push_tool_call(
        "toolu_1",
        "papote__request_permission",
        request("demo", "network:https://quay.io"),
    );
    w.provider.push_text("Left it.");
    w.send("Get ready to pull.");
    answer(&w, ConfirmChoice::Decline, Some("No."));
    assert!(stored(&w).granted_items().is_empty());
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "The person declined to run papote.request_permission. Reason: No.".into(),
            true
        )
    );
}

/// A world on a level of the person's own, `custom`, that is Papote's *Only most important*
/// with a `plugin.grant:*` row set to `state` first, so it can ask, add or refuse a small or
/// medium permission whatever the shipped levels do; it still asks before a host, so the locked
/// rows answer a large one.
fn world_on_custom(state: State) -> World {
    let mut w = world_with(ApprovalMode::Never, |_| {});
    let store = Arc::new(MemoryLevels::default());
    w.engine = w.restarted().with_levels(store.clone());
    let mut level = ApprovalLevel::preset(Preset::OnlyMostImportant);
    level.id = "custom".into();
    level.name = "Custom".into();
    level.rules.insert(
        0,
        Rule {
            item: item("plugin.grant:*"),
            size: SizeCondition::Any,
            state,
            once_a_turn: false,
        },
    );
    block_on(store.save_level(&super::dev_scope(), &level)).unwrap();
    block_on(w.engine.choose(
        &w.conv,
        &ChoicePatch {
            approval_mode: Some(ApprovalMode::new("custom").unwrap()),
            ..Default::default()
        },
    ))
    .unwrap();
    w
}

#[test]
fn a_level_that_allows_adds_it_with_no_card_and_says_so() {
    let w = world_on_custom(State::Allow);
    w.provider.push_tool_call(
        "toolu_1",
        "papote__request_permission",
        request("demo", "network:https://quay.io"),
    );
    w.provider.push_text("Added.");
    let run = w.send("Get ready to pull.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(confirmation_cards(&w), 0);
    let grant = stored(&w);
    assert_eq!(grant.granted_items(), [item("network:https://quay.io")]);
    assert!(matches!(
        grant.origin_of(&item("network:https://quay.io")),
        GrantOrigin::Level { level, conversation: Some(_) } if level == "custom"
    ));
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error, "{text}");
    assert!(
        text.ends_with("(Not asked: your approval level lets this through.)"),
        "{text}"
    );
}

#[test]
fn a_large_item_asks_though_the_level_allows_grants() {
    // A wildcard host and a shell are large: the locked row asks whatever the level says.
    let w = world_on_custom(State::Allow);
    w.provider.push_tool_call(
        "toolu_1",
        "papote__request_permission",
        request("demo", "network:https://*.docker.io"),
    );
    w.provider.push_text("Asked.");
    let run = w.send("Get ready to pull.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(confirmation_cards(&w), 1);
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(
        stored(&w).granted_items(),
        [item("network:https://*.docker.io")]
    );

    let w = world_on_custom(State::Allow);
    w.provider.push_tool_call(
        "toolu_1",
        "papote__request_permission",
        request("demo", "program:docker"),
    );
    w.provider.push_text("Asked.");
    let run = w.send("Get ready to run docker.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(confirmation_cards(&w), 1);
    assert!(stored(&w).granted_items().is_empty());
}

#[test]
fn papote_has_no_permissions_both_tools_point_to_the_levels() {
    let c = super::command::cmd_world();
    c.mode(ApprovalMode::Never);
    c.w.provider.push_tool_call(
        "toolu_1",
        "papote__request_permission",
        request("papote", "program:cargo"),
    );
    c.w.provider.push_tool_call(
        "toolu_2",
        "papote__list_permissions",
        json!({ "plugin": "papote" }),
    );
    c.w.provider
        .push_tool_call("toolu_3", "papote__list_permissions", json!({}));
    c.w.provider.push_text("Done.");
    let run = c.w.send("Get ready to build.");
    assert_eq!(c.w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(confirmation_cards(&c.w), 0, "nothing to ask");

    let (text, is_error) = result_of(&c.w, "toolu_1");
    assert!(is_error, "nothing is added: {text}");
    assert_eq!(text, crate::permission_tools::CORE_JUDGED);
    assert!(
        text.contains("Settings › Agents & models › Approval levels"),
        "{text}"
    );
    for id in ["toolu_2", "toolu_3"] {
        let (text, is_error) = result_of(&c.w, id);
        assert!(!is_error, "{text}");
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(
            v["permissions"]
                .as_array()
                .unwrap()
                .iter()
                .all(|o| o["plugin"] != "papote"),
            "{text}"
        );
        assert_eq!(v["papote"], crate::permission_tools::CORE_JUDGED);
        assert_eq!(v["approvalLevel"]["id"], "never");
    }
}

#[test]
fn the_shipped_levels_ask_before_adding_a_permission_but_never_ask() {
    for mode in [
        ApprovalMode::AskEvery,
        ApprovalMode::AskLarge,
        ApprovalMode::ImportantOnly,
    ] {
        let w = world_with(mode.clone(), |_| {});
        w.provider.push_tool_call(
            "toolu_1",
            "papote__request_permission",
            request("demo", "network:https://quay.io"),
        );
        w.provider.push_text("Asked.");
        let run = w.send("Get ready to pull.");
        assert_eq!(w.turn(&run).status, TurnStatus::Waiting, "{mode:?}");
        assert_eq!(confirmation_cards(&w), 1, "{mode:?}");
    }

    let w = world_with(ApprovalMode::Never, |_| {});
    w.provider.push_tool_call(
        "toolu_1",
        "papote__request_permission",
        request("demo", "network:https://quay.io"),
    );
    w.provider.push_text("Added.");
    let run = w.send("Get ready to pull.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(confirmation_cards(&w), 0);
    assert_eq!(
        stored(&w).granted_items(),
        [item("network:https://quay.io")]
    );
}

#[test]
fn a_level_that_denies_refuses_with_no_card() {
    let w = world_on_custom(State::Deny);
    w.provider.push_tool_call(
        "toolu_1",
        "papote__request_permission",
        request("demo", "network:https://quay.io"),
    );
    w.provider.push_text("Refused.");
    let run = w.send("Get ready to pull.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(confirmation_cards(&w), 0);
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error, "{text}");
    assert!(
        text.contains("refused by the agent's approval level"),
        "{text}"
    );
    assert!(stored(&w).granted_items().is_empty());
}

#[test]
fn what_cannot_be_granted_is_refused_before_any_card() {
    let w = world_with(ApprovalMode::ImportantOnly, |g| {
        g.grant_item(item("network:https://ghcr.io"));
        g.block_item(item("program:docker"));
    });
    let calls = [
        (
            "toolu_1",
            request("ghost", "network:https://quay.io"),
            "not added",
        ),
        (
            "toolu_2",
            request("demo", "network:https://ghcr.io"),
            "already granted",
        ),
        (
            "toolu_3",
            request("demo", "program:docker"),
            "blocked by the person: program:docker",
        ),
        (
            "toolu_4",
            request("demo", "tool:git.push"),
            "not something a plugin is granted",
        ),
        ("toolu_5", request("demo", "nonsense"), "invalid params"),
    ];
    for (id, input, _) in &calls {
        w.provider
            .push_tool_call(id, "papote__request_permission", input.clone());
    }
    w.provider.push_text("None.");
    let run = w.send("Try these.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(confirmation_cards(&w), 0);
    for (id, _, expected) in &calls {
        let (text, is_error) = result_of(&w, id);
        assert!(is_error && text.contains(expected), "{id}: {text}");
    }
}

#[test]
fn the_list_shows_granted_with_size_and_origin_blocked_and_the_level() {
    let w = world_with(ApprovalMode::ImportantOnly, |g| {
        g.grant_item(item("network:https://ghcr.io"));
        g.grant_item_by(
            item("program:docker"),
            GrantOrigin::Level {
                level: "never".into(),
                conversation: None,
            },
        );
        g.block_item(item("network:https://evil.example"));
    });
    w.provider.push_tool_call(
        "toolu_1",
        "papote__list_permissions",
        json!({ "plugin": "demo" }),
    );
    w.provider.push_tool_call(
        "toolu_2",
        "papote__list_permissions",
        json!({ "plugin": "nope" }),
    );
    w.provider.push_text("Listed.");
    w.send("What may demo do?");

    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    let demo = &v["permissions"][0];
    assert_eq!(demo["plugin"], "demo");
    let granted = demo["granted"].as_array().unwrap();
    assert_eq!(granted[0]["item"], "network:https://ghcr.io");
    assert_eq!(granted[0]["size"], "small");
    assert_eq!(granted[0]["origin"]["by"], "person");
    assert_eq!(granted[1]["item"], "program:docker");
    assert_eq!(granted[1]["size"], "large");
    assert_eq!(granted[1]["origin"]["by"], "level");
    assert_eq!(demo["blocked"][0], "network:https://evil.example");
    assert_eq!(v["approvalLevel"]["id"], "important-only");
    assert!(
        v["approvalLevel"]["rules"]
            .as_array()
            .is_some_and(|r| !r.is_empty()),
        "{text}"
    );
    // The two rows no level stores, which answer before its rules: without them a level that
    // allows `plugin.grant:*` would read as adding a large item with no card.
    let locked = &v["lockedRulesFirst"];
    assert_eq!(locked[0]["item"], "plugin.grant:*");
    assert_eq!(locked[0]["size"], "large");
    assert_eq!(locked[0]["state"], "ask");
    assert_eq!(locked[1]["item"], "workspace.delete:*");
    assert_eq!(locked[1]["state"], "ask");
    let (missing, is_error) = result_of(&w, "toolu_2");
    assert!(is_error && missing.contains("not added"), "{missing}");
}
