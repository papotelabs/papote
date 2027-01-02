//! A person's tab lent to an agent answers for the shared site only (wiki: Browser plugin ›
//! Sharing a tab). The host checks the tab's site before it sends the call, but the tab can
//! move between that check and the act (the person browses, the page moves itself, the agent's
//! own click leaves the site), or during it (`wait_for` may last a minute). So the engine checks
//! again, under the tab's slot lock, around each call of an agent on a lent tab:
//!
//! - **before** the act, the site of the tab's current history entry (the browser's own, which
//!   changes at a commit): another site refuses the call, which never runs;
//! - **during** it, each main-frame commit the page's events tell: one to another site marks
//!   the call as having left ([`SiteWatch::left`]), and `wait_for` ends on it;
//! - **after** it, the current entry again, then every event the browser sent up to that answer
//!   (a marker put behind them, [`SiteWatch::settle`]): a call whose tab showed another site at
//!   any moment has its answer dropped, so no text, title, address or picture of that site
//!   reaches the agent. A screenshot it took is deleted.
//!
//! The refusal names the shared site only, never the one the tab is on.

use crate::client::{CALL_TIMEOUT, CdpClient, Event};
use crate::page::{Page, lock};
use papote_core::plugin::browser::{BrowserAnswer, BrowserFailure, site_of};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

/// The method of the marker [`SiteWatch::settle`] puts in the page's events: no CDP event has a
/// method of this domain.
const MARKER: &str = "Papote.settled";

/// The site an agent's call on a lent tab is watched for, and whether the tab left it.
#[derive(Debug)]
struct Watched {
    site: String,
    left: bool,
}

#[derive(Debug)]
struct Inner {
    watched: Mutex<Option<Watched>>,
    /// The last marker the page's event task reached.
    reached: watch::Sender<u64>,
    next: AtomicU64,
}

/// One page's watch of its main frame's site, shared by the page and its event task.
#[derive(Debug, Clone)]
pub(crate) struct SiteWatch {
    inner: Arc<Inner>,
}

impl Default for SiteWatch {
    fn default() -> Self {
        Self {
            inner: Arc::new(Inner {
                watched: Mutex::new(None),
                reached: watch::channel(0).0,
                next: AtomicU64::new(0),
            }),
        }
    }
}

impl SiteWatch {
    /// From now on, a main-frame commit to another site than `site` marks the tab as left.
    pub(crate) fn watch(&self, site: &str) {
        *lock(&self.inner.watched) = Some(Watched {
            site: site.to_owned(),
            left: false,
        });
    }

    /// The call is over: commits are no longer judged.
    pub(crate) fn unwatch(&self) {
        lock(&self.inner.watched).take();
    }

    /// Whether the main frame committed a document of another site since [`SiteWatch::watch`].
    pub(crate) fn left(&self) -> bool {
        lock(&self.inner.watched).as_ref().is_some_and(|w| w.left)
    }

    /// Takes `event` of the page into account, in the page's event task: a main-frame commit
    /// is judged, a marker reached. `true` for a marker, which is no event of the browser's.
    pub(crate) fn on_event(&self, event: &Event, main_frame: &str) -> bool {
        match event.method.as_str() {
            MARKER => {
                let n = event.params.get("n").and_then(Value::as_u64).unwrap_or(0);
                self.inner
                    .reached
                    .send_modify(|reached| *reached = n.max(*reached));
                true
            }
            "Page.frameNavigated" => {
                let frame = &event.params["frame"];
                let main = frame.get("parentId").is_none()
                    && frame.get("id").and_then(Value::as_str) == Some(main_frame);
                if main && let Some(watched) = lock(&self.inner.watched).as_mut() {
                    let url = frame.get("url").and_then(Value::as_str).unwrap_or_default();
                    watched.left |= site_of(url).as_deref() != Some(watched.site.as_str());
                }
                false
            }
            _ => false,
        }
    }

    /// Waits until the page's event task has taken in every event the browser sent before
    /// now: a marker is put behind them ([`CdpClient::inject`]) and waited for.
    pub(crate) async fn settle(
        &self,
        client: &CdpClient,
        session: &str,
    ) -> Result<(), BrowserFailure> {
        let n = self.inner.next.fetch_add(1, Ordering::SeqCst) + 1;
        let mut reached = self.inner.reached.subscribe();
        let marker = Event {
            method: MARKER.into(),
            params: json!({ "n": n }),
        };
        if !client.inject(session, marker) {
            return Err(closed());
        }
        match tokio::time::timeout(CALL_TIMEOUT, reached.wait_for(|r| *r >= n)).await {
            Ok(Ok(_)) => Ok(()),
            _ => Err(closed()),
        }
    }
}

fn closed() -> BrowserFailure {
    BrowserFailure::Failed("the tab closed during the call".into())
}

/// Why a call on a tab lent for `site` does not run: the tab is elsewhere now.
fn elsewhere(site: &str) -> BrowserFailure {
    BrowserFailure::Failed(format!(
        "the tab is no longer on {site}, the site it is shared for: the call did not run, and \
         the share covers {site} only"
    ))
}

/// Why the answer of a call on a tab lent for `site` is dropped: the tab left it meanwhile.
fn left(site: &str) -> BrowserFailure {
    BrowserFailure::Failed(format!(
        "the tab left {site}, the site it is shared for, during the call: its answer is \
         dropped, and the share covers {site} only"
    ))
}

/// `Ok` when `url`, where a tab lent for `site` is, is on `site`; else the refusal, which
/// names nothing of `url`.
pub(crate) fn on(site: &str, url: &str) -> Result<(), BrowserFailure> {
    match site_of(url).as_deref() == Some(site) {
        true => Ok(()),
        false => Err(elsewhere(site)),
    }
}

/// Whether the tab's current history entry is on `site`.
async fn on_site(page: &Page, site: &str) -> Result<bool, BrowserFailure> {
    let url = page.history().await?.url;
    Ok(site_of(&url).as_deref() == Some(site))
}

/// Before an agent's call on a tab lent for `site`: watches its commits from now on, and
/// refuses when the tab is not on `site` now.
pub(crate) async fn before(page: &Page, site: &str) -> Result<(), BrowserFailure> {
    page.sites.watch(site);
    match on_site(page, site).await {
        Ok(true) => Ok(()),
        Ok(false) => {
            page.sites.unwatch();
            Err(elsewhere(site))
        }
        Err(e) => {
            page.sites.unwatch();
            Err(e)
        }
    }
}

/// After the call: `answer` when the tab stayed on `site` all along, else the refusal, a
/// screenshot the call took deleted. A page the call replaced (none watched) is judged by
/// where it is.
pub(crate) async fn after(
    page: &Page,
    site: &str,
    answer: Result<BrowserAnswer, BrowserFailure>,
) -> Result<BrowserAnswer, BrowserFailure> {
    let stayed = match on_site(page, site).await {
        Ok(true) => page
            .sites
            .settle(&page.client, page.session())
            .await
            .map(|()| !page.sites.left()),
        other => other,
    };
    page.sites.unwatch();
    let refusal = match stayed {
        Ok(true) => return answer,
        Ok(false) => left(site),
        // Where the tab is cannot be told (it closed): nothing of the call is given either.
        Err(e) => e,
    };
    if let Ok(BrowserAnswer::Screenshot(shot)) = &answer {
        let _ = tokio::fs::remove_file(&shot.path).await;
    }
    Err(refusal)
}

#[cfg(test)]
#[path = "site_watch_tests.rs"]
mod tests;
