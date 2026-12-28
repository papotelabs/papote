//! `answer_card` while something else holds the conversation: the loop that raised the card,
//! on its way out; a short action; a loop that drives the turn again.

use super::{World, ask_input, both, world};
use crate::card::{CardAnswer, CardStatus, QuestionAnswer};
use crate::conversation::{ConversationState, TurnStatus};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::ids::RunId;

fn sqlite() -> CardAnswer {
    CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    }
}

/// A world whose turn waits on a question card, and that turn.
fn waiting_world() -> (World, RunId) {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    let run = w.send("Pick one.");
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    (w, run)
}

#[test]
fn an_answer_as_the_card_shows_waits_for_the_loop_to_let_go() {
    let (w, run) = waiting_world();
    let card = w.pending_card();
    // The loop saved the card with its turn waiting and published `needs-you`, but still
    // holds the conversation (the bell, what was handed to it): the person answers in that
    // instant.
    let held = block_on(w.engine.hold_for_run(&w.conv, &run)).unwrap();
    let letting_go = async {
        assert_eq!(w.pending_card().id, card.id, "the answer waits");
        drop(held);
    };
    let (resumed, ()) = both(w.engine.answer_card(&card.id, &sqlite()), letting_go);
    assert_eq!(resumed.unwrap(), Some(run.clone()));
    let settled = w.cards().into_iter().find(|c| c.id == card.id).unwrap();
    assert_eq!(settled.status, Some(CardStatus::Answered));
    assert_eq!(w.turn(&run).status, TurnStatus::Running);

    // The loop drives the resumed turn: a second answer is refused at once, not waited for.
    let _driving = block_on(w.engine.hold_for_run(&w.conv, &run)).unwrap();
    let again = block_on(w.engine.answer_card(&card.id, &sqlite()));
    assert_eq!(again, Err(EngineError::Busy));
}

#[test]
fn an_answer_waits_for_a_short_action_that_holds_the_conversation() {
    let (w, run) = waiting_world();
    let card = w.pending_card();
    // A title a model wrote being saved, a change of level: never long.
    let short = w.engine.hold(&w.conv).unwrap();
    let letting_go = async {
        assert_eq!(w.pending_card().id, card.id, "the answer waits");
        drop(short);
    };
    let (resumed, ()) = both(w.engine.answer_card(&card.id, &sqlite()), letting_go);
    assert_eq!(resumed.unwrap(), Some(run));
}
