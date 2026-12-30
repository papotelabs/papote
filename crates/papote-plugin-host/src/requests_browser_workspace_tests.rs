//! Two workspaces on one engine: a workspace's view learns, closes, copies and shares with the
//! conversations of its own workspace only, as stored, even after its runner restarted; and each
//! call carries that workspace's `browser` setting, for a start of the engine it causes.

use super::tabs_tests::*;
use super::tests::A;
use crate::callers::{Caller, Callers};
use crate::requests::Answer;
use crate::requests_browser::{BrowserAccess, answer};
use crate::sandbox::BrowserLink;
use async_trait::async_trait;
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, PageAccess, PageOwner,
};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// A conversation nobody has: no workspace serves it, no page is open for it.
const UNKNOWN: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8GZ";

/// The runner of the Browser plugin in a second workspace, on the same engine and callers: A
/// and B are not its conversations.
fn other_workspace(s: &Setup) -> BrowserAccess {
    BrowserAccess {
        home: crate::requests_browser_home::nobody(),
        ..s.access.clone()
    }
}

async fn call_as(access: &BrowserAccess, serving: u64, method: &str, params: Value) -> Answer {
    answer(
        access.clone(),
        plugin(),
        method.into(),
        super::tests::relayed(Some(serving), params),
    )
    .await
}

fn ids(list: &Value) -> Vec<String> {
    list["tabs"].as_array().map_or(vec![], |t| {
        t.iter()
            .filter_map(|i| i["id"].as_str().map(str::to_owned))
            .collect()
    })
}

/// The closes and copies the engine was asked that name `id`. (It activates no agent's page,
/// whoever's, and answers them all alike.)
fn engine_asked_about(s: &Setup, id: &str) -> Vec<BrowserRequest> {
    let asked = s.fake.asked.lock().unwrap_or_else(|p| p.into_inner());
    asked
        .iter()
        .filter(|(_, _, r)| match r {
            BrowserRequest::TabClose(p) | BrowserRequest::TabDuplicate(p) => p.tab == id,
            _ => false,
        })
        .map(|(_, _, r)| r.clone())
        .collect()
}

/// `answer` with `from` written `to`, to compare two answers naming two ids.
fn named(answer: &Answer, from: &str, to: &str) -> String {
    format!("{answer:?}").replace(from, to)
}

#[tokio::test]
async fn a_view_never_learns_closes_nor_copies_another_workspaces_agent_page() -> Result<(), String>
{
    let s = setup();
    let _callers = s.callers()?;
    let mine = &s.access;
    let theirs = other_workspace(&s);
    // A's agent works in the first workspace, and calls the other's runner too.
    call_as(&theirs, AGENT_A, "browser.status", json!({}))
        .await
        .ok();

    let listed = call_as(mine, VIEW, "browser.tabs", json!({}))
        .await
        .map_err(show)?;
    assert_eq!(
        ids(&listed),
        ["t1", "t2", A],
        "its own workspace sees A's page"
    );
    let listed = call_as(&theirs, VIEW, "browser.tabs", json!({}))
        .await
        .map_err(show)?;
    assert_eq!(
        ids(&listed),
        ["t1", "t2"],
        "the person's tabs, never A's page"
    );

    // Each request of the view naming A's page is answered as for a conversation nobody has.
    for (method, params) in [
        ("browser.tab_close", json!({ "tab": A })),
        ("browser.tab_duplicate", json!({ "tab": A })),
        ("browser.tab_activate", json!({ "tab": A })),
        ("browser.read", json!({ "tab": A })),
        ("browser.screenshot", json!({ "tab": A })),
        ("browser.logs", json!({ "tab": A })),
    ] {
        let foreign = call_as(&theirs, VIEW, method, params.clone()).await;
        let mut unknown_params = params.clone();
        unknown_params["tab"] = json!(UNKNOWN);
        let unknown = call_as(&theirs, VIEW, method, unknown_params).await;
        assert_eq!(
            named(&foreign, A, UNKNOWN),
            format!("{unknown:?}"),
            "{method}: the same answer as for a conversation nobody has"
        );
        if let Ok(list) = &foreign {
            assert!(!ids(list).contains(&A.to_owned()), "{method}: {list}");
        }
    }
    assert_eq!(
        engine_asked_about(&s, A),
        [],
        "the engine never acted on A's page"
    );

    // The pages list follows the same rule.
    let pages = call_as(&theirs, VIEW, "browser.pages", json!({})).await;
    assert!(!format!("{pages:?}").contains(A), "{pages:?}");
    Ok(())
}

#[tokio::test]
async fn a_restarted_runner_still_lists_closes_and_copies_its_workspaces_agent_page()
-> Result<(), String> {
    let s = setup();
    let _callers = s.callers()?;
    // The runner was started again (an idle stop, a crash, a reload): A's agent has not called
    // it since, and its page is still open in the engine.
    let listed = call_as(&s.access, VIEW, "browser.tabs", json!({}))
        .await
        .map_err(show)?;
    assert_eq!(ids(&listed), ["t1", "t2", A], "A's page is listed");
    // (The fake engine fails both once asked: what counts is that it is asked.)
    call_as(&s.access, VIEW, "browser.tab_close", json!({ "tab": A }))
        .await
        .ok();
    call_as(
        &s.access,
        VIEW,
        "browser.tab_duplicate",
        json!({ "tab": A }),
    )
    .await
    .ok();
    let asked = engine_asked_about(&s, A);
    assert!(
        matches!(
            asked.as_slice(),
            [BrowserRequest::TabClose(_), BrowserRequest::TabDuplicate(_)]
        ),
        "the engine closed and copied A's page: {asked:?}"
    );
    Ok(())
}

#[tokio::test]
async fn a_view_shares_a_tab_with_its_own_workspaces_conversations_only() -> Result<(), String> {
    let s = setup();
    let _callers = s.callers()?;
    let theirs = other_workspace(&s);
    let share =
        |conversation: &str| json!({ "tab": "t1", "conversation": conversation, "level": "read" });
    let foreign = call_as(&theirs, VIEW, "browser.share", share(A)).await;
    let unknown = call_as(&theirs, VIEW, "browser.share", share(UNKNOWN)).await;
    assert!(foreign.is_err(), "{foreign:?}");
    assert_eq!(
        named(&foreign, A, UNKNOWN),
        format!("{unknown:?}"),
        "the same answer as for a conversation nobody has"
    );
    let t1 = papote_core::plugin::browser::TabId(1);
    assert_eq!(s.tabs().level_of(&conv(A), t1), None, "nothing was lent");

    // A share A's own workspace made: the other view still names who reads the person's tab,
    // and may take it away.
    call_as(&s.access, VIEW, "browser.share", share(A))
        .await
        .map_err(show)?;
    let listed = call_as(&theirs, VIEW, "browser.tabs", json!({}))
        .await
        .map_err(show)?;
    assert_eq!(
        listed["tabs"][0]["shares"][0]["conversation"], A,
        "{listed}"
    );
    let stopped = call_as(
        &theirs,
        VIEW,
        "browser.unshare",
        json!({ "tab": "t1", "conversation": A }),
    )
    .await
    .map_err(show)?;
    assert_eq!(stopped["tabs"][0]["shares"], json!([]), "{stopped}");
    assert_eq!(s.tabs().level_of(&conv(A), t1), None);
    Ok(())
}

/// An engine that records the `browser` setting each call carried, for a start it causes.
#[derive(Default)]
pub(super) struct Engine {
    pub(super) carried: Mutex<Vec<(BrowserRequest, Option<PathBuf>)>>,
}

impl Engine {
    pub(super) fn carried(&self) -> Vec<(BrowserRequest, Option<PathBuf>)> {
        self.carried
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
}

#[async_trait]
impl BrowserSource for Engine {
    async fn call(
        &self,
        _owner: PageOwner,
        _access: PageAccess,
        _request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        Err(BrowserFailure::Failed("called without its program".into()))
    }

    async fn call_for(
        &self,
        program: Option<PathBuf>,
        _owner: PageOwner,
        _access: PageAccess,
        request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        self.carried
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((request, program));
        Err(BrowserFailure::Failed("no page".into()))
    }
}

/// The Browser plugin's runner of a workspace whose `browser` setting is `program`, on `link`.
fn runner_of(link: &BrowserLink, callers: &Callers, program: &str) -> BrowserAccess {
    let program = PathBuf::from(program);
    BrowserAccess {
        link: link.clone(),
        granted: Arc::new(|| true),
        person_granted: Arc::new(|| true),
        callers: callers.clone(),
        program: Arc::new(move || Some(program.clone())),
        ..Default::default()
    }
}

#[tokio::test]
async fn each_call_carries_its_own_workspaces_program_whatever_another_did_between()
-> Result<(), String> {
    let engine = Arc::new(Engine::default());
    let link = BrowserLink::new(engine.clone());
    let callers = Callers::default();
    let _view = callers.enter(VIEW, Caller::Person);
    let one = runner_of(&link, &callers, "/opt/one");
    let two = runner_of(&link, &callers, "/opt/two");
    // Two workspaces' views, interleaved: a new tab and a copy may start the engine too.
    call_as(&one, VIEW, "browser.status", json!({})).await.ok();
    call_as(&two, VIEW, "browser.tab_new", json!({})).await.ok();
    call_as(&one, VIEW, "browser.status", json!({})).await.ok();
    call_as(&two, VIEW, "browser.tab_duplicate", json!({ "tab": "t1" }))
        .await
        .ok();
    let carried: Vec<(String, Option<PathBuf>)> = engine
        .carried()
        .into_iter()
        .map(|(request, program)| (format!("{request:?}"), program))
        .collect();
    let (one, two) = (
        Some(PathBuf::from("/opt/one")),
        Some(PathBuf::from("/opt/two")),
    );
    let programs: Vec<Option<PathBuf>> = carried.iter().map(|(_, p)| p.clone()).collect();
    assert_eq!(
        programs,
        [one.clone(), two.clone(), one, two],
        "{carried:?}"
    );
    Ok(())
}
