//! **Stop sharing** while an agent's call waits on the shared tab, end to end: the agent's
//! `wait_for` holds the plugin's component (it serves one message at a time) for up to its
//! 60 s, yet the Browser tab's tab list and **Stop sharing** answer at once, the share is
//! revoked, and the agent's wait ends with the words that its access ended. The tab's calls that
//! only relay a request to Papote are answered by the runner beside the component, the host
//! checking them as it checks the component's (wiki: Plugin system › Runtime, view relays).

// A failed unwrap here is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod common;

use common::{Agent, host_over, runner, serve, view};
use papote_browser::{Browser, BrowserService, EngineConfig};
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, PageAccess, PageOwner,
};
use papote_core::plugin::confirm_ask::{ConfirmAskAnswer, ConfirmAskDecision, ConfirmDesk};
use papote_core::plugin::names::PluginId;
use serde_json::json;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;

type Answered<'a> =
    Pin<Box<dyn Future<Output = Result<BrowserAnswer, BrowserFailure>> + Send + 'a>>;

/// The core's browser, telling the test when a `wait_for` reaches it: the agent's call is then
/// inside the engine, the component waiting on it.
struct Watched {
    browser: Arc<Browser>,
    waits: watch::Sender<u64>,
}

impl Watched {
    fn saw(&self, request: &BrowserRequest) {
        if matches!(request, BrowserRequest::WaitFor(_)) {
            self.waits.send_modify(|n| *n += 1);
        }
    }
}

// Written out as `async_trait` expands it: this crate does not depend on the macro.
impl BrowserSource for Watched {
    fn call<'a, 'b>(
        &'a self,
        owner: PageOwner,
        access: PageAccess,
        request: BrowserRequest,
    ) -> Answered<'b>
    where
        'a: 'b,
        Self: 'b,
    {
        self.saw(&request);
        self.browser.call(owner, access, request)
    }

    fn call_for<'a, 'b>(
        &'a self,
        program: Option<PathBuf>,
        owner: PageOwner,
        access: PageAccess,
        request: BrowserRequest,
    ) -> Answered<'b>
    where
        'a: 'b,
        Self: 'b,
    {
        self.saw(&request);
        self.browser.call_for(program, owner, access, request)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_sharing_ends_an_agents_wait_in_flight_at_once() {
    assert!(
        runner().exists(),
        "build the runner first: {}",
        runner().display()
    );
    let lab = tempfile::tempdir().unwrap();
    let browser = Arc::new(Browser::new(BrowserService::new(EngineConfig::new(
        &lab.path().join("app"),
    ))));
    let (waits, mut seen) = watch::channel(0u64);
    let watched = Arc::new(Watched {
        browser: browser.clone(),
        waits,
    });
    let desk = Arc::new(ConfirmDesk::default());
    let host = host_over(lab.path(), watched);
    host.set_confirm_desk(desk.clone());
    let conversation = ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8GD").unwrap();
    let pump = desk.pump(&conversation, &PluginId::parse("browser").unwrap());
    let agent = Agent { host, conversation };
    let site = serve().await;

    // The person opens the page in a tab of their own and lends it to the agent to read.
    let opened = view(
        &agent.host,
        "shell.tab:browser",
        "page.tab_new",
        json!({ "url": format!("{site}/") }),
    )
    .await
    .unwrap();
    let tab = opened["id"].as_str().expect("the tab's id").to_owned();
    let ask = json!({ "tab": tab, "level": "read", "reason": "wait for the page" });
    let allow = async {
        pump.next().await.answer(ConfirmAskAnswer {
            decision: ConfirmAskDecision::Confirmed,
            choice: Some("once".into()),
            options: None,
            reason: None,
            unattended: false,
        });
    };
    let (granted, ()) = tokio::join!(agent.call("request_access", ask), allow);
    assert!(!granted.is_error, "{}", granted.content);

    // The agent waits for a text the page never shows, as long as a wait may.
    let wait = json!({ "tab": tab, "text": "never shown", "timeoutMs": 60_000 });
    let waiting = agent.call("wait_for", wait);
    let shares_of = |list: &serde_json::Value| {
        let tabs = list["tabs"].as_array().cloned().unwrap_or_default();
        tabs.into_iter()
            .find(|t| t["id"] == tab.as_str())
            .map(|t| t["shares"].clone())
    };
    let person = async {
        // The wait reached the engine: the agent's call holds the component now.
        seen.wait_for(|n| *n > 0).await.unwrap();
        // The tab list answers meanwhile, the share still on it; then Stop sharing.
        let listed = view(&agent.host, "shell.tab:browser", "page.tabs", json!({})).await;
        let listed = listed.expect("the tab list answered while the agent waits");
        assert_eq!(
            shares_of(&listed).and_then(|s| s.as_array().map(Vec::len)),
            Some(1),
            "{listed}"
        );
        let stopped = view(
            &agent.host,
            "shell.tab:browser",
            "page.unshare",
            json!({ "tab": tab }),
        )
        .await;
        stopped.expect("Stop sharing answered while the agent waits")
    };
    // Bounded, so a regression fails here rather than hanging: the wait would end on its own at
    // 60 s with other words, and a view call behind it is given up at 15 s.
    let (waited, unshared) = tokio::time::timeout(Duration::from_secs(90), async {
        tokio::join!(waiting, person)
    })
    .await
    .expect("the agent's wait and Stop sharing ended");
    assert_eq!(shares_of(&unshared), Some(json!([])), "{unshared}");
    // Ended by the revocation, not by its own 60 s: it was in flight when the share went.
    assert!(
        waited.is_error
            && waited.content.contains("was revoked while the call ran")
            && waited.content.contains("the access ended"),
        "{}",
        waited.content
    );
    // And the agent holds nothing now.
    let after = agent.call("read", json!({ "tab": tab })).await;
    assert!(
        after.is_error && after.content.contains(&format!("no access to {tab}")),
        "{}",
        after.content
    );

    drop(pump);
    browser.service().stop().await.unwrap();
}
