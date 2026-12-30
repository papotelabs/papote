//! A plugin tool its manifest marks (medium or large) is judged by the level like any act: a
//! level that lets its size through, or an Allow row of the person's own on it, runs it with
//! no card. A large tool only Everything else allows still asks on a level that asks at all
//! (*Only most important*). The mark only gives the card its reason when one is shown.

use super::confirm_notify::result_of;
use super::plugin_gate::{dash_found, ran};
use super::{World, world};
use crate::approval_levels::{LevelStore, MemoryLevels};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::permission_items::{ApprovalLevel, Item, Preset, Rule, SizeCondition, State};
use crate::plugin::added::PluginGrant;
use crate::store::Store;
use crate::time::Timestamp;
use serde_json::json;
use std::sync::Arc;

/// A world on Papote's levels as shipped (and `extra` levels of the person's own), with `dash`
/// added to the workspace and no tool of it allowed there yet, in `mode`.
pub(super) fn shipped(mode: ApprovalMode, extra: &[ApprovalLevel]) -> World {
    let levels = Arc::new(MemoryLevels::default());
    let mut w = world();
    for level in extra {
        block_on(levels.save_level(&w.scope(), level)).unwrap();
    }
    w.engine = w.restarted().with_levels(levels);
    let m = dash_found(&w);
    block_on(
        w.store
            .set_added_plugins(&w.slug, vec![PluginGrant::of(&m, Timestamp(0))]),
    )
    .unwrap();
    let patch = ChoicePatch {
        approval_mode: Some(mode),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    w
}

#[test]
fn only_most_important_runs_a_medium_marked_tool_with_no_card_on_every_call() {
    let w = shipped(ApprovalMode::ImportantOnly, &[]);
    w.plugins.push(Ok(ran("Added t_1.")));
    w.plugins.push(Ok(ran("Added t_2.")));
    w.provider
        .push_tool_call("toolu_1", "dash__add_todo", json!({ "text": "a" }));
    w.provider
        .push_tool_call("toolu_2", "dash__add_todo", json!({ "text": "b" }));
    w.provider.push_text("Added both.");
    let run = w.send("Add two todos.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.plugins.calls().len(), 2);
    assert_eq!(result_of(&w, "toolu_2"), ("Added t_2.".into(), false));
    assert!(w.cards().is_empty(), "{:?}", w.cards());
}

#[test]
fn an_allow_row_of_the_persons_own_runs_a_large_marked_tool_with_no_card() {
    let mut mine = ApprovalLevel::preset(Preset::AskEvery);
    mine.id = "mine".into();
    mine.name = "Mine".into();
    mine.rules.insert(
        0,
        Rule {
            item: Item::parse("tool:dash.remove_todo").unwrap(),
            size: SizeCondition::Any,
            state: State::Allow,
            once_a_turn: false,
        },
    );
    let w = shipped(ApprovalMode::new("mine").unwrap(), &[mine]);
    w.plugins.push(Ok(ran("Removed t_1.")));
    w.provider
        .push_tool_call("toolu_1", "dash__remove_todo", json!({ "todo": "t_1" }));
    w.provider.push_text("Removed.");
    let run = w.send("Remove it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(result_of(&w, "toolu_1"), ("Removed t_1.".into(), false));
    assert!(w.cards().is_empty(), "{:?}", w.cards());
}

#[test]
fn the_same_large_marked_tool_still_asks_where_no_row_allows_it() {
    let w = shipped(ApprovalMode::ImportantOnly, &[]);
    w.provider
        .push_tool_call("toolu_1", "dash__remove_todo", json!({ "todo": "t_1" }));
    w.provider.push_text("Asked.");
    let run = w.send("Remove it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(w.plugins.calls().is_empty());
    assert_eq!(w.pending_card().kind(), "confirmation");
}
