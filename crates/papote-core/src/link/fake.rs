//! Fakes of the links' ports for tests here and in other crates (feature `fakes`): a store in
//! memory with the real one's rules, and a client that answers from a script and records what
//! it was asked.

use super::create::LinkPlugins;
use super::id::LinkId;
use super::ports::{LinkError, LinkStore, McpClient, Probe, ServerNews, WorkspaceLink};
use super::record::{Era, Link, LinkProtocol};
use crate::ids::WorkspaceSlug;
use crate::plugin::names::PluginId;
use async_trait::async_trait;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A test that panicked while holding the lock already failed; keep going with the data.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Links and their rows in memory.
#[derive(Debug, Default)]
pub struct FakeLinkStore {
    links: Mutex<BTreeMap<LinkId, Link>>,
    on: Mutex<BTreeMap<WorkspaceSlug, BTreeMap<LinkId, BTreeSet<String>>>>,
}

impl FakeLinkStore {
    /// A store holding `links`, on nowhere.
    pub fn with(links: impl IntoIterator<Item = Link>) -> Self {
        let store = Self::default();
        lock(&store.links).extend(links.into_iter().map(|l| (l.id.clone(), l)));
        store
    }

    /// The saved link `id`, read without the port.
    pub fn saved(&self, id: &LinkId) -> Option<Link> {
        lock(&self.links).get(id).cloned()
    }
}

#[async_trait]
impl LinkStore for FakeLinkStore {
    async fn links(&self) -> Result<Vec<Link>, LinkError> {
        Ok(lock(&self.links).values().cloned().collect())
    }

    async fn link(&self, id: &LinkId) -> Result<Option<Link>, LinkError> {
        Ok(self.saved(id))
    }

    async fn put(&self, link: Link) -> Result<(), LinkError> {
        lock(&self.links).insert(link.id.clone(), link);
        Ok(())
    }

    async fn remove(&self, id: &LinkId) -> Result<(), LinkError> {
        lock(&self.links).remove(id);
        for rows in lock(&self.on).values_mut() {
            rows.remove(id);
        }
        Ok(())
    }

    async fn enabled(&self, workspace: &WorkspaceSlug) -> Result<Vec<WorkspaceLink>, LinkError> {
        let on = lock(&self.on);
        let rows = on.get(workspace).into_iter().flatten();
        Ok(rows
            .map(|(link, allowed)| WorkspaceLink {
                link: link.clone(),
                allowed_tools: allowed.clone(),
            })
            .collect())
    }

    async fn on_in(&self, link: &LinkId) -> Result<Vec<WorkspaceSlug>, LinkError> {
        let on = lock(&self.on);
        Ok(on
            .iter()
            .filter(|(_, rows)| rows.contains_key(link))
            .map(|(ws, _)| ws.clone())
            .collect())
    }

    async fn set_enabled(
        &self,
        workspace: &WorkspaceSlug,
        link: &LinkId,
        on: bool,
    ) -> Result<(), LinkError> {
        if !lock(&self.links).contains_key(link) {
            return Err(LinkError::NotFound(link.clone()));
        }
        let mut rows = lock(&self.on);
        let rows = rows.entry(workspace.clone()).or_default();
        if on {
            rows.entry(link.clone()).or_default();
        } else {
            rows.remove(link);
        }
        Ok(())
    }

    async fn allow_tool(
        &self,
        workspace: &WorkspaceSlug,
        link: &LinkId,
        tool: &str,
    ) -> Result<(), LinkError> {
        let mut on = lock(&self.on);
        let allowed = on
            .get_mut(workspace)
            .and_then(|rows| rows.get_mut(link))
            .ok_or_else(|| LinkError::NotFound(link.clone()))?;
        allowed.insert(tool.to_owned());
        Ok(())
    }

    async fn disallow_tools(&self, link: &LinkId, tools: &[String]) -> Result<(), LinkError> {
        for allowed in lock(&self.on).values_mut().filter_map(|r| r.get_mut(link)) {
            allowed.retain(|t| !tools.contains(t));
        }
        Ok(())
    }
}

/// One call the fake client was asked: the link, the server's tool name, the input, the limit.
pub type FakeLinkCall = (LinkId, String, Value, Duration);

/// Answers from a script, per link: the probe, the `tools/list` pages (each answered by the
/// next, its cursor ignored), and queued `tools/call` results.
#[derive(Debug, Default)]
pub struct FakeMcpClient {
    probes: Mutex<BTreeMap<LinkId, Result<Probe, LinkError>>>,
    pages: Mutex<BTreeMap<LinkId, Result<Vec<Value>, LinkError>>>,
    results: Mutex<VecDeque<Result<Value, LinkError>>>,
    calls: Mutex<Vec<FakeLinkCall>>,
    probed: Mutex<Vec<LinkId>>,
    listed: Mutex<Vec<(LinkId, Option<String>)>>,
    at_page: Mutex<BTreeMap<LinkId, usize>>,
    news: Mutex<BTreeMap<LinkId, ServerNews>>,
    ended: Mutex<Vec<LinkId>>,
}

impl FakeMcpClient {
    /// `link`'s server lists `pages`, one per `tools/list`; it speaks the modern era unless a
    /// probe is set ([`FakeMcpClient::set_probe`]).
    pub fn set_pages(&self, link: &LinkId, pages: Vec<Value>) {
        lock(&self.pages).insert(link.clone(), Ok(pages));
    }

    /// `link`'s server fails every `tools/list` with `error`.
    pub fn fail_list(&self, link: &LinkId, error: LinkError) {
        lock(&self.pages).insert(link.clone(), Err(error));
    }

    /// What probing `link` answers.
    pub fn set_probe(&self, link: &LinkId, probe: Result<Probe, LinkError>) {
        lock(&self.probes).insert(link.clone(), probe);
    }

    /// Queues the answer of the next `tools/call`, whichever link.
    pub fn push_result(&self, result: Result<Value, LinkError>) {
        lock(&self.results).push_back(result);
    }

    /// The `tools/call`s made, in order.
    pub fn calls(&self) -> Vec<FakeLinkCall> {
        lock(&self.calls).clone()
    }

    /// What the next [`McpClient::take_news`] of `link` hands over.
    pub fn set_news(&self, link: &LinkId, news: ServerNews) {
        lock(&self.news).insert(link.clone(), news);
    }

    /// The links whose session was ended ([`McpClient::end_session`]), in order.
    pub fn ended(&self) -> Vec<LinkId> {
        lock(&self.ended).clone()
    }

    /// The links probed, in order.
    pub fn probed(&self) -> Vec<LinkId> {
        lock(&self.probed).clone()
    }

    /// The `tools/list` requests made: link and cursor, in order.
    pub fn listed(&self) -> Vec<(LinkId, Option<String>)> {
        lock(&self.listed).clone()
    }
}

/// The probe a fake server answers by default: modern, 2026-07-28.
pub fn modern_probe() -> Probe {
    Probe {
        protocol: LinkProtocol {
            era: Era::Modern,
            version: "2026-07-28".into(),
        },
        server_name: Some("fake".into()),
        instructions: None,
    }
}

#[async_trait]
impl McpClient for FakeMcpClient {
    async fn probe(&self, link: &Link) -> Result<Probe, LinkError> {
        lock(&self.probed).push(link.id.clone());
        lock(&self.probes)
            .get(&link.id)
            .cloned()
            .unwrap_or_else(|| Ok(modern_probe()))
    }

    async fn list_tools(&self, link: &Link, cursor: Option<&str>) -> Result<Value, LinkError> {
        lock(&self.listed).push((link.id.clone(), cursor.map(str::to_owned)));
        // A reading starts at the first page; each cursor asks for the next.
        let page = {
            let mut at = lock(&self.at_page);
            let n = at.entry(link.id.clone()).or_default();
            *n = if cursor.is_none() { 0 } else { *n + 1 };
            *n
        };
        match lock(&self.pages).get(&link.id) {
            Some(Ok(pages)) => Ok(pages
                .get(page)
                .cloned()
                .unwrap_or_else(|| serde_json::json!({ "tools": [] }))),
            Some(Err(e)) => Err(e.clone()),
            None => Err(LinkError::Failed("the fake server lists nothing".into())),
        }
    }

    async fn call_tool(
        &self,
        link: &Link,
        tool: &str,
        input: &Value,
        timeout: Duration,
    ) -> Result<Value, LinkError> {
        lock(&self.calls).push((link.id.clone(), tool.to_owned(), input.clone(), timeout));
        lock(&self.results)
            .pop_front()
            .unwrap_or_else(|| Err(LinkError::Failed("no result queued".into())))
    }

    fn take_news(&self, link: &LinkId) -> ServerNews {
        lock(&self.news).remove(link).unwrap_or_default()
    }

    async fn end_session(&self, link: &LinkId) -> Result<(), LinkError> {
        lock(&self.ended).push(link.clone());
        Ok(())
    }
}

/// The plugins found and added, as a test sets them.
#[derive(Debug, Default)]
pub struct FakeLinkPlugins {
    found: Mutex<Vec<PluginId>>,
    added: Mutex<BTreeMap<WorkspaceSlug, Vec<PluginId>>>,
}

impl FakeLinkPlugins {
    /// Papote has found `plugin`.
    pub fn find(&self, plugin: &str) {
        if let Ok(id) = PluginId::parse(plugin) {
            lock(&self.found).push(id);
        }
    }

    /// `plugin` is found and added to `workspace`.
    pub fn add(&self, workspace: &WorkspaceSlug, plugin: &str) {
        self.find(plugin);
        if let Ok(id) = PluginId::parse(plugin) {
            lock(&self.added)
                .entry(workspace.clone())
                .or_default()
                .push(id);
        }
    }
}

#[async_trait]
impl LinkPlugins for FakeLinkPlugins {
    fn found(&self) -> Vec<PluginId> {
        lock(&self.found).clone()
    }

    async fn added(&self, workspace: &WorkspaceSlug) -> Result<Vec<PluginId>, LinkError> {
        Ok(lock(&self.added)
            .get(workspace)
            .cloned()
            .unwrap_or_default())
    }
}
