//! Two workspaces on one engine, with no browser running: each lists and acts on its own tabs,
//! and a tab of the other, named by its number, is answered exactly as a tab that does not exist,
//! for every kind of request and for a stream. Nothing here needs the engine to start: each
//! refusal comes before it would.

use super::*;
use crate::{BrowserService, EngineConfig};
use papote_core::plugin::browser::screencast::{CastSettings, Frame, FrameSink, StreamId};
use papote_core::plugin::browser::{BrowserRequest, BrowserSource};
use serde_json::{Value, json};
use std::sync::Arc;

fn ws(slug: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(slug).expect("a slug")
}

fn engine(folder: &std::path::Path) -> Browser {
    Browser::new(BrowserService::new(EngineConfig::new(folder)))
}

async fn ask(
    browser: &Browser,
    ws: &WorkspaceSlug,
    owner: PageOwner,
    method: &str,
    params: Value,
) -> Result<BrowserAnswer, BrowserFailure> {
    let request = BrowserRequest::parse(method, &params)?;
    browser
        .call_for(None, Some(ws), owner, PageAccess::Unrestricted, request)
        .await
}

fn listed(answer: &Result<BrowserAnswer, BrowserFailure>) -> (Vec<String>, Option<String>) {
    match answer {
        Ok(BrowserAnswer::Tabs(list)) => (
            list.tabs.iter().map(|t| t.id.clone()).collect(),
            list.active.clone(),
        ),
        other => panic!("a list, not {other:?}"),
    }
}

struct Nobody;

impl FrameSink for Nobody {
    fn frame(&self, _stream: StreamId, _frame: &Frame) -> bool {
        true
    }

    fn live(&self, _stream: StreamId, _live: bool) -> bool {
        true
    }
}

#[tokio::test]
async fn a_workspace_never_reaches_another_workspaces_tab() {
    let folder = tempfile::tempdir().expect("a folder");
    let browser = engine(folder.path());
    let (one, two) = (ws("one"), ws("two"));
    let theirs = browser.tabs.create(Some(&one), None, true).expect("t1");
    let mine = browser.tabs.create(Some(&two), None, true).expect("t2");
    let gone = browser.tabs.create(Some(&two), None, false).expect("t3");
    assert!(browser.tabs.remove(Some(&two), gone));

    let list = ask(&browser, &two, PageOwner::Person, "browser.tabs", json!({})).await;
    assert_eq!(listed(&list), (vec!["t2".into()], Some("t2".into())));
    let list = ask(&browser, &one, PageOwner::Person, "browser.tabs", json!({})).await;
    assert_eq!(listed(&list), (vec!["t1".into()], Some("t1".into())));

    // Each request of `two` naming t1 (`one`'s) answers as for t3 (closed): tab requests by
    // their params, page requests by the owner the host routes them to.
    let by_param = [
        "browser.tab_activate",
        "browser.tab_duplicate",
        "browser.tab_close",
    ];
    let on_page = [
        ("browser.status", json!({})),
        ("browser.open", json!({ "url": "https://a.test/" })),
        ("browser.read", json!({})),
        ("browser.logs", json!({})),
        ("browser.screenshot", json!({})),
        ("browser.click", json!({ "selector": "#go" })),
        ("browser.navigate", json!({ "action": "back" })),
        ("browser.history", json!({})),
    ];
    let mut cases: Vec<(String, PageOwner, PageOwner, Value, Value)> = by_param
        .iter()
        .map(|m| {
            let (person, tab) = (
                PageOwner::Person,
                |t: TabId| json!({ "tab": t.to_string() }),
            );
            (
                (*m).to_owned(),
                person.clone(),
                person,
                tab(theirs),
                tab(gone),
            )
        })
        .collect();
    for (method, params) in on_page {
        let (a, b) = (PageOwner::Tab(theirs), PageOwner::Tab(gone));
        cases.push((method.into(), a, b, params.clone(), params));
    }
    for (method, foreign_owner, gone_owner, foreign_params, gone_params) in cases {
        let foreign = ask(&browser, &two, foreign_owner, &method, foreign_params).await;
        let unknown = ask(&browser, &two, gone_owner, &method, gone_params).await;
        assert_eq!(
            format!("{foreign:?}").replace(&theirs.to_string(), &gone.to_string()),
            format!("{unknown:?}"),
            "{method}: answered as a tab that is not there"
        );
    }

    // `one`'s tab is as it was: listed, active, not closed.
    let list = ask(&browser, &one, PageOwner::Person, "browser.tabs", json!({})).await;
    assert_eq!(listed(&list), (vec!["t1".into()], Some("t1".into())));
    assert!(browser.tabs.contains(Some(&two), mine));

    // A stream of `two` naming t1 is refused as one of t3; its own tab streams.
    let casts = browser.screencasts();
    let settings = || CastSettings::new(320, 240, None).expect("settings");
    let foreign = casts.watch_for(&two, PageOwner::Tab(theirs), settings(), Arc::new(Nobody));
    let unknown = casts.watch_for(&two, PageOwner::Tab(gone), settings(), Arc::new(Nobody));
    assert_eq!(
        format!("{foreign:?}").replace(&theirs.to_string(), &gone.to_string()),
        format!("{unknown:?}")
    );
    assert!(foreign.is_err(), "{foreign:?}");
    casts
        .watch_for(&two, PageOwner::Tab(mine), settings(), Arc::new(Nobody))
        .expect("its own tab streams");
    // The person's page of a stream is the workspace's own active tab.
    let person = casts
        .watch_for(&one, PageOwner::Person, settings(), Arc::new(Nobody))
        .expect("one's active tab");
    assert!(casts.stop(person.stream));
}

#[tokio::test]
async fn a_deleted_workspaces_tabs_close_and_the_others_stay() {
    let folder = tempfile::tempdir().expect("a folder");
    let browser = engine(folder.path());
    let (one, two) = (ws("one"), ws("two"));
    let a = browser.tabs.create(Some(&one), None, true).expect("t1");
    let b = browser.tabs.create(Some(&two), None, true).expect("t2");
    assert_eq!(browser.close_workspace(&one).await, vec![a]);
    let list = ask(&browser, &one, PageOwner::Person, "browser.tabs", json!({})).await;
    assert_eq!(listed(&list), (vec![], None));
    assert!(browser.tabs.contains(Some(&two), b));
}
