//! What the tests of the settings page's service share: fakes of every port, wired as the
//! server wires the real ones, the store publishing the topic `mcpLinks`.

use super::admin::LinkAdmin;
use super::create::LinkPorts;
use super::draft::{DraftClients, LinkDraft};
use super::fake::{FakeLinkPlugins, FakeLinkStore, FakeMcpClient};
use super::fake_secrets::FakeLinkSecrets;
use super::fake_sign_in::FakeOAuthSignIn;
use super::id::{LinkId, LinkSecret};
use super::ports::{BoxedFuture, SignInSpawn};
use super::record::LinkAuth;
use super::registry::LinkRegistry;
use super::secrets::LinkSecrets;
use super::view::PublishingLinkStore;
use crate::fakes::{FakeClock, RecordingSink, block_on};
use crate::ids::WorkspaceSlug;
use crate::plugin::fake::FakePlugins;
use crate::secret_store::SecretText;
use crate::secret_store::fake::MemorySecretStore;
use crate::secret_store::service::SecretService;
use crate::view::Topic;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

pub(super) struct World {
    pub store: Arc<FakeLinkStore>,
    pub secrets: Arc<FakeLinkSecrets>,
    /// The client of saved links.
    pub client: Arc<FakeMcpClient>,
    /// The client every draft gets: the same script, so a test sets one server.
    pub draft_client: Arc<FakeMcpClient>,
    /// The secrets each draft client was made with, in order.
    pub handed: Arc<Mutex<Vec<Arc<dyn LinkSecrets>>>>,
    pub plugins: Arc<FakeLinkPlugins>,
    pub sink: Arc<RecordingSink>,
    /// The sign-in's listener and flow.
    pub oauth: Arc<FakeOAuthSignIn>,
    /// The waits for the browser handed to the spawn hook, run by [`World::run_spawned`].
    pub spawned: Arc<Mutex<Vec<BoxedFuture<()>>>>,
    pub admin: LinkAdmin,
    pub ports: LinkPorts,
    pub ws: WorkspaceSlug,
}

pub(super) fn id(text: &str) -> LinkId {
    LinkId::parse(text).unwrap()
}

pub(super) fn tool(name: &str) -> Value {
    json!({ "name": name, "description": format!("Does {name}."),
            "inputSchema": { "type": "object" } })
}

/// A draft of `acme` at a public address, of kind `auth`, with `secret`.
pub(super) fn draft(auth: LinkAuth, secret: Option<&str>) -> LinkDraft {
    LinkDraft {
        id: "acme".into(),
        name: "Acme".into(),
        url: "https://mcp.acme.example/mcp".into(),
        auth,
        header_name: None,
        client_id: None,
        local_address: None,
        call_timeout_seconds: None,
        secret: secret.map(SecretText::new),
    }
}

pub(super) fn world() -> World {
    let secrets = Arc::new(FakeLinkSecrets::default());
    build(secrets.clone(), secrets)
}

/// A world whose links' secrets go through the real secret service into `store`
/// (`World::secrets` is then not the service's and stays empty).
pub(super) fn world_over(store: Arc<MemorySecretStore>) -> World {
    let service = SecretService::new(
        store,
        Arc::new(FakePlugins::default()),
        Arc::new(RecordingSink::default()),
        Arc::new(FakeClock::default()),
    );
    build(Arc::new(service), Arc::default())
}

fn build(through: Arc<dyn LinkSecrets>, secrets: Arc<FakeLinkSecrets>) -> World {
    let store = Arc::new(FakeLinkStore::default());
    let client = Arc::new(FakeMcpClient::default());
    let draft_client = Arc::new(FakeMcpClient::default());
    let plugins = Arc::new(FakeLinkPlugins::default());
    let sink = Arc::new(RecordingSink::default());
    let clock = Arc::new(FakeClock::default());
    let handed: Arc<Mutex<Vec<Arc<dyn LinkSecrets>>>> = Arc::default();
    let published = Arc::new(PublishingLinkStore::new(
        store.clone(),
        through.clone(),
        sink.clone(),
    ));
    let drafts: DraftClients = {
        let (handed, draft_client) = (handed.clone(), draft_client.clone());
        Arc::new(move |secrets| {
            handed.lock().unwrap().push(secrets);
            draft_client.clone()
        })
    };
    let ports = LinkPorts {
        store: published.clone(),
        secrets: through,
        drafts,
        plugins: plugins.clone(),
        clock: clock.clone(),
    };
    let registry = Arc::new(LinkRegistry::new(published, client.clone(), clock));
    let oauth = Arc::new(FakeOAuthSignIn::default());
    let spawned: Arc<Mutex<Vec<BoxedFuture<()>>>> = Arc::default();
    let spawn: SignInSpawn = {
        let spawned = spawned.clone();
        Arc::new(move |wait| spawned.lock().unwrap().push(wait))
    };
    let admin =
        LinkAdmin::new(ports.clone(), client.clone(), registry).with_sign_in(oauth.clone(), spawn);
    World {
        store,
        secrets,
        client,
        draft_client,
        handed,
        plugins,
        sink,
        oauth,
        spawned,
        admin,
        ports,
        ws: WorkspaceSlug::parse("dev").unwrap(),
    }
}

impl World {
    /// The draft's server (and a saved `acme`'s) lists `tools`.
    pub fn serve(&self, tools: &[&str]) {
        let page = json!({ "tools": tools.iter().map(|t| tool(t)).collect::<Vec<_>>() });
        self.draft_client.set_pages(&id("acme"), vec![page.clone()]);
        self.client.set_pages(&id("acme"), vec![page]);
    }

    /// The value `acme`'s `secret` holds in the store.
    pub fn stored(&self, secret: LinkSecret) -> Option<String> {
        block_on(self.secrets.get(&id("acme"), secret))
            .unwrap()
            .map(|v| v.expose().to_owned())
    }

    /// What the last draft client was handed for `acme`'s `secret`.
    pub fn handed(&self, secret: LinkSecret) -> Option<String> {
        let handed = self.handed.lock().unwrap().last().cloned()?;
        block_on(handed.get(&id("acme"), secret))
            .unwrap()
            .map(|v| v.expose().to_owned())
    }

    /// Runs every wait for the browser handed over so far, to its end: the test has made each
    /// browser come back or its listener end first.
    pub fn run_spawned(&self) {
        let waits: Vec<_> = self.spawned.lock().unwrap().drain(..).collect();
        for wait in waits {
            block_on(wait);
        }
    }

    /// How many patches the topic `mcpLinks` got.
    pub fn published(&self) -> usize {
        let ops = self.sink.ops();
        ops.iter().filter(|(t, _)| *t == Topic::McpLinks).count()
    }
}
