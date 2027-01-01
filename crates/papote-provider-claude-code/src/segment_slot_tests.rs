//! `claudeMaxProcesses` and nested runs: a nested `call_agent` runs while its caller's `claude`
//! waits on the call, so a segment of a conversation that already holds a slot must not wait
//! for another (wiki: Claude Code provider › Limits).

use super::*;
use crate::{ClaudeCodeProvider, Config};
use papote_core::claude_limits::SegmentLimits;
use papote_core::ids::{ConversationId, RunId};
use papote_core::outside::SessionStart;
use papote_core::provider::{ModelPrice, PriceTable};
use tokio::time::timeout;

/// Long enough for a start that does not wait on a slot, on a loaded machine.
const STARTS: Duration = Duration::from_secs(20);

/// Short: a start that waits on a slot is still waiting after it.
const WAITS: Duration = Duration::from_millis(300);

/// A provider whose `claude` is this test binary: handed claude's flags, it refuses them and
/// exits, so a segment starts (its slot taken, its files written) and nothing runs.
fn provider(data: &std::path::Path) -> ClaudeCodeProvider {
    let program = std::env::current_exe().expect("the test binary's path");
    let price = ModelPrice {
        input: 1.0,
        output: 1.0,
        cache_read: 1.0,
        cache_write: 1.0,
    };
    let prices = PriceTable {
        models: Vec::new(),
        fallback: price,
    };
    ClaudeCodeProvider::new(Config::new(Some(program), data.to_owned(), prices))
}

fn request(conversation: &str, run: &str, max_processes: u32) -> SegmentRequest {
    SegmentRequest {
        run: RunId::parse(run).expect("a run id"),
        conversation: ConversationId::parse(conversation).expect("a conversation id"),
        agent: "assistant".into(),
        model: "default".into(),
        effort: None,
        system: "Be brief.".into(),
        prompt: "hello".into(),
        images: Vec::new(),
        session: SessionStart::New("u-1".into()),
        working_folder: None,
        tools: Vec::new(),
        budget_micros: Some(1_000_000),
        limits: SegmentLimits::new(60, 10, max_processes, 4096),
        slot_wait: Default::default(),
        secret: false,
    }
}

#[tokio::test]
async fn without_a_limit_every_conversation_starts_at_once() {
    let data = tempfile::tempdir().expect("a temporary folder");
    let p = provider(data.path());
    let mut held = Vec::new();
    // More than the former default limit of 4 (the slots' own tests hold 40).
    for n in 0..6 {
        let conversation = format!("c_01ARZ3NDEKTSV4RRFFQ69G5F{n:02}");
        let run = format!("r_01ARZ3NDEKTSV4RRFFQ69G5F{n:02}");
        let segment = timeout(STARTS, start(&p.shared, request(&conversation, &run, 0)))
            .await
            .expect("no start waits when the limit is 0")
            .expect("it starts");
        held.push(segment);
    }
    assert_eq!(p.shared.slots.running(), 6);
    drop(held);
    assert_eq!(p.shared.slots.running(), 0);
}

const CONV: &str = "c_01ARZ3NDEKTSV4RRFFQ69G5FAV";
const OTHER: &str = "c_01ARZ3NDEKTSV4RRFFQ69G5FAW";

#[tokio::test]
async fn a_nested_segment_starts_at_a_limit_of_one_while_its_caller_runs() {
    let data = tempfile::tempdir().expect("a temporary folder");
    let p = provider(data.path());
    let caller = start(&p.shared, request(CONV, "r_01ARZ3NDEKTSV4RRFFQ69G5FA1", 1))
        .await
        .expect("the caller starts");
    // The nested run's segment, in the caller's conversation, while the caller holds the slot.
    let nested = timeout(
        STARTS,
        start(&p.shared, request(CONV, "r_01ARZ3NDEKTSV4RRFFQ69G5FA2", 1)),
    )
    .await
    .expect("a nested segment does not wait for its caller's slot")
    .expect("the nested segment starts");
    // A level further down, as a nested run calling again.
    let deeper = timeout(
        STARTS,
        start(&p.shared, request(CONV, "r_01ARZ3NDEKTSV4RRFFQ69G5FA3", 1)),
    )
    .await
    .expect("nor does one nested deeper")
    .expect("the deeper segment starts");
    assert_eq!(p.shared.slots.running(), 1, "the tree holds one slot");

    // Another conversation's segment still waits for the slot.
    let other = start(&p.shared, request(OTHER, "r_01ARZ3NDEKTSV4RRFFQ69G5FA4", 1));
    assert!(
        timeout(WAITS, other).await.is_err(),
        "a top-level start waits"
    );

    drop(deeper);
    drop(nested);
    assert_eq!(p.shared.slots.running(), 1, "the caller still holds it");
    drop(caller);
    assert_eq!(p.shared.slots.running(), 0);

    let other = timeout(
        STARTS,
        start(&p.shared, request(OTHER, "r_01ARZ3NDEKTSV4RRFFQ69G5FA5", 1)),
    )
    .await
    .expect("the freed slot lets the other conversation in")
    .expect("it starts");
    assert_eq!(p.shared.slots.running(), 1);
    drop(other);
    assert_eq!(p.shared.slots.running(), 0);
}
