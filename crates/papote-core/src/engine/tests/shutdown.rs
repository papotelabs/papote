//! The server stops: a running turn is left `interrupted` (resumable), as a restart leaves it;
//! a waiting one survives; nothing new starts.

use super::{ask_input, both, world};
use crate::card::{CardAnswer, CardBody, TurnFailedChoice, TurnFailedReason};
use crate::conversation::{ConversationState, TurnStatus};
use crate::engine::EngineError;
use crate::engine::shutdown::STOPPING;
use crate::fakes::{Script, block_on};
use crate::message::{MessageStatus, Role};
use crate::provider::ProviderEvent;

#[test]
fn shutdown_while_streaming_leaves_the_turn_interrupted_and_resume_finishes_it() {
    let w = world();
    w.provider
        .push(Script::Hang(vec![Ok(ProviderEvent::TextDelta(
            "Half an ans".into(),
        ))]));
    let run = block_on(w.engine.send(&w.conv, "Tell me a story.")).unwrap();

    let (driven, stopped) = both(w.engine.drive(&run), w.engine.shutdown());
    driven.unwrap();
    assert_eq!(stopped.unwrap(), 1, "one turn interrupted");
    assert!(w.engine.in_progress().is_empty());
    assert_eq!(
        w.plugins.shutdowns(),
        1,
        "the plugins' processes are stopped"
    );

    // Not ended as stopped by the person: interrupted, as a restart leaves it.
    let turn = w.turn(&run);
    assert_eq!(turn.status, TurnStatus::Waiting);
    assert!(turn.interrupted);
    assert_eq!(turn.ended_at, None);
    assert_eq!(turn.steps, 1, "the step's count is kept");
    let msgs = w.messages();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[1].role, Role::Assistant);
    assert_eq!(msgs[1].status, MessageStatus::Interrupted);
    assert!(msgs[1].blocks.is_empty(), "the partial text is not kept");
    assert_eq!(w.conversation().state, ConversationState::Interrupted);
    let card = w.pending_card();
    let CardBody::TurnFailed(data) = &card.body else {
        panic!("not turn-failed: {card:?}")
    };
    assert_eq!(data.reason, TurnFailedReason::Interrupted);

    // The next server resumes it.
    let engine = w.restarted();
    assert_eq!(
        block_on(engine.recover()).unwrap(),
        0,
        "nothing left running"
    );
    w.provider.push_text("A whole story.");
    let resume = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::Resume,
        provider: None,
        model: None,
    };
    let again = block_on(engine.answer_card(&card.id, &resume))
        .unwrap()
        .unwrap();
    assert_eq!(again, run);
    block_on(engine.drive(&again)).unwrap();
    let turn = w.turn(&run);
    assert_eq!(turn.status, TurnStatus::Completed);
    assert!(!turn.interrupted);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
    let last = w.messages().pop().unwrap();
    assert_eq!(last.status, MessageStatus::Complete);
}

#[test]
fn a_turn_waiting_on_a_card_is_left_waiting() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    let run = w.send("Pick.");
    let card = w.pending_card();

    assert_eq!(block_on(w.engine.shutdown()).unwrap(), 0);
    let turn = w.turn(&run);
    assert_eq!(turn.status, TurnStatus::Waiting);
    assert!(!turn.interrupted);
    assert_eq!(w.pending_card().id, card.id, "its card still waits");
}

#[test]
fn a_turn_saved_but_not_driven_yet_is_interrupted_and_never_driven() {
    let w = world();
    let run = block_on(w.engine.send(&w.conv, "Work.")).unwrap();

    assert_eq!(block_on(w.engine.shutdown()).unwrap(), 1);
    // The drive the server spawned after the send comes too late: it does nothing.
    block_on(w.engine.drive(&run)).unwrap();
    assert!(w.provider.requests().is_empty(), "no model call");
    let turn = w.turn(&run);
    assert_eq!(turn.status, TurnStatus::Waiting);
    assert!(turn.interrupted);
}

#[test]
fn no_action_starts_once_the_stop_began() {
    let w = world();
    assert!(w.engine.begin_shutdown());
    assert!(!w.engine.begin_shutdown(), "only the first call begins it");

    let refused = block_on(w.engine.send(&w.conv, "Hello?")).unwrap_err();
    assert_eq!(refused, EngineError::Conflict(STOPPING.into()));
    assert_eq!(block_on(w.engine.stop(&w.conv)).unwrap_err(), refused);
    assert!(w.messages().is_empty(), "nothing saved");
}
