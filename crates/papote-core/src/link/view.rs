//! The links as the settings page and the topic `mcpLinks` show them (wiki: External MCP servers
//! › The settings page): each record with the workspaces it is on in and which of its secrets
//! hold a value, names only.
//!
//! [`PublishingLinkStore`] wraps the store every user of links shares (the registry, the
//! engine, the `mcp.*` methods, the card), so the topic follows each change, whoever made it:
//! a turn's refresh changing a status as much as the person's switch.

use super::id::{LinkId, LinkSecret};
use super::ports::{LinkError, LinkStore, WorkspaceLink};
use super::record::Link;
use super::secrets::LinkSecrets;
use crate::ids::WorkspaceSlug;
use crate::path;
use crate::view::{EventSink, PatchOp, Topic};
use async_trait::async_trait;
use serde::Serialize;
use std::sync::Arc;
use ts_rs::TS;

/// One link on the settings page.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct McpLinkView {
    /// The record: no secret in it.
    #[serde(flatten)]
    pub link: Link,
    /// The workspaces it is on in, by slug.
    pub on: Vec<WorkspaceSlug>,
    /// Which secrets hold a value; `null` while the secret store is locked.
    pub secrets: Option<LinkSecretsSet>,
}

/// Whether each of a link's secrets holds a value. Never the value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct LinkSecretsSet {
    /// The bearer token.
    pub token: bool,
    /// The custom header's value.
    pub header: bool,
    /// The OAuth tokens.
    pub oauth: bool,
}

/// The topic `mcpLinks`: every link, by id. Each change sets `["links"]` whole.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct McpLinksSnapshot {
    /// The links, by id.
    pub links: Vec<McpLinkView>,
}

/// `link` with where it is on and which secrets it holds.
pub async fn link_view(
    store: &dyn LinkStore,
    secrets: &dyn LinkSecrets,
    link: Link,
) -> Result<McpLinkView, LinkError> {
    let on = store.on_in(&link.id).await?;
    let secrets = secrets
        .which_set(&link.id)
        .await
        .ok()
        .map(|set| LinkSecretsSet {
            token: set.contains(&LinkSecret::Token),
            header: set.contains(&LinkSecret::Header),
            oauth: set.contains(&LinkSecret::OAuth),
        });
    Ok(McpLinkView { link, on, secrets })
}

/// The view of the saved link `id`; [`LinkError::NotFound`] when there is none.
pub async fn saved_view(
    store: &dyn LinkStore,
    secrets: &dyn LinkSecrets,
    id: &LinkId,
) -> Result<McpLinkView, LinkError> {
    let link = store
        .link(id)
        .await?
        .ok_or_else(|| LinkError::NotFound(id.clone()))?;
    link_view(store, secrets, link).await
}

/// Every link, by id.
pub async fn links_snapshot(
    store: &dyn LinkStore,
    secrets: &dyn LinkSecrets,
) -> Result<McpLinksSnapshot, LinkError> {
    let mut links = Vec::new();
    for link in store.links().await? {
        links.push(link_view(store, secrets, link).await?);
    }
    Ok(McpLinksSnapshot { links })
}

/// A [`LinkStore`] that publishes the topic `mcpLinks` after each change it saves. Reads pass
/// through. A snapshot that cannot be read publishes nothing; the next change will.
pub struct PublishingLinkStore {
    inner: Arc<dyn LinkStore>,
    secrets: Arc<dyn LinkSecrets>,
    sink: Arc<dyn EventSink>,
}

impl PublishingLinkStore {
    /// `inner`, publishing to `sink`, with the secret flags read from `secrets`.
    pub fn new(
        inner: Arc<dyn LinkStore>,
        secrets: Arc<dyn LinkSecrets>,
        sink: Arc<dyn EventSink>,
    ) -> Self {
        Self {
            inner,
            secrets,
            sink,
        }
    }

    /// Sets `["links"]` of `mcpLinks` to the list as it is now. Also for a change made beside
    /// the store (a secret set or cleared).
    pub async fn publish(&self) {
        if let Ok(snapshot) = links_snapshot(self.inner.as_ref(), self.secrets.as_ref()).await {
            self.sink.publish(
                &Topic::McpLinks,
                vec![PatchOp::set(path!["links"], &snapshot.links)],
            );
        }
    }

    async fn published<T>(&self, done: Result<T, LinkError>) -> Result<T, LinkError> {
        if done.is_ok() {
            self.publish().await;
        }
        done
    }
}

#[async_trait]
impl LinkStore for PublishingLinkStore {
    async fn links(&self) -> Result<Vec<Link>, LinkError> {
        self.inner.links().await
    }

    async fn link(&self, id: &LinkId) -> Result<Option<Link>, LinkError> {
        self.inner.link(id).await
    }

    async fn put(&self, link: Link) -> Result<(), LinkError> {
        let done = self.inner.put(link).await;
        self.published(done).await
    }

    async fn remove(&self, id: &LinkId) -> Result<(), LinkError> {
        let done = self.inner.remove(id).await;
        self.published(done).await
    }

    async fn enabled(&self, workspace: &WorkspaceSlug) -> Result<Vec<WorkspaceLink>, LinkError> {
        self.inner.enabled(workspace).await
    }

    async fn on_in(&self, link: &LinkId) -> Result<Vec<WorkspaceSlug>, LinkError> {
        self.inner.on_in(link).await
    }

    async fn set_enabled(
        &self,
        workspace: &WorkspaceSlug,
        link: &LinkId,
        on: bool,
    ) -> Result<(), LinkError> {
        let done = self.inner.set_enabled(workspace, link, on).await;
        self.published(done).await
    }

    /// Not shown on the page: nothing to publish.
    async fn allow_tool(
        &self,
        workspace: &WorkspaceSlug,
        link: &LinkId,
        tool: &str,
    ) -> Result<(), LinkError> {
        self.inner.allow_tool(workspace, link, tool).await
    }

    /// Not shown on the page either: nothing to publish.
    async fn disallow_tools(&self, link: &LinkId, tools: &[String]) -> Result<(), LinkError> {
        self.inner.disallow_tools(link, tools).await
    }
}
