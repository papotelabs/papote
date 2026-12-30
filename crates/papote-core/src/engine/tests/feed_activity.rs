//! The feed's core records: agent tool calls, the cards an agent raises and the person's answer.

use super::{ask_input, world};
use crate::card::{CardAnswer, QuestionAnswer};
use crate::fakes::block_on;
use crate::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use serde_json::json;

fn of(w: &super::World, interface: ActivityInterface) -> Vec<Activity> {
    w.sink
        .activities()
        .into_iter()
        .filter(|a| a.interface == interface)
        .collect()
}

#[test]
fn a_failed_tool_call_is_a_tool_entry_without_its_arguments() {
    let mut w = world();
    w.engine = w.restarted().with_activity_sink(w.sink.clone());
    w.provider
        .push_tool_call("toolu_1", "papote__nothing", json!({ "secret": "hunter2" }));
    w.provider.push_text("ok");
    w.send("Go.");

    let tools = of(&w, ActivityInterface::Tool);
    assert_eq!(tools.len(), 1, "{tools:?}");
    let call = &tools[0];
    assert_eq!(call.plugin.to_string(), "papote");
    assert_eq!(call.kind.as_deref(), Some("tool.call"));
    assert_eq!(call.target, "papote.nothing");
    assert_eq!(call.outcome, ActivityOutcome::Failed);
    assert!(call.reason.is_some());
    assert_eq!(call.conversation, Some(w.conv.to_string()));
    let wire = serde_json::to_string(call).unwrap();
    assert!(!wire.contains("hunter2"), "arguments never reach the feed");
}

#[test]
fn an_ask_card_and_its_answer_are_request_and_user_entries() {
    let mut w = world();
    w.engine = w.restarted().with_activity_sink(w.sink.clone());
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.provider.push_text("SQLite it is.");
    let run = w.send("Pick a database.");

    let requests = of(&w, ActivityInterface::Request);
    assert_eq!(requests.len(), 1, "{requests:?}");
    assert_eq!(requests[0].kind.as_deref(), Some("request.ask"));
    assert_eq!(requests[0].conversation, Some(w.conv.to_string()));

    let card = w.pending_card();
    let answer = CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: Some("typed text".into()),
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();

    let users = of(&w, ActivityInterface::User);
    let answered: Vec<_> = users
        .iter()
        .filter(|a| a.kind.as_deref() == Some("user.answer"))
        .collect();
    assert_eq!(answered.len(), 1, "{users:?}");
    assert_eq!(answered[0].outcome, ActivityOutcome::Allowed);
    assert_eq!(answered[0].conversation, Some(w.conv.to_string()));
    let wire = serde_json::to_string(answered[0]).unwrap();
    assert!(
        !wire.contains("typed text"),
        "the text typed is never logged"
    );
}
