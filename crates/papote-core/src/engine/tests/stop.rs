//! `conversation.stop`: the person stops a turn while it streams or waits on a card.

use super::{ask_input, both, world};
use crate::card::{
    BudgetChoice, CardAnswer, CardBody, CardStatus, QuestionAnswer, TurnFailedChoice,
};
use crate::conversation::{ConversationState, SettingsPatch, TurnStatus};
use crate::engine::EngineError;
use crate::fakes::{Script, block_on};
use crate::history::STOPPED;
use crate::ids::{ConversationId, ToolCallId};
use crate::message::{Block, MessageStatus, Role};
use crate::provider::ProviderEvent;
use crate::view::PatchOp;
use serde_json::json;

fn hanging_text(text: &str) -> Script {
    Script::Hang(vec![Ok(ProviderEvent::TextDelta(text.into()))])
}

#[test]
fn stop_while_streaming_ends_the_turn_and_drops_the_partial_text() {
    let w = world();
    w.provider.push(hanging_text("Half an ans"));
    let run = block_on(w.engine.send(&w.conv, "Tell me a story.")).unwrap();

    let (driven, stopped) = both(w.engine.drive(&run), w.engine.stop(&w.conv));
    driven.unwrap();
    assert_eq!(stopped.unwrap(), Some(run.clone()));

    // The text was shown while it streamed…
    assert_eq!(w.sink.appended(&w.topic()), "");
    let shown = w.sink.ops().into_iter().any(
        |(_, op)| matches!(op, PatchOp::Set { ref value, .. } if value["text"] == "Half an ans"),
    );
    assert!(shown, "the partial text was streamed to the shell");
    // …but is not kept: the message is marked stopped and empty, as after a crash.
    let msgs = w.messages();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[1].role, Role::Assistant);
    assert_eq!(msgs[1].status, MessageStatus::Stopped);
    assert!(msgs[1].blocks.is_empty());
    let republished = w.sink.ops().into_iter().any(
        |(_, op)| matches!(op, PatchOp::Set { ref value, .. } if value["status"] == "stopped"),
    );
    assert!(republished, "the stopped message is patched to the shell");

    let turn = w.turn(&run);
    assert_eq!(turn.status, TurnStatus::Stopped);
    assert!(turn.ended_at.is_some());
    assert_eq!(turn.steps, 1);
    let conv = w.conversation();
    assert_eq!(conv.state, ConversationState::YourTurn);
    assert!(w.cards().is_empty());
}

#[test]
fn stop_then_send_again_does_not_send_the_stopped_text() {
    let w = world();
    w.provider.push(hanging_text("Never kept"));
    let run = block_on(w.engine.send(&w.conv, "First.")).unwrap();
    let (driven, stopped) = both(w.engine.drive(&run), w.engine.stop(&w.conv));
    driven.unwrap();
    stopped.unwrap();

    w.provider.push_text("Fine.");
    let second = w.send("Second.");
    assert_eq!(w.turn(&second).status, TurnStatus::Completed);
    let req = &w.provider.requests()[1];
    let sent = serde_json::to_string(&req.messages).unwrap();
    assert!(!sent.contains("Never kept"), "{sent}");
    assert_eq!(req.messages.len(), 2);
    assert!(req.messages.iter().all(|m| m.role == Role::User));
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}

#[test]
fn stop_while_a_question_is_pending_expires_the_card_and_answers_the_call() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    let run = w.send("Pick a database.");
    let card = w.pending_card();

    assert_eq!(block_on(w.engine.stop(&w.conv)).unwrap(), Some(run.clone()));

    let card = w.cards().into_iter().find(|c| c.id == card.id).unwrap();
    assert_eq!(card.status, Some(CardStatus::Expired));
    assert!(card.settled_at.is_some());
    assert_eq!(card.outcome, None);
    let published = w.sink.ops().into_iter().any(
        |(_, op)| matches!(op, PatchOp::Set { ref value, .. } if value["status"] == "expired"),
    );
    assert!(published, "the expired card is patched to the shell");

    let msgs = w.messages();
    let tool = msgs.last().unwrap();
    assert_eq!(tool.role, Role::Tool);
    assert_eq!(
        tool.blocks,
        vec![Block::ToolResult {
            tool_call_id: ToolCallId("toolu_1".into()),
            content: STOPPED.into(),
            is_error: true,
            command: None,
            failure: None,
            images: Vec::new(),
        }]
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);

    // The card can no longer be answered…
    let answer = CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    assert!(matches!(
        block_on(w.engine.answer_card(&card.id, &answer)),
        Err(EngineError::Conflict(_))
    ));
    // …and the next turn sends the call with its "stopped" result.
    w.provider.push_text("Ok.");
    w.send("Never mind.");
    let req = &w.provider.requests()[1];
    assert_eq!(req.messages.len(), 4);
    assert!(req.messages[2].has_result_for(&ToolCallId("toolu_1".into())));
    let sent = serde_json::to_string(&req.messages[2]).unwrap();
    assert!(sent.contains(STOPPED), "{sent}");
}

#[test]
fn stop_while_budget_paused_expires_the_card() {
    let w = world();
    let patch = SettingsPatch {
        max_steps_per_turn: Some(1),
        max_cost_per_turn: None,
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &patch)).unwrap();
    w.provider.push_tool_call("toolu_1", "nope__x", json!({}));
    let run = w.send("loop");
    let card = w.pending_card();
    assert!(matches!(card.body, CardBody::BudgetPaused(_)));

    assert_eq!(block_on(w.engine.stop(&w.conv)).unwrap(), Some(run.clone()));
    let card = w.cards().into_iter().find(|c| c.id == card.id).unwrap();
    assert_eq!(card.status, Some(CardStatus::Expired));
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
    let go = CardAnswer::BudgetPaused {
        choice: BudgetChoice::ContinueOnce,
    };
    assert!(block_on(w.engine.answer_card(&card.id, &go)).is_err());
}

#[test]
fn stop_after_a_restart_expires_the_interrupted_card() {
    let w = world();
    w.provider.push(hanging_text("cut"));
    let run = block_on(w.engine.send(&w.conv, "hi")).unwrap();
    // The first engine "crashes" mid-stream: it never ends the step.
    let restarted = w.restarted();
    block_on(restarted.recover()).unwrap();
    assert_eq!(
        block_on(restarted.stop(&w.conv)).unwrap(),
        Some(run.clone())
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert!(
        w.cards()
            .iter()
            .all(|c| c.status == Some(CardStatus::Expired))
    );
    let stop = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::Stop,
        provider: None,
        model: None,
    };
    let card = w.cards().remove(0);
    assert!(block_on(restarted.answer_card(&card.id, &stop)).is_err());
}

#[test]
fn stop_before_the_turn_starts_running_ends_it() {
    let w = world();
    w.provider.push_text("never asked");
    let run = block_on(w.engine.send(&w.conv, "hi")).unwrap();
    assert_eq!(block_on(w.engine.stop(&w.conv)).unwrap(), Some(run.clone()));
    // The task that was to drive it finds it stopped and does nothing.
    block_on(w.engine.drive(&run)).unwrap();
    assert!(w.provider.requests().is_empty());
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}

#[test]
fn stop_with_nothing_running_returns_none_and_changes_nothing() {
    let w = world();
    let commits = w.store.commits();
    let ops = w.sink.ops().len();
    assert_eq!(block_on(w.engine.stop(&w.conv)).unwrap(), None);

    w.provider.push_text("Done.");
    let run = w.send("hi");
    let commits_after_turn = w.store.commits();
    assert!(commits_after_turn > commits);
    let ops_after_turn = w.sink.ops().len();
    assert_eq!(block_on(w.engine.stop(&w.conv)).unwrap(), None);
    assert_eq!(w.store.commits(), commits_after_turn);
    assert_eq!(w.sink.ops().len(), ops_after_turn);
    assert!(ops_after_turn > ops);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn stop_of_an_unknown_conversation_is_not_found() {
    let w = world();
    let other = ConversationId::parse("c_01J00000000000000000000000").unwrap();
    assert!(matches!(
        block_on(w.engine.stop(&other)),
        Err(EngineError::NotFound { .. })
    ));
}
