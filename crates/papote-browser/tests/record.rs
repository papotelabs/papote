//! A recording on a real engine (`browser.record_start` and `browser.record_stop`): the page is
//! filmed as one more viewer of its cast, encoded to WebM by a hidden page of the engine, and
//! saved. On Windows a browser must be found; elsewhere a machine with none skips, saying so.

use crate::common;

use common::{Route, browser};
use papote_browser::Browser;
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserRequest, BrowserSource, PageOwner, Recorded, StoppedBy,
};
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

/// A page that changes every animation frame.
const MOVING: &str = r#"<!doctype html><html><head><title>Moving</title>
<style>html,body{margin:0;height:100%;background:#c00}#n{font:80px sans-serif;color:#fff}</style>
</head><body><div id="n">0</div><script>
let n = 0; const el = document.getElementById('n');
(function tick() { el.textContent = String(++n); requestAnimationFrame(tick); })();
</script></body></html>"#;

/// A page that never changes.
const STILL: &str = r#"<!doctype html><html><head><title>Still</title>
<style>html,body{margin:0;height:100%;background:#00c}</style></head><body></body></html>"#;

fn agent(n: u8) -> PageOwner {
    PageOwner::Conversation(
        ConversationId::parse(&format!("c_01HZX3K9Q4M7T2B8C5D6E7F8H{n}")).expect("an id"),
    )
}

async fn site() -> String {
    common::serve(HashMap::from([
        ("/moving", Route::html(MOVING)),
        ("/still", Route::html(STILL)),
    ]))
    .await
}

async fn call(
    browser: &Browser,
    owner: &PageOwner,
    request: BrowserRequest,
) -> Result<BrowserAnswer, String> {
    browser
        .call(owner.clone(), common::access_of(owner), request)
        .await
        .map_err(|e| e.to_string())
}

fn request(method: &str, params: serde_json::Value) -> BrowserRequest {
    BrowserRequest::parse(method, &params).expect("params")
}

/// A `record_start` of `file`, as the host sends it: the absolute file in place of the path.
fn start_of(file: &Path) -> BrowserRequest {
    let mut start = request("browser.record_start", json!({ "path": "film.webm" }));
    if let BrowserRequest::RecordStart(params) = &mut start {
        params.path = file.to_string_lossy().into_owned();
    }
    start
}

async fn stop(browser: &Browser, owner: &PageOwner) -> Result<Recorded, String> {
    match call(browser, owner, BrowserRequest::RecordStop).await? {
        BrowserAnswer::Recorded(recorded) => Ok(recorded),
        other => panic!("not a recording: {other:?}"),
    }
}

/// Opens `url` and starts a recording into `file`.
async fn film(browser: &Browser, owner: &PageOwner, url: &str, file: &Path) {
    let open = request("browser.open", json!({ "url": url }));
    call(browser, owner, open).await.expect("the page opens");
    let started = call(browser, owner, start_of(file))
        .await
        .expect("the recording starts");
    let BrowserAnswer::RecordStarted(started) = started else {
        panic!("not started: {started:?}");
    };
    assert_eq!(Path::new(&started.path), file);
}

/// Waits until the film has written something to its `.part` file: the encoder runs.
async fn until_writing(file: &Path) {
    let part = part_of(file);
    tokio::time::timeout(Duration::from_secs(60), async {
        loop {
            if std::fs::metadata(&part).is_ok_and(|m| m.len() > 0) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the encoder wrote its first chunk");
}

/// `out`'s real path, as the host sends a film's file (canonical, its folders made).
fn real(out: &tempfile::TempDir) -> std::path::PathBuf {
    out.path().canonicalize().expect("a real path")
}

fn part_of(file: &Path) -> std::path::PathBuf {
    let mut part = file.as_os_str().to_owned();
    part.push(".part");
    part.into()
}

/// What a WebM file is: the EBML magic, and the `webm` doctype in its header.
fn assert_webm(file: &Path, recorded: &Recorded) {
    let bytes = std::fs::read(file).expect("the saved file");
    assert_eq!(&bytes[..4], &[0x1A, 0x45, 0xDF, 0xA3], "an EBML header");
    assert!(
        bytes[..64].windows(4).any(|w| w == b"webm"),
        "the doctype is webm"
    );
    // The length is in Segment > Info (the patch), in milliseconds.
    let head = &bytes[..bytes.len().min(4096)];
    let at = head
        .windows(3)
        .position(|w| w == [0x44, 0x89, 0x88])
        .expect("a Duration in the head");
    let ms = f64::from_be_bytes(head[at + 3..at + 11].try_into().expect("8 bytes"));
    assert!(
        (ms - f64::from(recorded.duration_ms)).abs() < 100.0,
        "Duration {ms} ms, recorded {} ms",
        recorded.duration_ms
    );
    assert_eq!(bytes.len() as u64, recorded.bytes);
    assert!(recorded.bytes > 1000, "{} bytes", recorded.bytes);
    assert!(!part_of(file).exists(), "the part file is renamed");
}

#[tokio::test]
async fn a_moving_page_is_saved_as_a_webm() {
    let data = tempfile::tempdir().expect("data");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let out = tempfile::tempdir().expect("output");
    let videos = real(&out).join("videos");
    std::fs::create_dir(&videos).expect("the folder, which the host makes");
    let file = videos.join("moving.webm");
    let owner = agent(1);
    let url = format!("{}/moving", site().await);
    film(&browser, &owner, &url, &file).await;
    until_writing(&file).await;
    // The video is of what the page does meanwhile.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let recorded = stop(&browser, &owner).await.expect("the recording stops");
    assert_eq!(recorded.stopped_by, StoppedBy::Request);
    assert!(
        (1500..=60_000).contains(&recorded.duration_ms),
        "{} ms",
        recorded.duration_ms
    );
    assert!(recorded.frames >= 5, "{} frames", recorded.frames);
    assert_eq!(Path::new(&recorded.path), file);
    assert_webm(&file, &recorded);
    let again = stop(&browser, &owner).await.expect_err("answered once");
    assert!(again.contains("nothing is recorded"), "{again}");
}

/// Waits until the film's `.part` holds more than `size` bytes: its new size.
async fn grown_past(file: &Path, size: u64) -> u64 {
    let part = part_of(file);
    let grown = tokio::time::timeout(Duration::from_secs(60), async {
        loop {
            match std::fs::metadata(&part) {
                Ok(m) if m.len() > size => return m.len(),
                _ => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
    });
    grown.await.expect("the film is written while it runs")
}

#[tokio::test]
async fn a_page_that_never_stops_moving_is_written_while_it_is_filmed() {
    let data = tempfile::tempdir().expect("data");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let out = tempfile::tempdir().expect("output");
    let file = real(&out).join("busy.webm");
    let owner = agent(5);
    let url = format!("{}/moving", site().await);
    film(&browser, &owner, &url, &file).await;
    // Three flushes, each after the one before: the encoder's chunks reach the disk as it films.
    let mut size = 0;
    for _ in 0..3 {
        size = grown_past(&file, size).await;
    }
    let recorded = stop(&browser, &owner).await.expect("the recording stops");
    assert_eq!(recorded.stopped_by, StoppedBy::Request);
    assert!(recorded.bytes >= size, "{} < {size}", recorded.bytes);
    assert_webm(&file, &recorded);
}

#[tokio::test]
async fn a_page_that_does_not_change_still_gives_a_video_of_its_length() {
    let data = tempfile::tempdir().expect("data");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let out = tempfile::tempdir().expect("output");
    let file = real(&out).join("still.webm");
    let owner = agent(2);
    let url = format!("{}/still", site().await);
    film(&browser, &owner, &url, &file).await;
    until_writing(&file).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let recorded = stop(&browser, &owner).await.expect("the recording stops");
    assert!(recorded.frames >= 1, "{} frames", recorded.frames);
    assert!(recorded.duration_ms >= 1500, "{} ms", recorded.duration_ms);
    assert_webm(&file, &recorded);
}

#[tokio::test]
async fn a_second_recording_is_refused_and_a_closed_page_saves_its_video() {
    let data = tempfile::tempdir().expect("data");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let out = tempfile::tempdir().expect("output");
    let file = real(&out).join("closed.webm");
    let owner = agent(3);
    let url = format!("{}/moving", site().await);
    film(&browser, &owner, &url, &file).await;
    let other = real(&out).join("b.webm");
    let refused = call(&browser, &owner, start_of(&other))
        .await
        .expect_err("one recording a page");
    assert!(
        refused.contains("closed.webm"),
        "names the running file: {refused}"
    );
    until_writing(&file).await;
    // The conversation ends: its page closes, its video is saved.
    browser.close(&owner).await;
    let bytes = std::fs::read(&file).expect("saved when the page closed");
    assert_eq!(&bytes[..4], &[0x1A, 0x45, 0xDF, 0xA3]);
    assert!(!other.exists());
}

#[tokio::test]
async fn stopping_with_nothing_recorded_is_an_error() {
    let data = tempfile::tempdir().expect("data");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let why = stop(&browser, &agent(4)).await.expect_err("nothing");
    assert!(why.contains("nothing is recorded"), "{why}");
}
