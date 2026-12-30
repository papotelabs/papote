//! *Never ask* never asks: a host of `papote.run_trimmed`, a security settings change, a
//! proposed plugin and a move to a looser level go ahead with no card, and the result says it
//! was not asked; a Deny still refuses. *Only most important*, as Papote ships it, asks about
//! each of them as *Never ask* did before. A quiet level given the locked rows as its own (store
//! step 40) asks again, before Papote's own cards and a large tool alike.

use super::command::cmd_world;
use super::confirm_notify::result_of;
use super::plugin_gate_allow::shipped as with_dash;
use super::propose::{added, found, propose};
use super::security_settings_tool::{every_area, sec_world};
use super::{shipped, world};
use crate::approval_levels::LevelStore;
use crate::card::CardBody;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::command::reach::HostVerdict;
use crate::conversation::TurnStatus;
use crate::engine::unasked::NOT_ASKED;
use crate::fakes::block_on;
use crate::permission_items::{
    ApprovalLevel, Item, Preset, Rule, SizeCondition, State, locked_rules,
};
use serde_json::json;

/// A level 0.1.17 left asking nothing (*Never ask* with its `network:*` row set to Allow), as
/// the store's step 40 gives it: the locked rows first, as rules of its own.
fn upgraded() -> ApprovalLevel {
    let mut level = ApprovalLevel::preset(Preset::NeverAsk);
    level.id = "upgraded".into();
    level.name = "Upgraded".into();
    level.rules = locked_rules();
    level.rules.push(Rule {
        item: Item::parse("network:*").unwrap(),
        size: SizeCondition::Any,
        state: State::Allow,
        once_a_turn: false,
    });
    level
}

#[test]
fn a_level_given_the_locked_rows_asks_before_a_security_change_and_a_large_tool() {
    assert!(!upgraded().never_asks(), "the case under test");
    let s = sec_world("upgraded", &[upgraded()]);
    let w = &s.w;
    w.provider
        .push_tool_call("t1", "papote__set_security_settings", every_area());
    w.provider.push_text("Set.");
    let run = w.send("Loosen Ask every, shrink bash and drop my GitHub token.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(w.pending_card().kind(), "confirmation");
    assert_eq!(s.token_set(), Some(true), "nothing before the answer");

    // A large plugin tool only Everything else allows: a card, as on every level that asks.
    let w = with_dash(ApprovalMode::new("upgraded").unwrap(), &[upgraded()]);
    w.provider
        .push_tool_call("toolu_1", "dash__remove_todo", json!({ "todo": "t_1" }));
    w.provider.push_text("Asked.");
    let run = w.send("Remove it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(w.plugins.calls().is_empty());
    assert_eq!(w.pending_card().kind(), "confirmation");
}

#[test]
fn a_host_no_rule_names_passes_on_never_ask_and_asks_on_only_most_important() {
    for (mode, expected) in [
        (ApprovalMode::Never, HostVerdict::Allow),
        (ApprovalMode::ImportantOnly, HostVerdict::Ask),
    ] {
        let c = cmd_world();
        c.on_path(&["cargo"]);
        c.mode(mode.clone());
        c.call("t1", json!({ "argv": ["cargo", "fetch"] }));
        c.w.provider.push_text("Fetched.");
        c.w.send("Fetch.");
        let hosts = &c.fake.requests()[0].hosts;
        assert_eq!(
            hosts.verdict("https://static.crates.io"),
            expected,
            "{mode}"
        );
    }
}

#[test]
fn a_security_settings_change_is_applied_at_once_on_never_ask() {
    let s = sec_world("never", &[]);
    let w = &s.w;
    w.provider
        .push_tool_call("t1", "papote__set_security_settings", every_area());
    w.provider.push_text("Set.");
    let run = w.send("Loosen Ask every, shrink bash and drop my GitHub token.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "no card on Never ask");
    assert_eq!(s.token_set(), Some(false), "applied");
    let denied = block_on(s.levels.always_deny(&w.scope())).unwrap();
    assert_eq!(denied, [Item::parse("program:bash").unwrap()]);
    let (text, is_error) = result_of(w, "t1");
    assert!(!is_error, "{text}");
    assert!(
        text.starts_with(
            "Security settings changed, not asked: this conversation's approval level never asks."
        ),
        "{text}"
    );
}

#[test]
fn a_security_area_the_always_deny_list_holds_is_still_refused_on_never_ask() {
    let s = sec_world("never", &[]);
    let w = &s.w;
    let denied = vec![Item::parse("settings.change:secrets").unwrap()];
    block_on(s.levels.save_always_deny(&w.scope(), &denied)).unwrap();
    let remove = json!({ "secrets": { "remove": [ { "plugin": "github", "id": "token" } ] } });
    w.provider
        .push_tool_call("t1", "papote__set_security_settings", remove);
    w.provider.push_text("Cannot.");
    w.send("Drop my GitHub token.");
    assert!(w.cards().is_empty());
    assert_eq!(s.token_set(), Some(true), "nothing removed");
    let (text, is_error) = result_of(w, "t1");
    assert!(
        is_error && text.contains("may not change the secrets"),
        "{text}"
    );
}

#[test]
fn a_proposed_plugin_is_added_as_if_add_were_pressed_on_never_ask() {
    let w = world();
    found(&w);
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    w.provider
        .push_tool_call("t1", "papote__propose_plugin", propose("app"));
    w.provider.push_text("Done.");
    let run = w.send("Build it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "no card on Never ask");
    assert_eq!(added(&w), ["git", "app"]);
    let (text, is_error) = result_of(&w, "t1");
    assert!(!is_error, "{text}");
    assert!(text.starts_with("Added: app 1.0.0."), "{text}");
    assert!(text.ends_with(NOT_ASKED), "{text}");
}

#[test]
fn a_proposed_plugin_the_always_deny_list_holds_is_refused_on_never_ask() {
    let w = world();
    found(&w);
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    let denied = vec![Item::parse("plugin.add:app").unwrap()];
    block_on(w.engine.save_always_deny(&w.scope(), denied)).unwrap();
    w.provider
        .push_tool_call("t1", "papote__propose_plugin", propose("app"));
    w.provider.push_text("Cannot.");
    w.send("Build it.");
    assert!(w.cards().is_empty());
    assert!(added(&w).is_empty());
    let (text, is_error) = result_of(&w, "t1");
    assert!(is_error, "{text}");
    assert!(
        text.contains("plugin.add:app is not allowed here"),
        "{text}"
    );
}

#[test]
fn only_most_important_shows_the_proposal_and_asks_before_a_looser_level() {
    let w = shipped();
    found(&w);
    w.provider
        .push_tool_call("t1", "papote__propose_plugin", propose("app"));
    w.provider.push_text("Done.");
    let run = w.send("Build it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(w.pending_card().kind(), "add-plugin");
    assert!(added(&w).is_empty());

    // Moving itself to Never ask lets more through: the person is asked.
    let w = shipped();
    w.provider.push_tool_call(
        "t1",
        "papote__set_conversation_level",
        json!({ "level": "never" }),
    );
    w.provider.push_text("Waiting.");
    let run = w.send("Stop asking me.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.tool.as_deref(), Some("papote.set_conversation_level"));
    assert!(
        data.details.contains("- deleting a workspace\n"),
        "it stops asking there: {}",
        data.details
    );
    assert_eq!(w.conversation().approval_mode, ApprovalMode::ImportantOnly);
}
