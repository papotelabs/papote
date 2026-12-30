//! A person's tab shared with an agent for one site, on a real engine: what the tab logged on
//! the sites it showed before is never in the agent's answers. 127.0.0.1 and 127.0.0.2 are two
//! sites, as the share's own check reads them.

use crate::common;

use common::{Route, browser};
use papote_browser::Browser;
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserRequest, BrowserSource, LogEntry, Logs, PageAccess, PageOwner, TabId,
};
use serde_json::{Value, json};
use std::collections::HashMap;

/// The text of a log entry: a console line, an exception, or a request's address.
fn text_of(entry: &LogEntry) -> String {
    match entry {
        LogEntry::Console { text, .. } | LogEntry::Exception { text, .. } => text.clone(),
        LogEntry::FailedRequest { url, .. } | LogEntry::BlockedRequest { url, .. } => url.clone(),
    }
}

async fn logs_with(browser: &Browser, access: PageAccess) -> Logs {
    let tab = PageOwner::Tab(TabId(1));
    let request = BrowserRequest::parse("browser.logs", &json!({})).expect("a request");
    match browser.call(tab, access, request).await {
        Ok(BrowserAnswer::Logs(logs)) => logs,
        other => panic!("the logs, not {other:?}"),
    }
}

/// Waits until the person's own log of the tab holds `text`: events reach the log after the
/// call that caused them answers.
async fn logged(browser: &Browser, text: &str) -> Logs {
    for _ in 0..150 {
        let logs = logs_with(browser, PageAccess::Unrestricted).await;
        if logs.entries.iter().any(|e| text_of(e).contains(text)) {
            return logs;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("{text:?} was never logged")
}

async fn person(browser: &Browser, method: &str, params: Value) -> BrowserAnswer {
    let request = BrowserRequest::parse(method, &params).expect("a request");
    let owner = PageOwner::Tab(TabId(1));
    let first = matches!(request, BrowserRequest::Open(_));
    let owner = if first { PageOwner::Person } else { owner };
    browser
        .call(owner, PageAccess::Unrestricted, request)
        .await
        .expect("the person's call")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_shared_tab_gives_the_agent_only_the_log_of_the_site_shared() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let dead = common::dead_address().await;
    let shared = common::serve_on(
        "127.0.0.2",
        HashMap::from([(
            "/shared",
            Route::html(
                "<title>Shared</title><script>console.log('shared-line');\
                 console.error('shared-error')</script>",
            ),
        )]),
    )
    .await;
    let private = format!(
        "<title>Private</title><script>console.error('private-secret');\
         fetch('{dead}/private-request').catch(() => {{}});\
         addEventListener('pagehide', () => console.error('private-pagehide'));</script>\
         <a id=go href=\"{shared}/shared\">Go</a>"
    );
    let private = common::serve(HashMap::from([("/private", Route::html(private))])).await;

    // The person browses the private site, then follows a link to the shared one: no `open`,
    // so the tab's log is never started again.
    person(
        &browser,
        "browser.open",
        json!({ "url": format!("{private}/private") }),
    )
    .await;
    logged(&browser, "private-request").await;
    person(&browser, "browser.click", json!({ "selector": "#go" })).await;
    let theirs = logged(&browser, "shared-line").await;
    // The person's own view is unchanged: the whole log of the tab.
    assert!(
        theirs
            .entries
            .iter()
            .any(|e| text_of(e).contains("private-secret")),
        "{:#?}",
        theirs.entries
    );

    let lent = logs_with(&browser, PageAccess::lent("127.0.0.2", false)).await;
    let texts: Vec<String> = lent.entries.iter().map(text_of).collect();
    assert!(
        texts.iter().any(|t| t.contains("shared-line")),
        "the shared site's own lines: {texts:#?}"
    );
    assert!(
        !texts
            .iter()
            .any(|t| t.contains("private") || t.contains(&dead)),
        "nothing of the site before: {texts:#?}"
    );
    assert_eq!(lent.dropped, 0);
}

/// The texts the agent the tab is lent to for `site` reads.
async fn lent_texts(browser: &Browser, site: &str) -> Vec<String> {
    let lent = logs_with(browser, PageAccess::lent(site, false)).await;
    lent.entries.iter().map(text_of).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_open_of_a_fragment_keeps_the_lines_after_it_the_shared_sites() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let page = "<title>Shared</title><script>console.log('first-line');\
         addEventListener('hashchange', () => console.log('after-fragment'))</script>";
    let site = common::serve(HashMap::from([("/page", Route::html(page))])).await;
    person(
        &browser,
        "browser.open",
        json!({ "url": format!("{site}/page") }),
    )
    .await;
    logged(&browser, "first-line").await;

    // The agent the tab is lent to opens a part of the same document: no new document.
    let open = BrowserRequest::parse(
        "browser.open",
        &json!({ "url": format!("{site}/page#part") }),
    )
    .expect("a request");
    let lent = PageAccess::lent("127.0.0.1", false);
    let opened = browser.call(PageOwner::Tab(TabId(1)), lent, open).await;
    assert!(opened.is_ok(), "{opened:?}");
    logged(&browser, "after-fragment").await;
    let texts = lent_texts(&browser, "127.0.0.1").await;
    assert!(
        texts.iter().any(|t| t.contains("after-fragment")),
        "the line logged after the open: {texts:#?}"
    );
    assert!(
        !texts.iter().any(|t| t.contains("first-line")),
        "the log starts again at the open: {texts:#?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_the_old_page_logs_while_the_tab_moves_to_the_shared_site_is_never_the_agents() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    // Two sites of one server: the private page on `localhost`, the shared one on 127.0.0.1.
    let shared = "<title>Shared</title><script>console.log('shared-line')</script>";
    let private = "<title>Private</title><a id=go>Go</a><script>\
         go.href = 'http://127.0.0.1:' + location.port + '/shared';\
         go.onclick = () => console.error('private-leaving');\
         addEventListener('pagehide', () => console.error('private-pagehide'))</script>";
    let site = common::serve(HashMap::from([
        ("/shared", Route::html(shared)),
        ("/private", Route::html(private)),
    ]))
    .await;
    let private_url = format!("{}/private", site.replace("127.0.0.1", "localhost"));
    person(&browser, "browser.open", json!({ "url": private_url })).await;
    // The person follows the link to the other site: the old page logs as it goes, and in its
    // `pagehide` (which an engine running the old page in another process may never tell).
    person(&browser, "browser.click", json!({ "selector": "#go" })).await;
    let theirs = logged(&browser, "shared-line").await;
    assert!(
        theirs
            .entries
            .iter()
            .any(|e| text_of(e).contains("private-leaving")),
        "the person's log holds the old page's line: {:#?}",
        theirs.entries
    );
    let texts = lent_texts(&browser, "127.0.0.1").await;
    assert!(
        texts.iter().any(|t| t.contains("shared-line")),
        "the shared site's own line: {texts:#?}"
    );
    assert!(
        !texts.iter().any(|t| t.contains("private")),
        "the old page's line is withheld: {texts:#?}"
    );
}
