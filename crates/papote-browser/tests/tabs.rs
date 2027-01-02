//! The person's tabs on a real engine: open, list, activate, duplicate, close, and the page of
//! an ended conversation kept as a tab. On Windows a browser must be found; elsewhere a machine
//! with none skips, saying so.

use crate::common;

use common::{Route, browser, load_error_becomes, title_becomes, wait_for_tabs};
use papote_browser::Browser;
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::browser::screencast::relay::RelayInput;
use papote_core::plugin::browser::screencast::{CastSettings, Frame, FrameSink, StreamId};
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, LogEntry, PageAccess, PageOwner,
    TabId, TabInfo, TabList,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

async fn site() -> String {
    common::serve(HashMap::from([
        ("/one", Route::html("<title>One</title><h1>First</h1>")),
        ("/two", Route::html("<title>Two</title><h1>Second</h1>")),
    ]))
    .await
}

fn agent() -> PageOwner {
    PageOwner::Conversation(
        ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8G9").expect("a conversation id"),
    )
}

/// The workspace of the conversation whose page is kept as a tab.
fn home() -> WorkspaceSlug {
    WorkspaceSlug::parse("home").expect("a slug")
}

/// A call for workspace `ws`'s tabs (`None`: no workspace's, as [`common`]'s helpers ask).
async fn ask_in(
    browser: &Browser,
    ws: Option<&WorkspaceSlug>,
    owner: PageOwner,
    method: &str,
    params: Value,
) -> Result<BrowserAnswer, BrowserFailure> {
    let request = BrowserRequest::parse(method, &params)?;
    let access = common::access_of(&owner);
    browser.call_for(None, ws, owner, access, request).await
}

async fn ask(
    browser: &Browser,
    owner: PageOwner,
    method: &str,
    params: Value,
) -> Result<BrowserAnswer, BrowserFailure> {
    ask_in(browser, None, owner, method, params).await
}

async fn tabs(browser: &Browser) -> TabList {
    tabs_of(browser, None).await
}

async fn tabs_of(browser: &Browser, ws: Option<&WorkspaceSlug>) -> TabList {
    match ask_in(browser, ws, PageOwner::Person, "browser.tabs", json!({}))
        .await
        .expect("the list")
    {
        BrowserAnswer::Tabs(list) => list,
        other => panic!("a list, not {other:?}"),
    }
}

async fn tab_answer(browser: &Browser, method: &str, params: Value) -> TabInfo {
    match ask(browser, PageOwner::Person, method, params)
        .await
        .expect("a tab")
    {
        BrowserAnswer::Tab(info) => info,
        other => panic!("a tab, not {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tabs_open_activate_duplicate_and_close() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = site().await;

    assert_eq!(
        tabs(&browser).await.tabs,
        vec![],
        "no tab before the first open"
    );
    // The first `open` of the person's page makes the first tab: callers that know nothing of
    // tabs act on the active one.
    ask(
        &browser,
        PageOwner::Person,
        "browser.open",
        json!({ "url": format!("{site}/one") }),
    )
    .await
    .expect("opened");
    // The person's `open` answers while the page may still load: the list shows the title
    // once it has.
    let list = title_becomes(&browser, "t1", "One").await;
    assert_eq!(list.active.as_deref(), Some("t1"));
    assert_eq!(list.tabs.len(), 1);
    assert_eq!(list.tabs[0].title, "One");
    assert_eq!(list.tabs[0].page, PageOwner::Tab(TabId(1)));
    assert_eq!(list.tabs[0].owner, PageOwner::Person);

    // A new tab becomes the active one; the first keeps its page.
    let second = tab_answer(
        &browser,
        "browser.tab_new",
        json!({ "url": format!("{site}/two") }),
    )
    .await;
    assert_eq!((second.id.as_str(), second.active), ("t2", true));
    title_becomes(&browser, "t2", "Two").await;
    let read = |owner: PageOwner| ask(&browser, owner, "browser.read", json!({}));
    let BrowserAnswer::Read(on_first) = read(PageOwner::Tab(TabId(1))).await.expect("read") else {
        panic!("a read")
    };
    assert!(on_first.text.contains("First"), "{}", on_first.text);
    // `Person` is now the second tab.
    let BrowserAnswer::Read(on_active) = read(PageOwner::Person).await.expect("read") else {
        panic!("a read")
    };
    assert!(on_active.text.contains("Second"), "{}", on_active.text);

    // Activate, then duplicate: the copy opens right after the source, at its address.
    let activated = ask(
        &browser,
        PageOwner::Person,
        "browser.tab_activate",
        json!({ "tab": "t1" }),
    )
    .await
    .expect("activated");
    assert!(matches!(activated, BrowserAnswer::Tabs(l) if l.active.as_deref() == Some("t1")));
    let copy = tab_answer(&browser, "browser.tab_duplicate", json!({ "tab": "t1" })).await;
    assert_eq!(copy.id, "t3");
    title_becomes(&browser, "t3", "One").await;
    let order: Vec<String> = tabs(&browser)
        .await
        .tabs
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(order, ["t1", "t3", "t2"]);

    // Closing the active tab activates its neighbour; a closed one is gone for good.
    let BrowserAnswer::Tabs(after) = ask(
        &browser,
        PageOwner::Person,
        "browser.tab_close",
        json!({ "tab": "t3" }),
    )
    .await
    .expect("closed") else {
        panic!("a list")
    };
    assert_eq!(
        after.tabs.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        ["t1", "t2"]
    );
    assert_eq!(after.active.as_deref(), Some("t2"));
    let gone = read(PageOwner::Tab(TabId(3))).await;
    assert!(matches!(gone, Err(BrowserFailure::Failed(m)) if m.contains("open")));
    let refused = ask(
        &browser,
        PageOwner::Person,
        "browser.tab_activate",
        json!({ "tab": "t3" }),
    )
    .await;
    assert!(matches!(refused, Err(BrowserFailure::Failed(m)) if m.contains("no tab")));
    let bad = ask(
        &browser,
        PageOwner::Person,
        "browser.tab_new",
        json!({ "url": "file:///etc/passwd" }),
    )
    .await;
    assert!(matches!(bad, Err(BrowserFailure::Invalid(_))));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tab_says_when_it_shows_the_engines_error_page() {
    const REFUSED: Option<&str> = Some("net::ERR_CONNECTION_REFUSED");
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let dead = common::dead_address().await;
    let broken = format!(
        "<title>Broken</title><img src=\"{dead}/x.png\"><iframe src=\"{dead}/in\"></iframe>"
    );
    let site = common::serve(HashMap::from([
        ("/one", Route::html("<title>One</title>")),
        ("/broken", Route::html(broken)),
    ]))
    .await;
    let person =
        |method: &'static str, params: Value| ask(&browser, PageOwner::Person, method, params);
    let open = |url: String| person("browser.open", json!({ "url": url }));
    open(format!("{site}/one")).await.expect("opened");
    load_error_becomes(&browser, None).await;

    // Nothing answers: the open fails (at once, or past the person's settle time, which a
    // refusal on Windows' loopback can take), and the tab says which error page it shows.
    let _ = open(dead.clone()).await;
    load_error_becomes(&browser, REFUSED).await;
    // Back to the document that loaded clears it; Forward to the dead address sets it again.
    let back = json!({ "action": "back" });
    person("browser.navigate", back).await.expect("back");
    load_error_becomes(&browser, None).await;
    let forward = json!({ "action": "forward" });
    person("browser.navigate", forward).await.expect("forward");
    load_error_becomes(&browser, REFUSED).await;

    // A document that loads clears it, whatever its image and its frame fail to load.
    open(format!("{site}/broken")).await.expect("opened");
    let list = wait_for_tabs(&browser, "the broken page loaded", |l| {
        l.tabs
            .first()
            .is_some_and(|t| t.title == "Broken" && !t.loading)
    })
    .await;
    assert_eq!(list.tabs[0].load_error, None);
}

/// An agent's local page moving its main frame by itself (a link, `location.href`) to a host
/// the origin rules refuse: the guard fails the document request (`BlockedByClient`), the
/// engine commits its error page, and the tab the person watches says so with that code.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agents_page_sent_to_a_refused_host_shows_the_blocked_error_page() {
    const BLOCKED: Option<&str> = Some("net::ERR_BLOCKED_BY_CLIENT");
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    // `127.0.0.2` is refused by the rules' text (no `allowedHosts`), on a port where nothing
    // listens: were it ever sent, it would fail on the machine, never leave it.
    let port = common::dead_address().await;
    let port = port.rsplit(':').next().expect("a port").to_owned();
    let away = format!("http://127.0.0.2:{port}/away");
    let page = format!(
        "<title>Local</title><a id=link href=\"{away}\">Away</a>\
         <button id=script onclick=\"location.href='{away}?script'\">Go</button>"
    );
    let site = common::serve(HashMap::from([("/page", Route::html(page))])).await;
    let agent_does = |method: &'static str, params: Value| ask(&browser, agent(), method, params);
    let open = || agent_does("browser.open", json!({ "url": format!("{site}/page") }));

    for (button, url) in [
        ("#link", away.clone()),
        ("#script", format!("{away}?script")),
    ] {
        open().await.expect("the local page opens");
        load_error_becomes(&browser, None).await;
        let clicked = agent_does("browser.click", json!({ "selector": button })).await;
        println!("{button}: {clicked:?}");
        load_error_becomes(&browser, BLOCKED).await;
        // The guard is what failed it: the page's log has it blocked by the rules.
        let Ok(BrowserAnswer::Logs(logs)) = agent_does("browser.logs", json!({})).await else {
            panic!("the logs")
        };
        let blocked = logs
            .entries
            .iter()
            .any(|e| matches!(e, LogEntry::BlockedRequest { url: u, .. } if *u == url));
        assert!(blocked, "{button}: {:#?}", logs.entries);
    }
}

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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_person_wins_when_both_act_on_one_field() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = common::serve(HashMap::from([(
        "/form",
        Route::html(
            "<title>Form</title><input id=name aria-label=Name><input id=other aria-label=Other>",
        ),
    )]))
    .await;
    let tab = PageOwner::Tab(TabId(1));
    ask(
        &browser,
        PageOwner::Person,
        "browser.open",
        json!({ "url": format!("{site}/form") }),
    )
    .await
    .expect("opened");
    title_becomes(&browser, "t1", "Form").await;
    // The agent acts on the person's tab (lent to it), and focuses the name field.
    let lent = |request: &str, params: Value| {
        let request = BrowserRequest::parse(request, &params).expect("a request");
        browser.call(tab.clone(), PageAccess::lent("127.0.0.1", false), request)
    };
    lent(
        "browser.type",
        json!({ "selector": "#name", "text": "agent" }),
    )
    .await
    .expect("the agent types while nobody else does");

    // The person types through the stream: from now on that field is theirs.
    let casts = browser.screencasts();
    let settings = CastSettings::new(320, 240, None).expect("settings");
    let watching = casts
        .watch(tab.clone(), settings, Arc::new(Viewer))
        .expect("a stream");
    casts
        .input(watching.stream, RelayInput::Text("person".into()))
        .expect("the person's text");
    let paused = lent(
        "browser.type",
        json!({ "selector": "#name", "text": "again" }),
    )
    .await;
    let why = match paused {
        Err(BrowserFailure::Failed(why)) => why,
        other => panic!("the agent should have given way: {other:?}"),
    };
    assert!(
        why.contains("the person wins") && why.contains("try again"),
        "{why}"
    );
    let key = lent("browser.press", json!({ "key": "a" })).await;
    assert!(
        matches!(&key, Err(BrowserFailure::Failed(m)) if m.contains("typing")),
        "{key:?}"
    );
    // Another field is refused too while the person types: the focus moved there would take
    // the person's next keys.
    for (method, params) in [
        (
            "browser.type",
            json!({ "selector": "#other", "text": "free" }),
        ),
        ("browser.click", json!({ "selector": "#other" })),
        ("browser.press", json!({ "selector": "#other", "key": "a" })),
    ] {
        let other = lent(method, params).await;
        assert!(
            matches!(&other, Err(BrowserFailure::Failed(m)) if m.contains("person wins")),
            "{method}: {other:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agents_page_is_a_tab_and_stays_one_when_its_conversation_ends() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = site().await;
    ask(
        &browser,
        agent(),
        "browser.open",
        json!({ "url": format!("{site}/one") }),
    )
    .await
    .expect("the agent's page");
    // The person's tab is in the conversation's workspace.
    let home = home();
    ask_in(
        &browser,
        Some(&home),
        PageOwner::Person,
        "browser.open",
        json!({ "url": format!("{site}/two") }),
    )
    .await
    .expect("the person's page");

    // Always listed, after the person's tabs, owned by its conversation.
    let list = tabs_of(&browser, Some(&home)).await;
    let ids: Vec<&str> = list.tabs.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["t1", "c_01HZX3K9Q4M7T2B8C5D6E7F8G9"]);
    assert_eq!(list.tabs[1].owner, agent());
    assert_eq!(list.tabs[1].title, "One");

    // The conversation ends: the page stays as a tab of its workspace behind the active one,
    // and the person can browse anywhere in it, which the agent's page could not.
    let kept = browser.adopt(&agent(), Some(&home)).await.expect("a tab");
    let elsewhere = tabs(&browser).await;
    assert_eq!(elsewhere.tabs, vec![], "never another workspace's tab");
    let list = tabs_of(&browser, Some(&home)).await;
    assert_eq!(list.tabs.len(), 2, "no agent page is left: {:?}", list.tabs);
    assert_eq!(
        list.active.as_deref(),
        Some("t1"),
        "the active tab is not taken"
    );
    let adopted = list
        .tabs
        .iter()
        .find(|t| t.page == PageOwner::Tab(kept))
        .expect("the tab");
    assert_eq!(
        (adopted.owner.clone(), adopted.title.as_str()),
        (PageOwner::Person, "One")
    );
    let opened = ask_in(
        &browser,
        Some(&home),
        PageOwner::Tab(kept),
        "browser.open",
        json!({ "url": "http://10.255.255.1:9/" , "timeoutMs": 500 }),
    )
    .await;
    // Refused or timed out by the network, but never refused by the origin rules.
    let why = format!("{opened:?}");
    assert!(!why.contains("origin rules"), "{why}");
    let read = ask_in(
        &browser,
        Some(&home),
        PageOwner::Tab(kept),
        "browser.read",
        json!({}),
    );
    let BrowserAnswer::Read(read) = read.await.expect("read") else {
        panic!("a read")
    };
    assert!(
        !read.text.contains("untrusted"),
        "a person's tab is not marked: {}",
        read.text
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_page_of_a_conversation_of_no_workspace_closes_when_it_ends() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = site().await;
    let url = json!({ "url": format!("{site}/one") });
    ask(&browser, agent(), "browser.open", url)
        .await
        .expect("the agent's page");
    assert_eq!(
        browser.adopt(&agent(), None).await,
        None,
        "no Browser tab would show it"
    );
    let list = tabs(&browser).await;
    assert_eq!(list.tabs, vec![], "closed, not kept unseen");
}
