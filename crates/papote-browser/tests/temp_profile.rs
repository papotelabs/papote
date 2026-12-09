//! The fallback to a temporary profile on a real engine: a first browser holds the shared
//! profile, as a browser left by a dead server or another Papote server does, and a second
//! service starts on the same data folder. On Windows a browser must be found; elsewhere a
//! machine with none skips, saying so.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

mod common;

use papote_browser::{
    Browser, BrowserError, BrowserService, EngineConfig, TEMPORARY_PROFILE_NOTICE,
};
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserRequest, BrowserSource, BrowserStatus, Opened, PageOwner,
};
use serde_json::json;
use std::path::Path;
use std::time::Duration;

/// The names under `folder`; none when it is not there.
fn names(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

/// Asks `method` with `params` for the person's page.
async fn ask(browser: &Browser, method: &str, params: serde_json::Value) -> BrowserAnswer {
    let request = BrowserRequest::parse(method, &params).expect("a valid request");
    let owner = PageOwner::Person;
    let access = common::access_of(&owner);
    browser
        .call(owner, access, request)
        .await
        .unwrap_or_else(|e| panic!("{method} failed: {e:?}"))
}

async fn open_blank(browser: &Browser) -> Opened {
    match ask(browser, "browser.open", json!({ "url": "about:blank" })).await {
        BrowserAnswer::Opened(opened) => opened,
        other => panic!("an open, got {other:?}"),
    }
}

async fn status(browser: &Browser) -> BrowserStatus {
    match ask(browser, "browser.status", json!({})).await {
        BrowserAnswer::Status(status) => status,
        other => panic!("a status, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_engine_on_a_held_profile_runs_on_a_temporary_one() {
    let data = tempfile::tempdir().expect("a folder");
    let shared = data.path().join("browser").join("profile");
    let temp_root = data.path().join("browser").join("temp-profiles");

    // The holder: a first engine, on the shared profile.
    let Some(holder) = common::browser(&data).await else {
        return;
    };
    let held = holder.service().running().await.expect("the holder runs");
    assert!(!held.temporary_profile);
    assert_eq!(open_blank(&holder).await.notice, None);
    if cfg!(windows) {
        // What the engine reads before a start: the browser keeps `lockfile` open for writing
        // and shares it for reading only, so opening it for writing is a sharing violation.
        let opened = std::fs::OpenOptions::new()
            .write(true)
            .open(shared.join("lockfile"));
        let refused = opened.err().and_then(|e| e.raw_os_error());
        assert_eq!(refused, Some(32), "ERROR_SHARING_VIOLATION");
    }
    assert!(names(&temp_root).is_empty(), "{:?}", names(&temp_root));

    // A second service on the same data folder, as another server would be.
    let second = BrowserService::new(EngineConfig::new(data.path()));
    let info = second
        .start()
        .await
        .expect("the second engine starts, on a temporary profile");
    println!("second engine: {} ({})", info.browser, info.product);
    assert!(info.temporary_profile);
    assert_ne!(info.pid, held.pid, "an engine of its own");
    let made = names(&temp_root);
    assert_eq!(made.len(), 2, "one profile and its lock file: {made:?}");
    let profile = made
        .iter()
        .find(|n| !n.ends_with(".lock"))
        .expect("the profile");
    assert!(
        temp_root.join(profile).join("Local State").exists()
            || temp_root.join(profile).join("Default").exists(),
        "the browser runs on it: {:?}",
        names(&temp_root.join(profile))
    );

    // It works, and says what it is to the agent and the person.
    let browser = Browser::new(second.clone());
    let opened = open_blank(&browser).await;
    assert_eq!(opened.url, "about:blank");
    assert_eq!(opened.notice.as_deref(), Some(TEMPORARY_PROFILE_NOTICE));
    let engine = status(&browser).await.engine.expect("an engine");
    assert!(engine.temporary_profile);
    // The holder is left as it was.
    let engine = status(&holder).await.engine.expect("the holder's engine");
    assert!(!engine.temporary_profile);
    assert_eq!(open_blank(&holder).await.notice, None);

    // Its profile goes with it.
    assert!(second.stop().await.expect("stop"), "an engine ran");
    assert!(names(&temp_root).is_empty(), "{:?}", names(&temp_root));
    assert!(shared.is_dir(), "the shared profile is not touched");

    // The holder gone, the next start is on the shared profile again.
    assert!(holder.service().stop().await.expect("stop"));
    let again = second.start().await.expect("the engine starts again");
    assert!(!again.temporary_profile);
    assert_eq!(open_blank(&browser).await.notice, None);
    assert!(names(&temp_root).is_empty(), "{:?}", names(&temp_root));
    assert!(second.stop().await.expect("stop"));
}

/// What the fallback reads after a launch, where the lock cannot be read before it (Linux,
/// macOS) or changed in between: a browser started on a held profile exits at once, its
/// channel never opened, with code 0 (its command line handed to the holder) or 21 (Chromium's
/// code for a profile in use).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_browser_started_on_a_held_profile_leaves_with_a_code_that_says_so() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(holder) = common::browser(&data).await else {
        return;
    };
    let held = holder.service().running().await.expect("the holder runs");
    let shared = data.path().join("browser").join("profile");
    let started = papote_browser::launch(held.browser, &shared, Duration::from_secs(30)).await;
    match started {
        Err(BrowserError::ExitedEarly { code, status, .. }) => {
            println!("the second browser: {status}");
            assert!(matches!(code, Some(0 | 21)), "{status}");
        }
        Err(other) => panic!("another failure: {other}"),
        Ok(engine) => panic!("two browsers on one profile: {:?}", engine.info().pid),
    }
    assert!(
        holder.service().running().await.is_some(),
        "the holder runs on"
    );
    assert!(holder.service().stop().await.expect("stop"));
}
