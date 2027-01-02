//! A person's tab shared with an agent for one site, on a real engine: when the tab is on
//! another site as the agent's call runs (it moved after the host's check, or the call itself
//! took it there), the agent gets nothing of that site: no text, title nor address. 127.0.0.1
//! and 127.0.0.2 are two sites, as the share's own check reads them.

use crate::common;

use common::{Route, browser};
use papote_browser::Browser;
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, PageAccess, PageOwner, TabId,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The site the tab is shared for in these tests.
const SHARED: &str = "127.0.0.2";

/// What no answer to the agent may hold: the other site's words.
const PRIVATE_WORDS: &str = "private-words";

fn tab() -> PageOwner {
    PageOwner::Tab(TabId(1))
}

async fn person(browser: &Browser, method: &str, params: Value) -> BrowserAnswer {
    let request = BrowserRequest::parse(method, &params).expect("a request");
    let owner = match request {
        BrowserRequest::Open(_) => PageOwner::Person,
        _ => tab(),
    };
    browser
        .call(owner, PageAccess::Unrestricted, request)
        .await
        .expect("the person's call")
}

/// The agent's call on the tab shared for [`SHARED`].
async fn agent(
    browser: &Browser,
    method: &str,
    params: Value,
) -> Result<BrowserAnswer, BrowserFailure> {
    let request = BrowserRequest::parse(method, &params).expect("a request");
    browser
        .call(tab(), PageAccess::lent(SHARED, false), request)
        .await
}

/// `answer` is a refusal that names nothing of the private page at `private`.
fn refused_blind(what: &str, answer: &Result<BrowserAnswer, BrowserFailure>, private: &str) {
    let Err(failure) = answer else {
        panic!("{what}: the other site's answer reached the agent: {answer:?}")
    };
    let text = failure.to_string();
    for leak in [PRIVATE_WORDS, "Private", private] {
        assert!(!text.contains(leak), "{what}: {text:?} names {leak:?}");
    }
    assert!(
        text.contains(SHARED),
        "{what}: {text:?} names the shared site"
    );
}

/// A private page on 127.0.0.1: its title, its text, and the address it is served at.
async fn private_site() -> String {
    let page = format!("<title>Private</title><p>{PRIVATE_WORDS}</p>");
    let site = common::serve(HashMap::from([("/private", Route::html(page))])).await;
    format!("{site}/private")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tab_on_another_site_than_the_shared_one_answers_nothing_of_it() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let private = private_site().await;
    // The host checked the tab on the shared site; it is on the private one when the call runs.
    person(&browser, "browser.open", json!({ "url": private })).await;
    common::title_becomes(&browser, "t1", "Private").await;
    for (method, params) in [
        ("browser.read", json!({})),
        ("browser.status", json!({})),
        ("browser.history", json!({})),
        (
            "browser.wait_for",
            json!({ "text": PRIVATE_WORDS, "timeoutMs": 2000 }),
        ),
        ("browser.press", json!({ "key": "Tab" })),
    ] {
        let answer = agent(&browser, method, params).await;
        refused_blind(method, &answer, &private);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_click_that_takes_the_tab_to_another_site_answers_nothing_of_it() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let private = private_site().await;
    let shared = format!("<title>Shared</title><a id=go href=\"{private}\">Go</a>");
    let site = common::serve_on(SHARED, HashMap::from([("/shared", Route::html(shared))])).await;
    person(
        &browser,
        "browser.open",
        json!({ "url": format!("{site}/shared") }),
    )
    .await;
    common::title_becomes(&browser, "t1", "Shared").await;
    let clicked = agent(&browser, "browser.click", json!({ "selector": "#go" })).await;
    refused_blind("click", &clicked, &private);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_open_on_a_shared_tab_keeps_the_persons_size_and_storage() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = common::serve_on(
        SHARED,
        HashMap::from([("/shared", Route::html("<title>Shared</title>"))]),
    )
    .await;
    let url = format!("{site}/shared");
    person(&browser, "browser.open", json!({ "url": url })).await;
    common::title_becomes(&browser, "t1", "Shared").await;
    for extra in [
        json!({ "width": 400 }),
        json!({ "height": 300 }),
        json!({ "localStorage": { "k": "v" } }),
    ] {
        let mut params = json!({ "url": url });
        params
            .as_object_mut()
            .expect("an object")
            .extend(extra.as_object().expect("an object").clone());
        let opened = agent(&browser, "browser.open", params).await;
        assert!(
            matches!(&opened, Err(f) if f.to_string().contains("the person's tab")),
            "{extra}: {opened:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wait_ends_when_the_tab_leaves_the_shared_site() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let private = private_site().await;
    // The shared page moves itself to the private one a moment after it loads.
    let shared = format!(
        "<title>Shared</title><script>setTimeout(() => location = {:?}, 1500)</script>",
        private
    );
    let site = common::serve_on(SHARED, HashMap::from([("/shared", Route::html(shared))])).await;
    person(
        &browser,
        "browser.open",
        json!({ "url": format!("{site}/shared") }),
    )
    .await;
    let started = Instant::now();
    let waited = agent(
        &browser,
        "browser.wait_for",
        json!({ "text": PRIVATE_WORDS, "timeoutMs": 30000 }),
    )
    .await;
    refused_blind("wait_for", &waited, &private);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "the wait ended with the site, not at its timeout: {:?}",
        started.elapsed()
    );
}
