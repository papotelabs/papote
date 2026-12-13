//! The live layer of a conversation's tools on Papote's own loop, the cases the first build
//! left out (wiki: Core tools and cards › `papote.request_tool`, Tests): after a handoff the
//! bound holds the conversation's live changes, and the person's add while a step is in flight
//! is offered from the next step of the same turn.

use super::both;
use super::confirm_notify::result_of;
use super::request_tool::{offered, world_of};
use crate::conversation::TurnStatus;
use crate::conversation_tools::{ToolChanger, ToolsApply};
use crate::fakes::{Script, block_on};
use crate::provider::ProviderEvent;
use serde_json::json;

fn handoff(agent: &str) -> serde_json::Value {
    json!({ "agent": agent, "task": "Take it from here.", "mode": "handoff" })
}

#[test]
fn after_a_handoff_the_bound_holds_the_conversations_live_changes() {
    // `narrow` has `files.read`, not `git.push`; `helper` has every tool. The person adds
    // `git.push` and removes `files.read`: the handed-over turn keeps both decisions.
    let (w, _) = world_of("narrow", "never", &[]);
    block_on(w.engine.set_conversation_tools(
        &w.conv,
        &["git.push".into()],
        &["files.read".into()],
        false,
    ))
    .unwrap();
    w.provider
        .push_tool_call("h1", "papote__call_agent", handoff("helper"));
    w.provider.push_tool_call("g1", "git__push", json!({}));
    w.provider.push_tool_call("f1", "files__read", json!({}));
    w.provider.push_text("Pushed.");
    let run = w.send("Push it.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.conversation().agent, "helper");
    let after = offered(&w.provider.requests()[1]);
    assert!(after.contains(&"git.push".to_owned()), "{after:?}");
    assert!(!after.contains(&"files.read".to_owned()), "{after:?}");
    let (text, is_error) = result_of(&w, "f1");
    assert!(
        is_error && text.starts_with("files.read was removed from this conversation"),
        "{text}"
    );
    let calls = w.plugins.calls();
    assert_eq!(calls.len(), 1, "only the push reached a plugin");
    assert_eq!((calls[0].0.as_str(), calls[0].1.as_str()), ("git", "push"));
}

#[test]
fn the_persons_add_while_a_step_is_in_flight_is_offered_from_the_next_step() {
    let (w, _) = world_of("narrow", "never", &[]);
    // The first step waits once before answering: the person's add gets in then.
    w.provider.push(Script::Paused(vec![
        Ok(ProviderEvent::ToolCall {
            id: "f1".into(),
            name: "files__read".into(),
            input: json!({}),
        }),
        Ok(ProviderEvent::Finished("tool_use".into())),
    ]));
    w.provider.push_tool_call("g1", "git__push", json!({}));
    w.provider.push_text("Pushed.");
    let run = block_on(w.engine.send(&w.conv, "Read, then push.")).unwrap();
    let (driven, view) = both(
        w.engine.drive(&run),
        w.engine
            .set_conversation_tools(&w.conv, &["git.push".into()], &[], false),
    );
    driven.unwrap();
    let view = view.unwrap();
    assert_eq!(view.applies, ToolsApply::NextStep);
    assert!(view.offered.iter().any(|e| e.name == "git.push"));

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let requests = w.provider.requests();
    assert!(!offered(&requests[0]).contains(&"git.push".to_owned()));
    assert!(offered(&requests[1]).contains(&"git.push".to_owned()));
    let calls: Vec<_> = w
        .plugins
        .calls()
        .into_iter()
        .map(|(plugin, tool, _)| format!("{plugin}.{tool}"))
        .collect();
    assert_eq!(
        calls,
        ["files.read", "git.push"],
        "the push reached its plugin"
    );
    let changes = w.conversation().tool_changes;
    assert_eq!(changes.len(), 1, "kept by the loop's save");
    assert_eq!(
        (changes[0].tool.as_str(), changes[0].by),
        ("git.push", ToolChanger::Person)
    );
}
