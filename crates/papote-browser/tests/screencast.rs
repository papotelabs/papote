//! The streams of pages' frames on a real engine (build piece 9 of the Browser plugin): CDP's
//! `Page.startScreencast` in a headless page, paced by acknowledgement, only for a watched page.
//! On Windows a browser must be found; elsewhere a machine with none skips, saying so.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

mod common;

use base64::Engine as _;
use common::{Route, browser};
use papote_browser::Browser;
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::screencast::{CastSettings, Frame, FrameSink, StreamId};
use papote_core::plugin::browser::{BrowserRequest, BrowserSource, PageOwner};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// A page that changes every animation frame: the browser always has a new frame to send.
const MOVING: &str = r#"<!doctype html><html><head><title>Moving</title>
<style>html,body{margin:0;height:100%;background:#c00}#n{font:80px sans-serif;color:#fff}</style>
</head><body><div id="n">0</div><script>
let n = 0; const el = document.getElementById('n');
(function tick() { el.textContent = String(++n); requestAnimationFrame(tick); })();
</script></body></html>"#;

/// A page that never changes, all blue.
const STILL: &str = r#"<!doctype html><html><head><title>Still</title>
<style>html,body{margin:0;height:100%;background:#00c}</style></head><body></body></html>"#;

#[derive(Debug)]
enum Got {
    Frame(StreamId, Frame),
    Live(StreamId, bool),
}

/// A viewer that records what reaches it.
struct Recorder(mpsc::UnboundedSender<Got>);

impl FrameSink for Recorder {
    fn frame(&self, stream: StreamId, frame: &Frame) -> bool {
        self.0.send(Got::Frame(stream, frame.clone())).is_ok()
    }

    fn live(&self, stream: StreamId, live: bool) -> bool {
        self.0.send(Got::Live(stream, live)).is_ok()
    }
}

fn recorder() -> (Arc<dyn FrameSink>, mpsc::UnboundedReceiver<Got>) {
    let (tx, rx) = mpsc::unbounded_channel();
    (Arc::new(Recorder(tx)), rx)
}

/// The next frame within `wait`, skipping live notes.
async fn next_frame(rx: &mut mpsc::UnboundedReceiver<Got>, wait: Duration) -> Option<Frame> {
    let until = tokio::time::Instant::now() + wait;
    loop {
        match tokio::time::timeout_at(until, rx.recv()).await {
            Ok(Some(Got::Frame(_, frame))) => return Some(frame),
            Ok(Some(Got::Live(..))) => continue,
            Ok(None) | Err(_) => return None,
        }
    }
}

/// Everything that arrives within `wait`.
async fn drain(rx: &mut mpsc::UnboundedReceiver<Got>, wait: Duration) -> Vec<Got> {
    let until = tokio::time::Instant::now() + wait;
    let mut got = Vec::new();
    while let Ok(Some(item)) = tokio::time::timeout_at(until, rx.recv()).await {
        got.push(item);
    }
    got
}

fn frames(got: &[Got]) -> usize {
    got.iter().filter(|g| matches!(g, Got::Frame(..))).count()
}

/// A JPEG's width and height, from its start-of-frame segment.
fn jpeg_size(bytes: &[u8]) -> (u32, u32) {
    assert_eq!(&bytes[..2], &[0xFF, 0xD8], "a JPEG");
    let mut i = 2;
    while i + 9 < bytes.len() {
        assert_eq!(bytes[i], 0xFF, "a JPEG segment at {i}");
        let marker = bytes[i + 1];
        let len = usize::from(bytes[i + 2]) << 8 | usize::from(bytes[i + 3]);
        if matches!(marker, 0xC0..=0xC2) {
            let h = u32::from(bytes[i + 5]) << 8 | u32::from(bytes[i + 6]);
            let w = u32::from(bytes[i + 7]) << 8 | u32::from(bytes[i + 8]);
            return (w, h);
        }
        i += 2 + len;
    }
    panic!("no start of frame in the JPEG")
}

fn decode(frame: &Frame) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode(frame.data.as_bytes())
        .expect("base64")
}

async fn open(browser: &Browser, owner: &PageOwner, url: &str) {
    let request = BrowserRequest::parse("browser.open", &json!({ "url": url })).expect("params");
    browser
        .call(owner.clone(), common::access_of(owner), request)
        .await
        .expect("the page opens");
}

fn agent(n: u8) -> PageOwner {
    PageOwner::Conversation(
        ConversationId::parse(&format!("c_01HZX3K9Q4M7T2B8C5D6E7F8G{n}")).expect("an id"),
    )
}

async fn site() -> String {
    common::serve(HashMap::from([
        ("/moving", Route::html(MOVING)),
        ("/still", Route::html(STILL)),
    ]))
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_watched_page_streams_paced_frames_and_stops_when_unwatched() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = site().await;
    let casts = browser.screencasts();
    open(&browser, &PageOwner::Person, &format!("{site}/moving")).await;

    let (sink, mut rx) = recorder();
    let settings = CastSettings::new(640, 400, Some(60)).expect("settings");
    let watching = casts
        .watch(PageOwner::Person, settings, sink)
        .expect("watch");
    assert!(watching.live, "the person's page is open");
    let stream = watching.stream;

    // The first frame of a headless page: a JPEG within the size asked, of a 1280×800 page.
    let first = next_frame(&mut rx, Duration::from_secs(10))
        .await
        .expect("a first frame");
    let bytes = decode(&first);
    let (w, h) = jpeg_size(&bytes);
    println!(
        "first frame: #{} {w}×{h}, {} bytes ({} as base64), meta {:?}",
        first.number,
        bytes.len(),
        first.data.len(),
        first.meta
    );
    assert!(w <= 640 && h <= 400, "{w}×{h} fits 640×400");
    assert!(w >= 600 || h >= 380, "{w}×{h} is scaled to fit, not tiny");
    assert_eq!(first.meta.device_width, 1280.0);
    assert_eq!(first.meta.device_height, 800.0);

    // Paced: without an acknowledgement, nothing more, though the page changes all the time.
    let unacked = drain(&mut rx, Duration::from_millis(1500)).await;
    assert_eq!(
        frames(&unacked),
        0,
        "no frame before the first is acknowledged"
    );

    // Acknowledged at once each time: the page streams.
    let started = Instant::now();
    let mut last = first.number;
    let mut count = 0;
    while started.elapsed() < Duration::from_secs(2) {
        assert!(casts.ack(stream, last), "the stream runs");
        let frame = next_frame(&mut rx, Duration::from_secs(5))
            .await
            .expect("the next frame after an acknowledgement");
        assert!(frame.number > last, "frames come in order, never again");
        last = frame.number;
        count += 1;
    }
    println!("{count} frames in 2 s, each acknowledged at once");
    assert!(count >= 10, "only {count} frames in 2 s");

    // Stopped: no more frames, even acknowledged.
    assert!(casts.stop(stream));
    assert!(!casts.ack(stream, last), "a stopped stream is gone");
    let after = drain(&mut rx, Duration::from_millis(1500)).await;
    assert!(
        frames(&after) <= 1,
        "frames after the stop: {}",
        frames(&after)
    );
    assert!(!casts.stop(stream), "stopped once");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn frames_arrive_only_for_the_page_watched() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = site().await;
    let casts = browser.screencasts();
    // The person's page moves all the time; agent 1's is still and blue.
    open(&browser, &PageOwner::Person, &format!("{site}/moving")).await;
    open(&browser, &agent(1), &format!("{site}/still")).await;
    let settings = CastSettings::new(320, 200, None).expect("settings");

    // Watching agent 1's still page: its one blue frame, then nothing (it never changes), and
    // never the person's moving page.
    let (sink, mut rx) = recorder();
    let one = casts.watch(agent(1), settings, sink).expect("watch");
    assert!(one.live);
    let frame = next_frame(&mut rx, Duration::from_secs(10))
        .await
        .expect("the still page's frame");
    let bytes = decode(&frame);
    assert!(jpeg_size(&bytes).0 <= 320);
    assert!(casts.ack(one.stream, frame.number));
    let later = drain(&mut rx, Duration::from_millis(1500)).await;
    assert!(
        frames(&later) <= 1,
        "a still page sends no stream of frames, and the moving page none to it: {}",
        frames(&later)
    );

    // Agent 2 has no page: its stream waits, not live, no frames.
    let (sink, mut rx2) = recorder();
    let two = casts.watch(agent(2), settings, sink).expect("watch");
    assert!(!two.live, "agent 2 has no page yet");
    assert_eq!(
        frames(&drain(&mut rx2, Duration::from_millis(800)).await),
        0
    );
    // Its page opens: the stream follows its owner, told it is live, then frames.
    open(&browser, &agent(2), &format!("{site}/moving")).await;
    let got = next_live_then_frame(&mut rx2).await;
    assert_eq!(got.0, two.stream);
    // Closed: told it is no longer live.
    browser.close(&agent(2)).await;
    let ended = drain(&mut rx2, Duration::from_secs(2)).await;
    assert!(
        ended
            .iter()
            .any(|g| matches!(g, Got::Live(s, false) if *s == two.stream)),
        "told the page closed: {ended:?}"
    );
    assert!(casts.stop(two.stream));
    assert!(casts.stop(one.stream));
}

/// Waits for a `live: true` note, then a frame.
async fn next_live_then_frame(rx: &mut mpsc::UnboundedReceiver<Got>) -> (StreamId, Frame) {
    let until = tokio::time::Instant::now() + Duration::from_secs(10);
    let mut live = None;
    loop {
        match tokio::time::timeout_at(until, rx.recv()).await {
            Ok(Some(Got::Live(s, true))) => live = Some(s),
            Ok(Some(Got::Frame(s, f))) => {
                assert_eq!(live, Some(s), "told it is live before its first frame");
                return (s, f);
            }
            other => panic!("no live note and frame: {other:?}"),
        }
    }
}
