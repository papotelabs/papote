//! A plain prompt through the real `claude` on the person's subscription, with no engine: the
//! segment starts under the spawn path its memory cap takes (on Windows, `papote-process`'s own
//! `CreateProcessW` in a Job object with a memory limit), says `init`, answers, and ends.
//! Ignored by default (it costs real usage); run with
//! `cargo test -p papote-provider-claude-code --test integration live_plain:: -- --ignored`.

use papote_core::claude_limits::SegmentLimits;
use papote_core::fakes::CountingIds;
use papote_core::ids::{ConversationId, RunId};
use papote_core::outside::{OutsideAgent, SegmentEvent, SegmentRequest, SessionStart};
use papote_core::provider::{ModelPrice, PriceTable, ProviderEvent};
use papote_provider_claude_code::detect::locate;
use papote_provider_claude_code::{ClaudeCodeProvider, Config};
use std::time::{Duration, Instant};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real claude on the person's subscription"]
async fn a_plain_prompt_starts_answers_and_ends_under_the_memory_cap() {
    let Some(program) = locate(|k| std::env::var_os(k)) else {
        eprintln!("no claude here: nothing to check");
        return;
    };
    let data = tempfile::tempdir().unwrap();
    let p = ModelPrice {
        input: 1.0,
        output: 5.0,
        cache_read: 0.1,
        cache_write: 1.25,
    };
    let provider = ClaudeCodeProvider::new(Config::new(
        Some(program),
        data.path().to_owned(),
        PriceTable {
            models: Vec::new(),
            fallback: p,
        },
    ));
    let ids = CountingIds::default();
    let limits = SegmentLimits::default();
    assert!(limits.max_memory > 0, "the spec carries a memory limit");
    let request = SegmentRequest {
        run: RunId::generate(&ids),
        conversation: ConversationId::generate(&ids),
        agent: "assistant".into(),
        model: "haiku".into(),
        effort: None,
        system: "Answer in one word.".into(),
        prompt: "Say the word ready.".into(),
        images: Vec::new(),
        session: SessionStart::New(provider.new_session_id()),
        working_folder: None,
        tools: Vec::new(),
        budget_micros: Some(200_000),
        limits,
        slot_wait: Default::default(),
        secret: false,
    };
    let began = Instant::now();
    let mut segment = provider.start(request).await.unwrap();
    let (mut started, mut text, mut finished) = (false, String::new(), false);
    let reading = async {
        while let Some(event) = segment.next_event().await {
            match event.unwrap() {
                SegmentEvent::Started { session_id, model } => {
                    eprintln!("init after {:?}: {session_id} {model}", began.elapsed());
                    started = true;
                }
                SegmentEvent::Model(ProviderEvent::TextDelta(t)) => text.push_str(&t),
                SegmentEvent::Finished => finished = true,
                _ => {}
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(180), reading)
        .await
        .expect("the segment ended within 3 minutes");
    eprintln!("answer {text:?} after {:?}", began.elapsed());
    assert!(started, "an init line arrived");
    assert!(finished, "a result arrived and the segment finished");
    assert!(text.to_lowercase().contains("ready"), "the answer: {text}");
    drop(segment);
    let mcp = data.path().join("claude-code").join("mcp");
    let left = std::fs::read_dir(&mcp).map(|d| d.count()).unwrap_or(0);
    assert_eq!(left, 0, "the segment's MCP config is removed with it");
}
