//! Tools deferred from a session's start ([`ToolSpec::deferred`], the agent's `upfrontTools`):
//! listed deferred by a fresh start, kept so by a resumed session, whose request starts the same.

use super::*;
use crate::kept_note::tag_rule;
use crate::mcp_list::{DEFERRED_RULE, listed};
use papote_core::fakes::CountingIds;
use papote_core::ids::{ConversationId, RunId};
use serde_json::json;

const SESSION: &str = "7c1d2e3f-4a5b-4c6d-8e9f-0a1b2c3d4e5f";
const START: &str = "You are Papote's assistant.\n\n## Rules\nBe brief.";

/// A tool of wire name `name`, `*` at its end meaning the engine marked it deferred.
fn tool(name: &str) -> ToolSpec {
    let bare = name.trim_end_matches('*');
    ToolSpec::new(bare, "now", json!({"type": "object"})).with_deferred(name.ends_with('*'))
}

fn request(session: SessionStart, agent: &str, tools: &[&str]) -> SegmentRequest {
    let ids = CountingIds::default();
    SegmentRequest {
        run: RunId::generate(&ids),
        conversation: ConversationId::generate(&ids),
        agent: agent.into(),
        model: "default".into(),
        effort: None,
        system: START.into(),
        prompt: "the person's words".into(),
        images: Vec::new(),
        session,
        working_folder: None,
        tools: tools.iter().map(|n| tool(n)).collect(),
        budget_micros: None,
        limits: Default::default(),
        slot_wait: Default::default(),
        secret: false,
    }
}

fn new(tools: &[&str]) -> SegmentRequest {
    request(SessionStart::New(SESSION.into()), "assistant", tools)
}

fn resumed(tools: &[&str]) -> SegmentRequest {
    request(SessionStart::Resume(SESSION.into()), "assistant", tools)
}

fn names(tools: &[ToolSpec]) -> Vec<&str> {
    tools.iter().map(|t| t.name.as_str()).collect()
}

fn sorted(set: &HashSet<String>) -> Vec<&str> {
    let mut out: Vec<&str> = set.iter().map(String::as_str).collect();
    out.sort_unstable();
    out
}

/// The first segment of a session that defers `d__later` and `e__later`.
fn first() -> Plan {
    plan(new(&["a__ask", "d__later*", "b__read", "e__later*"]), None)
}

#[test]
fn a_fresh_start_lists_the_marked_tools_deferred_after_the_others_and_says_how_to_load_them() {
    let planned = first();
    assert_eq!(
        names(&planned.request.tools),
        ["a__ask", "b__read", "d__later", "e__later"],
        "every tool is still listed"
    );
    assert_eq!(sorted(&planned.deferred), ["d__later", "e__later"]);
    let kept = planned.keep.expect("kept");
    assert_eq!(kept.first, ["a__ask", "b__read"], "only the upfront ones");
    assert_eq!(
        kept.told, START,
        "the instructions, without Papote's own sentences"
    );
    let expected = format!("{START}\n\n{DEFERRED_RULE}\n\n{}", tag_rule(&kept.tag));
    assert!(planned.request.system == expected && kept.system == expected);
    assert_eq!(planned.request.prompt, "the person's words");
}

#[test]
fn a_session_that_defers_nothing_at_its_start_is_not_told_the_rule() {
    let planned = plan(new(&["a__ask", "b__read"]), None);
    assert!(planned.deferred.is_empty());
    let kept = planned.keep.expect("kept");
    assert!(planned.request.system == format!("{START}\n\n{}", tag_rule(&kept.tag)));
    assert!(!planned.request.system.contains("ToolSearch"));
    assert_eq!(kept.first, ["a__ask", "b__read"]);
}

#[test]
fn a_resumed_session_sends_the_same_start_and_keeps_its_deferred_tools_deferred() {
    let start = first();
    let kept = start.keep.clone().expect("kept");
    let again = plan(
        resumed(&["a__ask", "d__later*", "b__read", "e__later*"]),
        Some(kept.clone()),
    );
    assert!(
        again.request.system == start.request.system,
        "the same system prompt"
    );
    assert_eq!(names(&again.request.tools), names(&start.request.tools));
    assert_eq!(again.deferred, start.deferred);
    assert!(again.keep.is_none(), "what is kept stands");
    assert_eq!(
        again.request.prompt, "the person's words",
        "nothing to tell"
    );

    // Marks that changed since (another `upfrontTools`) do not move a tool across the start.
    let remarked = plan(
        resumed(&["a__ask*", "d__later", "b__read", "e__later*"]),
        Some(kept),
    );
    assert_eq!(
        names(&remarked.request.tools),
        ["a__ask", "b__read", "d__later", "e__later"]
    );
    assert_eq!(sorted(&remarked.deferred), ["d__later", "e__later"]);
    assert!(remarked.request.system == start.request.system);
}

#[test]
fn a_tool_added_later_is_deferred_beside_those_deferred_from_the_start() {
    let kept = first().keep.expect("kept");
    let planned = plan(
        resumed(&["c__new", "a__ask", "d__later*", "b__read", "e__later*"]),
        Some(kept),
    );
    assert_eq!(
        names(&planned.request.tools),
        ["a__ask", "b__read", "c__new", "d__later", "e__later"]
    );
    assert_eq!(
        sorted(&planned.deferred),
        ["c__new", "d__later", "e__later"]
    );
}

#[test]
fn a_session_file_written_before_deferral_resumes_with_all_its_tools_upfront() {
    // What a file held before tools could be deferred from the start: every first tool, a
    // system prompt with no sentence about deferred tools.
    let old = json!({
        "agent": "assistant",
        "system": format!("{START}\n\nA note of Papote's ..."),
        "told": START,
        "first": ["a__ask", "d__later", "b__read", "e__later"],
        "tag": "0123456789abcdef",
    });
    let kept: Kept = serde_json::from_value(old).expect("an older file reads");
    let planned = plan(
        resumed(&["a__ask", "d__later*", "b__read", "e__later*"]),
        Some(kept.clone()),
    );
    assert!(
        planned.deferred.is_empty(),
        "nothing moves out of the start"
    );
    assert_eq!(
        names(&planned.request.tools),
        ["a__ask", "d__later", "b__read", "e__later"]
    );
    assert!(planned.request.system == kept.system);
    assert!(planned.keep.is_none());
}

#[test]
fn starting_over_defers_the_marked_tools_of_the_agent_that_runs_now() {
    let kept = first().keep.expect("kept");
    // A handoff: another agent's marks, its own start.
    let handoff = request(
        SessionStart::Resume(SESSION.into()),
        "reviewer",
        &["a__ask*", "b__read"],
    );
    let planned = plan(handoff, Some(kept));
    assert_eq!(sorted(&planned.deferred), ["a__ask"]);
    let mine = planned.keep.expect("kept");
    assert_eq!(mine.first, ["b__read"]);
    assert!(planned.request.system.contains(DEFERRED_RULE));
    assert!(planned.request.prompt.contains("no longer apply"));

    // No file (compacted, or lost): a fresh start with the marks.
    let lost = plan(resumed(&["a__ask", "d__later*"]), None);
    assert_eq!(sorted(&lost.deferred), ["d__later"]);
    assert_eq!(lost.keep.expect("kept").first, ["a__ask"]);
}

#[tokio::test]
async fn the_list_claude_code_reads_marks_the_deferred_tools_and_the_file_keeps_the_upfront_ones() {
    let dir = tempfile::tempdir().expect("a folder");
    let (sent, offer) = planned(dir.path(), new(&["a__ask", "d__later*"])).await;
    let entries = listed(&offer, &sent.tools);
    let load = |i: usize| entries[i]["_meta"]["anthropic/alwaysLoad"].clone();
    assert_eq!(entries[0]["name"], "a__ask");
    assert_eq!(load(0), serde_json::Value::Null, "upfront");
    assert_eq!(entries[1]["name"], "d__later");
    assert_eq!(load(1), json!(false), "deferred");
    assert_eq!(load(2), json!(false), "then the tool always deferred");

    let mut keeper = offer.keeper;
    keeper.reached_model().await;
    let (again, offer) = planned(dir.path(), resumed(&["a__ask", "d__later*"])).await;
    assert!(again.system == sent.system);
    assert_eq!(sorted(&offer.deferred), ["d__later"]);
}
