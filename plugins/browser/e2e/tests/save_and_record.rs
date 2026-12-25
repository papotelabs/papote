//! The Browser plugin's `screenshot { saveTo }`, `record_start` and `record_stop`, called as the
//! engine calls them through the real plugin host and runner, on the core's real browser, with a
//! workspace folder set.

// A failed unwrap here is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod common;

use common::{Agent, host, runner, serve, ws};
use papote_browser::{Browser, BrowserService, EngineConfig};
use papote_core::ids::ConversationId;
use papote_core::plugin::PluginHost;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

/// An agent on a page of the local site, in a workspace whose folder is `<lab>/work`.
struct Lab {
    agent: Agent,
    browser: Arc<Browser>,
    lab: tempfile::TempDir,
    work: PathBuf,
}

async fn lab() -> Lab {
    assert!(
        runner().exists(),
        "build the runner first: {}",
        runner().display()
    );
    let lab = tempfile::tempdir().unwrap();
    let work = lab.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    let browser = Arc::new(Browser::new(BrowserService::new(EngineConfig::new(
        &lab.path().join("app"),
    ))));
    let host = host(lab.path(), browser.clone());
    host.set_workspace_folder(&ws(), Some(work.clone()));
    let agent = Agent {
        host,
        conversation: ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8GB").unwrap(),
    };
    let site = serve().await;
    agent
        .json("open", json!({ "url": format!("{site}/") }))
        .await;
    Lab {
        agent,
        browser,
        lab,
        work,
    }
}

/// Every file under `dir`, to show nothing was written where it must not be.
fn files_under(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files_under(&path));
        } else {
            found.push(path);
        }
    }
    found
}

#[tokio::test(flavor = "multi_thread")]
async fn a_screenshot_is_also_saved_in_the_workspace_and_a_path_outside_it_is_refused() {
    let Lab {
        agent,
        browser,
        lab,
        work,
    } = lab().await;

    let png = agent
        .call(
            "screenshot",
            json!({ "saveTo": ".papote/qa/runs/r1/shot.png" }),
        )
        .await;
    assert!(!png.is_error, "{}", png.content);
    assert!(
        png.content
            .contains("and in the workspace at .papote/qa/runs/r1/shot.png"),
        "{}",
        png.content
    );
    let saved = std::fs::read(work.join(".papote/qa/runs/r1/shot.png")).unwrap();
    assert!(saved.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(png.images.len(), 1);
    assert_eq!(saved, png.images[0].bytes);

    let jpg = agent.call("screenshot", json!({ "saveTo": "x.jpg" })).await;
    assert!(!jpg.is_error, "{}", jpg.content);
    assert!(
        jpg.content.contains("in the workspace at x.jpg"),
        "{}",
        jpg.content
    );
    let saved = std::fs::read(work.join("x.jpg")).unwrap();
    assert!(saved.starts_with(&[0xFF, 0xD8, 0xFF]));

    let absolute = lab.path().join("absolute.png");
    for target in [
        "../out.png".to_owned(),
        absolute.to_string_lossy().into_owned(),
    ] {
        let refused = agent.call("screenshot", json!({ "saveTo": target })).await;
        assert!(refused.is_error, "{target}: {}", refused.content);
        assert!(refused.images.is_empty(), "{target}");
    }
    assert!(!lab.path().join("out.png").exists());
    assert!(!work.join("out.png").exists());
    assert!(!absolute.exists());
    let mut written = files_under(&work);
    written.sort();
    assert_eq!(
        written,
        [work.join(".papote/qa/runs/r1/shot.png"), work.join("x.jpg")]
    );

    browser.service().stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_highlighted_screenshot_differs_from_a_plain_one_and_leaves_nothing_behind() {
    let Lab { agent, browser, .. } = lab().await;

    let before = agent.call("screenshot", json!({})).await;
    assert!(!before.is_error, "{}", before.content);
    let marked = agent
        .call(
            "screenshot",
            json!({ "highlight": [{ "selector": "#go", "label": "Send" }, { "selector": ".nope" }] }),
        )
        .await;
    assert!(!marked.is_error, "{}", marked.content);
    assert!(
        marked
            .content
            .contains("Highlighted: #go (1 matched), .nope (0 matched)"),
        "{}",
        marked.content
    );
    assert_ne!(
        marked.images[0].bytes, before.images[0].bytes,
        "the outline is in the image"
    );

    // The overlay is gone right after: the page shoots as it did, and holds nothing of ours.
    let after = agent.call("screenshot", json!({})).await;
    assert_eq!(after.images[0].bytes, before.images[0].bytes);
    // An element shot scrolls the page (a plain one too): the baseline is taken after it.
    let plain_element = agent.call("screenshot", json!({ "selector": "#go" })).await;
    assert!(!plain_element.is_error, "{}", plain_element.content);
    let before = agent.call("screenshot", json!({})).await;
    let element = agent
        .call(
            "screenshot",
            json!({ "selector": "#go", "highlight": [{ "selector": "#go" }] }),
        )
        .await;
    assert!(!element.is_error, "{}", element.content);
    let full = agent
        .call(
            "screenshot",
            json!({ "fullPage": true, "highlight": [{ "selector": "#go", "label": "x" }] }),
        )
        .await;
    assert!(!full.is_error, "{}", full.content);
    let again = agent.call("screenshot", json!({})).await;
    assert_eq!(again.images[0].bytes, before.images[0].bytes);

    // A shot that fails still takes the overlay down.
    let failed = agent
        .call(
            "screenshot",
            json!({ "selector": "#absent", "highlight": [{ "selector": "#go" }] }),
        )
        .await;
    assert!(failed.is_error);
    let last = agent.call("screenshot", json!({})).await;
    assert_eq!(last.images[0].bytes, before.images[0].bytes);

    browser.service().stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_recording_of_the_page_is_saved_as_a_webm_in_the_workspace() {
    let Lab {
        agent,
        browser,
        lab: _lab,
        work,
    } = lab().await;
    let path = ".papote/qa/runs/r1/run.webm";

    let refused = agent
        .call("record_start", json!({ "path": "clip.mp4" }))
        .await;
    assert!(refused.is_error, "{}", refused.content);
    assert!(
        refused.content.contains(".webm"),
        "the refusal names the format: {}",
        refused.content
    );
    let none = agent.call("record_stop", json!({})).await;
    assert!(none.is_error, "{}", none.content);

    let started = agent.ok("record_start", json!({ "path": path })).await;
    assert!(started.contains(path), "{started}");
    let second = agent
        .call("record_start", json!({ "path": "other.webm" }))
        .await;
    assert!(second.is_error, "{}", second.content);

    // The encoder is up once it has written its first chunk: what the page does from then on is
    // filmed.
    let mut part = work.join(path).into_os_string();
    part.push(".part");
    tokio::time::timeout(std::time::Duration::from_secs(60), async {
        while !std::fs::metadata(&part).is_ok_and(|m| m.len() > 0) {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the encoder wrote its first chunk");

    // Changes on the page, so the screencast has frames to record.
    agent
        .ok("type", json!({ "label": "Name", "text": "Ada" }))
        .await;
    agent.json("click", json!({ "text": "Send" })).await;
    agent
        .json(
            "wait_for",
            json!({ "text": "Clicked: Ada", "timeoutMs": 5000 }),
        )
        .await;
    agent
        .ok("type", json!({ "label": "Name", "text": "Ada Lovelace" }))
        .await;
    agent.json("click", json!({ "text": "Send" })).await;
    agent
        .json(
            "wait_for",
            json!({ "text": "Clicked: Ada Lovelace", "timeoutMs": 5000 }),
        )
        .await;

    let stopped = agent.json("record_stop", json!({})).await;
    assert_eq!(stopped["stoppedBy"], "request", "{stopped}");
    assert!(stopped["durationMs"].as_u64() > Some(0), "{stopped}");
    assert!(stopped["frames"].as_u64() > Some(0), "{stopped}");
    let file = work.join(path);
    let bytes = std::fs::read(&file).unwrap();
    assert!(bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]));
    assert_eq!(stopped["bytes"].as_u64(), Some(bytes.len() as u64));
    assert_eq!(stopped["path"], path, "{stopped}");

    // Stopping twice is an error: nothing runs any more.
    let again = agent.call("record_stop", json!({})).await;
    assert!(again.is_error, "{}", again.content);

    browser.service().stop().await.unwrap();
}
