//! The input requests on a real engine (build piece 3 of the Browser plugin): `click`, `type`,
//! `press` and `wheel` against a page this test serves on 127.0.0.1, which records every event
//! it gets, and whether the browser marked it trusted. On Windows a browser must be found;
//! elsewhere a machine with none skips, saying so.

use crate::common;

use common::{Route, browser};
use papote_browser::Browser;
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, PageOwner,
};
use serde_json::{Value, json};
use std::collections::HashMap;

/// The page: buttons, a form with a labelled field, a textarea, a link, a list that scrolls, a
/// button under a veil and a tall block, so the document scrolls too. Every event it gets is
/// written as JSON into `#log`.
const PAGE: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Input test</title>
<style>body { margin: 8px } #list { height: 100px; overflow-y: auto }
#list div { height: 40px } #tall { height: 2000px }
.under { position: relative } #veil { position: absolute; inset: 0; background: white }</style>
</head><body>
<button id="go">Send the form</button>
<button id="menu">Menu</button>
<form id="form"><label>Your name <input id="name" value="old"></label></form>
<textarea id="notes" placeholder="Notes">first</textarea>
<a id="next" href="/next">Next page</a>
<div id="list"><div>1</div><div>2</div><div>3</div><div>4</div><div>5</div>
<div>6</div><div>7</div><div>8</div><div>9</div><div>10</div></div>
<div class="under"><button id="hidden">Hidden button</button><div id="veil"></div></div>
<div id="tall"></div>
<pre id="log">[]</pre>
<script>
const seen = [];
const note = (entry) => { seen.push(entry); document.getElementById('log').textContent = JSON.stringify(seen); };
const where = (e) => e.target.id || e.target.tagName.toLowerCase();
document.getElementById('go').addEventListener('click', (e) => {
  note({ type: 'click', button: e.button, trusted: e.isTrusted, to: where(e) });
  document.title = 'clicked';
});
addEventListener('contextmenu', (e) => {
  e.preventDefault();
  note({ type: 'contextmenu', button: e.button, trusted: e.isTrusted, to: where(e) });
});
for (const type of ['keydown', 'keyup']) addEventListener(type, (e) => note({
  type, key: e.key, code: e.code, ctrl: e.ctrlKey, shift: e.shiftKey, trusted: e.isTrusted,
  at: performance.now(), to: where(e),
}), true);
addEventListener('input', (e) => note({ type: 'input', trusted: e.isTrusted, to: where(e), value: e.target.value }), true);
document.getElementById('form').addEventListener('submit', (e) => {
  e.preventDefault();
  note({ type: 'submit', value: document.getElementById('name').value });
});
document.getElementById('list').addEventListener('wheel', (e) => note({ type: 'wheel', trusted: e.isTrusted, deltaY: e.deltaY }), { passive: true });
</script>
</body></html>"#;

async fn serve() -> String {
    common::serve(HashMap::from([
        ("/page", Route::html(PAGE)),
        (
            "/next",
            Route::html("<!doctype html><title>Next</title><p>The next page</p>"),
        ),
    ]))
    .await
}

fn owner() -> PageOwner {
    PageOwner::Conversation(ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8G9").unwrap())
}

/// Sends `method` with `params` as a plugin would, through the family's parsing, on the
/// conversation's page.
async fn ask(browser: &Browser, method: &str, params: Value) -> Result<Value, BrowserFailure> {
    let request = BrowserRequest::parse(method, &params)?;
    let access = common::access_of(&owner());
    let answer: BrowserAnswer = browser.call(owner(), access, request).await?;
    Ok(serde_json::to_value(answer).unwrap())
}

async fn ok(browser: &Browser, method: &str, params: Value) -> Value {
    match ask(browser, method, params.clone()).await {
        Ok(answer) => answer,
        Err(e) => panic!("{method} {params} failed: {e}"),
    }
}

async fn failure(browser: &Browser, method: &str, params: Value) -> String {
    match ask(browser, method, params).await {
        Ok(answer) => panic!("{method} should fail, answered {answer}"),
        Err(e) => e.to_string(),
    }
}

/// The events the page recorded, oldest first; `forget` empties the list of those already read.
async fn seen(browser: &Browser) -> Vec<Value> {
    let read = ok(browser, "browser.read", json!({ "selector": "#log" })).await;
    serde_json::from_str(common::unmarked(read["text"].as_str().unwrap())).unwrap()
}

/// The recorded events of `type`.
fn of(events: &[Value], kind: &str) -> Vec<Value> {
    events
        .iter()
        .filter(|e| e["type"] == kind)
        .cloned()
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_gets_real_clicks_text_keys_and_wheels() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = serve().await;
    ok(
        &browser,
        "browser.open",
        json!({ "url": format!("{site}/page") }),
    )
    .await;

    // A click by visible text, then a right click by selector.
    let clicked = ok(
        &browser,
        "browser.click",
        json!({ "text": "Send the form" }),
    )
    .await;
    assert_eq!(
        clicked["clicked"], "button#go \"Send the form\"",
        "{clicked}"
    );
    assert_eq!(clicked["navigated"], false, "{clicked}");
    assert_eq!(clicked["title"], "clicked", "{clicked}");
    assert!(clicked["at"]["x"].as_f64().unwrap() > 0.0, "{clicked}");
    let right = json!({ "selector": "#menu", "button": "right" });
    ok(&browser, "browser.click", right).await;
    let events = seen(&browser).await;
    let click = &of(&events, "click")[0];
    assert_eq!(
        click,
        &json!({ "type": "click", "button": 0, "trusted": true, "to": "go" })
    );
    let menu = &of(&events, "contextmenu")[0];
    assert_eq!(menu["button"], 2, "{menu}");
    assert_eq!(menu["trusted"], true, "{menu}");

    // What cannot be clicked says why.
    let covered = failure(&browser, "browser.click", json!({ "selector": "#hidden" })).await;
    // The page's words it quotes come between the untrusted markers: an agent's page.
    use papote_core::plugin::browser::{UNTRUSTED_CLOSE as CLOSE, UNTRUSTED_OPEN as OPEN};
    let button = format!("{OPEN}\nbutton#hidden \"Hidden button\"\n{CLOSE}");
    let veil = format!("{OPEN}\ndiv#veil\n{CLOSE}");
    assert_eq!(covered, format!("{button} is covered by {veil}"));
    let none = failure(&browser, "browser.click", json!({ "text": "No such" })).await;
    assert!(none.contains("no element"), "{none}");
    let many = failure(&browser, "browser.click", json!({ "selector": "button" })).await;
    assert!(many.contains("3 elements"), "{many}");

    // Typing replaces by label, appends by selector and submits; the text is never echoed.
    let typed = ok(
        &browser,
        "browser.type",
        json!({ "label": "Your name", "text": "Ada" }),
    )
    .await;
    assert_eq!(typed["typed"], "input#name \"Your name\"", "{typed}");
    assert_eq!(
        (typed["length"].as_u64(), typed["cleared"].as_bool()),
        (Some(3), Some(true))
    );
    let appended = json!({ "selector": "#name", "text": " L", "clear": false, "submit": true });
    let typed = ok(&browser, "browser.type", appended).await;
    assert!(!typed.to_string().contains(" L"), "{typed}");
    let notes = json!({ "label": "Notes", "text": " more", "clear": false });
    ok(&browser, "browser.type", notes).await;
    let events = seen(&browser).await;
    let inputs = of(&events, "input");
    assert!(inputs.iter().all(|e| e["trusted"] == true), "{inputs:?}");
    let last_of = |to: &str| {
        inputs
            .iter()
            .rev()
            .find(|e| e["to"] == to)
            .map(|e| e["value"].clone())
    };
    assert_eq!(last_of("name"), Some(json!("Ada L")), "{inputs:?}");
    assert_eq!(last_of("notes"), Some(json!("first more")), "{inputs:?}");
    assert_eq!(
        of(&events, "submit"),
        [json!({ "type": "submit", "value": "Ada L" })]
    );
    let not_field = failure(
        &browser,
        "browser.type",
        json!({ "selector": "#go", "text": "x" }),
    )
    .await;
    assert!(not_field.contains("not a field"), "{not_field}");

    // A key held 300 ms on the page, then a chord the page may have (Ctrl+Shift+Z). The browser's
    // own chords are refused before anything is sent: Ctrl+Shift+K duplicated the tab in Edge.
    let held = json!({ "selector": "body", "key": "a", "holdMs": 300 });
    let pressed = ok(&browser, "browser.press", held).await;
    assert_eq!(pressed["to"], "the page (body)", "{pressed}");
    assert_eq!(
        (pressed["key"].as_str(), pressed["code"].as_str()),
        (Some("a"), Some("KeyA"))
    );
    assert!(pressed["heldMs"].as_u64().unwrap() >= 300, "{pressed}");
    let chord = json!({ "key": "z", "modifiers": ["Control", "Shift"] });
    let pressed = ok(&browser, "browser.press", chord).await;
    assert_eq!(pressed["key"], "Z", "{pressed}");
    let events = seen(&browser).await;
    let keys: Vec<&Value> = events
        .iter()
        .filter(|e| e["type"] == "keydown" || e["type"] == "keyup")
        .filter(|e| e["to"] == "body")
        .collect();
    let a_down = keys
        .iter()
        .find(|e| e["type"] == "keydown" && e["key"] == "a")
        .unwrap();
    let a_up = keys
        .iter()
        .find(|e| e["type"] == "keyup" && e["key"] == "a")
        .unwrap();
    let page_held = a_up["at"].as_f64().unwrap() - a_down["at"].as_f64().unwrap();
    assert!(
        page_held >= 290.0,
        "the page saw the key held {page_held} ms"
    );
    assert!(
        a_down["trusted"] == true && a_down["code"] == "KeyA",
        "{a_down}"
    );
    let chord: Vec<String> = keys
        .iter()
        .skip_while(|e| e["key"] != "Control")
        .map(|e| {
            format!(
                "{} {}",
                e["type"].as_str().unwrap(),
                e["key"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(
        chord,
        [
            "keydown Control",
            "keydown Shift",
            "keydown Z",
            "keyup Z",
            "keyup Shift",
            "keyup Control"
        ]
    );
    let k = keys.iter().find(|e| e["key"] == "Z").unwrap();
    assert!(k["ctrl"] == true && k["shift"] == true, "{k}");
    let refused = json!({ "key": "k", "modifiers": ["Control", "Shift"] });
    let refused = failure(&browser, "browser.press", refused).await;
    assert!(
        refused.contains("Ctrl+Shift+K is a browser shortcut"),
        "{refused}"
    );
    assert!(refused.contains("so the page stays open"), "{refused}");
    let unknown = failure(&browser, "browser.press", json!({ "key": "Hyper" })).await;
    assert!(unknown.contains("not a key"), "{unknown}");

    // A wheel over the list scrolls the list; one at a point over the tall block, the page.
    let wheeled = ok(
        &browser,
        "browser.wheel",
        json!({ "selector": "#list", "deltaY": 120, "steps": 1 }),
    )
    .await;
    assert!(
        wheeled["over"].as_str().unwrap().starts_with("div"),
        "{wheeled}"
    );
    let scrolled = wheeled["scrolled"].as_array().unwrap();
    assert_eq!(scrolled.len(), 1, "{wheeled}");
    assert_eq!(scrolled[0]["selector"], "#list", "{wheeled}");
    assert!(
        scrolled[0]["after"]["top"].as_f64().unwrap() > 0.0,
        "{wheeled}"
    );
    let wheels = of(&seen(&browser).await, "wheel");
    assert_eq!(
        wheels,
        [json!({ "type": "wheel", "trusted": true, "deltaY": 120 })]
    );
    let page = json!({ "x": 640, "y": 700, "deltaY": 300, "steps": 2 });
    let wheeled = ok(&browser, "browser.wheel", page).await;
    let html = &wheeled["scrolled"][0];
    assert_eq!(html["selector"], "html", "{wheeled}");
    assert_eq!(html["after"]["top"].as_f64(), Some(600.0), "{wheeled}");
    let outside = json!({ "x": 5000, "y": 1, "deltaY": 100 });
    let outside = failure(&browser, "browser.wheel", outside).await;
    assert!(outside.contains("outside the window"), "{outside}");

    // A click on a link navigates and says where to.
    let clicked = ok(&browser, "browser.click", json!({ "text": "Next page" })).await;
    assert_eq!(clicked["navigated"], true, "{clicked}");
    assert_eq!(clicked["url"], format!("{site}/next"), "{clicked}");
    assert_eq!(clicked["title"], "Next", "{clicked}");
    browser.service().stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn input_needs_an_open_page() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let why = failure(&browser, "browser.click", json!({ "text": "Go" })).await;
    assert!(why.contains("no page is open"), "{why}");
    browser.service().stop().await.unwrap();
}
