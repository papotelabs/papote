//! The person's tabs on a real engine while an address never answers: the person's `open`,
//! `tab_new` and `tab_duplicate` answer once the navigation started, and the tab, its list and
//! its close are not held by the load meanwhile; an agent's `open` still waits for its load.

use crate::common;

use common::{Route, browser};
use papote_browser::Browser;
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::screencast::{CastSettings, Frame, FrameSink, StreamId};
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, PageOwner, Size, TabId, TabList,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Well under the person's `open` timeout (10 s in the Browser tab) and the view's 15 s.
const PROMPT: Duration = Duration::from_secs(5);

async fn ask(
    browser: &Browser,
    owner: PageOwner,
    method: &str,
    params: Value,
) -> Result<BrowserAnswer, BrowserFailure> {
    let request = BrowserRequest::parse(method, &params)?;
    let access = common::access_of(&owner);
    browser.call(owner, access, request).await
}

/// `call`'s answer and how long it took.
async fn timed<T>(call: impl Future<Output = T>) -> (T, Duration) {
    let started = Instant::now();
    let answer = call.await;
    (answer, started.elapsed())
}

async fn tabs(browser: &Browser) -> TabList {
    match ask(browser, PageOwner::Person, "browser.tabs", json!({})).await {
        Ok(BrowserAnswer::Tabs(list)) => list,
        other => panic!("a list, not {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_persons_open_answers_once_a_slow_navigation_started() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = common::serve(HashMap::from([("/one", Route::html("<title>One</title>"))])).await;
    let stalled = common::stalled_address().await;
    let person =
        |method: &'static str, params: Value| ask(&browser, PageOwner::Person, method, params);
    person("browser.open", json!({ "url": format!("{site}/one") }))
        .await
        .expect("opened");
    let loaded = common::wait_for_tabs(&browser, "/one loaded", |l| {
        l.tabs.first().is_some_and(|t| !t.loading)
    })
    .await;
    assert_eq!(loaded.tabs[0].loading_url, None, "nothing loads");

    // As the Browser tab opens: a 10 s timeout. Answered once the navigation started.
    let slow = format!("{stalled}/slow");
    let open = json!({ "url": slow, "timeoutMs": 10_000 });
    let (opened, took) = timed(person("browser.open", open)).await;
    assert!(took < PROMPT, "the open held the tab {took:?}: {opened:?}");
    assert!(matches!(opened, Ok(BrowserAnswer::Opened(_))), "{opened:?}");
    let first = tabs(&browser).await.tabs.remove(0);
    assert!(first.loading, "the tab says it still loads: {first:?}");
    // What it loads, though its address is still the page it shows (a view reloaded now
    // shows it in its bar).
    assert_eq!(
        first.loading_url.as_deref(),
        Some(slow.as_str()),
        "{first:?}"
    );
    assert_eq!(first.url, format!("{site}/one"));

    // A new tab and a duplicate on that address answer as promptly, under the view's deadline.
    let new = json!({ "url": format!("{stalled}/new") });
    let (made, took) = timed(person("browser.tab_new", new)).await;
    assert!(took < PROMPT, "tab_new took {took:?}: {made:?}");
    let Ok(BrowserAnswer::Tab(made)) = made else {
        panic!("a tab, not {made:?}")
    };
    let (copy, took) = timed(person("browser.tab_duplicate", json!({ "tab": made.id }))).await;
    assert!(took < PROMPT, "tab_duplicate took {took:?}: {copy:?}");
    assert!(matches!(copy, Ok(BrowserAnswer::Tab(_))), "{copy:?}");

    // The loading tab closes at once: no load holds its page.
    let (closed, took) = timed(person("browser.tab_close", json!({ "tab": "t1" }))).await;
    assert!(took < PROMPT, "the close took {took:?}");
    let Ok(BrowserAnswer::Tabs(left)) = closed else {
        panic!("a list, not {closed:?}")
    };
    assert!(left.tabs.iter().all(|t| t.id != "t1"), "{:?}", left.tabs);

    // An agent's open still waits for its load, and fails when it does not come.
    let agent = PageOwner::Conversation(
        ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8G9").expect("a conversation id"),
    );
    let open = json!({ "url": format!("{stalled}/agent"), "timeoutMs": 2_000 });
    let (waited, took) = timed(ask(&browser, agent, "browser.open", open)).await;
    assert!(waited.is_err(), "{waited:?}");
    assert!(
        took >= Duration::from_millis(1_900),
        "the agent's open waited {took:?}"
    );
}

/// The Browser tab's stream, which asks the tab it shows to take its box's size.
struct Viewer;

impl FrameSink for Viewer {
    fn frame(&self, _stream: StreamId, _frame: &Frame) -> bool {
        true
    }

    fn live(&self, _stream: StreamId, _live: bool) -> bool {
        true
    }
}

/// The size tab `t2`'s page has now, by its `status`.
async fn size_of_t2(browser: &Browser) -> Option<Size> {
    match ask(
        browser,
        PageOwner::Tab(TabId(2)),
        "browser.status",
        json!({}),
    )
    .await
    {
        Ok(BrowserAnswer::Status(status)) => status.page.map(|p| p.size),
        _ => None,
    }
}

/// The stream asks a tab that loads another site for a new size (its box changed, or Papote's
/// page reloaded): the browser answers that only once the navigation commits or fails, 20 s and
/// more later. The tab's history, status, list, activation and close never wait that long.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stream_resizing_a_loading_tab_never_holds_its_calls() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = common::serve(HashMap::from([("/one", Route::html("<title>One</title>"))])).await;
    let stalled = common::stalled_address().await;
    let t2 = PageOwner::Tab(TabId(2));
    ask(
        &browser,
        PageOwner::Person,
        "browser.open",
        json!({ "url": format!("{site}/one") }),
    )
    .await
    .expect("opened");
    ask(&browser, PageOwner::Person, "browser.tab_new", json!({}))
        .await
        .expect("a new tab");
    let casts = browser.screencasts();
    let box_of = |width, height| {
        CastSettings::new(width, height, None)
            .expect("settings")
            .following(1.0)
    };
    let _first = casts
        .watch(t2.clone(), box_of(800, 600), Arc::new(Viewer))
        .expect("a stream");
    let first = Size {
        width: 800,
        height: 600,
    };
    let deadline = Instant::now() + PROMPT;
    while size_of_t2(&browser).await != Some(first) {
        assert!(Instant::now() < deadline, "the stream never sized t2");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let open = json!({ "url": format!("{stalled}/slow"), "timeoutMs": 10_000 });
    let opened = ask(&browser, t2.clone(), "browser.open", open).await;
    assert!(matches!(opened, Ok(BrowserAnswer::Opened(_))), "{opened:?}");
    let loading = tabs(&browser).await.tabs.into_iter().find(|t| t.id == "t2");
    assert!(loading.is_some_and(|t| t.loading), "t2 still loads");
    let _second = casts
        .watch(t2.clone(), box_of(820, 580), Arc::new(Viewer))
        .expect("a stream");

    let calls = [
        (t2.clone(), "browser.history", json!({})),
        (t2.clone(), "browser.status", json!({})),
        (PageOwner::Person, "browser.tabs", json!({})),
        (
            PageOwner::Person,
            "browser.tab_activate",
            json!({ "tab": "t1" }),
        ),
        (
            PageOwner::Person,
            "browser.tab_close",
            json!({ "tab": "t2" }),
        ),
    ];
    let mut sized = None;
    for (owner, method, params) in calls {
        let (answer, took) = timed(ask(&browser, owner, method, params)).await;
        assert!(
            took < PROMPT,
            "{method} waited {took:?} on the loading tab: {answer:?}"
        );
        match answer {
            Ok(BrowserAnswer::Status(status)) => sized = status.page.map(|p| p.size),
            Ok(BrowserAnswer::Tabs(list)) if method == "browser.tab_close" => {
                assert!(list.tabs.iter().all(|t| t.id != "t2"), "{:?}", list.tabs);
            }
            answer => assert!(answer.is_ok(), "{method}: {answer:?}"),
        }
    }
    // The new size is taken as set: the browser applies it once the navigation ends.
    let second = Size {
        width: 820,
        height: 580,
    };
    assert_eq!(sized, Some(second));
}
