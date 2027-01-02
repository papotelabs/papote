//! The Browser tab's calls on a tab that loads an address that never answers, while its page's
//! stream asks it for a new size (the person resized the Browser tab, or Papote's page reloaded):
//! the browser answers that resize only once the navigation commits or fails, 20 s and more
//! later, and the tab's history, the list, an activation and its close never wait that long; and
//! a new address typed in such a tab opens at once. Through the real host and runner, as the
//! Browser tab (`shell.tab:browser`) calls them.

// A failed unwrap here is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod common;

use common::{host, runner, serve, stalled, view};
use papote_browser::{Browser, BrowserService, EngineConfig};
use papote_core::plugin::browser::screencast::{CastSettings, Frame, FrameSink, StreamId};
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserRequest, BrowserSource, PageAccess, PageOwner, Size, TabId,
};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Well under the view's 15 s deadline; the hold this guards against was 5 s to 15 s.
const PROMPT: Duration = Duration::from_secs(5);
/// How often a wait looks again.
const LOOK: Duration = Duration::from_millis(50);

/// The Browser tab's stream: it takes every frame, and asks the page for its box's size.
struct Viewer;

impl FrameSink for Viewer {
    fn frame(&self, _stream: StreamId, _frame: &Frame) -> bool {
        true
    }

    fn live(&self, _stream: StreamId, _live: bool) -> bool {
        true
    }
}

/// A box of `width` × `height`, followed by the page at scale 1, as the Browser tab watches.
fn box_of(width: u32, height: u32) -> CastSettings {
    CastSettings::new(width, height, None)
        .expect("settings")
        .following(1.0)
}

/// The size `tab`'s page has now, by its `status`.
async fn size_of(browser: &Browser, tab: TabId) -> Option<Size> {
    let request = BrowserRequest::parse("browser.status", &json!({})).unwrap();
    match browser
        .call(PageOwner::Tab(tab), PageAccess::Unrestricted, request)
        .await
    {
        Ok(BrowserAnswer::Status(status)) => status.page.map(|p| p.size),
        _ => None,
    }
}

/// Tab `id` in the Browser tab's list, read through the plugin.
async fn listed(host: &papote_plugin_host::Host, id: &str) -> Option<Value> {
    let list = view(host, "shell.tab:browser", "page.tabs", json!({}))
        .await
        .unwrap();
    list["tabs"]
        .as_array()?
        .iter()
        .find(|t| t["id"] == id)
        .cloned()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stream_resizing_a_loading_tab_never_holds_the_browser_tabs_calls() {
    assert!(
        runner().exists(),
        "build the runner first: {}",
        runner().display()
    );
    let lab = tempfile::tempdir().unwrap();
    let browser = Arc::new(Browser::new(BrowserService::new(EngineConfig::new(
        &lab.path().join("app"),
    ))));
    let host = host(lab.path(), browser.clone());
    let site = serve().await;
    // Takes the connection and never answers: the load goes on until it is given up.
    let slow = format!("{}/x", stalled().await);
    let call = |handler: &'static str, args: Value| view(&host, "shell.tab:browser", handler, args);

    // The person's first tab on a page that loads, and a second one on the same page by
    // `localhost`: another site than 127.0.0.1's, so the slow open below goes to another site,
    // which is what holds the resize.
    call("page.tab_new", json!({ "url": format!("{site}/") }))
        .await
        .unwrap();
    let other_site = site.replace("127.0.0.1", "localhost");
    let second = call("page.tab_new", json!({ "url": format!("{other_site}/") }))
        .await
        .unwrap();
    assert_eq!(second["id"], "t2", "{second}");
    assert!(
        second["url"]
            .as_str()
            .is_some_and(|u| u.starts_with("http://localhost:")),
        "{second}"
    );
    let t2 = TabId(2);

    // The Browser tab watches it in an 800 × 600 box, and the page takes that size.
    let casts = browser.screencasts();
    let _first = casts
        .watch(PageOwner::Tab(t2), box_of(800, 600), Arc::new(Viewer))
        .expect("a stream");
    let first = Size {
        width: 800,
        height: 600,
    };
    let deadline = Instant::now() + PROMPT;
    while size_of(&browser, t2).await != Some(first) {
        assert!(Instant::now() < deadline, "the stream never sized t2");
        tokio::time::sleep(LOOK).await;
    }

    // The person opens an address that never answers: the open answers while the tab loads.
    let (opened, took) = timed(call("page.open", json!({ "url": &slow, "tab": "t2" }))).await;
    assert!(took < PROMPT, "the open took {took:?}: {opened:?}");
    opened.unwrap();
    let deadline = Instant::now() + PROMPT;
    loop {
        let tab = listed(&host, "t2").await.expect("t2 listed");
        // A load that failed at once would make this test check nothing: say so.
        assert!(tab["loadError"].is_null(), "{slow} failed at once: {tab}");
        if tab["loading"] == true {
            break;
        }
        assert!(Instant::now() < deadline, "t2 never said it loads: {tab}");
        tokio::time::sleep(LOOK).await;
    }

    // Once the load is under way, the Browser tab's box changes: the stream asks for 820 × 580.
    let _second = casts
        .watch(PageOwner::Tab(t2), box_of(820, 580), Arc::new(Viewer))
        .expect("a stream");
    // The resize runs in a task of its own: the calls below mean nothing until it holds the
    // tab's slot, which the browser says (it holds it while the load is pending).
    let deadline = Instant::now() + PROMPT;
    while browser.resizing() == 0 {
        assert!(Instant::now() < deadline, "the resize never took t2's slot");
        tokio::time::sleep(LOOK).await;
    }

    let calls = [
        ("page.history", json!({ "tab": "t2" })),
        ("page.tabs", json!({})),
        ("page.tab_activate", json!({ "tab": "t1" })),
        ("page.tab_close", json!({ "tab": "t2" })),
    ];
    for (handler, args) in calls {
        let (answer, took) = timed(call(handler, args)).await;
        assert!(
            took < PROMPT,
            "{handler} waited {took:?} on the loading tab: {answer:?}"
        );
        let answer = answer.unwrap_or_else(|e| panic!("{handler}: {e:?}"));
        if handler == "page.tab_close" {
            let tabs = answer["tabs"].as_array().expect("a list");
            assert!(tabs.iter().all(|t| t["id"] != "t2"), "{answer}");
        }
    }
    browser.service().stop().await.unwrap();
}

/// Waits until tab `id` of the Browser tab's list is at an address starting with `prefix` and no
/// longer loads: answers how long that took from `since`.
async fn landed(
    host: &papote_plugin_host::Host,
    id: &str,
    prefix: &str,
    since: Instant,
) -> Duration {
    let deadline = Instant::now() + PROMPT;
    loop {
        let tab = listed(host, id).await.expect("the tab listed");
        let at = tab["url"].as_str().unwrap_or_default();
        if at.starts_with(prefix) && tab["loading"] == false {
            return since.elapsed();
        }
        assert!(
            Instant::now() < deadline,
            "{id} never reached {prefix}: {tab}"
        );
        tokio::time::sleep(LOOK).await;
    }
}

/// The person types another address while the tab still loads one that never answers (QA:
/// `http://10.255.255.1/q`, then `https://example.com` + Enter in the same tab, measured 10 s at
/// 2d96c88, where the first open held the plugin for its whole 10 s timeout): the new address
/// opens at once, the old load dropped; typed while the first open itself still runs too, when
/// it waits only for that open's bounded answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_address_typed_in_a_loading_tab_opens_at_once() {
    assert!(
        runner().exists(),
        "build the runner first: {}",
        runner().display()
    );
    let lab = tempfile::tempdir().unwrap();
    let browser = Arc::new(Browser::new(BrowserService::new(EngineConfig::new(
        &lab.path().join("app"),
    ))));
    let host = host(lab.path(), browser.clone());
    let site = serve().await;
    let slow = format!("{}/q", stalled().await);
    // Another site than the stalled 127.0.0.1's, as example.com is another than 10.255.255.1.
    let other = site.replace("127.0.0.1", "localhost");
    let call = |handler: &'static str, args: Value| view(&host, "shell.tab:browser", handler, args);
    call("page.tab_new", json!({ "url": format!("{site}/") }))
        .await
        .unwrap();
    // The person watches the tab, as the Browser tab does.
    let _watching = browser
        .screencasts()
        .watch(PageOwner::Tab(TabId(1)), box_of(800, 600), Arc::new(Viewer))
        .expect("a stream");

    // The slow address, then, once the tab says it loads it, another one.
    let (opened, took) = timed(call("page.open", json!({ "url": &slow, "tab": "t1" }))).await;
    assert!(took < PROMPT, "the slow open took {took:?}: {opened:?}");
    let deadline = Instant::now() + PROMPT;
    while listed(&host, "t1").await.expect("t1 listed")["loading"] != true {
        assert!(Instant::now() < deadline, "t1 never said it loads {slow}");
        tokio::time::sleep(LOOK).await;
    }
    let since = Instant::now();
    let (again, took) = timed(call(
        "page.open",
        json!({ "url": format!("{other}/"), "tab": "t1" }),
    ))
    .await;
    assert!(took < PROMPT, "the second open waited {took:?}: {again:?}");
    again.unwrap();
    let took = landed(&host, "t1", &other, since).await;
    assert!(took < PROMPT, "the new address took {took:?} to open");

    // Both typed at once: the second waits only for the first's bounded answer.
    let since = Instant::now();
    let first = call("page.open", json!({ "url": &slow, "tab": "t1" }));
    let second = call(
        "page.open",
        json!({ "url": format!("{site}/"), "tab": "t1" }),
    );
    let (first, second) = tokio::join!(first, second);
    assert!(first.is_ok(), "{first:?}");
    second.unwrap();
    let took = landed(&host, "t1", &site, since).await;
    assert!(
        took < PROMPT,
        "the second address, typed during the first open, took {took:?}"
    );
    browser.service().stop().await.unwrap();
}

/// `call`'s answer and how long it took.
async fn timed<T>(call: impl Future<Output = T>) -> (T, Duration) {
    let started = Instant::now();
    let answer = call.await;
    (answer, started.elapsed())
}
