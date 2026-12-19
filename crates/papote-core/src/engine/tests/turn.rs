//! A turn: streamed text, `papote.ask`, tool errors, provider failures.

use super::{ask_input, world};
use crate::card::{
    CardAnswer, CardBody, CardOutcome, CardStatus, QuestionAnswer, TurnFailedChoice,
    TurnFailedReason,
};
use crate::conversation::{ConversationState, TurnStatus};
use crate::engine::EngineError;
use crate::fakes::{Script, block_on};
use crate::message::{Block, MessageStatus, Role};
use crate::provider::{ProviderError, ProviderErrorKind, ProviderEvent, Usage};
use crate::view::PatchOp;
use serde_json::json;

#[test]
fn text_streams_as_appends_and_is_saved() {
    let w = world();
    w.provider.push_text("Hello world");
    let run = w.send("Say hello.");

    assert_eq!(w.sink.appended(&w.topic()), " world");
    let first_block_set = w.sink.ops().into_iter().any(|(_, op)| {
        matches!(op, PatchOp::Set { ref path, ref value } if path.len() == 4 && value["text"] == "Hello")
    });
    assert!(
        first_block_set,
        "the first chunk opens the block with a set"
    );

    let msgs = w.messages();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[1].role, Role::Assistant);
    assert_eq!(msgs[1].status, MessageStatus::Complete);
    assert_eq!(
        msgs[1].blocks,
        vec![Block::Text {
            text: "Hello world".into()
        }]
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let conv = w.conversation();
    assert_eq!(conv.state, ConversationState::YourTurn);
    assert_eq!(conv.title, "Say hello");

    let req = &w.provider.requests()[0];
    assert_eq!(req.model, "fake-model");
    assert_eq!(req.messages.len(), 1);
    assert_eq!(req.tools[0].name, "papote__ask");
}

#[test]
fn cost_is_counted_from_usage() {
    let w = world();
    w.provider.push(Script::Stream(vec![
        Ok(ProviderEvent::TextDelta("ok".into())),
        Ok(ProviderEvent::Usage(Usage {
            input_tokens: 1000,
            output_tokens: 500,
            ..Default::default()
        })),
        Ok(ProviderEvent::Finished("end_turn".into())),
    ]));
    let run = w.send("hi");
    // $1/MTok in, $2/MTok out: 1000 + 1000 micros.
    assert_eq!(w.turn(&run).cost_micros, 2000);
    assert_eq!(w.conversation().cost_micros, 2000);
}

#[test]
fn ask_suspends_the_turn_and_the_answer_resumes_it() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.provider.push_text("SQLite it is.");
    let run = w.send("Pick a database.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);
    let card = w.pending_card();
    assert_eq!(card.kind(), "question");
    assert_eq!(
        card.tool_call_id.as_ref().map(|t| t.0.as_str()),
        Some("toolu_1")
    );
    assert_eq!(
        card.fallback,
        "Question: Which database? (SQLite, Postgres, Other)"
    );
    assert_eq!(w.provider.requests().len(), 1);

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
    let resumed = block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
    assert_eq!(resumed.as_ref(), Some(&run));
    block_on(w.engine.drive(&run)).unwrap();

    let card = w.cards().into_iter().next().unwrap();
    assert_eq!(card.status, Some(CardStatus::Answered));
    assert!(matches!(card.outcome, Some(CardOutcome::Question(_))));
    let second = &w.provider.requests()[1];
    let result = second.messages.last().unwrap();
    assert_eq!(result.role, Role::Tool);
    assert_eq!(
        result.blocks,
        vec![Block::ToolResult {
            tool_call_id: card.tool_call_id.clone().unwrap(),
            content: "Database: SQLite".into(),
            is_error: false,
            command: None,
            failure: None,
            images: Vec::new(),
        }]
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}

#[test]
fn a_card_is_answered_once_and_with_its_own_kind() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.send("Pick.");
    let card = w.pending_card();
    let wrong = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::Resume,
        provider: None,
        model: None,
    };
    assert!(matches!(
        block_on(w.engine.answer_card(&card.id, &wrong)),
        Err(EngineError::Invalid(_))
    ));
    let bad = CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["Mongo".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    assert!(matches!(
        block_on(w.engine.answer_card(&card.id, &bad)),
        Err(EngineError::Invalid(_))
    ));
    let dismiss = CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec![],
            other: None,
            notes: None,
            dismissed: true,
            attachments: vec![],
        }],
    };
    block_on(w.engine.answer_card(&card.id, &dismiss)).unwrap();
    assert_eq!(w.cards()[0].status, Some(CardStatus::Declined));
    assert!(matches!(
        block_on(w.engine.answer_card(&card.id, &dismiss)),
        Err(EngineError::Conflict(_))
    ));
}

#[test]
fn invalid_or_unknown_tool_calls_get_error_results() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", json!({ "questions": [] }));
    w.provider
        .push_tool_call("toolu_2", "files__read", json!({}));
    w.provider.push_text("Sorry.");
    let run = w.send("Go.");
    assert!(w.cards().is_empty());
    let reqs = w.provider.requests();
    assert_eq!(reqs.len(), 3);
    let first = reqs[1].messages.last().unwrap();
    assert!(
        matches!(&first.blocks[0], Block::ToolResult { is_error: true, content, .. } if content.starts_with("invalid params"))
    );
    let second = reqs[2].messages.last().unwrap();
    // Every result of a `files.*` call reaches the model marked as that plugin's, the core's
    // refusal included.
    let unknown =
        crate::plugin::plugin_text::mark_tool_result("files.read", "unknown tool: files.read");
    assert!(
        matches!(&second.blocks[0], Block::ToolResult { is_error: true, content, .. } if *content == unknown),
        "{:?}",
        second.blocks[0]
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn a_turn_cannot_start_while_another_waits() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.send("Pick.");
    assert!(matches!(
        block_on(w.engine.send(&w.conv, "again")),
        Err(EngineError::Conflict(_))
    ));
    assert!(matches!(
        block_on(w.engine.send(&w.conv, "  ")),
        Err(EngineError::Invalid(_))
    ));
}

#[test]
fn a_provider_failure_raises_turn_failed_and_retry_resumes() {
    let w = world();
    w.provider.push(Script::Refuse(ProviderError {
        kind: ProviderErrorKind::RateLimit,
        message: "slow down".into(),
        retry_after_seconds: Some(30),
    }));
    let run = w.send("hi");
    let card = w.pending_card();
    let CardBody::TurnFailed(data) = &card.body else {
        panic!("not turn-failed")
    };
    assert_eq!(data.reason, TurnFailedReason::RateLimit);
    assert_eq!(data.retry_after_seconds, Some(30));
    assert_eq!(card.fallback, "Turn failed: rate-limit. slow down");
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);

    let resume = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::Resume,
        provider: None,
        model: None,
    };
    assert!(
        block_on(w.engine.answer_card(&card.id, &resume)).is_err(),
        "Resume is for interrupted turns"
    );
    w.provider.push_text("hello");
    let retry = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::Retry,
        provider: None,
        model: None,
    };
    let again = block_on(w.engine.answer_card(&card.id, &retry))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&again)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.turn(&run).steps, 2);
}

#[test]
fn a_stream_cut_mid_answer_keeps_no_text_and_is_not_sent_back() {
    let w = world();
    w.provider.push(Script::Stream(vec![
        Ok(ProviderEvent::TextDelta("Half an ans".into())),
        Err(ProviderError::new(
            ProviderErrorKind::Unavailable,
            "overloaded",
        )),
    ]));
    w.send("hi");
    let msgs = w.messages();
    assert_eq!(msgs[1].status, MessageStatus::Interrupted);
    assert!(msgs[1].blocks.is_empty(), "a cut-off answer keeps no text");

    // The last patch on the message replaces the streamed text with no blocks.
    let path = crate::path!["messages", msgs[1].id.to_string()];
    let last = w
        .sink
        .ops()
        .into_iter()
        .rev()
        .find_map(|(_, op)| match op {
            PatchOp::Set { path: p, value } if p == path => Some(value),
            _ => None,
        })
        .unwrap();
    assert_eq!(last["status"], "interrupted");
    assert_eq!(last["blocks"], json!([]));

    let card = w.pending_card();
    w.provider.push_text("Whole answer");
    let retry = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::Retry,
        provider: None,
        model: None,
    };
    let run = block_on(w.engine.answer_card(&card.id, &retry))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    let second = &w.provider.requests()[1];
    assert_eq!(second.messages.len(), 1, "the cut answer is not sent back");
    assert_eq!(second.messages[0].role, Role::User);
}

#[test]
fn a_tool_call_id_reused_in_a_later_turn_does_not_get_the_old_cards_answer() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.provider.push_text("SQLite it is.");
    let first = w.send("Pick a database.");
    let card = w.pending_card();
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
    block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
    block_on(w.engine.drive(&first)).unwrap();
    assert_eq!(w.turn(&first).status, TurnStatus::Completed);

    // The agent uses the same call id again in a new turn: a new question, not the old answer.
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    let second = w.send("And the cache?");
    assert_eq!(w.turn(&second).status, TurnStatus::Waiting);
    let pending = w.pending_card();
    assert_eq!((pending.kind(), &pending.turn_id), ("question", &second));
}
