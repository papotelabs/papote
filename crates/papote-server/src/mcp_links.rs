//! The MCP links as the server wires them (wiki: External MCP servers): the store's records,
//! wrapped so every change publishes the topic `mcpLinks`; one [`HttpMcpClient`] every saved
//! link shares, and one made for each draft (**Test**, **Add**) so a draft's secret never sits
//! in the shared one; the registry the engine offers tools from; the hook that reads again, on
//! the runtime, the links a turn's start offered from a cache that is due; the OAuth sign-in
//! over the shared client, its wait for the browser run on the runtime; and the service of the
//! `mcp.*` methods ([`McpLinks`]).

use async_trait::async_trait;
use papote_core::engine::LinkRefreshHook;
use papote_core::ids::WorkspaceSlug;
use papote_core::link::view::PublishingLinkStore;
use papote_core::link::{
    DraftClients, LinkAdmin, LinkError, LinkPlugins, LinkPorts, LinkRegistry, LinkSecrets,
    LinkStore, McpClient, SignInSpawn,
};
use papote_core::plugin::PluginHost;
use papote_core::plugin::names::PluginId;
use papote_core::store::Store;
use papote_core::time::Clock;
use papote_core::view::EventSink;
use papote_mcp_client::HttpMcpClient;
use papote_mcp_client::oauth::HttpSignIn;
use std::sync::Arc;

/// What the links are made of.
pub(crate) struct LinkParts {
    /// The links' records, without the topic.
    pub store: Arc<dyn LinkStore>,
    /// The secret service, as the links' secrets.
    pub secrets: Arc<dyn LinkSecrets>,
    /// The person's store: the workspaces and the plugins added to each.
    pub records: Arc<dyn Store>,
    /// The plugin host: the plugins found.
    pub host: Arc<dyn PluginHost>,
    /// Where `mcpLinks` is published.
    pub sink: Arc<dyn EventSink>,
    /// The engine's clock.
    pub clock: Arc<dyn Clock>,
}

/// The links wired: the registry and refresh hook for the engine, the service for the methods.
pub(crate) struct WiredLinks {
    /// The registry the engine offers and calls link tools through.
    pub registry: Arc<LinkRegistry>,
    /// Reads due links again without holding a turn.
    pub refresh: LinkRefreshHook,
    /// The `mcp.*` methods' service.
    pub methods: McpLinks,
}

/// What the `mcp.*` methods act on.
pub struct McpLinks {
    /// Settings › MCP servers.
    pub admin: Arc<LinkAdmin>,
    /// The person's store, to tell an unknown workspace apart (`-32001`).
    pub records: Arc<dyn Store>,
}

/// Wires the links over `parts`.
pub(crate) fn wire_links(parts: LinkParts) -> WiredLinks {
    let store: Arc<dyn LinkStore> = Arc::new(PublishingLinkStore::new(
        parts.store,
        parts.secrets.clone(),
        parts.sink,
    ));
    let http = Arc::new(HttpMcpClient::new(parts.secrets.clone()));
    let client: Arc<dyn McpClient> = http.clone();
    let registry = Arc::new(LinkRegistry::new(
        store.clone(),
        client.clone(),
        parts.clock.clone(),
    ));
    let drafts: DraftClients = Arc::new(|secrets| Arc::new(HttpMcpClient::new(secrets)));
    let plugins = Arc::new(ServerLinkPlugins {
        host: parts.host,
        records: parts.records.clone(),
    });
    let ports = LinkPorts {
        store,
        secrets: parts.secrets,
        drafts,
        plugins,
        clock: parts.clock,
    };
    let admin = LinkAdmin::new(ports, client, registry.clone())
        .with_sign_in(Arc::new(HttpSignIn::new(http)), sign_in_spawn());
    let admin = Arc::new(admin);
    WiredLinks {
        refresh: refresh_hook(registry.clone()),
        registry,
        methods: McpLinks {
            admin,
            records: parts.records,
        },
    }
}

/// Each link handed over is read again, all at once, on the current runtime (outside one,
/// never in the server, they wait for the next turn's start). A failed read is saved as the
/// link's status by the registry itself.
fn refresh_hook(registry: Arc<LinkRegistry>) -> LinkRefreshHook {
    Arc::new(move |ids| {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let registry = registry.clone();
        runtime.spawn(async move {
            let reads = ids.iter().map(|id| registry.refresh(id));
            futures_util::future::join_all(reads).await;
        });
    })
}

/// A sign-in's wait for the browser runs on the current runtime. Outside one (never in the
/// server) it is dropped, which closes its listener. The accounts' sign-ins share it.
pub(crate) fn sign_in_spawn() -> SignInSpawn {
    Arc::new(|wait| {
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(wait);
        }
    })
}

/// The plugins a link's id is kept apart from: those the host found, and those added to a
/// workspace in the person's store.
struct ServerLinkPlugins {
    host: Arc<dyn PluginHost>,
    records: Arc<dyn Store>,
}

#[async_trait]
impl LinkPlugins for ServerLinkPlugins {
    fn found(&self) -> Vec<PluginId> {
        self.host
            .found()
            .valid
            .into_iter()
            .map(|manifest| manifest.id)
            .collect()
    }

    async fn added(&self, workspace: &WorkspaceSlug) -> Result<Vec<PluginId>, LinkError> {
        let grants = self
            .records
            .added_plugins(workspace)
            .await
            .map_err(|e| LinkError::Store(e.to_string()))?;
        Ok(grants.into_iter().map(|grant| grant.plugin).collect())
    }
}
