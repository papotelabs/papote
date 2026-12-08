//! The person's queued messages on an outside agent (Claude Code): handed to the running
//! segment and recorded read where the agent reads them, or, when it takes none or never reads
//! them, read at the start of the next segment of the same turn.

use super::both;
use super::outside::{Cc, cc};
use super::outside_fake::Do;
use crate::conversation::TurnStatus;
use crate::engine::{EngineError, Sent};
use crate::fakes::block_on;
use crate::ids::MessageId;
use crate::message::{Block, Message, MessageStatus, Role};
use std::future::poll_fn;
use std::sync::atomic::Ordering;
use std::task::Poll;

fn queued(sent: Result<Sent, EngineError>) -> MessageId {
    match sent {
        Ok(Sent::Queued(id)) => id,
        other => panic!("not queued: {other:?}"),
    }
}

fn said(messages: &[Message]) -> Vec<(Role, String)> {
    messages
        .iter()
        .map(|m| {
            let text = m
                .blocks
                .iter()
                .filter_map(|b| match b {
                    Block::Text { text } => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            (m.role, text)
        })
        .collect()
}

/// Runs a turn from `text` beside `with`, polled after the turn each time.
fn turn_beside<T>(w: &Cc, text: &str, with: impl Future<Output = T>) -> T {
    let run = block_on(w.engine.send(&w.conv, text)).unwrap();
    let (driven, out) = both(w.engine.drive(&run), with);
    driven.unwrap();
    out
}

#[test]
fn a_message_queued_mid_segment_is_handed_over_and_read_where_the_agent_reads_it() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Setting it up."),
        Do::EndStep,
        Do::WaitInbox(1),
        Do::Read,
        Do::Step,
        Do::Text("On port 8080."),
        Do::EndStep,
        Do::Finish,
    ]);
    let id = queued(turn_beside(
        &w,
        "Set up the server",
        w.engine.send_with(&w.conv, "Use port 8080", &[]),
    ));
    assert_eq!(w.agent.inbox.texts(), ["Use port 8080"]);
    assert_eq!(w.agent.requests().len(), 1, "read in the same segment");
    let msgs = w.messages();
    assert_eq!(
        said(&msgs),
        [
            (Role::User, "Set up the server".into()),
            (Role::Assistant, "Setting it up.".into()),
            (Role::User, "Use port 8080".into()),
            (Role::Assistant, "On port 8080.".into()),
        ]
    );
    assert!(
        msgs.iter()
            .all(|m| m.id != id && m.turn_id == msgs[0].turn_id)
    );
    assert_eq!(msgs[2].status, MessageStatus::Complete);
    let run = msgs[0].turn_id.clone();
    assert_eq!(
        block_on(w.engine.turn(&run)).unwrap().status,
        TurnStatus::Completed
    );
    let synced = w.conversation().outside_session.unwrap().synced;
    assert_eq!(synced.as_ref(), Some(&msgs[3].id));
}

#[test]
fn a_message_handed_to_the_agent_can_no_longer_be_taken_back() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Working."),
        Do::EndStep,
        Do::WaitInbox(1),
        Do::Yield,
        Do::Yield,
        Do::Read,
        Do::Step,
        Do::Text("Noted."),
        Do::EndStep,
        Do::Finish,
    ]);
    let refused = turn_beside(&w, "Go", async {
        let id = queued(w.engine.send_with(&w.conv, "Stop after this", &[]).await);
        poll_fn(|cx| {
            if w.agent.inbox.texts().is_empty() {
                cx.waker().wake_by_ref();
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;
        w.engine.unqueue(&w.conv, &id).await
    });
    match refused {
        Err(EngineError::Conflict(said)) => assert!(said.contains("already sent to the agent")),
        other => panic!("{other:?}"),
    }
    assert!(said(&w.messages()).contains(&(Role::User, "Stop after this".into())));
}

#[test]
fn an_agent_with_no_inbox_reads_the_message_in_the_next_segment_of_the_turn() {
    let w = cc();
    w.agent.no_inbox.store(true, Ordering::SeqCst);
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("First part."),
        Do::Yield,
        Do::EndStep,
        Do::Finish,
    ]);
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Second part."),
        Do::EndStep,
        Do::Finish,
    ]);
    queued(turn_beside(
        &w,
        "Write it",
        w.engine.send_with(&w.conv, "In French", &[]),
    ));
    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2, "one more segment, the same turn");
    assert_eq!(requests[1].prompt, "In French");
    let msgs = w.messages();
    assert_eq!(
        said(&msgs),
        [
            (Role::User, "Write it".into()),
            (Role::Assistant, "First part.".into()),
            (Role::User, "In French".into()),
            (Role::Assistant, "Second part.".into()),
        ]
    );
    assert!(msgs.iter().all(|m| m.turn_id == msgs[0].turn_id));
}

#[test]
fn a_queued_message_starting_with_a_slash_is_no_command() {
    use crate::engine::outside_prompt::not_a_command;
    assert_eq!(not_a_command("/compact".into()), "\n/compact");
    assert_eq!(not_a_command("hi /x".into()), "hi /x");
}

#[test]
fn a_message_handed_but_never_read_waits_for_the_next_segment() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Done."),
        Do::EndStep,
        Do::WaitInbox(1),
        Do::Finish,
    ]);
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Also done."),
        Do::EndStep,
        Do::Finish,
    ]);
    queued(turn_beside(
        &w,
        "Do it",
        w.engine.send_with(&w.conv, "And the docs", &[]),
    ));
    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].prompt, "And the docs");
    assert!(
        w.messages()
            .iter()
            .all(|m| m.status == MessageStatus::Complete)
    );
}
