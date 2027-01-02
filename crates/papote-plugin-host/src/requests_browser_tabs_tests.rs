//! The tab family as the host answers it: who sees which tabs, what a share lets an agent do,
//! the card of `request_access`, and what revoking does to a call in flight.

use super::tests::{A, conversation};
use crate::callers::{Caller, Callers, Entered};
use crate::requests::Answer;
use crate::requests_browser::{BrowserAccess, answer};
use crate::requests_confirm::ConfirmAccess;
use crate::sandbox::BrowserLink;
use async_trait::async_trait;
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::browser::{
    AccessLevel, BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, PageAccess,
    PageOwner, ShareDuration, TabId, TabRef, no_tab,
};
use papote_core::plugin::confirm_ask::ConfirmDesk;
use papote_core::plugin::names::PluginId;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

pub(super) const B: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8GB";
pub(super) const VIEW: u64 = 1;
pub(super) const AGENT_A: u64 = 2;
pub(super) const AGENT_B: u64 = 3;

/// A browser with person tabs at known addresses; every ordinary call fails after being recorded.
#[derive(Default)]
pub(super) struct Fake {
    pub(super) pages: Mutex<BTreeMap<u32, String>>,
    pub(super) asked: Mutex<Vec<(PageOwner, PageAccess, BrowserRequest)>>,
    /// Clicks wait for ever: a call in flight.
    pub(super) hang_clicks: Mutex<bool>,
    /// The tabs loading, and the address each loads.
    pub(super) loading: Mutex<BTreeMap<u32, String>>,
}

impl Fake {
    pub(super) fn go(&self, tab: u32, url: &str) {
        self.pages
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(tab, url.to_owned());
    }

    pub(super) fn reached(&self) -> Vec<(PageOwner, PageAccess)> {
        let asked = self.asked.lock().unwrap_or_else(|p| p.into_inner());
        asked
            .iter()
            .filter(|(_, _, r)| !matches!(r, BrowserRequest::Status | BrowserRequest::Tabs))
            .map(|(o, a, _)| (o.clone(), a.clone()))
            .collect()
    }

    /// The list: the person's tabs of [`MAIN`] when `mine`, and every agent's page.
    fn list(&self, mine: bool) -> Value {
        let pages = self.pages.lock().unwrap_or_else(|p| p.into_inner());
        let loading = self.loading.lock().unwrap_or_else(|p| p.into_inner());
        let mut tabs: Vec<Value> = pages
            .iter()
            .filter(|_| mine)
            .map(|(n, url)| {
                json!({ "id": format!("t{n}"), "page": { "tab": n }, "owner": "person",
                    "url": url, "title": "T", "favicon": null, "loading": loading.contains_key(n),
                    "loadingUrl": loading.get(n),
                    "active": *n == 1, "closed": false, "shares": [], "access": null })
            })
            .collect();
        tabs.push(json!({ "id": A, "page": { "conversation": A },
            "owner": { "conversation": A }, "url": "http://localhost/own", "title": "",
            "favicon": null, "loading": false, "active": false, "closed": false,
            "shares": [], "access": null, "loadError": "net::ERR_FAILED" }));
        let active = if mine { json!("t1") } else { Value::Null };
        json!({ "tabs": tabs, "active": active })
    }
}

/// The workspace whose person tabs the fake holds.
pub(super) const MAIN: &str = "main";

pub(super) fn slug(s: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(s).unwrap_or_else(|e| panic!("{e}"))
}

fn tabs_answer(list: Value) -> Result<BrowserAnswer, BrowserFailure> {
    serde_json::from_value(list)
        .map(BrowserAnswer::Tabs)
        .map_err(|e| BrowserFailure::Failed(e.to_string()))
}

#[async_trait]
impl BrowserSource for Fake {
    /// As the engine: the person's tabs are [`MAIN`]'s, and a call of another workspace sees
    /// none of them, each answered as a tab that is not there.
    async fn call_for(
        &self,
        _program: Option<std::path::PathBuf>,
        workspace: Option<&WorkspaceSlug>,
        owner: PageOwner,
        access: PageAccess,
        request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        if workspace == Some(&slug(MAIN)) {
            return self.call(owner, access, request).await;
        }
        let named = |text: &str| match TabRef::parse(text) {
            Ok(TabRef::Person(id)) => Some(id),
            _ => None,
        };
        match (&owner, &request) {
            (PageOwner::Tab(id), _) => Err(no_tab(*id)),
            (_, BrowserRequest::Tabs) => tabs_answer(self.list(false)),
            (_, BrowserRequest::TabClose(p)) if named(&p.tab).is_some() => {
                tabs_answer(self.list(false))
            }
            (_, BrowserRequest::TabActivate(p) | BrowserRequest::TabDuplicate(p)) => {
                match named(&p.tab) {
                    Some(id) => Err(no_tab(id)),
                    None => self.call(owner, access, request).await,
                }
            }
            _ => self.call(owner, access, request).await,
        }
    }

    async fn call(
        &self,
        owner: PageOwner,
        access: PageAccess,
        request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        self.asked.lock().unwrap_or_else(|p| p.into_inner()).push((
            owner.clone(),
            access,
            request.clone(),
        ));
        match (&owner, request) {
            (PageOwner::Tab(id), BrowserRequest::Status) => {
                let url = self
                    .pages
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .get(&id.0)
                    .cloned();
                let page = url.map(
                    |u| json!({ "url": u, "title": "T", "size": { "width": 1280, "height": 800 } }),
                );
                let status = json!({ "api": 1, "engine": null, "page": page });
                serde_json::from_value(status)
                    .map(BrowserAnswer::Status)
                    .map_err(|e| BrowserFailure::Failed(e.to_string()))
            }
            (_, BrowserRequest::Tabs) => tabs_answer(self.list(true)),
            (_, BrowserRequest::Click(_))
                if *self.hang_clicks.lock().unwrap_or_else(|p| p.into_inner()) =>
            {
                std::future::pending().await
            }
            _ => Err(BrowserFailure::Failed("the page did not answer".into())),
        }
    }
}

pub(super) struct Setup {
    pub(super) access: BrowserAccess,
    pub(super) fake: Arc<Fake>,
    pub(super) desk: Arc<ConfirmDesk>,
}

pub(super) fn plugin() -> PluginId {
    PluginId::parse("browser").unwrap_or_else(|e| panic!("{e}"))
}

pub(super) fn setup() -> Setup {
    let fake = Arc::new(Fake::default());
    fake.go(1, "https://a.test/home");
    fake.go(2, "https://b.test/page");
    let desk = Arc::new(ConfirmDesk::default());
    let callers = Callers::default();
    let d = desk.clone();
    let confirm = ConfirmAccess {
        desk: Arc::new(move || d.clone()),
        callers: callers.clone(),
        ws: slug(MAIN),
        plugin: plugin(),
        plugin_name: "Browser".into(),
        log: Arc::new(|_| {}),
        asking: Arc::default(),
    };
    let access = BrowserAccess {
        link: BrowserLink::new(fake.clone()),
        granted: Arc::new(|| true),
        person_granted: Arc::new(|| true),
        callers: callers.clone(),
        confirm: Some(confirm),
        // The setting's default.
        tell_sites: Arc::new(|| true),
        // A and B are this workspace's conversations, as stored.
        home: super::tests::homes(&[A, B]),
        workspace: Some(slug(MAIN)),
        ..Default::default()
    };
    Setup { access, fake, desk }
}

impl Setup {
    /// Registers the three callers: the person's view, and agents A and B.
    pub(super) fn callers(&self) -> Result<[Entered<'_>; 3], String> {
        let callers = &self.access.callers;
        Ok([
            callers.enter(VIEW, Caller::Person),
            callers.enter(AGENT_A, Caller::Tool(conversation(A)?, None)),
            callers.enter(AGENT_B, Caller::Tool(conversation(B)?, None)),
        ])
    }

    pub(super) async fn call(&self, serving: u64, method: &str, params: Value) -> Answer {
        answer(
            self.access.clone(),
            plugin(),
            method.into(),
            super::tests::relayed(Some(serving), params),
        )
        .await
    }

    pub(super) fn tabs(&self) -> &papote_core::plugin::browser::TabAccess {
        &self.access.link.origins.tabs
    }
}

pub(super) fn show((code, why): (i64, String)) -> String {
    format!("{code}: {why}")
}

pub(super) fn conv(id: &str) -> ConversationId {
    conversation(id).unwrap_or_else(|e| panic!("{e}"))
}

pub(super) fn message(answer: &Answer) -> String {
    match answer {
        Err((_, why)) => why.clone(),
        Ok(value) => format!("answered {value}"),
    }
}

#[tokio::test]
async fn an_agent_acts_only_on_a_tab_shared_with_it_at_a_level_that_allows_the_call()
-> Result<(), String> {
    let s = setup();
    let _callers = s.callers()?;
    let click = json!({ "tab": "t1", "selector": "#go" });
    let none = s.call(AGENT_A, "browser.click", click.clone()).await;
    assert!(
        message(&none).contains("no access to t1"),
        "{}",
        message(&none)
    );
    assert!(s.fake.reached().is_empty());

    s.tabs()
        .share(
            TabId(1),
            &conv(A),
            AccessLevel::Read,
            "a.test",
            ShareDuration::UntilStopped,
        )
        .map_err(|e| e.to_string())?;
    for (method, params) in [
        ("browser.click", click.clone()),
        (
            "browser.type",
            json!({ "tab": "t1", "selector": "#q", "text": "x" }),
        ),
        ("browser.press", json!({ "tab": "t1", "key": "Enter" })),
        (
            "browser.wheel",
            json!({ "tab": "t1", "x": 5, "y": 5, "deltaY": 100 }),
        ),
    ] {
        let refused = s.call(AGENT_A, method, params).await;
        assert!(
            message(&refused).contains("may only read t1"),
            "{method}: {}",
            message(&refused)
        );
    }
    let resize = s
        .call(
            AGENT_A,
            "browser.resize",
            json!({ "tab": "t1", "width": 800, "height": 600 }),
        )
        .await;
    assert!(message(&resize).contains("not available on the person's tab"));
    assert!(s.fake.reached().is_empty(), "nothing reached the page");

    let read = s
        .call(AGENT_A, "browser.read", json!({ "tab": "t1" }))
        .await;
    assert!(
        message(&read).contains("did not answer"),
        "{}",
        message(&read)
    );
    assert_eq!(
        s.fake.reached(),
        [(PageOwner::Tab(TabId(1)), PageAccess::lent("a.test", true))]
    );

    // Control, one conversation at a time.
    s.tabs()
        .share(
            TabId(1),
            &conv(A),
            AccessLevel::Control,
            "a.test",
            ShareDuration::UntilStopped,
        )
        .map_err(|e| e.to_string())?;
    let click_ok = s.call(AGENT_A, "browser.click", click.clone()).await;
    assert!(message(&click_ok).contains("did not answer"));
    let other = s
        .call(AGENT_B, "browser.read", json!({ "tab": "t1" }))
        .await;
    assert!(
        message(&other).contains("no access"),
        "another conversation has none"
    );
    assert!(
        s.tabs()
            .share(
                TabId(1),
                &conv(B),
                AccessLevel::Control,
                "a.test",
                ShareDuration::Turn
            )
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn a_tab_that_changed_site_ends_the_access_and_open_stays_on_the_site() -> Result<(), String>
{
    let s = setup();
    let _callers = s.callers()?;
    s.tabs()
        .share(
            TabId(1),
            &conv(A),
            AccessLevel::Control,
            "a.test",
            ShareDuration::UntilStopped,
        )
        .map_err(|e| e.to_string())?;
    let elsewhere = s
        .call(
            AGENT_A,
            "browser.open",
            json!({ "tab": "t1", "url": "https://c.test/" }),
        )
        .await;
    assert!(
        message(&elsewhere).contains("shared for a.test only"),
        "{}",
        message(&elsewhere)
    );
    assert!(s.fake.reached().is_empty());

    s.fake.go(1, "https://c.test/moved");
    let moved = s
        .call(AGENT_A, "browser.read", json!({ "tab": "t1" }))
        .await;
    assert!(
        message(&moved).contains("no longer on a.test"),
        "{}",
        message(&moved)
    );
    assert_eq!(s.tabs().level_of(&conv(A), TabId(1)), None);
    Ok(())
}

#[tokio::test]
async fn an_agent_names_its_own_page_or_a_shared_tab_never_another_agents() -> Result<(), String> {
    let s = setup();
    let _callers = s.callers()?;
    let own = s.call(AGENT_A, "browser.read", json!({ "tab": A })).await;
    assert!(message(&own).contains("did not answer"));
    assert_eq!(s.fake.reached()[0].0, PageOwner::Conversation(conv(A)));
    let theirs = s.call(AGENT_A, "browser.read", json!({ "tab": B })).await;
    assert!(message(&theirs).contains("another conversation's page"));
    let bad = s
        .call(AGENT_A, "browser.read", json!({ "tab": "tab one" }))
        .await;
    assert!(
        matches!(bad, Err((crate::rpc_codes::INVALID_PARAMS, _))),
        "{bad:?}"
    );
    Ok(())
}

#[tokio::test]
async fn the_person_lists_every_tab_with_its_shares_and_an_agent_only_its_own() -> Result<(), String>
{
    let s = setup();
    let _callers = s.callers()?;
    // A is this workspace's conversation: the view lists its page.
    let shared = s
        .call(
            VIEW,
            "browser.share",
            json!({ "tab": "t2", "conversation": A, "level": "read" }),
        )
        .await
        .map_err(show)?;
    let t2 = &shared["tabs"][1];
    assert_eq!(t2["id"], "t2");
    assert_eq!(t2["shares"][0]["level"], "read");
    assert_eq!(t2["shares"][0]["site"], "b.test");

    let all = s
        .call(VIEW, "browser.tabs", json!({}))
        .await
        .map_err(show)?;
    assert_eq!(all["tabs"].as_array().map(Vec::len), Some(3));
    assert_eq!(all["active"], "t1");
    assert_eq!(all["tabs"][2]["loadError"], "net::ERR_FAILED");
    assert_eq!(all["tabs"][0].get("loadError"), None, "absent when none");

    let mine = s
        .call(AGENT_A, "browser.tabs", json!({}))
        .await
        .map_err(show)?;
    let ids: Vec<&str> = mine["tabs"].as_array().map_or(vec![], |t| {
        t.iter().filter_map(|i| i["id"].as_str()).collect()
    });
    assert_eq!(ids, ["t2", A]);
    assert_eq!(mine["tabs"][0]["access"], "read");
    assert_eq!(mine["tabs"][1]["access"], "control");
    assert_eq!(mine["tabs"][1].get("loadError"), None, "the view's only");
    assert_eq!(mine["active"], Value::Null);
    let theirs = s
        .call(AGENT_B, "browser.tabs", json!({}))
        .await
        .map_err(show)?;
    assert_eq!(theirs["tabs"].as_array().map(Vec::len), Some(0));

    let stop = s
        .call(VIEW, "browser.unshare", json!({ "tab": "t2" }))
        .await
        .map_err(show)?;
    assert_eq!(stop["tabs"][1]["shares"], json!([]));
    Ok(())
}

#[tokio::test]
async fn only_the_person_manages_tabs_and_only_an_agent_asks_for_access() -> Result<(), String> {
    let s = setup();
    let _callers = s.callers()?;
    for (method, params) in [
        ("browser.tab_new", json!({})),
        ("browser.tab_close", json!({ "tab": "t1" })),
        (
            "browser.share",
            json!({ "tab": "t1", "conversation": A, "level": "control" }),
        ),
        ("browser.unshare", json!({ "tab": "t1" })),
    ] {
        let refused = s.call(AGENT_A, method, params).await;
        assert!(
            message(&refused).contains("only the person's view"),
            "{method}"
        );
    }
    let asked = s
        .call(
            VIEW,
            "browser.request_access",
            json!({ "tab": "t1", "level": "read", "reason": "why" }),
        )
        .await;
    assert!(message(&asked).contains("only an agent asks"));
    let about_blank = s
        .call(
            VIEW,
            "browser.share",
            json!({ "tab": "t9", "conversation": A, "level": "read" }),
        )
        .await;
    assert!(message(&about_blank).contains("t9 is not open"));
    Ok(())
}
