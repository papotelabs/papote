//! The origin rules on the real engine (piece 4): an agent's page opens a local page, its own
//! requests to a private address are blocked and counted, those of a frame of another site too,
//! while its request to a public host it was never allowed is sent (decided 2026-11-27: an
//! approved page loads from any public host); a redirect to a refused host fails the `open`;
//! the person's page sends the same requests.
//!
//! Every address refused here fails fast when sent (`127.0.0.2` and `127.0.0.3` on a port
//! nothing listens on, a `.invalid` name), so the person's page loads as quickly.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

mod common;

use common::{Route, browser, dead_address};
use papote_browser::Browser;
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::BrowserSource;
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, LogEntry, Logs, OriginRules, PageAccess,
    PageOwner,
};
use serde_json::{Value, json};
use std::collections::HashMap;

fn agent() -> PageOwner {
    PageOwner::Conversation(ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8G9").expect("id"))
}

async fn ask(
    browser: &Browser,
    owner: PageOwner,
    method: &str,
    params: Value,
) -> Result<BrowserAnswer, BrowserFailure> {
    let access = match owner {
        PageOwner::Person => PageAccess::Unrestricted,
        PageOwner::Conversation(_) => PageAccess::Limited(OriginRules::default()),
    };
    let request = BrowserRequest::parse(method, &params)?;
    browser.call(owner, access, request).await
}

async fn logs(browser: &Browser, owner: PageOwner) -> Logs {
    match ask(browser, owner, "browser.logs", json!({})).await {
        Ok(BrowserAnswer::Logs(logs)) => logs,
        other => panic!("logs: {other:?}"),
    }
}

fn blocked(logs: &Logs) -> Vec<&str> {
    logs.entries
        .iter()
        .filter_map(|e| match e {
            LogEntry::BlockedRequest { url, .. } => Some(url.as_str()),
            _ => None,
        })
        .collect()
}

/// The site: a page asking for refused addresses, a frame of another site (\`localhost\` for a
/// page on \`127.0.0.1\`) asking for one too, and a redirect to a refused host.
async fn site() -> (String, String) {
    let dead = dead_address().await;
    let port = dead.rsplit(':').next().expect("a port").to_owned();
    let refused_image = format!("http://127.0.0.2:{port}/blocked.png");
    let in_frame = format!("http://127.0.0.3:{port}/in-frame.png");
    // The site's own port is known once it is served: the frame and the fetch read it.
    let page = format!(
        r#"<!doctype html><title>Origin</title>
<p id="fetched">waiting</p>
<img src="{refused_image}">
<script src="https://cdn.example.invalid/x.js"></script>
<iframe id="frame"></iframe>
<button id="pop" onclick="window.open('http://localhost:' + location.port + '/frame')">Pop</button>
<script>
  const port = location.port;
  document.getElementById('frame').src = 'http://localhost:' + port + '/frame';
  fetch('http://localhost:' + port + '/ok.json').then(r => r.text())
    .then(t => document.getElementById('fetched').textContent = 'fetched ' + t);
</script>"#
    );
    let frame = format!(r#"<!doctype html><p>frame</p><img src="{in_frame}">"#);
    let ok = Route {
        status: "200 OK",
        headers: "Content-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\n".into(),
        body: "\"ok\"".into(),
    };
    let address = common::serve(HashMap::from([
        ("/page", Route::html(page)),
        ("/frame", Route::html(frame)),
        ("/ok.json", ok),
        (
            "/redirect",
            Route::redirect(&format!("http://127.0.0.2:{port}/r")),
        ),
    ]))
    .await;
    (address, in_frame)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agents_page_is_held_to_the_rules_and_the_persons_is_not() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let (site, in_frame) = site().await;
    let page = format!("{site}/page");

    // An agent: the local page opens, its refused requests are blocked and counted.
    let opened = ask(&browser, agent(), "browser.open", json!({ "url": page }))
        .await
        .expect("a local page opens");
    println!("{opened:?}");
    ask(
        &browser,
        agent(),
        "browser.wait_for",
        json!({ "text": "fetched \"ok\"" }),
    )
    .await
    .expect("its allowed request to localhost went");
    // The frame loads after the page; give its request time to be decided.
    let mut agent_logs = logs(&browser, agent()).await;
    for _ in 0..50 {
        if blocked(&agent_logs).contains(&in_frame.as_str()) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        agent_logs = logs(&browser, agent()).await;
    }
    println!("{agent_logs:#?}");
    let urls = blocked(&agent_logs);
    assert!(urls.iter().any(|u| u.ends_with("/blocked.png")), "{urls:?}");
    // A public host the page was never allowed: sent (it fails, the name resolving nowhere),
    // neither blocked nor held.
    assert!(
        !urls.contains(&"https://cdn.example.invalid/x.js"),
        "a public host is not blocked: {urls:?}"
    );
    assert!(
        urls.contains(&in_frame.as_str()),
        "the frame's own request: {urls:?}"
    );
    let failed_refused = agent_logs.entries.iter().any(|e| {
        matches!(e, LogEntry::FailedRequest { url, .. }
            if url.contains("127.0.0.2") || url.contains("127.0.0.3"))
    });
    assert!(
        !failed_refused,
        "a blocked request is not counted again as failed"
    );
    let mut sent_public = false;
    for _ in 0..50 {
        sent_public = agent_logs.entries.iter().any(
            |e| matches!(e, LogEntry::FailedRequest { url, .. } if url.contains("example.invalid")),
        );
        if sent_public {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        agent_logs = logs(&browser, agent()).await;
    }
    assert!(sent_public, "the public request was sent: {agent_logs:#?}");

    // A window the page opens is closed and logged.
    ask(
        &browser,
        agent(),
        "browser.click",
        json!({ "selector": "#pop" }),
    )
    .await
    .expect("clicked");
    let mut closed = false;
    for _ in 0..50 {
        let entries = logs(&browser, agent()).await.entries;
        closed = entries.iter().any(
            |e| matches!(e, LogEntry::BlockedRequest { reason, .. } if reason.contains("window")),
        );
        if closed {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(closed, "{:#?}", logs(&browser, agent()).await);

    // A redirect to a refused host fails the open, and says why.
    let redirected = ask(
        &browser,
        agent(),
        "browser.open",
        json!({ "url": format!("{site}/redirect") }),
    )
    .await;
    println!("{redirected:?}");
    assert!(
        matches!(&redirected, Err(BrowserFailure::Failed(m))
            if m.contains("origin rules blocked") && m.contains("127.0.0.2")),
        "{redirected:?}"
    );

    // The browser refuses an open the rules do not allow, whatever the host checked.
    for url in [
        "https://example.com/",
        "http://10.0.0.1/",
        "file:///C:/x.html",
    ] {
        let refused = ask(&browser, agent(), "browser.open", json!({ "url": url })).await;
        assert!(
            matches!(&refused, Err(BrowserFailure::Failed(_))),
            "{url}: {refused:?}"
        );
    }

    // The person: the same page sends every request.
    ask(
        &browser,
        PageOwner::Person,
        "browser.open",
        json!({ "url": page }),
    )
    .await
    .expect("the person's page opens");
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let person = logs(&browser, PageOwner::Person).await;
    println!("{person:#?}");
    assert!(blocked(&person).is_empty(), "nothing blocked: {person:?}");
    assert!(
        person
            .entries
            .iter()
            .any(|e| matches!(e, LogEntry::FailedRequest { url, .. }
            if url.ends_with("/blocked.png"))),
        "sent, and refused by nothing listening: {person:?}"
    );
    browser.service().stop().await.expect("stopped");
}
