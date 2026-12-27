//! The wait for the starts a call of an outside agent caused, before its new list is read
//! (wiki: Agent protocol › Tools of a conversation, the Claude Code row), over the fake agent
//! and a fake host whose plugins list their tools only once their start has ended
//! ([`FakePlugins::tools_once_settled`](crate::plugin::fake::FakePlugins::tools_once_settled)):
//! a plugin just added or read again is waited for, its component's compile included; one that
//! was already starting before the call is not; Stop ends the wait; a start that fails ends it
//! too, and ends no segment twice.

use super::agents::tool;
use super::both;
use super::request_tool::request;
use super::request_tool_outside::{listed, reply_to};
use super::tools_changed_outside::{dev, installed, results_for, says, script, step_of};
use super::tools_changed_siblings::{CHECK, SITE, add, rebuilt};
use crate::choice::ApprovalMode;
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::plugin::PluginHost;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::atomic::Ordering;

const BUILD: &str = "app.build";
const READ: &str = "papote.read_conversation";

fn propose_app() -> (&'static str, &'static str, Value) {
    let input = json!({ "id": "app", "reason": "To build the project." });
    ("t1", "papote__propose_plugin", input)
}

fn only(plugin: &str) -> BTreeSet<String> {
    BTreeSet::from([plugin.to_owned()])
}

#[test]
fn a_plugin_just_added_is_waited_for_until_it_lists_its_tools() {
    let w = installed(ApprovalMode::Never);
    // Its component compiles once it is added: no list before its start has ended.
    w.plugins
        .tools_once_settled("app", vec![tool("app__build")]);
    script(&w, &[propose_app()]);
    w.agent.script(says("Ready to build.").to_vec());
    let run = w.send("Build it.");

    let turn = block_on(w.engine.turn(&run)).unwrap();
    assert_eq!(turn.status, TurnStatus::Completed);
    // Not starting before the call: nothing is left out of the wait.
    assert_eq!(w.plugins.settles(), [BTreeSet::new()]);
    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2, "a second segment, in the same turn");
    assert!(!listed(&requests[0]).contains(&BUILD.to_owned()));
    assert!(listed(&requests[1]).contains(&BUILD.to_owned()));
    assert_eq!(reply_to(&w, "t1"), None, "held until the list is read");
}

#[test]
fn a_plugin_already_starting_before_the_call_is_not_waited_for() {
    let w = installed(ApprovalMode::Never);
    // The person added `app` a moment ago: its component still compiles.
    add(&w, "app");
    w.plugins
        .tools_once_settled("app", vec![tool("app__build")]);
    script(&w, &[("t1", "papote__request_tool", request(READ))]);
    w.agent.script(says("I can read it now.").to_vec());
    w.send("Check the writer's report.");

    assert_eq!(w.plugins.settles(), [only("app")], "left out of the wait");
    assert_eq!(w.plugins.unsettled(&dev()), only("app"), "still starting");
    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2, "the tool it asked for ends the segment");
    let offered = listed(&requests[1]);
    assert!(offered.contains(&READ.to_owned()), "{offered:?}");
    assert!(!offered.contains(&BUILD.to_owned()), "{offered:?}");
}

#[test]
fn a_plugin_already_starting_that_loses_its_list_keeps_the_segment() {
    // It was starting again before the call, the list of its earlier start still offered;
    // read again, its new start has none yet, which is not a change.
    let w = rebuilt(Vec::new());
    w.plugins.tools_once_settled(SITE, Vec::new());
    w.plugins
        .set_plugin_tools(SITE, vec![tool("site-tools__check")]);
    script(&w, &[("t1", "papote__reload_plugin_source", json!({}))]);
    w.send("Read the plugin again.");

    assert_eq!(w.plugins.settles(), [only(SITE)]);
    let requests = w.agent.requests();
    assert_eq!(requests.len(), 1, "not started again without its tools");
    assert!(listed(&requests[0]).contains(&CHECK.to_owned()));
    assert!(reply_to(&w, "t1").is_some());
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 0);
}

#[test]
fn stop_during_the_wait_ends_the_turn() {
    let w = installed(ApprovalMode::Never);
    w.plugins
        .tools_once_settled("app", vec![tool("app__build")]);
    // The compile lasts: only the stop ends the wait.
    w.plugins.hang_settles();
    script(&w, &[propose_app()]);
    let run = block_on(w.engine.send(&w.conv, "Build it.")).unwrap();
    let (driven, stopped) = both(w.engine.drive(&run), w.engine.stop(&w.conv));
    driven.unwrap();

    assert_eq!(stopped.unwrap(), Some(run.clone()));
    let turn = block_on(w.engine.turn(&run)).unwrap();
    assert_eq!(turn.status, TurnStatus::Stopped);
    assert_eq!(w.plugins.settles().len(), 1, "it was waiting");
    assert_eq!(w.agent.requests().len(), 1, "no segment after the stop");
    assert_eq!(w.plugins.added(&dev()).len(), 2, "the plugin stays added");
    assert_eq!(results_for(&w, "t1"), 1, "the result is kept");
}

#[test]
fn a_plugin_added_that_fails_to_start_ends_the_wait_and_no_segment() {
    let w = installed(ApprovalMode::Never);
    // Its start fails: once it has ended, the plugin lists nothing.
    w.plugins.tools_once_settled("app", Vec::new());
    script(&w, &[propose_app()]);
    w.send("Build it.");

    assert_eq!(w.plugins.settles().len(), 1);
    assert!(
        w.plugins.unsettled(&dev()).is_empty(),
        "its start has ended"
    );
    let (text, is_error) = reply_to(&w, "t1").unwrap();
    assert!(!is_error && text.starts_with("Added: app"), "{text}");
    assert_eq!(
        w.agent.requests().len(),
        1,
        "no tool more: the segment goes on"
    );
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 0);
}

#[test]
fn a_plugin_that_fails_at_each_reload_ends_one_segment_not_one_per_call() {
    // Read again, its backend no longer starts: the tool it listed is gone, once.
    let w = rebuilt(Vec::new());
    script(&w, &[("t1", "papote__reload_plugin_source", json!({}))]);
    let mut again = step_of(&[("t2", "papote__reload_plugin_source", json!({}))]);
    again.remove(0);
    again.extend(says("It still does not start."));
    w.agent.script(again);
    w.send("Read the plugin again.");

    assert_eq!(w.plugins.settles().len(), 2, "each reload is waited for");
    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2, "the second reload changes nothing");
    assert!(listed(&requests[0]).contains(&CHECK.to_owned()));
    assert!(!listed(&requests[1]).contains(&CHECK.to_owned()));
    assert_eq!(reply_to(&w, "t1"), None, "held: its tool is gone");
    assert!(reply_to(&w, "t2").is_some(), "answered in its segment");
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 1);
}
