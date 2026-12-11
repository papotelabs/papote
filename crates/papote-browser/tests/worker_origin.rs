//! The origin rules on a dedicated worker's requests, on the real engine. A dedicated worker's
//! target has no `Fetch`: its guard turns on only the auto-attach and lets it run, trusting the
//! browser to pause its requests on its frame's session. This checks that trust: a worker from
//! a `blob:` URL (as a plugin view of Papote's shell runs), one from a file, one it starts, and
//! one a frame of another site starts all run, their allowed request goes, and their refused one
//! is blocked and logged.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

mod common;

use common::{Route, browser, dead_address};
use papote_browser::Browser;
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, LogEntry, OriginRules,
    PageAccess, PageOwner,
};
use serde_json::{Value, json};
use std::collections::HashMap;

fn agent() -> PageOwner {
    PageOwner::Conversation(ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8G9").expect("id"))
}

async fn ask(
    browser: &Browser,
    method: &str,
    params: Value,
) -> Result<BrowserAnswer, BrowserFailure> {
    let request = BrowserRequest::parse(method, &params)?;
    let access = PageAccess::Limited(OriginRules::default());
    browser.call(agent(), access, request).await
}

/// The URLs the agent's page's log holds blocked, with their reasons.
async fn blocked(browser: &Browser) -> Vec<(String, String)> {
    match ask(browser, "browser.logs", json!({})).await {
        Ok(BrowserAnswer::Logs(logs)) => logs
            .entries
            .into_iter()
            .filter_map(|e| match e {
                LogEntry::BlockedRequest { url, reason, .. } => Some((url, reason)),
                _ => None,
            })
            .collect(),
        other => panic!("logs: {other:?}"),
    }
}

/// A worker's script: fetches the allowed `/ok.json` of its origin (a path alone does not
/// resolve against a `blob:` URL), then `refused`, and posts `"<ok> <refused>"`, each `sent` or
/// `refused`.
fn fetches(refused: &str) -> String {
    format!(
        "const go = (u) => fetch(u).then(() => 'sent', () => 'refused');
         Promise.all([go(location.origin + '/ok.json'), go('{refused}')])
           .then((r) => postMessage(r.join(' ')));"
    )
}

/// JavaScript making a worker from `source` as a `blob:` URL.
fn blob_worker(source: &str, module: bool) -> String {
    let kind = if module { "module" } else { "classic" };
    format!(
        "new Worker(URL.createObjectURL(new Blob([{}], {{ type: 'text/javascript' }})), \
         {{ type: '{kind}' }})",
        serde_json::to_string(source).unwrap()
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dedicated_workers_requests_are_held_to_the_rules() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let dead = dead_address().await;
    let port = dead.rsplit(':').next().expect("a port").to_owned();
    let refused = |name: &str| format!("http://127.0.0.2:{port}/{name}");
    let nested = blob_worker(&fetches(&refused("from-nested")), false);
    let blob = format!(
        "{} const n = {nested}; n.onmessage = (e) => postMessage('nested ' + e.data);",
        fetches(&refused("from-blob"))
    );
    let page = format!(
        r#"<!doctype html><p id="blob">waiting</p><p id="nested">waiting</p><p id="file">waiting</p>
<script>
const show = (id, text) => document.getElementById(id).textContent = id + ' ' + text;
const w = {};
w.onmessage = (e) => e.data.startsWith('nested ') ? show('nested', e.data.slice(7)) : show('blob', e.data);
new Worker('/w.js').onmessage = (e) => show('file', e.data);
const frame = document.createElement('iframe');
frame.src = 'http://localhost:' + location.port + '/frame';
document.body.append(frame);
</script>"#,
        blob_worker(&blob, true)
    );
    let frame = format!(
        "<!doctype html><script>{};</script>",
        blob_worker(&fetches(&refused("from-frame-worker")), false)
    );
    let ok = Route {
        status: "200 OK",
        headers: "Content-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\n".into(),
        body: "\"ok\"".into(),
    };
    let script = Route {
        status: "200 OK",
        headers: "Content-Type: text/javascript\r\n".into(),
        body: fetches(&refused("from-file")),
    };
    let site = common::serve(HashMap::from([
        ("/page", Route::html(page)),
        ("/frame", Route::html(frame)),
        ("/w.js", script),
        ("/ok.json", ok),
    ]))
    .await;

    ask(
        &browser,
        "browser.open",
        json!({ "url": format!("{site}/page") }),
    )
    .await
    .expect("a local page opens");
    for id in ["blob", "nested", "file"] {
        let waited = ask(
            &browser,
            "browser.wait_for",
            json!({ "text": format!("{id} sent refused"), "timeoutMs": 5000 }),
        )
        .await;
        assert!(
            waited.is_ok(),
            "the {id} worker ran, its allowed request went and its refused one did not: \
             {waited:?} {:?}",
            blocked(&browser).await
        );
    }
    let mut urls = Vec::new();
    for _ in 0..50 {
        urls = blocked(&browser).await;
        if urls.iter().any(|(u, _)| u.ends_with("/from-frame-worker")) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    println!("{urls:#?}");
    for name in ["from-blob", "from-nested", "from-file", "from-frame-worker"] {
        assert!(
            urls.iter().any(|(u, _)| *u == refused(name)),
            "{name} blocked by the guard: {urls:?}"
        );
    }
    assert!(
        !urls.iter().any(|(_, r)| r.contains("left paused")),
        "no worker left paused: {urls:?}"
    );
    browser.service().stop().await.expect("stopped");
}
