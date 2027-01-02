//! The person wins on a real engine: an agent's input on a tab gives way when the person typed
//! in it a moment ago, checked right before the agent's focus and keys, not only when its call
//! began (its element may take seconds to be ready meanwhile).

use crate::common;

use common::{Route, browser, title_becomes};
use papote_core::plugin::browser::screencast::relay::RelayInput;
use papote_core::plugin::browser::screencast::{CastSettings, Frame, FrameSink, StreamId};
use papote_core::plugin::browser::{
    BrowserFailure, BrowserRequest, BrowserSource, PageAccess, PageOwner, TabId,
};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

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
async fn the_person_typing_while_the_agent_waits_for_its_field_wins() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    // The agent's field shows a moment after the page loads; the person's has the focus.
    let page = "<title>Form</title><input id=mine autofocus aria-label=Mine>\
                <input id=late aria-label=Late style=display:none>\
                <script>setTimeout(() => late.style.display = '', 800)</script>";
    let site = common::serve(HashMap::from([("/form", Route::html(page))])).await;
    let open = BrowserRequest::parse("browser.open", &json!({ "url": format!("{site}/form") }))
        .expect("a request");
    browser
        .call(PageOwner::Person, PageAccess::Unrestricted, open)
        .await
        .expect("opened");
    title_becomes(&browser, "t1", "Form").await;
    let tab = PageOwner::Tab(TabId(1));
    let casts = browser.screencasts();
    let settings = CastSettings::new(320, 240, None).expect("settings");
    let watching = casts
        .watch(tab.clone(), settings, Arc::new(Viewer))
        .expect("a stream");

    // The agent's type waits for its field to show; the person types meanwhile (or just
    // before: either way within the window when the agent would focus its field).
    let request = BrowserRequest::parse(
        "browser.type",
        &json!({ "selector": "#late", "text": "agent" }),
    )
    .expect("a request");
    let typed = browser.call(tab, PageAccess::lent("127.0.0.1", false), request);
    let person = async {
        casts
            .input(watching.stream, RelayInput::Text("hunter2".into()))
            .expect("the person's text");
    };
    let (typed, ()) = tokio::join!(typed, person);
    assert!(
        matches!(&typed, Err(BrowserFailure::Failed(m)) if m.contains("person wins")),
        "the agent should have given way: {typed:?}"
    );
}
