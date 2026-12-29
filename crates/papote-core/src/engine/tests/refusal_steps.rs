//! The line a tool's result has for an access refused after the call, by what the
//! conversation's level would do with a request for the item: a level that asks leaves the line
//! as it was (the card already shown is its answer); one that adds the item at once names the
//! call that does; one that refuses says the card is the only way.

use super::World;
use super::confirm_notify::result_of;
use super::permission_steps::{choose, levels_with_custom};
use super::permission_tools::declare_network;
use super::refused::{failed, refusal_cards, refused, refusing_world};
use crate::card::CardBody;
use crate::choice::ApprovalMode;
use crate::conversation::TurnStatus;
use crate::permission_items::State;
use crate::plugin::activity::{Activity, ActivityInterface};
use crate::plugin::fake::Reporter;
use serde_json::json;
use std::sync::Arc;

/// [`refusing_world`] on the person's own level whose `plugin.grant:*` row is `state`.
fn refusing_world_on_custom(state: State) -> World {
    let mut w = refusing_world();
    w.engine = w.restarted().with_levels(levels_with_custom(state));
    // The new engine has its own desk: the plugin reports to that one.
    let desk = w.engine.refusal_desk();
    w.plugins
        .set_reporter(Reporter(Arc::new(move |a: &Activity| desk.report(a))));
    choose(&w, ApprovalMode::new("custom").unwrap());
    // The manifest declares the host: one it never declared is large and asks at any level.
    declare_network(&w, "demo", &["https://h.org"]);
    w
}

/// The plugin's `fetch` is refused the host `h.org`, and the agent's call of it fails.
fn fetch_refused_a_host(w: &World) {
    w.plugins.report_next(vec![refused(
        w,
        ActivityInterface::Http,
        "https://h.org:443/a",
    )]);
    w.plugins.push(Ok(failed()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
}

#[test]
fn at_a_shipped_level_the_line_is_that_of_the_card_already_shown() {
    // The level asks before adding a permission, and the card is out: a request would only
    // ask the person a second time, so the line names none.
    let w = refusing_world();
    fetch_refused_a_host(&w);
    w.provider.push_text("I could not fetch it.");
    w.send("Fetch it.");
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "refused by the sandbox: network https://h.org. The person has been asked; retry \
             only if you are told it is allowed."
                .to_owned(),
            true
        )
    );
    assert_eq!(refusal_cards(&w).len(), 1);
}

#[test]
fn a_tools_refusal_names_the_request_when_the_level_adds_the_item_at_once() {
    // A host is small: the level adds it at once, and the result names the call that does.
    let w = refusing_world_on_custom(State::Allow);
    fetch_refused_a_host(&w);
    w.provider.push_tool_call(
        "toolu_2",
        "papote__request_permission",
        json!({ "plugin": "demo", "item": "network:https://h.org", "reason": "To fetch it." }),
    );
    w.provider.push_text("Fetched.");
    let run = w.send("Fetch it.");
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "refused by the sandbox: network https://h.org. The person has been asked on a \
             card, and you need not wait for it: papote__request_permission { \"plugin\": \
             \"demo\", \"item\": \"network:https://h.org\" } adds it at once at your approval \
             level; then retry."
                .to_owned(),
            true
        )
    );
    assert_eq!(
        result_of(&w, "toolu_2"),
        (
            "Granted: network:https://h.org for demo. (Not asked: your approval level lets \
             this through.)"
                .to_owned(),
            false
        )
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let gate_cards = w
        .cards()
        .iter()
        .filter(|c| matches!(c.body, CardBody::Confirmation(_)))
        .count();
    assert_eq!(gate_cards, 0, "the request showed no card");
}

#[test]
fn a_tools_refusal_at_a_level_that_refuses_says_the_card_is_the_only_way() {
    let w = refusing_world_on_custom(State::Deny);
    fetch_refused_a_host(&w);
    w.provider.push_text("I could not fetch it.");
    w.send("Fetch it.");
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "refused by the sandbox: network https://h.org. The person has been asked on a \
             card; your approval level refuses to add it yourself, so retry only if you are \
             told it is allowed."
                .to_owned(),
            true
        )
    );
    assert_eq!(refusal_cards(&w).len(), 1, "the person is still asked");
}
