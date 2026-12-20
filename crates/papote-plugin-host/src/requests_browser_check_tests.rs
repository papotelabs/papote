//! `browser.check` as the host answers a runner: any view of a plugin granted the browser,
//! `browser.person` or not; only http and https to a local or listed host, any other refused
//! at once with nothing held for the person; one check at a time; the whole call bounded; no
//! owner's page asked for anything.

use super::tests::{A, conversation, relayed, runner_full};
use super::*;
use crate::callers::Caller;
use crate::requests::PlainRequests;
use async_trait::async_trait;
use papote_core::plugin::browser::{
    BrowserSource, CheckParams, Checked, OriginDesk, PageAccess, Problems,
};
use papote_core::plugin::view_ref::ViewRef;
use serde_json::json;
use std::sync::Mutex;
use tokio::sync::Notify;

/// How the fake engine answers a check.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// At once, 200.
    Answer,
    /// Never.
    Hang,
    /// Once [`Checker::release`] is woken.
    Gated,
}

/// A fake engine: records the checks and any page call (which a check must never make).
struct Checker {
    mode: Mode,
    checks: Mutex<Vec<(OriginRules, CheckParams)>>,
    page_calls: Mutex<Vec<PageOwner>>,
    entered: Notify,
    release: Notify,
}

impl Checker {
    fn new(mode: Mode) -> Arc<Self> {
        Arc::new(Self {
            mode,
            checks: Mutex::default(),
            page_calls: Mutex::default(),
            entered: Notify::new(),
            release: Notify::new(),
        })
    }

    fn checks(&self) -> Vec<(OriginRules, CheckParams)> {
        self.checks
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    fn page_calls(&self) -> usize {
        self.page_calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .len()
    }
}

#[async_trait]
impl BrowserSource for Checker {
    async fn call(
        &self,
        owner: PageOwner,
        _access: PageAccess,
        _request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        self.page_calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(owner);
        Err(BrowserFailure::Failed("not a page call".into()))
    }

    async fn check(
        &self,
        rules: OriginRules,
        params: CheckParams,
    ) -> Result<Checked, BrowserFailure> {
        let url = params.url.clone();
        self.checks
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((rules, params));
        self.entered.notify_one();
        match self.mode {
            Mode::Answer => {}
            Mode::Hang => std::future::pending::<()>().await,
            Mode::Gated => self.release.notified().await,
        }
        Ok(Checked {
            url,
            status: Some(200),
            elapsed_ms: 12,
            title: "Up".into(),
            problems: Problems::default(),
            thumbnail: None,
        })
    }
}

/// A runner granted `browser` but not `browser.person`, its workspace listing
/// `status.example.com`, served by `checker` through a link sharing `desk`.
fn runner(
    checker: &Arc<Checker>,
    desk: &Arc<OriginDesk>,
    callers: &Callers,
    allowed: &[&str],
) -> Result<PlainRequests, String> {
    let link = BrowserLink::new(checker.clone()).with_origins(desk.clone());
    runner_full(link, (true, false), callers, allowed, None)
}

/// A view that does not act for the person, as a Dashboard panel is.
fn panel() -> Result<Caller, String> {
    Ok(Caller::View(Some(ViewRef::parse("shell.tab:notes")?)))
}

fn check(url: &str) -> Value {
    json!({ "url": url })
}

#[tokio::test]
async fn a_view_checks_a_local_or_listed_host_without_the_persons_page() -> Result<(), String> {
    let checker = Checker::new(Mode::Answer);
    let desk = Arc::new(OriginDesk::default());
    // Lent to a conversation: a check never borrows what an agent was allowed.
    desk.lend(&conversation(A)?, "lent.example.com");
    let callers = Callers::default();
    let requests = runner(&checker, &desk, &callers, &["status.example.com"])?;
    let _panel = callers.enter(1, panel()?);
    let _unnamed = callers.enter(2, Caller::View(None));
    let _person = callers.enter(3, Caller::Person);
    for (serving, url) in [
        (1, "http://localhost:1420/"),
        (2, "https://status.example.com/health"),
        (3, "http://[::1]:8080/"),
    ] {
        let answer = requests("browser.check".into(), relayed(Some(serving), check(url))).await;
        assert_eq!(
            answer,
            Ok(
                json!({ "url": url, "status": 200, "elapsedMs": 12, "title": "Up",
                "problems": { "consoleErrors": 0, "exceptions": 0, "failedRequests": 0,
                              "blockedRequests": 0 } })
            ),
            "{url}"
        );
    }
    let checks = checker.checks();
    assert_eq!(checks.len(), 3);
    let rules = &checks[0].0;
    assert_eq!(
        rules.check_open("https://lent.example.com/"),
        Verdict::Ask("lent.example.com".into())
    );
    assert_eq!(checker.page_calls(), 0, "no owner's page was asked for");
    Ok(())
}

#[tokio::test]
async fn another_host_is_refused_at_once_with_nothing_held() -> Result<(), String> {
    let checker = Checker::new(Mode::Answer);
    let desk = Arc::new(OriginDesk::default());
    let callers = Callers::default();
    let requests = runner(&checker, &desk, &callers, &["status.example.com"])?;
    // An agent's call of the plugin under way: an `open` it made would be held on it.
    let ticket = desk.begin(&conversation(A)?, &PluginId::parse("browser")?);
    let _panel = callers.enter(1, panel()?);
    for (url, why) in [
        ("https://example.org/", "example.org is not checked"),
        ("http://192.168.1.10/", "private network address"),
    ] {
        let answer = requests("browser.check".into(), relayed(Some(1), check(url))).await;
        assert!(
            matches!(&answer, Err((REFUSED, m)) if m.starts_with("browser.check: ") && m.contains(why)),
            "{url}: {answer:?}"
        );
    }
    assert!(ticket.take().is_none(), "nothing held for a card");
    assert!(checker.checks().is_empty());
    Ok(())
}

#[tokio::test]
async fn only_http_and_https_are_checked() -> Result<(), String> {
    let checker = Checker::new(Mode::Answer);
    let desk = Arc::new(OriginDesk::default());
    let callers = Callers::default();
    let requests = runner(&checker, &desk, &callers, &["file:"])?;
    let _panel = callers.enter(1, panel()?);
    for url in [
        "file:///C:/Windows/win.ini",
        "ftp://localhost/",
        "about:blank",
    ] {
        let answer = requests("browser.check".into(), relayed(Some(1), check(url))).await;
        assert!(
            matches!(&answer, Err((REFUSED, m)) if m.contains("not an http or https address")),
            "{url}: {answer:?}"
        );
    }
    let bad = requests(
        "browser.check".into(),
        relayed(Some(1), json!({ "url": 7 })),
    )
    .await;
    assert!(matches!(&bad, Err((INVALID_PARAMS, _))), "{bad:?}");
    assert!(checker.checks().is_empty());
    Ok(())
}

#[tokio::test]
async fn the_whole_check_is_bounded_and_frees_its_turn() -> Result<(), String> {
    let checker = Checker::new(Mode::Hang);
    let desk = Arc::new(OriginDesk::default());
    let callers = Callers::default();
    let requests = runner(&checker, &desk, &callers, &[])?;
    let _panel = callers.enter(1, panel()?);
    let params = json!({ "url": "http://localhost:9/", "timeoutMs": 50 });
    for _ in 0..2 {
        let answer = requests("browser.check".into(), relayed(Some(1), params.clone())).await;
        assert!(
            matches!(&answer, Err((REFUSED, m)) if m.contains("did not answer within 50 ms")),
            "{answer:?}"
        );
    }
    assert_eq!(
        checker.checks().len(),
        2,
        "the turn came back after the timeout"
    );
    Ok(())
}

#[tokio::test]
async fn one_check_at_a_time() -> Result<(), String> {
    let checker = Checker::new(Mode::Gated);
    let desk = Arc::new(OriginDesk::default());
    let callers = Callers::default();
    let requests = runner(&checker, &desk, &callers, &[])?;
    let _panel = callers.enter(1, panel()?);
    let entered = checker.entered.notified();
    let first = tokio::spawn(requests(
        "browser.check".into(),
        relayed(Some(1), check("http://localhost/")),
    ));
    entered.await;
    let second = requests(
        "browser.check".into(),
        relayed(Some(1), check("http://localhost/")),
    )
    .await;
    assert!(
        matches!(&second, Err((REFUSED, m)) if m.contains("another check")),
        "{second:?}"
    );
    checker.release.notify_one();
    let first = first.await.map_err(|e| e.to_string())?;
    assert!(first.is_ok(), "{first:?}");
    Ok(())
}

#[tokio::test]
async fn an_agent_or_no_caller_is_refused() -> Result<(), String> {
    let checker = Checker::new(Mode::Answer);
    let desk = Arc::new(OriginDesk::default());
    let callers = Callers::default();
    let requests = runner(&checker, &desk, &callers, &[])?;
    let _tool = callers.enter(1, Caller::Tool(conversation(A)?, None));
    let agent = requests(
        "browser.check".into(),
        relayed(Some(1), check("http://localhost/")),
    )
    .await;
    assert!(
        matches!(&agent, Err((REFUSED, m)) if m.contains("views only")),
        "{agent:?}"
    );
    let timer = requests(
        "browser.check".into(),
        relayed(None, check("http://localhost/")),
    )
    .await;
    assert!(
        matches!(&timer, Err((REFUSED, m)) if m.contains("one of its views")),
        "{timer:?}"
    );
    assert!(checker.checks().is_empty());
    Ok(())
}
