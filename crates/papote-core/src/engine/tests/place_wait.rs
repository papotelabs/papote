//! A conversation whose start waits for a process slot is shown waiting for a place
//! (`waitingForPlaceSince`), in memory only, until the slot is got or the start ends another
//! way: Stop, a failure, its future dropped.

use super::both;
use super::outside::{Cc, cc};
use super::outside_fake::Do;
use crate::conversation::{ConversationState, TurnStatus};
use crate::engine::{DEFAULT_SYSTEM_PROMPT, Engine, EngineConfig};
use crate::fakes::block_on;
use crate::ids::RunId;
use crate::outside::NativeCompaction;
use crate::provider::{ProviderError, ProviderErrorKind};
use crate::view::{PatchOp, PathSeg, Topic};
use std::future::{Future, poll_fn};
use std::task::Poll;

fn answer() -> Vec<Do> {
    vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Hi."),
        Do::EndStep,
        Do::Finish,
    ]
}

/// A turn sent, not driven yet.
fn sent(w: &Cc) -> RunId {
    w.agent.script(answer());
    block_on(w.engine.send(&w.conv, "Hello")).unwrap()
}

/// Waits, letting the turn beside it run, until the conversation is shown waiting.
async fn shown_waiting(w: &Cc) {
    let mut polls = 0;
    poll_fn(|cx| {
        if w.engine.place_wait_of(&w.conv).is_some() {
            return Poll::Ready(());
        }
        polls += 1;
        assert!(polls < 1_000, "the start never said it waits");
        cx.waker().wake_by_ref();
        Poll::Pending
    })
    .await;
}

/// The headers published on `topic`, in order: `waitingForPlaceSince` and `updatedAt`.
fn headers(w: &Cc, topic: &Topic) -> Vec<(Option<i64>, i64)> {
    let header = |path: &[PathSeg]| matches!(path.first(), Some(PathSeg::Key(k)) if k == "conversation" || k == "conversations");
    w.sink
        .ops()
        .into_iter()
        .filter(|(t, _)| t == topic)
        .filter_map(|(_, op)| match op {
            PatchOp::Set { path, value } if header(&path) => Some((
                value["waitingForPlaceSince"].as_i64(),
                value["updatedAt"].as_i64().unwrap(),
            )),
            _ => None,
        })
        .collect()
}

/// The three topics a header is published on: its own, the list of all, its workspace's.
fn topics(w: &Cc) -> [Topic; 3] {
    let slug = w.conversation().workspace.unwrap();
    [
        Topic::Conversation(w.conv.clone()),
        Topic::Conversations,
        Topic::Workspace(slug),
    ]
}

/// No wait is left: none in memory, none saved, and the last header published says none.
fn assert_no_wait_left(w: &Cc) {
    assert_eq!(w.engine.place_wait_of(&w.conv), None);
    assert_eq!(w.conversation().waiting_for_place_since, None);
    for topic in topics(w) {
        let last = headers(w, &topic).pop().unwrap();
        assert_eq!(last.0, None, "{topic:?}");
    }
}

#[test]
fn a_start_waiting_for_a_slot_shows_the_conversation_waiting_until_it_has_the_slot() {
    let w = cc();
    let freed = w.agent.no_free_slot();
    let run = sent(&w);
    let (driven, ()) = both(w.engine.drive(&run), async {
        shown_waiting(&w).await;
        let since = w.engine.place_wait_of(&w.conv);
        // Every snapshot says so; the saved record does not, and its state stays `working`.
        let own = w.engine.conversation_snapshot(&w.conv).await.unwrap();
        assert_eq!(own.conversation.waiting_for_place_since, since);
        assert_eq!(own.conversation.state, ConversationState::Working);
        let all = w.engine.conversations_snapshot().await.unwrap();
        let listed = all.conversations[&w.conv].clone().unwrap();
        assert_eq!(listed.waiting_for_place_since, since);
        let slug = listed.workspace.clone().unwrap();
        let ws = w.engine.workspace_snapshot(&slug).await.unwrap();
        let in_ws = ws.conversations[&w.conv].clone().unwrap();
        assert_eq!(in_ws.waiting_for_place_since, since);
        let saved = w.conversation();
        assert_eq!(saved.waiting_for_place_since, None);
        // Published on each topic with the time it began and the saved `updatedAt`.
        for topic in topics(&w) {
            let last = headers(&w, &topic).pop().unwrap();
            assert_eq!(last, (since.map(|t| t.0), saved.updated_at.0), "{topic:?}");
        }
        freed.raise();
    });
    driven.unwrap();

    assert_eq!(w.conversation().state, ConversationState::YourTurn);
    assert_no_wait_left(&w);
    for topic in topics(&w) {
        let published = headers(&w, &topic);
        let waiting: Vec<usize> = (0..published.len())
            .filter(|&i| published[i].0.is_some())
            .collect();
        let [at] = waiting[..] else {
            panic!("published waiting once on {topic:?}: {published:?}");
        };
        // Taken back by the very next header, `updatedAt` as it was.
        assert_eq!(published[at + 1], (None, published[at].1), "{topic:?}");
    }
}

#[test]
fn a_start_that_gets_its_slot_at_once_never_shows_waiting() {
    let w = cc();
    let run = sent(&w);
    block_on(w.engine.drive(&run)).unwrap();
    for topic in topics(&w) {
        let published = headers(&w, &topic);
        assert!(!published.is_empty());
        assert!(published.iter().all(|h| h.0.is_none()), "{topic:?}");
    }
    assert_no_wait_left(&w);
}

#[test]
fn stop_while_waiting_for_a_slot_takes_the_wait_back() {
    let w = cc();
    let _never_freed = w.agent.no_free_slot();
    let run = sent(&w);
    let (driven, stopped) = both(w.engine.drive(&run), async {
        shown_waiting(&w).await;
        w.engine.stop(&w.conv).await
    });
    driven.unwrap();
    assert_eq!(stopped.unwrap(), Some(run.clone()));
    let turn = block_on(w.engine.ports.store.turn(&run)).unwrap().unwrap();
    assert_eq!(turn.status, TurnStatus::Stopped);
    assert_no_wait_left(&w);
}

#[test]
fn a_start_that_fails_after_its_wait_takes_the_wait_back() {
    let w = cc();
    let freed = w.agent.no_free_slot();
    let failure = ProviderError::new(ProviderErrorKind::Unavailable, "claude was not found");
    w.agent.start_fails.lock().unwrap().push_back(failure);
    let run = sent(&w);
    let (driven, ()) = both(w.engine.drive(&run), async {
        shown_waiting(&w).await;
        freed.raise();
    });
    driven.unwrap();
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);
    assert_no_wait_left(&w);
}

#[test]
fn a_turn_dropped_while_waiting_leaves_no_wait_and_a_restart_finds_none() {
    let w = cc();
    let _never_freed = w.agent.no_free_slot();
    let run = sent(&w);
    {
        let mut drive = Box::pin(w.engine.drive(&run));
        // Polled until its start says it waits, then dropped: the server stopping its task.
        block_on(poll_fn(|cx| {
            for _ in 0..3 {
                assert!(drive.as_mut().poll(cx).is_pending());
            }
            Poll::Ready(())
        }));
        assert!(w.engine.place_wait_of(&w.conv).is_some());
    }
    assert_no_wait_left(&w);

    // Papote started again over the same data: the record holds no wait to show.
    let mut ports = w.engine.ports.clone();
    ports.sink = std::sync::Arc::new(crate::fakes::RecordingSink::default());
    let config = EngineConfig {
        system_prompt: DEFAULT_SYSTEM_PROMPT.into(),
        max_tokens: 1024,
    };
    let again = Engine::new(ports, config);
    let own = block_on(again.conversation_snapshot(&w.conv)).unwrap();
    assert_eq!(own.conversation.waiting_for_place_since, None);
    let all = block_on(again.conversations_snapshot()).unwrap();
    let listed = all.conversations[&w.conv].clone().unwrap();
    assert_eq!(listed.waiting_for_place_since, None);
}

#[test]
fn a_compaction_waiting_for_a_slot_shows_the_conversation_waiting_too() {
    let w = cc();
    let run = sent(&w);
    block_on(w.engine.drive(&run)).unwrap();
    let freed = w.agent.no_free_slot();
    let done = NativeCompaction {
        tokens_before: Some(12_000),
        cost_micros: 3_000,
    };
    w.agent.native.lock().unwrap().push_back(Ok(Some(done)));
    let (compacted, ()) = both(w.engine.compact(&w.conv, None), async {
        shown_waiting(&w).await;
        let own = w.engine.conversation_snapshot(&w.conv).await.unwrap();
        assert!(own.conversation.waiting_for_place_since.is_some());
        freed.raise();
    });
    assert_eq!(compacted.unwrap().waiting_for_place_since, None);
    assert_no_wait_left(&w);
}
