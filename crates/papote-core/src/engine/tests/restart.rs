//! Restarts: a waiting turn survives; a running one becomes `turn-failed` `interrupted`.

use super::{ask_input, world};
use crate::card::{
    CardAnswer, CardBody, CardOutcome, CardStatus, Choice, ChoiceOutcome, QuestionAnswer,
    TurnFailedChoice, TurnFailedReason,
};
use crate::conversation::{ConversationState, TurnStatus};
use crate::fakes::block_on;
use crate::history::CUT_OFF;
use crate::ids::{MessageId, ToolCallId};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::store::{ChangeSet, Store};

#[test]
fn a_turn_waiting_on_a_question_survives_a_restart() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    let run = w.send("Pick.");
    let card = w.pending_card();

    let engine = w.restarted();
    assert_eq!(block_on(engine.recover()).unwrap(), 0);
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);

    w.provider.push_text("ok");
    let answer = CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["Postgres".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    let resumed = block_on(engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(engine.drive(&resumed)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

/// Leaves a turn running with an assistant message in `status`, as a crash would.
fn crash_mid_step(
    w: &super::World,
    status: MessageStatus,
    blocks: Vec<Block>,
) -> crate::ids::RunId {
    let run = block_on(w.engine.send(&w.conv, "Work.")).unwrap();
    let msg = Message {
        id: MessageId::generate(w.ids.as_ref()),
        conversation_id: w.conv.clone(),
        turn_id: run.clone(),
        role: Role::Assistant,
        status,
        created_at: crate::time::Timestamp(0),
        blocks,
        prompt_sources: None,
        agent: None,
    };
    block_on(w.store.commit(ChangeSet {
        messages: vec![msg],
        ..Default::default()
    }))
    .unwrap();
    run
}

#[test]
fn a_running_turn_is_interrupted_and_resume_resends() {
    let w = world();
    let run = crash_mid_step(
        &w,
        MessageStatus::Streaming,
        vec![Block::Text {
            text: "Half".into(),
        }],
    );

    let engine = w.restarted();
    assert_eq!(block_on(engine.recover()).unwrap(), 1);
    assert_eq!(w.messages()[1].status, MessageStatus::Interrupted);
    assert_eq!(w.conversation().state, ConversationState::Interrupted);
    let card = w.pending_card();
    let CardBody::TurnFailed(data) = &card.body else {
        panic!("not turn-failed")
    };
    assert_eq!(data.reason, TurnFailedReason::Interrupted);
    assert_eq!(card.tool_call_id, None);

    w.provider.push_text("Whole");
    let resume = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::Resume,
        provider: None,
        model: None,
    };
    let again = block_on(engine.answer_card(&card.id, &resume))
        .unwrap()
        .unwrap();
    assert_eq!(w.conversation().state, ConversationState::Working);
    block_on(engine.drive(&again)).unwrap();
    assert_eq!(
        w.provider.requests()[0].messages.len(),
        1,
        "re-sent from the last saved point"
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(!w.turn(&run).interrupted);
}

#[test]
fn resume_without_the_card_id_resumes_an_interrupted_conversation() {
    let w = world();
    let run = crash_mid_step(&w, MessageStatus::Streaming, vec![]);
    let engine = w.restarted();
    block_on(engine.recover()).unwrap();
    assert_eq!(w.conversation().state, ConversationState::Interrupted);

    w.provider.push_text("Whole");
    let again = block_on(engine.resume_interrupted(&w.conv)).unwrap();
    assert_eq!(again, run);
    assert_eq!(w.conversation().state, ConversationState::Working);
    assert_eq!(w.cards().pop().unwrap().status, Some(CardStatus::Answered));
    block_on(engine.drive(&again)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}

#[test]
fn a_message_to_an_interrupted_conversation_queues_in_its_turn() {
    let w = world();
    crash_mid_step(&w, MessageStatus::Streaming, vec![]);
    let engine = w.restarted();
    block_on(engine.recover()).unwrap();

    let sent = block_on(engine.send(&w.conv, "Also this.")).unwrap_err();
    // `send` starts turns only on the person's turn; `send_with` queues in the open one.
    assert!(matches!(sent, crate::engine::EngineError::Conflict(_)));
    let queued = block_on(engine.send_with(&w.conv, "Also this.", &[])).unwrap();
    assert!(matches!(queued, crate::engine::Sent::Queued(_)));
    assert_eq!(w.conversation().state, ConversationState::Interrupted);
}

#[test]
fn resume_is_refused_on_a_conversation_that_is_not_interrupted() {
    let w = world();
    let refused = block_on(w.engine.resume_interrupted(&w.conv));
    assert!(matches!(
        refused,
        Err(crate::engine::EngineError::Conflict(_))
    ));

    // A turn waiting on a question is `needs-you`, not interrupted.
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.send("Pick.");
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);
    let refused = block_on(w.engine.resume_interrupted(&w.conv));
    assert!(matches!(
        refused,
        Err(crate::engine::EngineError::Conflict(_))
    ));
    assert_eq!(w.pending_card().status, Some(CardStatus::Pending));
}

#[test]
fn a_cut_off_tool_call_is_reported_not_rerun() {
    let w = world();
    let call = Block::ToolCall {
        id: ToolCallId("toolu_9".into()),
        name: "papote.ask".into(),
        input: ask_input(),
        started_at: None,
    };
    crash_mid_step(&w, MessageStatus::Complete, vec![call]);
    let engine = w.restarted();
    block_on(engine.recover()).unwrap();
    let card = w.pending_card();

    w.provider.push_text("ok");
    let resume = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::Resume,
        provider: None,
        model: None,
    };
    let again = block_on(engine.answer_card(&card.id, &resume))
        .unwrap()
        .unwrap();
    block_on(engine.drive(&again)).unwrap();
    assert_eq!(w.cards().len(), 1, "no question card was shown");
    let sent = w.provider.requests()[0].messages.last().cloned().unwrap();
    assert_eq!(
        sent.blocks,
        vec![Block::ToolResult {
            tool_call_id: ToolCallId("toolu_9".into()),
            content: CUT_OFF.into(),
            is_error: true,
            command: None,
            failure: None,
            images: Vec::new(),
        }]
    );
}

#[test]
fn stop_on_an_interrupted_turn_expires_the_card() {
    let w = world();
    let run = crash_mid_step(&w, MessageStatus::Streaming, vec![]);
    let engine = w.restarted();
    block_on(engine.recover()).unwrap();
    let card = w.pending_card();
    let switch = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::SwitchModel,
        provider: None,
        model: Some("fake-small".into()),
    };
    assert!(
        block_on(engine.answer_card(&card.id, &switch)).is_err(),
        "an interrupted turn takes Resume or Stop"
    );
    assert_eq!(w.conversation().state, ConversationState::Interrupted);
    let stop = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::Stop,
        provider: None,
        model: None,
    };
    assert_eq!(block_on(engine.answer_card(&card.id, &stop)).unwrap(), None);
    let card = w.cards().pop().unwrap();
    assert_eq!(card.status, Some(CardStatus::Expired));
    assert_eq!(
        card.outcome,
        Some(CardOutcome::Choice(ChoiceOutcome {
            choice: Choice::Stopped,
            model: None,
        }))
    );
    assert!(card.settled_at.is_some());
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}
