//! The person's tabs on the engine's pages: list, open, close, activate, duplicate, and the page
//! of an ended conversation kept as a tab ([`Browser::adopt_page`]); and the agents' pages open
//! now ([`Browser::agent_pages`]).
//!
//! The list never waits for a page that an agent's call holds: it answers what was last read of
//! it ([`crate::tabs::Seen`]), so a tab does not flicker while an agent acts on it.

use crate::on_page::{OnPage, TabOp};
use crate::page::{Page, lock};
use crate::pages::Browser;
use crate::tabs::Seen;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::browser::{
    AgentPage, AgentPages, BrowserAnswer, BrowserFailure, MAX_URL, OpenParams, PageAccess,
    PageOwner, TabId, TabInfo, TabList, TabRef, no_tab, nothing_to_duplicate,
};
use std::time::Duration;

/// How long the list waits for a page's icon: a page that does not answer has none.
const FAVICON_WAIT: Duration = Duration::from_millis(400);

/// The script that finds a page's icon: the one it names, else `/favicon.ico` of its site.
const FAVICON: &str = "(function () { \
    const link = document.querySelector('link[rel~=\"icon\" i]'); \
    if (link && link.href) return link.href; \
    return location.protocol.startsWith('http') ? location.origin + '/favicon.ico' : null; })()";

impl Page {
    /// What the page looks like now, for the list. `None` when the browser would not tell.
    async fn look(&self) -> Option<Seen> {
        let history = self.history().await.ok()?;
        let loading = self.navigations.borrow().loading;
        let favicon = match loading {
            true => None,
            false => tokio::time::timeout(FAVICON_WAIT, self.evaluate(FAVICON))
                .await
                .ok()
                .and_then(Result::ok)
                .and_then(|v| v.as_str().map(str::to_owned)),
        };
        let (load_error, loading_url) = {
            let error = lock(&self.load_error);
            (error.shown(), error.loading_url().filter(|_| loading))
        };
        Some(Seen {
            url: history.url,
            title: history.title,
            favicon,
            loading,
            load_error,
            loading_url,
        })
    }
}

impl Browser {
    /// Does what the person asked of the tabs of workspace `ws`: another workspace's tab is
    /// answered as one that is not there.
    pub(crate) async fn tab_op(
        &self,
        ws: Option<&WorkspaceSlug>,
        op: TabOp,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        match op {
            TabOp::List => Ok(BrowserAnswer::Tabs(self.tab_list(ws).await)),
            TabOp::New(params) => self
                .new_tab(ws, params.url, None)
                .await
                .map(BrowserAnswer::Tab),
            TabOp::Close(params) => {
                self.close_tab(ws, tab_ref(&params.tab)?).await;
                Ok(BrowserAnswer::Tabs(self.tab_list(ws).await))
            }
            TabOp::Activate(params) => {
                match tab_ref(&params.tab)? {
                    TabRef::Person(id) if self.tabs.activate(ws, id) => {}
                    TabRef::Person(id) => return Err(no_tab(id)),
                    TabRef::Agent(_) => {
                        return Err(BrowserFailure::Invalid(
                            "an agent's page is watched, not activated: stream it by its conversation"
                                .into(),
                        ));
                    }
                }
                Ok(BrowserAnswer::Tabs(self.tab_list(ws).await))
            }
            TabOp::Duplicate(params) => {
                let from = tab_ref(&params.tab)?;
                let url = self.url_of(ws, &from).await?;
                let after = match from {
                    TabRef::Person(id) => Some(id),
                    TabRef::Agent(_) => None,
                };
                // The copy is the workspace's that asked: the tab it came from is its own.
                self.new_tab(ws, Some(url), after)
                    .await
                    .map(BrowserAnswer::Tab)
            }
        }
    }

    /// The tabs: `ws`'s, in order, then every conversation's open page (the host keeps those of
    /// `ws`'s conversations).
    pub(crate) async fn tab_list(&self, ws: Option<&WorkspaceSlug>) -> TabList {
        let (order, active) = self.tabs.snapshot(ws);
        let mut tabs = Vec::new();
        for id in order {
            tabs.push(self.tab_info(&PageOwner::Tab(id), active == Some(id)).await);
        }
        let mut agents: Vec<PageOwner> = lock(&self.slots)
            .keys()
            .filter(|o| matches!(o, PageOwner::Conversation(_)))
            .cloned()
            .collect();
        agents.sort_by_key(ToString::to_string);
        for owner in agents {
            let info = self.tab_info(&owner, false).await;
            // A conversation's slot with no page (closed, or never opened) is no tab.
            if !info.closed {
                tabs.push(info);
            }
        }
        TabList {
            tabs,
            active: active.map(|id| id.to_string()),
        }
    }

    /// Every conversation's open page, by conversation id (piece 13). A page busy with its
    /// agent's call is listed without waiting for it, its address unknown (empty) meanwhile;
    /// the address is read from the browser's history, which answers while a page loads.
    /// Every conversation's: the host keeps those of the asking workspace.
    pub(crate) async fn agent_pages(&self) -> AgentPages {
        let slots: Vec<_> = lock(&self.slots)
            .iter()
            .filter_map(|(owner, slot)| match owner {
                PageOwner::Conversation(id) => Some((id.clone(), slot.clone())),
                PageOwner::Person | PageOwner::Tab(_) => None,
            })
            .collect();
        let mut pages = Vec::new();
        for (conversation, slot) in slots {
            let Ok(mut slot) = slot.try_lock() else {
                pages.push(AgentPage {
                    conversation,
                    url: String::new(),
                    title: String::new(),
                });
                continue;
            };
            let Some(page) = slot.open_page() else {
                continue;
            };
            let (url, title) = match page.history().await {
                Ok(h) => (h.url, h.title),
                Err(_) => (String::new(), String::new()),
            };
            pages.push(AgentPage {
                conversation,
                url,
                title,
            });
        }
        pages.sort_by(|a, b| a.conversation.to_string().cmp(&b.conversation.to_string()));
        AgentPages { pages }
    }

    async fn tab_info(&self, owner: &PageOwner, active: bool) -> TabInfo {
        let slot = lock(&self.slots).get(owner).cloned();
        let mut seen = self.tabs.last_seen(owner);
        let mut closed = false;
        if let Some(Ok(mut slot)) = slot.as_ref().map(|s| s.try_lock()) {
            match slot.open_page() {
                Some(page) => {
                    if let Some(now) = page.look().await {
                        seen = now;
                    }
                }
                None => {
                    closed = slot.closed.is_some() || matches!(owner, PageOwner::Conversation(_))
                }
            }
            self.tabs.remember(owner, seen.clone());
        }
        let id = TabRef::of(owner).map(|r| r.to_string()).unwrap_or_default();
        TabInfo {
            url: seen.url,
            title: seen.title,
            favicon: seen.favicon,
            loading: seen.loading,
            active,
            closed,
            load_error: seen.load_error,
            loading_url: seen.loading_url,
            ..TabInfo::new(id, owner.clone())
        }
    }

    /// Opens a tab of `ws` (behind `after` when given), on `url` when given, and makes it `ws`'s
    /// active one. A failed load leaves the tab open and says so.
    async fn new_tab(
        &self,
        ws: Option<&WorkspaceSlug>,
        url: Option<String>,
        after: Option<TabId>,
    ) -> Result<TabInfo, BrowserFailure> {
        if let Some(url) = url.as_deref() {
            check_address(url)?;
        }
        let id = self.tabs.create(ws, after, true)?;
        let owner = PageOwner::Tab(id);
        let blank = OnPage::Open(OpenParams::to("about:blank"));
        if let Err(why) = self
            .on_page(owner.clone(), PageAccess::Unrestricted, blank)
            .await
        {
            self.close_tab(ws, TabRef::Person(id)).await;
            return Err(why);
        }
        if let Some(url) = url.filter(|u| u != "about:blank") {
            let open = OnPage::Open(OpenParams::to(url.as_str()));
            self.on_page(owner.clone(), PageAccess::Unrestricted, open)
                .await
                .map_err(|why| {
                    BrowserFailure::Failed(format!("{why} (the tab {id} stays open)"))
                })?;
        }
        Ok(self.tab_info(&owner, true).await)
    }

    /// Closes a tab of `ws`, or an agent's page. A tab that is not there, or is another
    /// workspace's, is closed already: it is left as it is.
    pub(crate) async fn close_tab(&self, ws: Option<&WorkspaceSlug>, tab: TabRef) {
        match tab {
            TabRef::Person(id) if self.tabs.contains(ws, id) => {
                self.close(&PageOwner::Tab(id)).await;
                self.tabs.remove(ws, id);
            }
            TabRef::Person(_) => {}
            TabRef::Agent(id) => {
                let owner = PageOwner::Conversation(id);
                self.close(&owner).await;
                self.tabs.forget(&owner);
            }
        }
    }

    /// Closes every tab of `ws` (it was deleted) and answers their numbers.
    pub(crate) async fn close_tabs_of(&self, ws: &WorkspaceSlug) -> Vec<TabId> {
        let gone = self.tabs.remove_workspace(ws);
        for id in &gone {
            self.close(&PageOwner::Tab(*id)).await;
        }
        gone
    }

    /// The address a tab of `ws` is at, for a duplicate.
    async fn url_of(
        &self,
        ws: Option<&WorkspaceSlug>,
        tab: &TabRef,
    ) -> Result<String, BrowserFailure> {
        let owner = tab.owner();
        if let TabRef::Person(id) = tab
            && !self.tabs.contains(ws, *id)
        {
            return Err(no_tab(*id));
        }
        let info = self.tab_info(&owner, false).await;
        match info.url.is_empty() {
            true => Err(nothing_to_duplicate(tab)),
            false => Ok(info.url),
        }
    }

    /// The conversation of `owner` ended: its page stays open as a tab of the person's in `ws`,
    /// the conversation's workspace, behind its active one, no longer limited. Its video is
    /// saved. The new tab's number; `None` (the page closed instead) when the conversation had no
    /// page open, is of no workspace (no Browser tab would show it), or the engine has the most
    /// tabs.
    pub(crate) async fn adopt_page(
        &self,
        owner: &PageOwner,
        ws: Option<&WorkspaceSlug>,
    ) -> Option<TabId> {
        if !matches!(owner, PageOwner::Conversation(_)) {
            return None;
        }
        self.films.close(owner).await;
        let slot = lock(&self.slots).remove(owner)?;
        let opened = slot.lock().await.open_page().is_some();
        let made = match (opened, ws) {
            (true, Some(ws)) => self.tabs.create(Some(ws), None, false).ok(),
            _ => None,
        };
        let Some(id) = made else {
            if let Some(page) = slot.lock().await.page.take() {
                self.openers.remove(page.target());
                page.close().await;
            }
            self.casts.tidy(owner);
            self.tabs.forget(owner);
            return None;
        };
        let tab = PageOwner::Tab(id);
        // Held until the scripts' removals answered (bounded; the adoption never fails on
        // them): the tab is in the slots and listed at once, but a call on it, the person's
        // included, waits on this lock, so the next document it loads has WebRTC.
        let held = slot.lock().await;
        let lifted = held.page.as_ref().map(|page| {
            self.openers.remove(page.target());
            page.lift_limits()
        });
        lock(&self.slots).insert(tab.clone(), slot.clone());
        self.casts.rekey(owner, &tab);
        self.tabs.remember(&tab, self.tabs.last_seen(owner));
        self.tabs.forget(owner);
        if let Some(lifted) = lifted {
            lifted.await;
        }
        drop(held);
        Some(id)
    }
}

/// `text` as a tab's name, for the request's caller.
fn tab_ref(text: &str) -> Result<TabRef, BrowserFailure> {
    TabRef::parse(text).map_err(BrowserFailure::Invalid)
}

/// A new tab opens an http or https address, or `about:blank`: the same addresses a page opens
/// from the address bar.
fn check_address(url: &str) -> Result<(), BrowserFailure> {
    let lower = url.to_ascii_lowercase();
    let web =
        lower.starts_with("http://") || lower.starts_with("https://") || lower == "about:blank";
    match (web, url.chars().count() <= MAX_URL) {
        (true, true) => Ok(()),
        (false, _) => Err(BrowserFailure::Invalid(
            "browser.tab_new: only http, https and about:blank addresses open".into(),
        )),
        (_, false) => Err(BrowserFailure::Invalid(format!(
            "browser.tab_new: the address is over {MAX_URL} characters"
        ))),
    }
}

#[cfg(test)]
#[path = "pages_workspace_tests.rs"]
mod workspace_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_tab_opens_web_addresses_only() {
        assert!(check_address("https://docs.rs/").is_ok());
        assert!(check_address("HTTP://localhost:5173").is_ok());
        assert!(check_address("about:blank").is_ok());
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "docs.rs",
            "data:text/html,x",
        ] {
            assert!(
                matches!(check_address(bad), Err(BrowserFailure::Invalid(_))),
                "{bad}"
            );
        }
        let long = format!("https://a.example/{}", "x".repeat(MAX_URL));
        assert!(matches!(
            check_address(&long),
            Err(BrowserFailure::Invalid(_))
        ));
    }

    #[test]
    fn a_tab_is_named_t_number_or_by_conversation() {
        assert!(matches!(tab_ref("t2"), Ok(TabRef::Person(TabId(2)))));
        assert!(matches!(tab_ref("nope"), Err(BrowserFailure::Invalid(_))));
        assert!(no_tab(TabId(9)).to_string().contains("t9"));
    }
}
