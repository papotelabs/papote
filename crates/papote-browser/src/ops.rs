//! What a request does on its page: open a URL, read it, wait for something in it.

use crate::active::when_active;
use crate::client::CdpError;
use crate::page::{Page, failed, lock};
use crate::scripts;
use papote_core::plugin::browser::{
    BrowserFailure, History, NavigateAction, OpenParams, Opened, PageState, ReadAnswer, ReadForm,
    ReadParams, ScrollContainer, Size, WaitForParams, WaitTarget, Waited,
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::Instant;

/// CDP's `Page.getNavigationHistory` answer as a [`History`], with the entries' ids in order
/// and the current entry's index.
pub(crate) fn history_of(list: &Value) -> (History, Vec<i64>, usize) {
    let entries = list
        .get("entries")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let ids: Vec<i64> = entries
        .iter()
        .map(|e| e.get("id").and_then(Value::as_i64).unwrap_or_default())
        .collect();
    let current = list
        .get("currentIndex")
        .and_then(Value::as_u64)
        .and_then(|i| usize::try_from(i).ok())
        .filter(|i| *i < entries.len())
        .unwrap_or(0);
    let text = |key: &str| {
        entries
            .get(current)
            .and_then(|e| e.get(key))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let history = History {
        url: text("url"),
        title: text("title"),
        can_go_back: current > 0,
        can_go_forward: current + 1 < entries.len(),
    };
    (history, ids, current)
}

/// How often `wait_for` looks again.
const POLL: Duration = Duration::from_millis(100);

/// The longest the person's own `open` waits for its navigation ([`Page::open`]): past it the
/// call answers and the page goes on loading, its tab saying so (`loading`, then `loadError`).
/// A slow or unreachable address would otherwise hold the call for its whole timeout, and with
/// it the tab's other calls, its close and every call of the plugin behind it.
pub(crate) const PERSON_SETTLE: Duration = Duration::from_secs(1);

/// How far an `open`'s navigation got when the call answers.
struct Navigated {
    /// The new document's loader id: `None` for a move within the same document, or a
    /// navigation the browser has not answered yet.
    loader: Option<String>,
    /// Whether it is still under way: only for the person's own `open`, past
    /// [`PERSON_SETTLE`].
    underway: bool,
}

impl Page {
    /// Opens `params.url` at `size`: writes the `localStorage` values before the document's
    /// scripts run, waits for its `load`, and reports where it ended up and what went wrong.
    ///
    /// The person's own `open` (an unrestricted page, nothing to write in `localStorage`) waits
    /// for no more than [`PERSON_SETTLE`]: a failure the browser tells by then is the call's,
    /// a later one is told by the tab's `loadError`, and the answer says where the page is
    /// when the call answers. An agent's `open` and a check always wait for the `load`.
    pub(crate) async fn open(
        &mut self,
        params: &OpenParams,
        size: Size,
    ) -> Result<Opened, BrowserFailure> {
        // Unrestricted: neither an agent's page (nor a check's) nor a tab lent to an agent.
        let persons = !self.limited() && self.shared_site().is_none();
        let settle = (persons && params.local_storage.is_empty()).then_some(PERSON_SETTLE);
        if size != self.size {
            self.resize(size).await?;
        }
        lock(&self.log).reset();
        let origin = scripts::storage_origin(&params.url);
        let script = match origin {
            Some(origin) if !params.local_storage.is_empty() => {
                let source = scripts::write_local_storage(&params.local_storage, &origin);
                let added = self
                    .call(
                        "Page.addScriptToEvaluateOnNewDocument",
                        json!({ "source": source }),
                    )
                    .await?;
                added
                    .get("identifier")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            }
            _ => None,
        };
        // The open's navigation, and its redirects, are judged by where it goes ([`crate::top`]).
        lock(&self.top).opening = crate::top::host_of(&params.url);
        let loaded = self.navigate(params, settle).await;
        lock(&self.top).opening = None;
        if let Some(identifier) = script {
            // Once only: a later document of the page is not written again.
            self.call(
                "Page.removeScriptToEvaluateOnNewDocument",
                json!({ "identifier": identifier }),
            )
            .await?;
        }
        let navigated = loaded?;
        let place = match navigated.underway {
            // Between documents a script may find no context: the history answers meanwhile.
            true => self.place_by_history().await?,
            false => self.place().await?,
        };
        let site = self.shared_site();
        let log = lock(&self.log);
        let loader = navigated.loader;
        Ok(Opened {
            url: place.url,
            status: loader.as_deref().and_then(|l| log.document_status(l)),
            title: place.title,
            size: self.size,
            problems: log.problems_in(site.as_deref()),
            // The engine's, not the page's: [`crate::Browser`] adds it.
            notice: None,
        })
    }

    /// Navigates and waits for the new document's `load`. With `settle`, waits no longer than
    /// that (nor than the open's timeout) and answers the navigation as under way past it.
    async fn navigate(
        &self,
        params: &OpenParams,
        settle: Option<Duration>,
    ) -> Result<Navigated, BrowserFailure> {
        let full = Duration::from_millis(u64::from(params.timeout_ms()));
        let timeout = settle.map_or(full, |s| s.min(full));
        let underway = |loader: Option<&str>| Navigated {
            loader: loader.map(str::to_owned),
            underway: true,
        };
        let started = Instant::now();
        let answer = self
            .client
            .call(
                Some(self.session()),
                "Page.navigate",
                json!({ "url": params.url }),
                timeout,
            )
            .await;
        let navigated = match answer {
            // The browser goes on with it; its late answer is dropped by the client.
            Err(CdpError::Timeout { .. }) if settle.is_some() => return Ok(underway(None)),
            other => other.map_err(failed)?,
        };
        if let Some(error) = navigated.get("errorText").and_then(Value::as_str) {
            // Refused by the origin rules (piece 4): the open itself, or a redirect of it.
            let blocked = error
                .contains("ERR_BLOCKED_BY_CLIENT")
                .then(|| lock(&self.log).last_blocked().cloned())
                .flatten();
            return Err(BrowserFailure::Failed(match blocked {
                Some((url, why)) => format!(
                    "could not open {}: the origin rules blocked {url}: {why}",
                    params.url
                ),
                None => format!("could not open {}: {error}", params.url),
            }));
        }
        let Some(loader) = navigated.get("loaderId").and_then(Value::as_str) else {
            return Ok(Navigated {
                loader: None,
                underway: false,
            });
        };
        let mut loads = self.loads.clone();
        let left = timeout.saturating_sub(started.elapsed());
        let waited = tokio::time::timeout(left, loads.wait_for(|l| l.iter().any(|x| x == loader)));
        match waited.await {
            Ok(Ok(_)) => Ok(Navigated {
                loader: Some(loader.to_owned()),
                underway: false,
            }),
            Ok(Err(_)) => Err(BrowserFailure::Failed(
                "the page closed while it loaded".into(),
            )),
            Err(_) if settle.is_some() => Ok(underway(Some(loader))),
            Err(_) => Err(BrowserFailure::Failed(format!(
                "{} did not finish loading within {} s; `read` and `logs` show how far it got",
                params.url,
                timeout.as_secs()
            ))),
        }
    }

    /// The page's address, title and size now.
    pub(crate) async fn place(&self) -> Result<PageState, BrowserFailure> {
        let place = self.evaluate(scripts::WHERE).await?;
        let text = |key: &str| {
            place
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Ok(PageState {
            url: text("url"),
            title: text("title"),
            size: self.size,
        })
    }

    /// [`Page::place`] for a caller that holds the tab ([`crate::Browser`]'s `status`): a
    /// script finds no context while a navigation to another site is pending, so past
    /// [`PERSON_SETTLE`] the history answers instead, whose title may be the address.
    pub(crate) async fn place_now(&self) -> Result<PageState, BrowserFailure> {
        match tokio::time::timeout(PERSON_SETTLE, self.place()).await {
            Ok(place) => place,
            Err(_) => self.place_by_history().await,
        }
    }

    /// The page's address and title as its history has them: what answers between documents.
    async fn place_by_history(&self) -> Result<PageState, BrowserFailure> {
        let history = self.history().await?;
        Ok(PageState {
            url: history.url,
            title: history.title,
            size: self.size,
        })
    }

    /// Where the page is in its history: the browser's own entries, read while a document loads.
    pub(crate) async fn history(&self) -> Result<History, BrowserFailure> {
        let list = self.call("Page.getNavigationHistory", json!({})).await?;
        Ok(history_of(&list).0)
    }

    /// CDP's `Page.getNavigationHistory`, once the page restored by Back or Forward is active:
    /// for [`Page::navigate_by`], whose answer follows a move in the history.
    async fn navigation_history(&self) -> Result<Value, BrowserFailure> {
        when_active(|| self.call("Page.getNavigationHistory", json!({}))).await
    }

    /// Back, Forward, Reload or Stop, answered once the browser took it (not after `load`);
    /// Back with no entry before, or Forward with none after, does nothing.
    pub(crate) async fn navigate_by(
        &self,
        action: NavigateAction,
    ) -> Result<History, BrowserFailure> {
        match action {
            NavigateAction::Back | NavigateAction::Forward => {
                let list = self.navigation_history().await?;
                let (_, entries, current) = history_of(&list);
                let to = match action {
                    NavigateAction::Back => current.checked_sub(1),
                    _ => Some(current + 1),
                };
                if let Some(id) = to.and_then(|i| entries.get(i)).copied() {
                    let entry = json!({ "entryId": id });
                    when_active(|| self.call("Page.navigateToHistoryEntry", entry.clone())).await?;
                }
            }
            NavigateAction::Reload => {
                self.call("Page.reload", json!({})).await?;
            }
            NavigateAction::Stop => {
                self.call("Page.stopLoading", json!({})).await?;
            }
        }
        Ok(history_of(&self.navigation_history().await?).0)
    }

    /// The page in the form asked.
    pub(crate) async fn read(&self, params: &ReadParams) -> Result<ReadAnswer, BrowserFailure> {
        let place = self.place().await?;
        let mut answer = ReadAnswer {
            url: place.url,
            title: place.title,
            form: params.form,
            text: String::new(),
            containers: Vec::new(),
            truncated: false,
        };
        match params.form {
            ReadForm::Text => {
                let value = self
                    .evaluate(&scripts::text_of(params.selector.as_deref()))
                    .await?;
                let Some(text) = value.as_str() else {
                    let selector = params.selector.as_deref().unwrap_or("body");
                    return Err(BrowserFailure::Failed(format!(
                        "no element matches {selector:?}"
                    )));
                };
                (answer.text, answer.truncated) = scripts::cut_text(text.to_owned());
            }
            ReadForm::Accessibility => {
                let tree = self.call("Accessibility.getFullAXTree", json!({})).await?;
                let nodes = tree.get("nodes").and_then(Value::as_array);
                (answer.text, answer.truncated) =
                    scripts::ax_outline(nodes.map(Vec::as_slice).unwrap_or_default());
            }
            ReadForm::Scroll => {
                let value = self.evaluate(&scripts::scroll_containers()).await?;
                answer.containers = serde_json::from_value::<Vec<ScrollContainer>>(value)
                    .map_err(|e| BrowserFailure::Failed(format!("unreadable containers: {e}")))?;
            }
        }
        Ok(answer)
    }

    /// Waits until the text or the element is there, looking every 100 ms.
    pub(crate) async fn wait_for(&self, params: &WaitForParams) -> Result<Waited, BrowserFailure> {
        let script = match &params.target {
            WaitTarget::Text(text) => scripts::has_text(text),
            WaitTarget::Selector(selector) => scripts::has_element(selector),
        };
        let timeout = Duration::from_millis(u64::from(params.timeout_ms()));
        let started = Instant::now();
        loop {
            match self.evaluate(&script).await {
                Ok(Value::Bool(true)) => {
                    let waited_ms = started.elapsed().as_millis();
                    return Ok(Waited {
                        waited_ms: u32::try_from(waited_ms).unwrap_or(u32::MAX),
                    });
                }
                // A bad selector never matches: say so now rather than at the timeout.
                Err(e) if matches!(params.target, WaitTarget::Selector(_)) && is_syntax(&e) => {
                    return Err(e);
                }
                // Not there yet, or the page is between documents.
                _ => {}
            }
            // A tab lent for a site that left it waits no more ([`crate::site_watch`]).
            if self.sites.left() {
                return Err(BrowserFailure::Failed(
                    "the tab left the site it is shared for".into(),
                ));
            }
            if started.elapsed() >= timeout {
                let what = match &params.target {
                    WaitTarget::Text(text) => format!("the text {text:?}"),
                    WaitTarget::Selector(selector) => format!("an element matching {selector:?}"),
                };
                return Err(BrowserFailure::Failed(format!(
                    "{what} did not appear within {} ms",
                    params.timeout_ms()
                )));
            }
            tokio::time::sleep(POLL).await;
        }
    }
}

/// Whether `failure` is a selector the page could not parse.
fn is_syntax(failure: &BrowserFailure) -> bool {
    failure.to_string().contains("is not a valid selector")
}
