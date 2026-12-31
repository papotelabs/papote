//! The origin rules on the real engine (piece 4): an agent's page opens a local page, its own
//! requests to a private address are blocked and counted, those of a frame of another site too,
//! while its request to a public host it was never allowed is sent (decided 2026-11-27: an
//! approved page loads from any public host); a redirect to a refused host fails the `open`;
//! the person's page sends the same requests.
//!
//! Every address refused here fails fast when sent (`127.0.0.2` and `127.0.0.3` on a port
//! nothing listens on, a `.invalid` name), so the person's page loads as quickly.

use crate::common;

use common::{Route, browser, dead_address};
use papote_browser::Browser;
use papote_browser::Lookup;
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::BrowserSource;
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, LogEntry, Logs, OriginRules, PageAccess,
    PageOwner,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;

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
        PageOwner::Person | PageOwner::Tab(_) => PageAccess::Unrestricted,
        PageOwner::Conversation(_) => PageAccess::Limited(OriginRules::default()),
    };
    let request = BrowserRequest::parse(method, &params)?;
    browser.call(owner, access, request).await
}

/// The names the tests resolve: `cdn.example.invalid` public, `router.example.invalid` and
/// `rebind.example.invalid` on the person's network; any other name does not resolve.
fn names() -> Lookup {
    Arc::new(|name: String| {
        let found: Option<IpAddr> = match name.as_str() {
            "cdn.example.invalid" => "93.184.215.14".parse().ok(),
            "router.example.invalid" => "192.168.1.1".parse().ok(),
            "rebind.example.invalid" => "10.0.0.1".parse().ok(),
            _ => None,
        };
        Box::pin(async move {
            found
                .map(|ip| vec![ip])
                .ok_or_else(|| "no such name".into())
        })
    })
}

/// The browser of the tests, resolving [`names`].
async fn engine(data: &tempfile::TempDir) -> Option<common::Held> {
    browser(data)
        .await
        .map(|held| held.map(|b| b.with_lookup(names())))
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
<img src="http://router.example.invalid/admin.png">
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
    let Some(browser) = engine(&data).await else {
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
    // A public name of a private address: resolved, and refused.
    assert!(
        urls.contains(&"http://router.example.invalid/admin.png"),
        "{urls:?}"
    );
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
    // The page's requests go on after the open answers: wait for the one that fails.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let person = loop {
        let person = logs(&browser, PageOwner::Person).await;
        let sent = person.entries.iter().any(
            |e| matches!(e, LogEntry::FailedRequest { url, .. } if url.ends_with("/blocked.png")),
        );
        if sent || std::time::Instant::now() >= until {
            break person;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };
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

/// `ask` with the access `access` for an agent's page.
async fn ask_as(
    browser: &Browser,
    access: PageAccess,
    method: &str,
    params: Value,
) -> Result<BrowserAnswer, BrowserFailure> {
    let request = BrowserRequest::parse(method, &params)?;
    browser.call(agent(), access, request).await
}

/// The text of the agent's page, its markers taken off.
async fn text(browser: &Browser) -> String {
    match ask(browser, agent(), "browser.read", json!({})).await {
        Ok(BrowserAnswer::Read(read)) => common::unmarked(&read.text).to_owned(),
        other => panic!("read: {other:?}"),
    }
}

/// Waits up to 5 s for the agent's page to show `wanted`.
async fn shows(browser: &Browser, wanted: &str) {
    let waited = ask(
        browser,
        agent(),
        "browser.wait_for",
        json!({ "text": wanted, "timeoutMs": 5000 }),
    )
    .await;
    assert!(
        waited.is_ok(),
        "{wanted:?}: {waited:?} in {:?}",
        text(browser).await
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_that_is_not_local_does_not_reach_the_machine() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = engine(&data).await else {
        return;
    };
    let local = common::serve(HashMap::from([(
        "/secret.json",
        Route {
            status: "200 OK",
            headers: "Content-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\n".into(),
            body: "\"secret\"".into(),
        },
    )]))
    .await;
    let port = local.rsplit(':').next().expect("a port");
    // A page on 127.0.0.2, which the setting lists: allowed, but not one of the machine's names.
    let page = format!(
        r#"<!doctype html><p id="got">waiting</p><script>
fetch('http://localhost:{port}/secret.json').then(r => r.text())
  .then(t => document.getElementById('got').textContent = 'got ' + t,
        () => document.getElementById('got').textContent = 'refused');
</script>"#
    );
    let listed = common::serve_on("127.0.0.2", HashMap::from([("/", Route::html(page))])).await;
    let access = PageAccess::Limited(OriginRules::new(["127.0.0.2"]));
    ask_as(
        &browser,
        access.clone(),
        "browser.open",
        json!({ "url": listed }),
    )
    .await
    .expect("a listed host opens");
    shows(&browser, "refused").await;
    let urls: Vec<String> = blocked(&logs(&browser, agent()).await)
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert!(urls.iter().any(|u| u.contains("/secret.json")), "{urls:?}");

    // A lent name that resolves to the person's network is not opened.
    let mut lent = OriginRules::default();
    lent.lend("rebind.example.invalid");
    let refused = ask_as(
        &browser,
        PageAccess::Limited(lent),
        "browser.open",
        json!({ "url": "http://rebind.example.invalid/" }),
    )
    .await;
    assert!(
        matches!(&refused, Err(BrowserFailure::Failed(m)) if m.contains("resolves to 10.0.0.1")),
        "{refused:?}"
    );
    browser.service().stop().await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_storage_values_reach_only_the_opened_origins_top_document() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = engine(&data).await else {
        return;
    };
    let show = r#"<!doctype html><p id="t"></p><script>
const v = localStorage.getItem('papote.token');
document.getElementById('t').textContent = (window === top ? 'top ' : 'frame ') + v;
if (window !== top) parent.postMessage('frame ' + v, '*');
</script>"#;
    // The site on 127.0.0.1; its frame and its redirect target on `localhost`, another origin.
    let site = common::serve(HashMap::from([("/show", Route::html(show))])).await;
    let port = site.rsplit(':').next().expect("a port").to_owned();
    let framed = format!(
        r#"<!doctype html><p id="t"></p><p id="f"></p>
<script>
addEventListener('message', (e) => document.getElementById('f').textContent = e.data);
document.getElementById('t').textContent = 'top ' + localStorage.getItem('papote.token');
</script><iframe src="http://localhost:{port}/show"></iframe>"#
    );
    let other = common::serve(HashMap::from([
        ("/framed", Route::html(framed)),
        (
            "/hop",
            Route::redirect(&format!("http://localhost:{port}/show")),
        ),
    ]))
    .await;
    let storage = json!({ "papote.token": "secret" });
    let framed = json!({ "url": format!("{other}/framed"), "localStorage": storage });
    ask(&browser, agent(), "browser.open", framed)
        .await
        .expect("opened");
    shows(&browser, "top secret").await;
    shows(&browser, "frame null").await;
    // A redirect to another origin gets nothing.
    let hop = json!({ "url": format!("{other}/hop"), "localStorage": storage });
    ask(&browser, agent(), "browser.open", hop)
        .await
        .expect("opened");
    shows(&browser, "top null").await;
    browser.service().stop().await.expect("stopped");
}

/// The page opens its own `confirm` from a timer once it is resized to 375 px, which the test
/// asks for after the click has answered. Set at load, that timer raced the click: a dialog the
/// page opens while a click's events are on their way is taken for the click's own, and the
/// engine drops an event that reaches it while a dialog shows (`Page::input`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dialog_never_freezes_the_page() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = engine(&data).await else {
        return;
    };
    let page = r#"<!doctype html><p id="a">none</p><p id="o">unasked</p>
<button id="del">Delete</button>
<script>alert('loaded');
document.getElementById('del').onclick = () =>
  document.getElementById('a').textContent = confirm('Delete it?') ? 'deleted' : 'kept';
addEventListener('resize', () => {
  if (innerWidth === 375) setTimeout(() =>
    document.getElementById('o').textContent = confirm('On its own?') ? 'agreed' : 'dismissed');
});
</script>"#;
    let site = common::serve(HashMap::from([("/", Route::html(page))])).await;
    ask(&browser, agent(), "browser.open", json!({ "url": site }))
        .await
        .expect("an alert on load does not hold the open");
    ask(
        &browser,
        agent(),
        "browser.click",
        json!({ "selector": "#del" }),
    )
    .await
    .expect("clicked");
    shows(&browser, "deleted").await;
    // No click, text or key is under way any more: what the timer opens now is the page's own.
    let size = json!({ "width": 375, "height": 667 });
    ask(&browser, agent(), "browser.resize", size)
        .await
        .expect("resized");
    shows(&browser, "dismissed").await;
    let entries = logs(&browser, agent()).await.entries;
    let dialogs: Vec<&str> = entries
        .iter()
        .filter_map(|e| match e {
            LogEntry::Console { level, text, .. } if level == "dialog" => Some(text.as_str()),
            _ => None,
        })
        .collect();
    let said = |words: [&str; 2]| dialogs.iter().any(|t| words.iter().all(|w| t.contains(w)));
    assert!(said(["alert", "loaded"]), "{dialogs:?}");
    assert!(said(["Delete it?", "accepted"]), "{dialogs:?}");
    assert!(
        said(["On its own?", "dismissed"]),
        "a confirm no input caused is dismissed: {dialogs:?}"
    );
    browser.service().stop().await.expect("stopped");
}
