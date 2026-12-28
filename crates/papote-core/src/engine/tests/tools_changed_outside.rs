//! A plugin added during a turn on an outside agent (Claude Code), over the fake agent (wiki:
//! Agent protocol › Tools of a conversation, the Claude Code row): a segment's list is fixed
//! when it starts, so a `papote.propose_plugin` that goes through with no card ends the
//! segment, as a granted `papote.request_tool` does, and the next one, in the same turn, lists
//! the plugin's tools. A call that changes nothing (already added, an error, a refusal, a
//! plugin with no tool) ends no segment: each one started costs a model call.

use super::agents::tool;
use super::both;
use super::outside::{Cc, cc};
use super::outside_fake::Do;
use super::plugin_gate::ran;
use super::request_tool_outside::{listed, reply_to};
use crate::approval_levels::{LevelScope, MemoryLevels};
use crate::card::{BudgetChoice, CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::ids::WorkspaceSlug;
use crate::message::Block;
use crate::outside::SessionStart;
use crate::permission_items::Item;
use crate::plugin::added::Found;
use crate::plugin::manifest::parse;
use crate::propose::AddChoice;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::Ordering;

const BUILD: &str = "app.build";
const READ: &str = "papote.read_conversation";

pub(super) fn dev() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// `cc`'s world where `app` (it requires `git`; its backend lists `build` once added) and
/// `git` (no tool) are installed, on the level `mode` of Papote's own, with a store for the
/// Always deny list.
pub(super) fn installed(mode: ApprovalMode) -> Cc {
    let levels = Arc::new(MemoryLevels::default());
    let w = on_level(cc().with_engine(|e| e.with_levels(levels)), mode);
    let m = |id: &str, extra: Value| {
        let mut v = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1 });
        if let (Some(v), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
            v.extend(extra.clone());
        }
        parse(&v.to_string()).unwrap()
    };
    w.plugins.set_found(Found {
        valid: vec![
            m("app", json!({ "requires": { "git": "^1.0.0" } })),
            m("git", json!({})),
        ],
        refused: Default::default(),
    });
    w.plugins.set_plugin_tools("app", vec![tool("app__build")]);
    w
}

pub(super) fn on_level(w: Cc, mode: ApprovalMode) -> Cc {
    let patch = ChoicePatch {
        approval_mode: Some(mode),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    w
}

fn propose(id: &str) -> Value {
    json!({ "id": id, "reason": "To build the project." })
}

/// A segment's first step: the calls `calls`, each then asked for, in order.
pub(super) fn step_of(calls: &[(&'static str, &'static str, Value)]) -> Vec<Do> {
    let mut script = vec![Do::Start("claude-ran"), Do::Step];
    script.extend(
        calls
            .iter()
            .map(|(id, name, input)| Do::Call(id, name, input.clone())),
    );
    script.push(Do::EndStep);
    script.extend(calls.iter().map(|(id, _, _)| Do::Ask(id)));
    script
}

/// What the agent does once it holds its results: one more step, then the end of its turn.
pub(super) fn says(text: &'static str) -> [Do; 4] {
    [Do::Step, Do::Text(text), Do::EndStep, Do::Finish]
}

/// The segment `step_of(calls)`. Its end is read only by a segment that got every result:
/// one the engine ends at a call never says it.
pub(super) fn script(w: &Cc, calls: &[(&'static str, &'static str, Value)]) {
    let mut segment = step_of(calls);
    segment.extend(says("I hold every result."));
    w.agent.script(segment);
}

/// How many results Papote's record holds for call `id`.
pub(super) fn results_for(w: &Cc, id: &str) -> usize {
    w.messages()
        .iter()
        .flat_map(|m| &m.blocks)
        .filter(|b| matches!(b, Block::ToolResult { tool_call_id, .. } if tool_call_id.0 == id))
        .count()
}

fn added(w: &Cc) -> Vec<String> {
    let added = w.plugins.added(&dev());
    added.iter().map(|g| g.plugin.to_string()).collect()
}

#[test]
fn a_plugin_added_with_no_card_ends_the_segment_and_the_next_one_lists_its_tools() {
    let w = installed(ApprovalMode::Never);
    script(&w, &[("t1", "papote__propose_plugin", propose("app"))]);
    let mut second = vec![
        Do::Step,
        Do::Call("t2", "app__build", json!({})),
        Do::EndStep,
        Do::Ask("t2"),
    ];
    second.extend(says("Built."));
    w.agent.script(second);
    w.plugins.push(Ok(ran("Built in 2 s.")));
    let run = w.send("Build it.");

    let turn = block_on(w.engine.turn(&run)).unwrap();
    assert_eq!(turn.status, TurnStatus::Completed);
    assert_eq!(added(&w), ["git", "app"]);
    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2, "a second segment, in the same turn");
    assert!(!listed(&requests[0]).contains(&BUILD.to_owned()));
    assert!(listed(&requests[1]).contains(&BUILD.to_owned()));
    assert_eq!(
        w.agent.killed.load(Ordering::SeqCst),
        1,
        "the first segment ends there"
    );
    assert_eq!(reply_to(&w, "t1"), None, "held, as a handoff's result");
    // The next segment resumes the session and reads the result from Papote's record.
    assert_eq!(requests[1].session, SessionStart::Resume("s-1".into()));
    assert!(
        requests[1].prompt.contains(
            "- papote.propose_plugin (call t1): result: Added: app 1.0.0. Its tools are \
             available from your next step."
        ),
        "{}",
        requests[1].prompt
    );
    // The tool it was promised is called in the same turn.
    assert_eq!(
        reply_to(&w, "t2").map(|(_, is_error)| is_error),
        Some(false)
    );
    assert_eq!(w.plugins.calls().len(), 1);
}

#[test]
fn a_proposal_that_changes_no_tool_ends_no_segment() {
    // Already added, unknown, refused by the Always deny list, and a plugin with no tool.
    let cases = [
        ("app", "Already added.", false),
        ("nope", "unknown plugin", true),
        ("app", "refused by the agent's approval level", true),
        ("git", "Added: git 1.0.0.", false),
    ];
    for (i, (plugin, said, error)) in cases.into_iter().enumerate() {
        let w = installed(ApprovalMode::Never);
        match i {
            0 => {
                let gateway = w.engine.plugin_gateway();
                let plan = block_on(gateway.add_plan(&dev(), "app")).unwrap();
                block_on(gateway.add(&dev(), "app", &plan)).unwrap();
            }
            2 => {
                let denied = vec![Item::parse("plugin.add:app").unwrap()];
                let scope = LevelScope::Workspace(dev());
                block_on(w.engine.save_always_deny(&scope, denied)).unwrap();
            }
            _ => {}
        }
        script(&w, &[("t1", "papote__propose_plugin", propose(plugin))]);
        let run = w.send("Build it.");

        let turn = block_on(w.engine.turn(&run)).unwrap();
        assert_eq!(turn.status, TurnStatus::Completed, "{said}");
        let (text, is_error) = reply_to(&w, "t1").unwrap();
        assert!(text.starts_with(said), "{said}: {text}");
        assert_eq!(is_error, error, "{said}");
        assert_eq!(w.agent.requests().len(), 1, "{said}: no other segment");
        assert_eq!(w.agent.killed.load(Ordering::SeqCst), 0, "{said}");
    }
}

#[test]
fn a_plugin_added_on_its_card_is_listed_and_its_first_call_still_asks() {
    let w = installed(ApprovalMode::AskEvery);
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__propose_plugin", propose("app")),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Hang,
    ]);
    let run = w.send("Build it.");
    let card = w.pending_card();
    assert_eq!(card.kind(), "add-plugin");
    assert!(added(&w).is_empty(), "nothing before the person says so");
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 1, "the card ends it");

    w.agent.script(vec![
        Do::Step,
        Do::Call("t2", "app__build", json!({})),
        Do::EndStep,
        Do::Ask("t2"),
        Do::Hang,
    ]);
    let answer = CardAnswer::AddPlugin {
        choice: AddChoice::Add,
        reason: None,
        plan: None,
        declined: Default::default(),
    };
    block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();

    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2);
    assert!(listed(&requests[1]).contains(&BUILD.to_owned()));
    // Listed is not allowed: the level still judges the call, here on the gate's card.
    let turn = block_on(w.engine.turn(&run)).unwrap();
    assert_eq!(turn.status, TurnStatus::Waiting);
    assert!(matches!(w.pending_card().body, CardBody::Confirmation(_)));
    assert!(w.plugins.calls().is_empty(), "not run before the answer");
}

#[test]
fn a_call_of_the_new_tool_the_level_denies_is_refused_after_the_new_segment() {
    let w = installed(ApprovalMode::Never);
    let denied = vec![Item::parse("tool:app.build").unwrap()];
    let scope = LevelScope::Workspace(dev());
    block_on(w.engine.save_always_deny(&scope, denied)).unwrap();
    script(&w, &[("t1", "papote__propose_plugin", propose("app"))]);
    let mut second = vec![
        Do::Step,
        Do::Call("t2", "app__build", json!({})),
        Do::EndStep,
        Do::Ask("t2"),
    ];
    second.extend(says("Refused."));
    w.agent.script(second);
    w.send("Build it.");

    assert_eq!(w.agent.requests().len(), 2);
    let (text, is_error) = reply_to(&w, "t2").unwrap();
    assert!(is_error, "{text}");
    assert!(w.plugins.calls().is_empty(), "the denied tool never ran");
}

#[test]
fn the_other_calls_of_the_step_run_once_and_keep_their_results() {
    let rename = || ("t-rename", "papote__rename", json!({ "title": "Renamed" }));
    let add = || ("t-add", "papote__propose_plugin", propose("app"));
    // After the proposal: its request dies with the segment, so it runs before the next one.
    // Before it: answered in the segment that asked.
    for (calls, answered) in [([add(), rename()], false), ([rename(), add()], true)] {
        let w = installed(ApprovalMode::Never);
        script(&w, &calls);
        w.agent.script(says("Done.").to_vec());
        let run = w.send("Build it.");

        let turn = block_on(w.engine.turn(&run)).unwrap();
        assert_eq!(turn.status, TurnStatus::Completed);
        let requests = w.agent.requests();
        assert_eq!(requests.len(), 2, "answered in its segment: {answered}");
        assert!(listed(&requests[1]).contains(&BUILD.to_owned()));
        assert_eq!(w.conversation().title, "Renamed");
        assert_eq!(
            (results_for(&w, "t-add"), results_for(&w, "t-rename")),
            (1, 1),
            "each ran once"
        );
        assert_eq!(reply_to(&w, "t-add"), None, "held");
        assert_eq!(reply_to(&w, "t-rename").is_some(), answered);
        assert_eq!(w.agent.replies().len(), usize::from(answered));
        // The new segment is told both results, whichever its session already holds.
        for call in [
            "papote.propose_plugin (call t-add)",
            "papote.rename (call t-rename)",
        ] {
            let line = format!("- {call}: result: ");
            assert!(requests[1].prompt.contains(&line), "{}", requests[1].prompt);
        }
    }
}

#[test]
fn the_cap_still_pauses_the_turn_before_the_new_segment() {
    let w = installed(ApprovalMode::Never);
    let one_step = serde_json::from_value(json!({ "maxStepsPerTurn": 1 })).unwrap();
    block_on(w.engine.set_settings(&dev(), &one_step)).unwrap();
    script(&w, &[("t1", "papote__propose_plugin", propose("app"))]);
    let run = w.send("Build it.");

    assert_eq!(added(&w), ["git", "app"]);
    let card = w.pending_card();
    assert!(matches!(card.body, CardBody::BudgetPaused(_)));
    assert_eq!(w.agent.requests().len(), 1, "no segment past the cap");
    assert_eq!(reply_to(&w, "t1"), None);

    w.agent.script(says("Built.").to_vec());
    let go = CardAnswer::BudgetPaused {
        choice: BudgetChoice::ContinueOnce,
    };
    block_on(w.engine.answer_card(&card.id, &go)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2);
    assert!(listed(&requests[1]).contains(&BUILD.to_owned()));
    assert!(
        requests[1].prompt.contains("(call t1): result: Added: app"),
        "{}",
        requests[1].prompt
    );
}

#[test]
fn stop_ends_the_turn_in_the_segment_the_new_list_started() {
    let w = installed(ApprovalMode::Never);
    script(&w, &[("t1", "papote__propose_plugin", propose("app"))]);
    w.agent
        .script(vec![Do::Step, Do::Text("Building"), Do::Hang]);
    let run = block_on(w.engine.send(&w.conv, "Build it.")).unwrap();
    let (driven, stopped) = both(w.engine.drive(&run), w.engine.stop(&w.conv));
    driven.unwrap();

    assert_eq!(stopped.unwrap(), Some(run.clone()));
    let turn = block_on(w.engine.turn(&run)).unwrap();
    assert_eq!(turn.status, TurnStatus::Stopped);
    assert_eq!(w.agent.requests().len(), 2);
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 2);
    assert_eq!(results_for(&w, "t1"), 1, "the result is kept");
}

#[test]
fn a_call_id_reused_in_a_later_turn_ends_no_segment() {
    let w = installed(ApprovalMode::Never);
    script(&w, &[("t1", "papote__propose_plugin", propose("app"))]);
    w.agent.script(says("Added.").to_vec());
    w.send("Get the build plugin.");
    let (requests, killed) = (
        w.agent.requests().len(),
        w.agent.killed.load(Ordering::SeqCst),
    );

    // The agent reuses `t1` in the next turn, for a proposal that changes nothing.
    let mut again = step_of(&[("t1", "papote__propose_plugin", propose("app"))]);
    again.remove(0);
    again.extend(says("It is there."));
    w.agent.script(again);
    w.send("Is it there?");

    let (text, is_error) = reply_to(&w, "t1").unwrap();
    assert_eq!((text.as_str(), is_error), ("Already added.", false));
    assert_eq!(w.agent.requests().len(), requests + 1, "one segment");
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), killed, "none ended");
}

#[test]
fn a_tool_the_person_added_meanwhile_does_not_end_the_segment_at_the_agents_next_call() {
    let w = installed(ApprovalMode::Never);
    let mut segment = vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Looking."),
        Do::EndStep,
        // The person's add gets in here.
        Do::Yield,
    ];
    let mut call = step_of(&[("t1", "papote__propose_plugin", propose("nope"))]);
    call.remove(0);
    segment.extend(call);
    segment.extend(says("No such plugin."));
    w.agent.script(segment);
    let run = block_on(w.engine.send(&w.conv, "Look around.")).unwrap();
    let (driven, view) = both(
        w.engine.drive(&run),
        w.engine
            .set_conversation_tools(&w.conv, &[READ.into()], &[], false),
    );
    driven.unwrap();

    assert!(view.unwrap().offered.iter().any(|e| e.name == READ));
    assert!(reply_to(&w, "t1").is_some(), "answered in its segment");
    assert_eq!(w.agent.requests().len(), 1, "the segment was not ended");
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 0);
}
