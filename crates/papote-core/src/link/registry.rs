//! The link registry (wiki: External MCP servers › Where it sits, The tool list): the links on
//! in a workspace, their cached tools and status, read through [`LinkStore`] and refreshed
//! through [`McpClient`].
//!
//! It never polls: a link is read again at a turn's start when its cache is due
//! ([`LinkRegistry::start_turn`]), on the person's **Test**, and when the settings page is
//! shown. A turn waits only for a link with no cache yet or whose last check failed; the
//! others are offered from their cache and handed back to be refreshed without waiting.

use super::fence::{Closed, WorkFence};
use super::id::LinkId;
use super::notice::LinkNotice;
use super::ports::{LinkError, LinkStore, McpClient, ServerNews};
use super::reading::read_tools;
use super::record::{Link, LinkStatus, LinkTool};
use super::result::{LinkOutcome, link_outcome};
use super::snapshot::LinkSnapshot;
use super::tool_list::{lost_allowances, merge_tools};
use crate::ids::WorkspaceSlug;
use crate::time::{Clock, Timestamp};
use futures_util::future::join_all;
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// A cache younger than this is used without reading the list again, in milliseconds.
pub const FRESH_FOR_MS: i64 = 60_000;
/// A failing link is tried again at a turn's start once its last try is this old.
pub const RETRY_FAILING_AFTER_MS: i64 = 30_000;

/// What a turn's start found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TurnLinks {
    /// The tools the turn offers, frozen for all its steps.
    pub snapshot: LinkSnapshot,
    /// One line for each link on that is left out because it did not answer or needs signing
    /// in again, and for each connected link with tools the person had on that changed and wait
    /// for review, for the conversation's `notification` ([`LinkNotice`]).
    pub notices: Vec<LinkNotice>,
    /// Links offered from a cache that is due: the engine refreshes them
    /// ([`LinkRegistry::refresh`]) without holding the turn, for the next one.
    pub refresh_later: Vec<LinkId>,
}

impl TurnLinks {
    /// Puts `link` in the turn by its status: offered when connected (its changed tools noted),
    /// else left out with a notice.
    fn offer(&mut self, link: Link, allowed: BTreeSet<String>) {
        match link.status {
            LinkStatus::Connected => {
                let changed: Vec<&LinkTool> =
                    link.tools.iter().filter(|t| t.on && !t.approved).collect();
                if !changed.is_empty() {
                    self.notices.push(LinkNotice::held_back(&link, &changed));
                }
                self.snapshot.push(link, allowed);
            }
            LinkStatus::Failing { .. } => self.notices.push(LinkNotice::not_answering(&link)),
            LinkStatus::NeedsSignIn { .. } => {
                self.notices.push(LinkNotice::needs_sign_in(&link));
            }
            LinkStatus::Unchecked => {}
        }
    }
}

/// The links' domain service: pure, every effect through its ports.
pub struct LinkRegistry {
    store: Arc<dyn LinkStore>,
    client: Arc<dyn McpClient>,
    clock: Arc<dyn Clock>,
    /// Links whose server said its list changed (`notifications/tools/list_changed`).
    stale: Mutex<BTreeSet<LinkId>>,
    /// Closed while the MCP servers feature is off: no refresh or call reaches a server.
    fence: WorkFence,
}

impl LinkRegistry {
    /// A registry over its ports.
    pub fn new(
        store: Arc<dyn LinkStore>,
        client: Arc<dyn McpClient>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            store,
            client,
            clock,
            stale: Mutex::new(BTreeSet::new()),
            fence: WorkFence::default(),
        }
    }

    /// The MCP servers feature is off: refuses every refresh and call from now on and aborts
    /// those running, so none reaches a server after this returns ([`WorkFence`]). Call it
    /// before the sessions are ended, so none is made again after; the sweep that ends them
    /// asks [`LinkRegistry::still_closed`] with the answer.
    pub fn close(&self) -> Closed {
        self.fence.close()
    }

    /// The MCP servers feature is on: refreshes and calls run again.
    pub fn open(&self) {
        self.fence.open();
    }

    /// Whether refreshes and calls may run ([`LinkRegistry::close`]).
    pub fn is_open(&self) -> bool {
        self.fence.is_open()
    }

    /// Whether the registry is still closed by `closed`: neither opened since nor closed
    /// again.
    pub fn still_closed(&self, closed: Closed) -> bool {
        self.fence.still_closed(closed)
    }

    fn stale(&self) -> MutexGuard<'_, BTreeSet<LinkId>> {
        // A panic while holding it leaves a set of ids, still usable.
        self.stale.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Marks `link`'s list to be read again at the next turn's start, as its server asked.
    pub fn mark_stale(&self, link: &LinkId) {
        self.stale().insert(link.clone());
    }

    /// The links on in `workspace` at a turn's start: those due and with no cache, or failing,
    /// are read now (all at once); the rest are offered from their cache. Only connected links
    /// are offered; each one left out because it failed gets a notice, and so does each one
    /// whose tools on changed and are held back for review ([`LinkNotice::held_back`]).
    pub async fn start_turn(&self, workspace: &WorkspaceSlug) -> Result<TurnLinks, LinkError> {
        let now = self.clock.now();
        let found = self.enabled_links(workspace).await?;
        let mut turn = TurnLinks::default();
        let mut wait = Vec::new();
        for (link, _) in &found {
            if !self.due(link, now) {
                continue;
            }
            if link.checked_at.is_none() || link.status.is_failing() {
                wait.push(link.id.clone());
            } else {
                turn.refresh_later.push(link.id.clone());
            }
        }
        let read = join_all(wait.iter().map(|id| self.refresh(id))).await;
        for (link, allowed) in found {
            let link = match wait.iter().position(|id| *id == link.id) {
                Some(i) => match &read[i] {
                    Ok(fresh) => fresh.clone(),
                    Err(LinkError::NotFound(_)) => continue,
                    Err(_) => self.store.link(&link.id).await?.unwrap_or(link),
                },
                None => link,
            };
            turn.offer(link, allowed);
        }
        Ok(turn)
    }

    /// The links on in `workspace` as they stand in the store, offered by their status as a
    /// turn would offer them, but read-only: nothing is refreshed, no list is read from a
    /// server, nothing is saved, and a link with no cache is left out. For listing outside a
    /// turn ([`LinkRegistry::start_turn`] is for a turn's start).
    pub async fn current(&self, workspace: &WorkspaceSlug) -> Result<TurnLinks, LinkError> {
        let mut turn = TurnLinks::default();
        for (link, allowed) in self.enabled_links(workspace).await? {
            turn.offer(link, allowed);
        }
        Ok(turn)
    }

    /// The links on in `workspace`, each with the tools the person allowed.
    async fn enabled_links(
        &self,
        workspace: &WorkspaceSlug,
    ) -> Result<Vec<(Link, BTreeSet<String>)>, LinkError> {
        let mut found = Vec::new();
        for row in self.store.enabled(workspace).await? {
            if let Some(link) = self.store.link(&row.link).await? {
                found.push((link, row.allowed_tools));
            }
        }
        Ok(found)
    }

    /// Whether `link`'s list should be read again: never read, marked stale, older than
    /// [`FRESH_FOR_MS`], or failing and last tried over [`RETRY_FAILING_AFTER_MS`] ago.
    fn due(&self, link: &Link, now: Timestamp) -> bool {
        let Some(checked) = link.checked_at else {
            return true;
        };
        let age = now.0.saturating_sub(checked.0);
        if link.status.is_failing() {
            return age >= RETRY_FAILING_AFTER_MS;
        }
        self.stale().contains(&link.id) || age >= FRESH_FOR_MS
    }

    /// Reads `id`'s tool list again (probing its era first when none is remembered), merges it
    /// with the person's decisions and saves the link with its new status. A tool that changed,
    /// is new or was dropped loses its **Always allow** in every workspace first
    /// ([`lost_allowances`]). The reading's faults replace [`Link::faults`] whole. A failure is
    /// saved as the status and returned; the cached tools and faults are kept. A locked secret store is returned and saved as nothing: the server was not
    /// asked. Refused while closed ([`LinkRegistry::close`]), and cut short when it closes,
    /// changing nothing then.
    pub async fn refresh(&self, id: &LinkId) -> Result<Link, LinkError> {
        self.fence.run(self.refresh_open(id)).await
    }

    async fn refresh_open(&self, id: &LinkId) -> Result<Link, LinkError> {
        let mut link = self
            .store
            .link(id)
            .await?
            .ok_or_else(|| LinkError::NotFound(id.clone()))?;
        let read = self.read_tools(&mut link).await;
        if let Err(LinkError::SecretStoreLocked) = read {
            // The server was not asked: its status and the time of its last check stand.
            return Err(LinkError::SecretStoreLocked);
        }
        link.checked_at = Some(self.clock.now());
        let outcome = match read {
            Ok((tools, faults)) => {
                // Before the save: were it lost after, the next reading would see no change
                // and an allowance would outlive the text the person saw.
                let lost = lost_allowances(&link.tools, &tools);
                if !lost.is_empty() {
                    self.store.disallow_tools(id, &lost).await?;
                }
                link.tools = tools;
                link.faults = faults;
                link.status = LinkStatus::Connected;
                self.stale().remove(id);
                Ok(())
            }
            Err(e) => {
                link.status = status_of(&e);
                Err(e)
            }
        };
        // After the stale mark was cleared: a list_changed heard while reading still counts.
        self.hear(&mut link);
        self.store.put(link.clone()).await?;
        outcome.map(|()| link)
    }

    /// The merged tools and the faults of the reading.
    async fn read_tools(&self, link: &mut Link) -> Result<(Vec<LinkTool>, Vec<String>), LinkError> {
        let reading = read_tools(self.client.as_ref(), link).await?;
        let listing = reading.listing;
        Ok((merge_tools(&link.tools, listing.tools), listing.faults))
    }

    /// Whether the person allowed `tool` (offered name) of `link` to run without asking in
    /// `workspace`, read now rather than from a turn's snapshot, so an **Always allow** given
    /// during the turn counts at once. `false` when the link is not on there.
    pub async fn allows(
        &self,
        workspace: &WorkspaceSlug,
        link: &LinkId,
        tool: &str,
    ) -> Result<bool, LinkError> {
        let rows = self.store.enabled(workspace).await?;
        Ok(rows
            .iter()
            .any(|r| &r.link == link && r.allowed_tools.contains(tool)))
    }

    /// Whether `link` is on in `workspace`.
    pub async fn is_on(&self, workspace: &WorkspaceSlug, link: &LinkId) -> Result<bool, LinkError> {
        let rows = self.store.enabled(workspace).await?;
        Ok(rows.iter().any(|r| &r.link == link))
    }

    /// The card's **Always allow**: `tool` (offered name) of `link` runs without asking in
    /// `workspace` from now on.
    pub async fn allow_tool(
        &self,
        workspace: &WorkspaceSlug,
        link: &LinkId,
        tool: &str,
    ) -> Result<(), LinkError> {
        self.store.allow_tool(workspace, link, tool).await
    }

    /// Calls `tool` (the server's own name) of `link` with `input`, within the link's call
    /// limit, and reads the result. A failure changes the link's saved status (failing, or
    /// needs sign-in), never the turn's snapshot, and is not repeated; a locked secret store
    /// changes nothing (the call was not sent). Refused while closed
    /// ([`LinkRegistry::close`]), and cut short when it closes.
    pub async fn call(
        &self,
        link: &Link,
        tool: &str,
        input: &Value,
    ) -> Result<LinkOutcome, LinkError> {
        self.fence.run(self.call_open(link, tool, input)).await
    }

    async fn call_open(
        &self,
        link: &Link,
        tool: &str,
        input: &Value,
    ) -> Result<LinkOutcome, LinkError> {
        let timeout = Duration::from_secs(u64::from(link.call_timeout_seconds));
        let called = self.client.call_tool(link, tool, input, timeout).await;
        let news = self.client.take_news(&link.id);
        if called.is_ok() && news.is_empty() {
            return called.map(|result| link_outcome(&result));
        }
        if let Some(mut saved) = self.store.link(&link.id).await? {
            self.apply(&mut saved, news);
            if let Err(e) = &called
                && *e != LinkError::SecretStoreLocked
            {
                saved.status = status_of(e);
                saved.checked_at = Some(self.clock.now());
            }
            self.store.put(saved).await?;
        }
        called.map(|result| link_outcome(&result))
    }

    /// Takes what the client learnt of `link`'s server on its own into the record.
    fn hear(&self, link: &mut Link) {
        let news = self.client.take_news(&link.id);
        self.apply(link, news);
    }

    /// A protocol found again replaces the remembered one; a changed list makes the link stale.
    fn apply(&self, link: &mut Link, news: ServerNews) {
        if let Some(protocol) = news.protocol {
            link.protocol = Some(protocol);
        }
        if news.list_changed {
            self.mark_stale(&link.id);
        }
    }
}

/// The status a failure leaves the link in.
fn status_of(error: &LinkError) -> LinkStatus {
    match error {
        LinkError::NeedsSignIn(reason) => LinkStatus::NeedsSignIn {
            reason: reason.clone(),
        },
        other => LinkStatus::Failing {
            reason: other.to_string(),
        },
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
