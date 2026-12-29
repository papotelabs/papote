use super::*;
use crate::mcp::Start;
use crate::memory::Readings;
use crate::output::read_stdout;
use crate::running::Running;
use papote_core::ids::ConversationId;
use papote_core::process_owners::{ProcessOwner, ProcessOwners};
use papote_process::{ChildStdout, Io, Supervised};
use papote_provider_cli_common::output::{STDERR_TAIL, keep_lines};
use std::sync::atomic::Ordering;
use tokio::io::AsyncReadExt;

async fn kept(input: Vec<u8>, credential: &str) -> Vec<u8> {
    let tail = Mutex::new(Vec::new());
    keep_lines("claude", std::io::Cursor::new(input), &tail, credential).await;
    tail.into_inner().unwrap_or_else(|p| p.into_inner())
}

#[tokio::test]
async fn stderr_lines_are_kept_with_the_credential_removed() {
    let out = kept(b"one\r\nkey sk-secret here\ntwo".to_vec(), "sk-secret").await;
    assert_eq!(out, b"one\nkey <credential> here\ntwo\n");
}

#[tokio::test]
async fn an_empty_credential_changes_nothing() {
    assert_eq!(kept(b"abc\n".to_vec(), "").await, b"abc\n");
}

#[tokio::test]
async fn a_line_with_no_newline_is_read_in_bounded_pieces_and_only_its_tail_kept() {
    // Ten times the tail, with no newline: never held whole, and only the tail stays.
    let mut input = vec![b'a'; 10 * STDERR_TAIL];
    input.extend_from_slice(b"END");
    let out = kept(input, "sk-secret").await;
    assert_eq!(out.len(), STDERR_TAIL, "the tail is capped");
    assert!(out.ends_with(b"END\n"));
}

const MIB: u64 = 1024 * 1024;

/// A segment with no `claude`, what feeds it, what it is registered in, and what it would
/// write on claude's stdin.
struct Bare {
    segment: Segment,
    tx: mpsc::Sender<Item>,
    running: Arc<Running>,
    owners: Arc<ProcessOwners>,
    route: Arc<Route>,
    stdin: mpsc::UnboundedReceiver<Vec<u8>>,
}

/// The tool a held call asks for.
const ASK: &str = "cards__ask";

fn conversation() -> ConversationId {
    ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap()
}

/// A segment with no `claude`: its channel is fed by the test, its child (if any) is the
/// test's own.
async fn bare(cap: u64, child: Option<Supervised>) -> Bare {
    let endpoint = Endpoint::start().await.unwrap();
    let (tx, rx) = mpsc::channel(CHANNEL);
    let ask = papote_core::provider::ToolSpec {
        name: ASK.into(),
        description: "Asks the person".into(),
        input_schema: serde_json::json!({"type": "object"}),
    };
    let route = endpoint.register("r_test", "cred".into(), vec![ask], tx.clone());
    let slot = Arc::new(crate::slots::Slots::default())
        .acquire(&conversation(), None, &Default::default())
        .await;
    let owners = ProcessOwners::new(Arc::new(papote_core::fakes::FakeClock::default()));
    let running = Arc::new(Running::new(owners.clone()));
    let tree = running.add(conversation());
    if let Some(child) = child {
        tree.hold(child);
    }
    let none = std::env::temp_dir().join("papote-segment-test-no-such-config.json");
    let (lines, stdin) = mpsc::unbounded_channel();
    let segment = Segment {
        tree,
        rx,
        endpoint,
        route: route.clone(),
        run: "r_test".into(),
        config_file: none,
        system_file: None,
        stderr: Arc::default(),
        stderr_task: None,
        tasks: Vec::new(),
        started: true,
        over: false,
        done: false,
        finish_next: false,
        feed: Arc::new(Feed::new(lines)),
        echoed: 0,
        start_timeout: Duration::from_secs(60),
        idle_timeout: Duration::from_secs(600),
        memory: crate::memory::new_watch(cap),
        _slot: slot,
    };
    Bare {
        segment,
        tx,
        running,
        owners,
        route,
        stdin,
    }
}

/// A child that runs until killed, and its stdout, which ends once the whole tree is gone.
fn sleeper() -> (Supervised, ChildStdout) {
    let spec = if cfg!(windows) {
        papote_process::Spec::new("cmd").args(["/D", "/C", "ping -n 60 127.0.0.1"])
    } else {
        papote_process::Spec::new("sh").args(["-c", "sleep 60"])
    };
    // With a memory limit, as a segment has: on Windows, the same spawn path as claude.
    let spec = spec.stdout(Io::Piped).memory_limit(4096 * MIB);
    let mut child = spawn(&spec).unwrap();
    let stdout = child.take_stdout().unwrap();
    (child, stdout)
}

/// Whether the tree whose stdout this is has ended: its output reaches its end.
async fn ended(mut stdout: ChildStdout) -> bool {
    let mut sink = Vec::new();
    let read = stdout.read_to_end(&mut sink);
    tokio::time::timeout(Duration::from_secs(10), read)
        .await
        .is_ok()
}

const OVER_4096: &str = "Claude Code's processes used more than 4096 MB (the workspace's \
                         claudeMaxMemoryMb limit); the turn failed";

#[tokio::test]
async fn a_tree_over_the_cap_is_killed_and_the_turn_fails_naming_the_cap() {
    let (child, stdout) = sleeper();
    let mut b = bare(4096 * MIB, Some(child)).await;
    b.tx.send(Item::OverMemory(5000 * MIB)).await.unwrap();
    let failure = b.segment.next_event().await.unwrap().unwrap_err();
    assert_eq!(failure.kind, ProviderErrorKind::Other);
    assert_eq!(failure.message, OVER_4096);
    assert!(!b.segment.tree.holds(), "the tree was taken");
    assert!(
        ended(stdout).await,
        "and killed, before the segment is dropped"
    );
    assert!(
        b.segment.next_event().await.is_none(),
        "the segment is over"
    );
}

#[tokio::test]
async fn the_cap_is_read_before_a_full_channel() {
    let mut b = bare(4096 * MIB, None).await;
    for _ in 0..CHANNEL {
        b.tx.try_send(Item::Parsed(Parsed::StepStarted)).unwrap();
    }
    // The watch of the segment's own readings, on its full channel.
    let readings = b.segment.memory.readings().clone();
    let every = Duration::from_millis(1);
    let reads = readings_of(&[5000 * MIB]);
    let watching = crate::memory::watch(reads, 4096 * MIB, every, readings.clone(), b.tx.clone());
    tokio::time::timeout(Duration::from_secs(5), watching)
        .await
        .expect("the watch does not wait for room in the channel");
    assert_eq!(readings.over().load(Ordering::SeqCst), 5000 * MIB);
    let failure = b.segment.next_event().await.unwrap().unwrap_err();
    assert_eq!(failure.message, OVER_4096, "before the queued lines");
}

#[tokio::test]
async fn an_early_end_within_a_tenth_of_the_cap_names_the_cap() {
    let mut b = bare(4096 * MIB, None).await;
    let highest = b.segment.memory.readings().highest();
    highest.store(3700 * MIB, Ordering::Relaxed);
    b.tx.send(Item::Eof).await.unwrap();
    let failure = b.segment.next_event().await.unwrap().unwrap_err();
    assert_eq!(failure.message, OVER_4096);

    let mut b = bare(4096 * MIB, None).await;
    let highest = b.segment.memory.readings().highest();
    highest.store(3600 * MIB, Ordering::Relaxed);
    b.tx.send(Item::Eof).await.unwrap();
    let failure = b.segment.next_event().await.unwrap().unwrap_err();
    assert_eq!(failure.kind, ProviderErrorKind::Unavailable);
    assert!(
        failure
            .message
            .starts_with("Claude Code ended without a result")
    );
}

/// Readings taken in turn, the last one repeated.
fn readings_of(values: &[u64]) -> impl Fn() -> Result<u64, papote_process::ProcessError> + use<> {
    let values = values.to_vec();
    let at = std::sync::atomic::AtomicUsize::new(0);
    move || {
        let i = at.fetch_add(1, Ordering::Relaxed).min(values.len() - 1);
        Ok(values[i])
    }
}

#[tokio::test]
async fn the_watch_reports_the_first_reading_over_the_cap_once() {
    let (tx, mut rx) = mpsc::channel(CHANNEL);
    let readings = Arc::new(Readings::default());
    let reads = readings_of(&[100 * MIB, 4096 * MIB, 4097 * MIB, 9000 * MIB]);
    let every = Duration::from_millis(1);
    crate::memory::watch(reads, 4096 * MIB, every, readings.clone(), tx).await;
    assert!(matches!(rx.recv().await, Some(Item::OverMemory(b)) if b == 4097 * MIB));
    assert!(rx.recv().await.is_none(), "one report, then the watch ends");
    assert_eq!(readings.highest().load(Ordering::Relaxed), 4097 * MIB);
    assert_eq!(readings.over().load(Ordering::SeqCst), 4097 * MIB);
}

#[tokio::test]
async fn a_tree_under_the_cap_is_left_alone() {
    let (tx, mut rx) = mpsc::channel(CHANNEL);
    let readings = Arc::new(Readings::default());
    let reads = readings_of(&[100 * MIB, 4096 * MIB, 300 * MIB]);
    let every = Duration::from_millis(1);
    let watching = crate::memory::watch(reads, 4096 * MIB, every, readings.clone(), tx);
    let _ = tokio::time::timeout(Duration::from_millis(100), watching).await;
    assert!(rx.try_recv().is_err(), "nothing reported");
    assert_eq!(readings.highest().load(Ordering::Relaxed), 4096 * MIB);
    assert_eq!(readings.over().load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn reading_stdout_waits_while_the_channel_is_full() {
    let lines = include_str!("../tests/fixtures/text.jsonl").repeat(20);
    let endpoint = Endpoint::start().await.unwrap();
    let (tx, mut rx) = mpsc::channel(4);
    let route = endpoint.register("r_test", "cred".into(), Vec::new(), tx.clone());
    let reading = tokio::spawn(read_stdout(std::io::Cursor::new(lines), tx, route));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!reading.is_finished(), "it waits for the engine");
    assert_eq!(rx.len(), 4, "with the channel full");
    let mut items = 0;
    while let Some(item) = rx.recv().await {
        items += 1;
        if matches!(item, Item::Eof) {
            break;
        }
    }
    assert!(items > 4, "the rest came once there was room: {items}");
    assert!(reading.await.is_ok());
}

// No segment, and so no `claude`, outlives its turn: whichever way the segment ends, once the
// engine drops it (as it does on every end of `read_segment`), its tree is dead and the
// registry holds nothing.

/// Reads the segment to its end (its last event), drops it, and checks that nothing is left.
async fn ends_clean(
    mut b: Bare,
    stdout: ChildStdout,
) -> Option<Result<SegmentEvent, ProviderError>> {
    let owners: Vec<ProcessOwner> = b.owners.snapshot().into_iter().map(|r| r.owner).collect();
    let id = conversation();
    let (workspace, title) = (None, None);
    let owner = ProcessOwner::Conversation {
        id,
        workspace,
        title,
    };
    assert_eq!(
        owners,
        [owner],
        "its claude is its conversation's while it runs"
    );
    let mut last = None;
    while let Some(event) = b.segment.next_event().await {
        last = Some(event);
    }
    assert_eq!(b.running.count(), 1, "registered while it lives");
    drop(b.segment);
    assert_eq!(b.running.count(), 0, "the registry forgets the segment");
    assert!(
        b.owners.snapshot().is_empty(),
        "and so do the process owners"
    );
    assert_eq!(b.route.in_flight(), 0);
    assert!(ended(stdout).await, "its tree is gone");
    last
}

async fn with_sleeper() -> (Bare, ChildStdout) {
    let (child, stdout) = sleeper();
    (bare(4096 * MIB, Some(child)).await, stdout)
}

#[tokio::test]
async fn a_good_result_leaves_nothing_running() {
    let (b, stdout) = with_sleeper().await;
    b.tx.send(Item::Parsed(Parsed::Done)).await.unwrap();
    b.tx.send(Item::Eof).await.unwrap();
    let last = ends_clean(b, stdout).await;
    assert!(matches!(last, Some(Ok(SegmentEvent::Finished))));
}

#[tokio::test]
async fn a_result_error_leaves_nothing_running() {
    let (b, stdout) = with_sleeper().await;
    let failed = ProviderError::new(ProviderErrorKind::Other, "invalid_request");
    b.tx.send(Item::Parsed(Parsed::Failed(failed)))
        .await
        .unwrap();
    let last = ends_clean(b, stdout).await;
    assert_eq!(last.unwrap().unwrap_err().message, "invalid_request");
}

#[tokio::test]
async fn the_idle_timeout_leaves_nothing_running() {
    let (mut b, stdout) = with_sleeper().await;
    b.segment.idle_timeout = Duration::from_millis(50);
    let last = ends_clean(b, stdout).await;
    let said = last.unwrap().unwrap_err().message;
    assert!(said.starts_with("Claude Code was silent"), "{said}");
}

#[tokio::test]
async fn the_start_timeout_leaves_nothing_running() {
    let (mut b, stdout) = with_sleeper().await;
    b.segment.started = false;
    b.segment.start_timeout = Duration::from_millis(50);
    let last = ends_clean(b, stdout).await;
    let said = last.unwrap().unwrap_err().message;
    assert!(said.starts_with("Claude Code did not start"), "{said}");
}

#[tokio::test]
async fn the_memory_cap_leaves_nothing_running() {
    let (b, stdout) = with_sleeper().await;
    b.tx.send(Item::OverMemory(5000 * MIB)).await.unwrap();
    let last = ends_clean(b, stdout).await;
    assert_eq!(last.unwrap().unwrap_err().message, OVER_4096);
}

#[tokio::test]
async fn stop_mid_read_leaves_nothing_running() {
    let (mut b, stdout) = with_sleeper().await;
    // The engine races the read against Stop and drops the segment mid-read.
    let read = tokio::time::timeout(Duration::from_millis(50), b.segment.next_event()).await;
    assert!(read.is_err(), "nothing came");
    drop(b.segment);
    assert_eq!(b.running.count(), 0);
    assert!(ended(stdout).await);
}

#[tokio::test]
async fn a_held_call_ends_with_its_segment_and_leaves_nothing_running() {
    let (mut b, stdout) = with_sleeper().await;
    b.route.seen.add("toolu_1");
    let params = serde_json::json!({"name": ASK, "_meta": {"claudecode/toolUseId": "toolu_1"}});
    let route = b.route.clone();
    let held = tokio::spawn(async move { crate::mcp::call(&route, &params).await });
    let Some(Ok(SegmentEvent::ToolRequest(request))) = b.segment.next_event().await else {
        panic!("the call reached the engine");
    };
    assert_eq!(b.route.in_flight(), 1);
    // A card waits: the engine drops the segment, and the call's reply unanswered.
    drop(b.segment);
    drop(request);
    let answer = tokio::time::timeout(Duration::from_secs(5), held)
        .await
        .expect("the held call ends with the segment")
        .unwrap();
    assert_eq!(answer["isError"], true);
    assert_eq!(b.route.in_flight(), 0);
    assert_eq!(b.running.count(), 0);
    assert!(ended(stdout).await);
}

#[tokio::test]
async fn the_purge_kills_a_segment_of_its_conversation_only() {
    let (mine, my_stdout) = with_sleeper().await;
    let (child, other_stdout) = sleeper();
    let other = mine
        .running
        .add(ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAW").unwrap());
    other.hold(child);
    assert_eq!(mine.running.end_conversation(&conversation()), 1);
    assert!(
        ended(my_stdout).await,
        "the purged conversation's claude is killed"
    );
    assert!(other.holds(), "the other conversation's is left alone");
    assert_eq!(mine.running.count(), 2, "both segments live until dropped");
    let mut segment = mine.segment;
    // What the reading of stdout sends once the killed claude's output ends.
    mine.tx.send(Item::Eof).await.unwrap();
    let failure = segment.next_event().await.unwrap().unwrap_err();
    assert_eq!(failure.kind, ProviderErrorKind::Unavailable);
    drop(other);
    assert!(ended(other_stdout).await);
}

/// The text of the stream-json user line `bytes`.
fn line_text(bytes: &[u8]) -> String {
    let line: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    assert_eq!(line["type"], "user");
    line["message"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn a_message_queued_meanwhile_goes_to_stdin_and_its_echo_says_it_was_read() {
    let mut b = bare(4096 * MIB, None).await;
    let inbox = b.segment.inbox().expect("a segment takes messages");
    inbox.send("Use port 8080".into(), Vec::new()).unwrap();
    let written = b.stdin.try_recv().expect("written on stdin at once");
    assert_eq!(line_text(&written), "Use port 8080");
    b.tx.send(Item::Parsed(Parsed::UserRead)).await.unwrap();
    assert!(matches!(
        b.segment.next_event().await,
        Some(Ok(SegmentEvent::UserMessageRead))
    ));
    // Every message read: the result closes stdin, and the segment finishes.
    b.tx.send(Item::Parsed(Parsed::Done)).await.unwrap();
    b.tx.send(Item::Eof).await.unwrap();
    assert!(matches!(
        b.segment.next_event().await,
        Some(Ok(SegmentEvent::Finished))
    ));
    assert!(matches!(
        b.stdin.try_recv(),
        Err(mpsc::error::TryRecvError::Disconnected)
    ));
    assert!(
        inbox.send("too late".into(), Vec::new()).is_err(),
        "a closed segment takes no more"
    );
}

#[tokio::test]
async fn a_result_before_the_echo_keeps_stdin_open_until_the_next_result() {
    let mut b = bare(4096 * MIB, None).await;
    let inbox = b.segment.inbox().unwrap();
    inbox.send("One more thing".into(), Vec::new()).unwrap();
    let _ = b.stdin.try_recv().unwrap();
    // Claude's turn ended before it read the message: it reads it in another turn. The
    // first result's own cost is reported at once.
    let cost = Parsed::Cost { micros: 574_804 };
    b.tx.send(Item::Parsed(cost)).await.unwrap();
    b.tx.send(Item::Parsed(Parsed::Done)).await.unwrap();
    b.tx.send(Item::Parsed(Parsed::UserRead)).await.unwrap();
    assert!(matches!(
        b.segment.next_event().await,
        Some(Ok(SegmentEvent::Cost { micros: 574_804 }))
    ));
    assert!(matches!(
        b.segment.next_event().await,
        Some(Ok(SegmentEvent::UserMessageRead))
    ));
    assert!(
        matches!(b.stdin.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
        "stdin stays open past the first result"
    );
    b.tx.send(Item::Parsed(Parsed::StepStarted)).await.unwrap();
    assert!(matches!(
        b.segment.next_event().await,
        Some(Ok(SegmentEvent::StepStarted))
    ));
    b.tx.send(Item::Parsed(Parsed::Done)).await.unwrap();
    b.tx.send(Item::Eof).await.unwrap();
    assert!(matches!(
        b.segment.next_event().await,
        Some(Ok(SegmentEvent::Finished))
    ));
    assert!(matches!(
        b.stdin.try_recv(),
        Err(mpsc::error::TryRecvError::Disconnected)
    ));
}

#[tokio::test]
async fn stdin_gets_each_line_in_order_then_closes() {
    let (lines, rx) = mpsc::unbounded_channel();
    lines.send(b"one\n".to_vec()).unwrap();
    lines.send(b"two\n".to_vec()).unwrap();
    drop(lines);
    let mut written = Vec::new();
    write_stdin(&mut written, rx).await;
    assert_eq!(written, b"one\ntwo\n");
}
