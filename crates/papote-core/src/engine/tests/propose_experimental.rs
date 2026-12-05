//! Plugins whose manifest says `experimental`: proposable (the instructions, the tool)
//! only while Settings › Experimental has experimental plugins on.

use super::{World, world};
use crate::experimental::ExperimentalFlags;
use crate::fakes::block_on;
use crate::instructions::PROPOSABLE_HEADING;
use crate::message::{Block, Role};
use crate::plugin::added::{Found, PluginGrant};
use crate::plugin::manifest::{Manifest, parse};
use crate::propose::UNKNOWN_PLUGIN_ID;
use crate::store::Store;
use crate::time::Timestamp;
use serde_json::json;
use std::sync::Arc;

fn manifest(id: &str, experimental: bool) -> Manifest {
    let v = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1,
        "experimental": experimental });
    parse(&v.to_string()).unwrap()
}

/// A world whose flags have experimental plugins `on` or off; `lab` is experimental, `files`
/// is not, `old` is experimental and added.
fn world_with(on: bool) -> World {
    let mut w = world();
    let flags = ExperimentalFlags::default().with(
        crate::experimental::ExperimentalFlag::ExperimentalPlugins,
        on,
    );
    w.engine = w.engine.with_flag_source(Arc::new(flags));
    let old = PluginGrant::of(&manifest("old", true), Timestamp(0));
    block_on(w.store.set_added_plugins(&w.slug, vec![old])).unwrap();
    w.plugins.set_found(Found {
        valid: vec![
            manifest("files", false),
            manifest("lab", true),
            manifest("old", true),
        ],
        refused: Default::default(),
    });
    w
}

/// The system prompt of the next step.
fn next_step(w: &World) -> String {
    w.provider.push_text("Ok.");
    w.send("Hi");
    w.provider.requests().pop().unwrap().system
}

/// Sends a proposal of `id`; a card ends the step with no result yet (see [`call`]).
fn propose(w: &World, id: &str) {
    w.provider.push_tool_call(
        "toolu_x",
        "papote__propose_plugin",
        json!({ "id": id, "reason": "Because." }),
    );
    w.provider.push_text("OK.");
    w.send("Go.");
}

/// The result the model got for a proposal that showed no card.
fn call(w: &World, id: &str) -> (String, bool) {
    propose(w, id);
    let messages = w.messages();
    let tool = messages
        .iter()
        .rev()
        .find(|m| m.role == Role::Tool)
        .unwrap();
    match tool.blocks.last().unwrap() {
        Block::ToolResult {
            content, is_error, ..
        } => (content.clone(), *is_error),
        other => panic!("not a result: {other:?}"),
    }
}

#[test]
fn off_the_instructions_leave_experimental_plugins_out() {
    let w = world_with(false);
    let system = next_step(&w);
    assert!(system.contains(PROPOSABLE_HEADING), "{system}");
    assert!(
        system.contains("`files`") && !system.contains("`lab`"),
        "{system}"
    );
}

#[test]
fn on_the_instructions_offer_them_as_before() {
    let w = world_with(true);
    let system = next_step(&w);
    assert!(
        system.contains("`files`") && system.contains("`lab`"),
        "{system}"
    );
}

#[test]
fn off_the_tool_refuses_an_experimental_plugin_as_unknown_but_not_one_already_added() {
    let w = world_with(false);
    assert_eq!(call(&w, "lab"), (UNKNOWN_PLUGIN_ID.into(), true));
    assert!(w.cards().is_empty());
    assert_eq!(call(&w, "old"), ("Already added.".into(), false));
    propose(&w, "files");
    assert_eq!(w.pending_card().kind(), "add-plugin");
}

#[test]
fn on_the_tool_shows_the_card_of_an_experimental_plugin() {
    let w = world_with(true);
    propose(&w, "lab");
    assert_eq!(w.pending_card().kind(), "add-plugin");
}
