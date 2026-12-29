//! `papote.request_tool` for an agent whose file sets a fixed `tools` list that does not name
//! it: in a workspace every agent is served it ([`crate::tools::OFFERED_UNLESS_DENIED`]),
//! unless its file denies it, the person removed it, or the agent that called it or handed it
//! the turn does not have it; what it asks for is still judged by the level, the caller's bound
//! and [`crate::request_tool::NOT_REQUESTABLE`].

use super::World;
use super::agents::{file, start_with, tool, with_agents};
use super::call_agent::call;
use super::confirm_notify::result_of;
use super::request_tool::{offered, request};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::request_tool::REQUEST_TOOL;
use serde_json::json;

/// `with_agents` plus `fixed`, whose front matter has `lists` (its `tools` and
/// `disallowedTools` lines), `caller` (`files.read`, `papote.call_agent`: no
/// `papote.request_tool`) and `closed` (the same, denying `papote.request_tool`); the plugins
/// offer `files.read` and `git.push`; the dev loop on, so `papote.request_restart` is a tool
/// here; a conversation of `agent` on Never ask.
fn world_with(lists: &str, agent: &str) -> World {
    let (mut w, files) = with_agents();
    let agent_file = |name: &str, lists: &str| {
        file(
            &format!(".papote/agents/{name}.md"),
            &format!("---\nname: {name}\ndescription: Works.\n{lists}---\nWork."),
        )
    };
    files.0.lock().unwrap().extend([
        agent_file("fixed", lists),
        agent_file("caller", "tools: [files.read, papote.call_agent]\n"),
        agent_file(
            "closed",
            "tools: [files.read, papote.call_agent]\ndisallowedTools: [papote.request_tool]\n",
        ),
    ]);
    w.engine = w
        .restarted()
        .with_agent_files(files.clone())
        .with_dev_loop(true);
    w.plugins
        .set_tools(vec![tool("files__read"), tool("git__push")]);
    start_with(&mut w, agent);
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::new("never").unwrap()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    w
}

fn has(list: &[String], name: &str) -> bool {
    list.iter().any(|n| n == name)
}

#[test]
fn every_list_is_offered_request_tool_unless_something_denies_it() {
    use crate::agent_file::ToolFilter;
    use crate::tools::offered_to;
    let file = |tools: &[&str], deny: &[&str]| {
        ToolFilter::new(
            Some(tools.iter().map(|t| (*t).to_owned()).collect()),
            deny.iter().map(|t| (*t).to_owned()).collect(),
        )
    };
    let fixed = file(&["files.read"], &[]);
    assert!(
        offered_to(&fixed, REQUEST_TOOL),
        "a list that does not name it"
    );
    assert!(offered_to(&ToolFilter::default(), REQUEST_TOOL));
    assert!(
        !offered_to(&fixed, "git.push"),
        "the rule is for request_tool alone"
    );
    for deny in [REQUEST_TOOL, "papote.*", "*.request_tool", "*"] {
        assert!(
            !offered_to(&file(&["files.read"], &[deny]), REQUEST_TOOL),
            "{deny}"
        );
    }
    let removed = fixed
        .clone()
        .with_changes(Vec::new(), vec![REQUEST_TOOL.to_owned()]);
    assert!(!offered_to(&removed, REQUEST_TOOL), "the person's removal");
    // Bounded by a caller or a handoff: never where the outer layer denies it.
    let closed = file(&["papote.call_agent"], &[REQUEST_TOOL]);
    let named = file(&[REQUEST_TOOL], &[]);
    assert!(!offered_to(&named.within(closed), REQUEST_TOOL));
    assert!(offered_to(
        &fixed.clone().within(fixed.clone()),
        REQUEST_TOOL
    ));
    assert!(!offered_to(
        &ToolFilter::always_present_only(),
        REQUEST_TOOL
    ));
    assert!(!offered_to(&crate::learn::teacher_filter(), REQUEST_TOOL));
    assert!(
        offered_to(&fixed.unattended(), REQUEST_TOOL),
        "not withheld"
    );
}

#[test]
fn a_fixed_list_without_request_tool_is_served_it_and_gets_what_it_asks_for() {
    let w = world_with("tools: [files.read]\n", "fixed");
    w.provider.push_tool_call("p0", "git__push", json!({}));
    w.provider
        .push_tool_call("t1", "papote__request_tool", request("git.push"));
    w.provider.push_tool_call("p1", "git__push", json!({}));
    w.provider.push_text("Pushed.");
    let run = w.send("Push it.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let requests = w.provider.requests();
    let first = offered(&requests[0]);
    assert!(has(&first, REQUEST_TOOL), "{first:?}");
    assert!(!has(&first, "git.push"), "{first:?}");
    // The missing tool names the way, and the way works.
    assert_eq!(
        result_of(&w, "p0"),
        (
            "git.push exists but is not available to this conversation. papote__request_tool \
             adds it at once at your approval level."
                .into(),
            true
        )
    );
    let (text, is_error) = result_of(&w, "t1");
    assert!(!is_error && text.starts_with("Added: git.push."), "{text}");
    assert!(has(&offered(&requests[2]), "git.push"), "the next step");
    let calls = w.plugins.calls();
    assert_eq!(
        calls.len(),
        1,
        "only the push after the add reached the plugin"
    );
    assert_eq!((calls[0].0.as_str(), calls[0].1.as_str()), ("git", "push"));
}

#[test]
fn a_denial_in_the_file_or_the_persons_removal_keeps_it_away() {
    for lists in [
        "tools: [files.read]\ndisallowedTools: [papote.request_tool]\n",
        "tools: [files.read]\ndisallowedTools: [papote.*]\n",
        "tools: [files.read]\ndisallowedTools: [\"*.request_tool\"]\n",
    ] {
        let w = world_with(lists, "fixed");
        w.provider
            .push_tool_call("t1", "papote__request_tool", request("git.push"));
        w.provider.push_text("Cannot.");
        w.send("Push it.");
        assert!(
            !has(&offered(&w.provider.requests()[0]), REQUEST_TOOL),
            "{lists}"
        );
        assert_eq!(
            result_of(&w, "t1"),
            (
                "papote.request_tool exists but is not available to this conversation. Only \
                 the person can add it, in this conversation's tools."
                    .into(),
                true
            ),
            "{lists}"
        );
        assert!(w.conversation().tool_changes.is_empty(), "{lists}");
    }

    let w = world_with("tools: [files.read]\n", "fixed");
    block_on(
        w.engine
            .set_conversation_tools(&w.conv, &[], &[REQUEST_TOOL.into()], false),
    )
    .unwrap();
    w.provider
        .push_tool_call("t1", "papote__request_tool", request("git.push"));
    w.provider.push_text("Cannot.");
    w.send("Push it.");
    assert!(!has(&offered(&w.provider.requests()[0]), REQUEST_TOOL));
    let (text, is_error) = result_of(&w, "t1");
    assert!(
        is_error && text.starts_with("papote.request_tool was removed from this conversation"),
        "{text}"
    );
}

#[test]
fn a_called_agent_never_gets_more_than_its_caller() {
    // `caller` does not name it: it and the agent it calls are served it, and what that agent
    // asks for past its caller's tools is refused.
    let w = world_with("tools: [files.read]\n", "caller");
    w.provider.push_tool_call(
        "c1",
        "papote__call_agent",
        call("fixed", "Push it.", "nested"),
    );
    w.provider
        .push_tool_call("t1", "papote__request_tool", request("git.push"));
    w.provider.push_text("My caller cannot push either.");
    w.provider.push_text("Not pushed.");
    w.send("Push it.");
    let requests = w.provider.requests();
    assert!(has(&offered(&requests[0]), REQUEST_TOOL), "the caller");
    assert!(
        has(&offered(&requests[1]), REQUEST_TOOL),
        "the called agent"
    );
    assert_eq!(
        result_of(&w, "t1"),
        (
            "git.push is not available to the agent that called you: a called agent never \
             gets more than its caller. Ask the person, or tell your caller."
                .into(),
            true
        )
    );
    assert!(w.conversation().tool_changes.is_empty());

    // `closed` denies it: an agent it calls or hands the turn to is not served it, though
    // that agent's own file names it.
    for mode in ["nested", "handoff"] {
        let w = world_with("tools: [files.read, papote.request_tool]\n", "closed");
        w.provider
            .push_tool_call("c1", "papote__call_agent", call("fixed", "Push it.", mode));
        w.provider
            .push_tool_call("t1", "papote__request_tool", request("git.push"));
        w.provider.push_text("Cannot.");
        w.provider.push_text("Not pushed.");
        w.send("Push it.");
        let requests = w.provider.requests();
        assert!(!has(&offered(&requests[0]), REQUEST_TOOL), "{mode}");
        assert!(!has(&offered(&requests[1]), REQUEST_TOOL), "{mode}");
        let (text, is_error) = result_of(&w, "t1");
        assert!(
            is_error && text.starts_with("papote.request_tool exists but"),
            "{mode}: {text}"
        );
        assert!(w.conversation().tool_changes.is_empty(), "{mode}");
    }
}

#[test]
fn what_cannot_be_requested_stays_so() {
    let w = world_with("tools: [files.read]\n", "fixed");
    w.provider.push_tool_call(
        "t1",
        "papote__request_tool",
        request("papote.request_restart"),
    );
    w.provider.push_text("Cannot.");
    w.send("Restart.");
    let first = offered(&w.provider.requests()[0]);
    assert!(has(&first, REQUEST_TOOL) && !has(&first, "papote.request_restart"));
    assert_eq!(
        result_of(&w, "t1"),
        ("unknown tool: papote.request_restart".into(), true)
    );
    assert!(w.conversation().tool_changes.is_empty());
}
