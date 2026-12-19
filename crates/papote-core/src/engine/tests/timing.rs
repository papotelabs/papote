//! What a view times and counts without its own clock: the turns of the snapshot (when each
//! started and ended), the header's message count, and when each tool call began to run.

use super::{ask_input, world};
use crate::card::{CardAnswer, QuestionAnswer};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::message::{Block, Message, Role};
use crate::time::Timestamp;
use crate::view::{PatchOp, PathSeg, Topic};
use serde_json::json;

fn call_started(m: &Message) -> Vec<Option<Timestamp>> {
    m.blocks
        .iter()
        .filter_map(|b| match b {
            Block::ToolCall { started_at, .. } => Some(*started_at),
            _ => None,
        })
        .collect()
}

#[test]
fn the_snapshot_holds_each_turn_with_when_it_ended() {
    let w = world();
    w.provider.push_text("One.");
    let first = w.send("First.");
    w.provider.push_text("Two.");
    let second = w.send("Second.");

    let snap = block_on(w.engine.conversation_snapshot(&w.conv)).unwrap();
    assert_eq!(snap.turns.len(), 2);
    for run in [&first, &second] {
        let turn = &snap.turns[run];
        assert_eq!(turn.status, TurnStatus::Completed);
        let ended = turn.ended_at.expect("a completed turn has its end");
        assert!(ended > turn.started_at);
    }
    let json = serde_json::to_value(&snap).unwrap();
    assert!(json["turns"][first.to_string()]["endedAt"].is_number());
}

#[test]
fn every_saved_turn_is_published_and_the_last_patch_carries_its_end() {
    let w = world();
    w.provider.push_text("Hi.");
    let run = w.send("Hello.");
    let turn_sets: Vec<serde_json::Value> = w
        .sink
        .ops()
        .into_iter()
        .filter(|(topic, _)| *topic == w.topic())
        .filter_map(|(_, op)| match op {
            PatchOp::Set { path, value }
                if path == vec![PathSeg::from("turns"), PathSeg::from(run.to_string())] =>
            {
                Some(value)
            }
            _ => None,
        })
        .collect();
    // Saved on send, on the step, and when it completed.
    assert!(turn_sets.len() >= 3, "{turn_sets:?}");
    assert_eq!(turn_sets[0]["status"], "running");
    assert!(turn_sets[0].get("endedAt").is_none());
    let last = turn_sets.last().unwrap();
    assert_eq!(last["status"], "completed");
    assert_eq!(
        last["endedAt"],
        json!(w.turn(&run).ended_at.map(|t| t.0)),
        "the patch carries the saved end"
    );
}

#[test]
fn the_header_counts_every_message_and_its_last_patch_agrees() {
    let w = world();
    assert_eq!(w.conversation().message_count, 0);
    w.provider
        .push_tool_call("toolu_1", "papote__rename", json!({ "title": "Named" }));
    w.provider.push_text("Done.");
    w.send("Name it.");

    // The person's message, the call, its result, the answer.
    assert_eq!(w.messages().len(), 4);
    let saved = w.conversation();
    assert_eq!(saved.message_count, 4);
    let last_header = w
        .sink
        .ops()
        .into_iter()
        .filter(|(topic, _)| *topic == Topic::Conversations)
        .filter_map(|(_, op)| match op {
            PatchOp::Set { value, .. } => Some(value),
            _ => None,
        })
        .next_back()
        .unwrap();
    assert_eq!(last_header["messageCount"], 4);
    let snap = block_on(w.engine.conversations_snapshot()).unwrap();
    let listed = snap.conversations[&w.conv].as_ref().unwrap();
    assert_eq!(listed.message_count, 4);
}

#[test]
fn a_stop_counts_the_results_it_adds() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    let run = w.send("Ask me.");
    assert_eq!(w.conversation().message_count, 2);
    block_on(w.engine.stop(&w.conv)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert!(w.turn(&run).ended_at.is_some());
    // The tool message with "stopped by the person".
    assert_eq!(w.messages().len(), 3);
    assert_eq!(w.conversation().message_count, 3);
}

#[test]
fn a_call_is_stamped_when_it_runs_and_keeps_its_stamp_across_a_card() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.provider.push_text("Fine.");
    let run = w.send("Pick one.");

    let msgs = w.messages();
    let call = &msgs[1];
    let [Some(started)] = call_started(call)[..] else {
        panic!("the call is stamped once it runs: {call:?}");
    };
    assert!(started >= call.created_at);
    // Published before the card: the block set carries the stamp.
    let stamped = w.sink.ops().into_iter().any(|(_, op)| {
        matches!(&op, PatchOp::Set { path, value }
            if path.len() == 4 && value["type"] == "toolCall" && value["startedAt"] == started.0)
    });
    assert!(stamped);

    w.clock.advance(5_000);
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
    block_on(w.engine.drive(&run)).unwrap();
    let msgs = w.messages();
    assert_eq!(call_started(&msgs[1]), vec![Some(started)], "set once");
    assert_eq!(msgs[2].role, Role::Tool);
}

#[test]
fn calls_of_one_answer_are_stamped_one_after_the_other() {
    let w = world();
    w.provider.push(crate::fakes::Script::Stream(vec![
        Ok(crate::provider::ProviderEvent::ToolCall {
            id: "toolu_1".into(),
            name: "papote__rename".into(),
            input: json!({ "title": "A" }),
        }),
        Ok(crate::provider::ProviderEvent::ToolCall {
            id: "toolu_2".into(),
            name: "papote__rename".into(),
            input: json!({ "title": "B" }),
        }),
        Ok(crate::provider::ProviderEvent::Finished("tool_use".into())),
    ]));
    w.provider.push_text("Done.");
    w.send("Rename twice.");
    let msgs = w.messages();
    let stamps = call_started(&msgs[1]);
    assert_eq!(stamps.len(), 2);
    let (Some(a), Some(b)) = (stamps[0], stamps[1]) else {
        panic!("both stamped: {stamps:?}");
    };
    assert!(a < b, "the second starts when it runs, after the first");
    assert!(a >= msgs[1].created_at);
}
