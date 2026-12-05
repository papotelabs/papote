//! The `browser.*` family on a real engine (build piece 2 of the Browser plugin), against a
//! page this test serves on 127.0.0.1. On Windows a browser must be found; elsewhere a machine
//! with none skips, saying so.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

mod common;

use common::{Route, browser, dead_address};
use papote_browser::Browser;
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, LogEntry, PageOwner, ReadForm,
};
use serde_json::{Value, json};
use std::collections::HashMap;

/// The page: reads `localStorage` in its first script, logs an error, fetches a missing file,
/// loads an image from a port nothing listens on, throws, shows its size, and adds an element
/// after 400 ms.
const PAGE: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Papote test page</title>
<script>window.storedAtStart = localStorage.getItem('papote.test');</script>
<style>#list { height: 100px; overflow-y: auto; overscroll-behavior: contain }
#list div { height: 40px }</style></head>
<body>
<h1>Hello from the test</h1>
<button aria-label="Send the form">Go</button>
<p id="stored"></p>
<p id="size"></p>
<div id="list"><div>1</div><div>2</div><div>3</div><div>4</div><div>5</div></div>
<img src="DEAD/nothing.png" alt="">
<script>
document.getElementById('stored').textContent = 'stored: ' + window.storedAtStart;
const size = () => document.getElementById('size').textContent = 'size ' + innerWidth + 'x' + innerHeight;
size();
addEventListener('resize', size);
console.error('boom from the page');
fetch('/missing.json');
setTimeout(() => { throw new Error('thrown later'); }, 0);
setTimeout(() => {
  const late = document.createElement('p');
  late.id = 'late';
  late.textContent = 'Arrived late';
  document.body.appendChild(late);
}, 400);
</script>
</body></html>"#;

/// The site: `/` redirects to `/page`, which is [`PAGE`]; anything else is a 404.
async fn serve() -> String {
    let page = PAGE.replace("DEAD", &dead_address().await);
    common::serve(HashMap::from([
        ("/", Route::redirect("/page")),
        ("/page", Route::html(page)),
    ]))
    .await
}

/// Sends `method` with `params` as a plugin would, through the family's parsing. The params'
/// `owner` is taken out first, as the host sets it from the call it serves (decision 14).
async fn ask(
    browser: &Browser,
    method: &str,
    mut params: Value,
) -> Result<BrowserAnswer, BrowserFailure> {
    let owner: PageOwner = params
        .as_object_mut()
        .and_then(|p| p.remove("owner"))
        .and_then(|o| serde_json::from_value(o).ok())
        .ok_or_else(|| BrowserFailure::Invalid("the test names no owner".into()))?;
    let request = BrowserRequest::parse(method, &params)?;
    let access = common::access_of(&owner);
    browser.call(owner, access, request).await
}

fn agent() -> Value {
    json!({ "conversation": "c_01HZX3K9Q4M7T2B8C5D6E7F8G9" })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pages_open_read_log_wait_and_resize() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = serve().await;

    // Status before any page: the engine, no page.
    let BrowserAnswer::Status(status) =
        ask(&browser, "browser.status", json!({ "owner": agent() }))
            .await
            .expect("status")
    else {
        panic!("a status")
    };
    assert_eq!(status.api, 1);
    assert!(status.engine.is_some());
    assert_eq!(status.page, None);
    let none = ask(&browser, "browser.read", json!({ "owner": agent() })).await;
    assert!(matches!(none, Err(BrowserFailure::Failed(m)) if m.contains("open")));

    // open: localStorage written before the page's first script, the redirect followed.
    let opened = ask(
        &browser,
        "browser.open",
        json!({ "owner": agent(), "url": format!("{site}/"), "width": 1000, "height": 700,
                "localStorage": { "papote.test": "written first" } }),
    )
    .await
    .expect("opened");
    let BrowserAnswer::Opened(opened) = opened else {
        panic!("an open")
    };
    println!("{opened:?}");
    assert_eq!(opened.url, format!("{site}/page"), "after the redirect");
    assert_eq!(opened.status, Some(200));
    assert_eq!(opened.title, "Papote test page");
    assert_eq!((opened.size.width, opened.size.height), (1000, 700));
    assert!(opened.problems.console_errors >= 1, "{:?}", opened.problems);

    // wait_for: the element added after 400 ms, then the text.
    let BrowserAnswer::Waited(waited) = ask(
        &browser,
        "browser.wait_for",
        json!({ "owner": agent(), "selector": "#late", "timeoutMs": 5000 }),
    )
    .await
    .expect("found") else {
        panic!("a wait")
    };
    println!("waited {} ms", waited.waited_ms);
    ask(
        &browser,
        "browser.wait_for",
        json!({ "owner": agent(), "text": "Arrived late" }),
    )
    .await
    .expect("the text is there");
    let missing = ask(
        &browser,
        "browser.wait_for",
        json!({ "owner": agent(), "text": "never shown", "timeoutMs": 300 }),
    )
    .await;
    assert!(matches!(missing, Err(BrowserFailure::Failed(m)) if m.contains("did not appear")));
    let bad = ask(
        &browser,
        "browser.wait_for",
        json!({ "owner": agent(), "selector": "[[" }),
    )
    .await;
    assert!(matches!(bad, Err(BrowserFailure::Failed(m)) if m.contains("not a valid selector")));

    // read, in its three forms.
    let read = |form: &str, selector: Option<&str>| {
        let mut params = json!({ "owner": agent(), "as": form });
        if let Some(s) = selector {
            params["selector"] = json!(s);
        }
        let browser = &browser;
        async move {
            match ask(browser, "browser.read", params).await.expect("read") {
                BrowserAnswer::Read(read) => read,
                other => panic!("a read, got {other:?}"),
            }
        }
    };
    let text = read("text", None).await;
    assert_eq!(text.form, ReadForm::Text);
    assert!(text.text.contains("Hello from the test"), "{}", text.text);
    assert!(text.text.contains("stored: written first"), "{}", text.text);
    // An agent's page: what it reads is marked untrusted.
    assert_eq!(
        common::unmarked(&read("text", Some("#stored")).await.text),
        "stored: written first"
    );
    let tree = read("accessibility", None).await;
    println!("{}", tree.text);
    assert!(
        tree.text.contains("heading \"Hello from the test\""),
        "{}",
        tree.text
    );
    assert!(
        tree.text.contains("button \"Send the form\""),
        "{}",
        tree.text
    );
    let scroll = read("scroll", None).await;
    println!("{:?}", scroll.containers);
    assert_eq!(
        scroll.containers.first().map(|c| c.selector.as_str()),
        Some("html")
    );
    let list = scroll
        .containers
        .iter()
        .find(|c| c.selector == "#list")
        .expect("the list scrolls");
    assert_eq!((list.client_height, list.scroll_height), (100.0, 200.0));
    assert_eq!(list.overflow_y, "auto");
    assert_eq!(list.overscroll_behavior, "contain");

    // logs: the console error, the exception, the 404 and the refused connection.
    let BrowserAnswer::Logs(logs) = ask(&browser, "browser.logs", json!({ "owner": agent() }))
        .await
        .expect("logs")
    else {
        panic!("logs")
    };
    println!("{logs:#?}");
    let has = |f: &dyn Fn(&LogEntry) -> bool| logs.entries.iter().any(f);
    assert!(has(&|e| matches!(e, LogEntry::Console { level, text, .. }
        if level == "error" && common::unmarked(text) == "boom from the page")));
    assert!(has(
        &|e| matches!(e, LogEntry::Exception { text, .. } if text.contains("thrown later"))
    ));
    assert!(has(
        &|e| matches!(e, LogEntry::FailedRequest { url, status: Some(404), .. }
        if url.ends_with("/missing.json"))
    ));
    assert!(has(
        &|e| matches!(e, LogEntry::FailedRequest { url, status: None, error: Some(_), .. }
        if url.contains("nothing.png"))
    ));

    // resize: the page sees its new size without a reload.
    let resized = ask(
        &browser,
        "browser.resize",
        json!({ "owner": agent(), "width": 375, "height": 667 }),
    )
    .await
    .expect("resized");
    assert!(matches!(resized, BrowserAnswer::Resized(r) if r.size.width == 375));
    ask(
        &browser,
        "browser.wait_for",
        json!({ "owner": agent(), "text": "size 375x667" }),
    )
    .await
    .expect("the page saw its new size");
    assert_eq!(
        common::unmarked(&read("text", Some("#stored")).await.text),
        "stored: written first",
        "no reload"
    );

    // One page per owner: the person's is apart, and the size is the agent's own.
    let person = json!("person");
    let BrowserAnswer::Status(status) = ask(&browser, "browser.status", json!({ "owner": person }))
        .await
        .expect("status")
    else {
        panic!("a status")
    };
    assert_eq!(status.page, None, "the person has no page yet");
    let BrowserAnswer::Status(status) =
        ask(&browser, "browser.status", json!({ "owner": agent() }))
            .await
            .expect("status")
    else {
        panic!("a status")
    };
    let page = status.page.expect("the agent's page");
    assert_eq!(
        (page.url.as_str(), page.size.width),
        (format!("{site}/page").as_str(), 375)
    );

    let owner =
        PageOwner::Conversation(ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8G9").expect("id"));
    browser.close(&owner).await;
    let closed = ask(&browser, "browser.logs", json!({ "owner": agent() })).await;
    assert!(matches!(closed, Err(BrowserFailure::Failed(m)) if m.contains("open")));
    browser.service().stop().await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_address_nothing_answers_is_a_clear_failure() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let failed = ask(
        &browser,
        "browser.open",
        json!({ "owner": "person", "url": dead_address().await }),
    )
    .await;
    println!("{failed:?}");
    assert!(matches!(failed, Err(BrowserFailure::Failed(m))
        if m.contains("could not open") && m.contains("ERR_CONNECTION_REFUSED")));
    browser.service().stop().await.expect("stopped");
}
