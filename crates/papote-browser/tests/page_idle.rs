//! A conversation's page closes after its own idle time, on a real engine, with the idle time
//! cut to seconds: an unused page closes while a recently used one stays, a watched page stays
//! until an idle time after its stream ends, the closed page says so once and opens again, and
//! the person's page is left alone. On Windows a browser must be found; elsewhere a machine with
//! none skips, saying so.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

mod common;

use common::{Route, browser_of};
use papote_browser::{Browser, EngineConfig};
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::screencast::{CastSettings, Frame, FrameSink, StreamId};
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, PageOwner,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{Instant, sleep, sleep_until};

/// The pages' idle time in this test.
const IDLE: Duration = Duration::from_secs(3);

/// A viewer that takes every frame and forgets it.
struct Viewer;

impl FrameSink for Viewer {
    fn frame(&self, _stream: StreamId, _frame: &Frame) -> bool {
        true
    }

    fn live(&self, _stream: StreamId, _live: bool) -> bool {
        true
    }
}

fn conversation(id: &str) -> PageOwner {
    PageOwner::Conversation(ConversationId::parse(id).expect("an id"))
}

async fn call(
    browser: &Browser,
    owner: &PageOwner,
    method: &str,
    params: Value,
) -> Result<BrowserAnswer, BrowserFailure> {
    let request = BrowserRequest::parse(method, &params)?;
    browser
        .call(owner.clone(), common::access_of(owner), request)
        .await
}

async fn open(browser: &Browser, owner: &PageOwner, site: &str) -> Instant {
    let opened = call(browser, owner, "browser.open", json!({ "url": site })).await;
    assert!(matches!(opened, Ok(BrowserAnswer::Opened(_))), "{opened:?}");
    Instant::now()
}

/// Whether the person's list of the agents' pages (which uses no page) lists `owner`'s.
async fn listed(browser: &Browser, owner: &PageOwner) -> bool {
    let PageOwner::Conversation(id) = owner else {
        panic!("only a conversation's page is listed")
    };
    match call(browser, &PageOwner::Person, "browser.pages", json!({})).await {
        Ok(BrowserAnswer::Pages(pages)) => pages.pages.iter().any(|p| &p.conversation == id),
        other => panic!("not pages: {other:?}"),
    }
}

/// Waits, up to `within`, for `owner`'s page to be closed.
async fn closes(browser: &Browser, owner: &PageOwner, within: Duration) {
    let until = Instant::now() + within;
    while listed(browser, owner).await {
        assert!(
            Instant::now() < until,
            "{owner} still open after {within:?}"
        );
        sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_conversations_page_closes_after_its_own_idle_time() {
    let data = tempfile::tempdir().expect("a folder");
    let mut config = EngineConfig::new(data.path());
    config.page_idle = IDLE;
    let Some(browser) = browser_of(config).await else {
        return;
    };
    let site = common::serve(HashMap::from([(
        "/",
        Route::html("<!doctype html><title>Idle</title><p>idle</p>"),
    )]))
    .await;
    let idle = conversation("c_01HZX3K9Q4M7T2B8C5D6E7F8G1");
    let used = conversation("c_01HZX3K9Q4M7T2B8C5D6E7F8G2");
    let watched = conversation("c_01HZX3K9Q4M7T2B8C5D6E7F8G3");
    let person = PageOwner::Person;
    let casts = browser.screencasts();
    let settings = CastSettings::new(320, 240, None).expect("settings");

    open(&browser, &idle, &site).await;
    let watched_used = open(&browser, &watched, &site).await;
    open(&browser, &person, &site).await;
    let stream = casts
        .watch(watched.clone(), settings, Arc::new(Viewer))
        .expect("watching");
    sleep(IDLE / 2).await;
    open(&browser, &used, &site).await;

    // The unused page closes; the one used since and the watched one stay.
    closes(&browser, &idle, IDLE * 3).await;
    assert!(listed(&browser, &used).await, "used recently");
    assert!(listed(&browser, &watched).await, "watched");
    let read = call(&browser, &used, "browser.read", json!({})).await;
    assert!(matches!(read, Ok(BrowserAnswer::Read(_))), "{read:?}");

    // The closed page says so once; a stream that comes now sees no live page.
    let first = call(&browser, &idle, "browser.logs", json!({})).await;
    assert!(
        matches!(&first, Err(BrowserFailure::Failed(m))
            if m.contains("has closed") && m.contains("no browser call")),
        "{first:?}"
    );
    let again = call(&browser, &idle, "browser.read", json!({})).await;
    assert!(
        matches!(&again, Err(BrowserFailure::Failed(m)) if m.contains("no page is open")),
        "{again:?}"
    );
    let late = casts
        .watch(idle.clone(), settings, Arc::new(Viewer))
        .expect("watching");
    assert!(!late.live, "the closed page is not live");
    casts.stop(late.stream);

    // Watched well past its idle time, the page stays; it closes an idle time after the
    // stream ends, not before.
    sleep_until(watched_used + IDLE + Duration::from_secs(1)).await;
    assert!(
        listed(&browser, &watched).await,
        "watched past its idle time"
    );
    casts.stop(stream.stream);
    let stopped = Instant::now();
    sleep(IDLE - Duration::from_secs(1)).await;
    assert!(
        listed(&browser, &watched).await,
        "closed before its idle time"
    );
    closes(&browser, &watched, IDLE * 2).await;
    assert!(
        stopped.elapsed() >= IDLE,
        "closed {:?} after",
        stopped.elapsed()
    );

    // The person's page is left alone.
    let status = call(&browser, &person, "browser.status", json!({})).await;
    assert!(
        matches!(&status, Ok(BrowserAnswer::Status(s)) if s.page.is_some()),
        "{status:?}"
    );

    // The next open makes a new page.
    open(&browser, &idle, &site).await;
    assert!(listed(&browser, &idle).await);
    browser.service().stop().await.expect("stopped");
}
