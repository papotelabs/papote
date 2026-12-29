//! Shared helpers of the WebSocket tests: a server on 127.0.0.1 over SQLite in memory and a
//! scripted provider, and a JSON-RPC client.

// Each test file uses its own part of these helpers.
#![allow(dead_code)]

use futures_util::{SinkExt, StreamExt};
use papote_core::engine::{DEFAULT_SYSTEM_PROMPT, EngineConfig};
use papote_core::fakes::ScriptedProvider;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::ChangeRefusal;
use papote_core::plugin::gateway::GatewayError;
use papote_core::providers::Providers;
use papote_plugin_host::{Catalog, Sandbox, runner_beside};
use papote_server::auth::{PROTOCOL, TOKEN_PREFIX, Token};
use papote_server::provider_admin::ProviderAdmin;
use papote_server::system::{SystemClock, UlidIds};
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

pub const TOKEN: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
pub const ORIGIN: &str = "http://tauri.localhost";

/// A server with no plugins.
pub async fn start() -> (u16, Arc<ScriptedProvider>) {
    start_with(Catalog::default()).await
}

/// A server with `plugins`, each valid one added to the workspace `default`.
pub async fn start_with(plugins: Catalog) -> (u16, Arc<ScriptedProvider>) {
    let server = start_on(Arc::new(SqliteStore::open_in_memory().unwrap()), plugins).await;
    (server.port, server.provider)
}

/// A server with `plugins`, each valid one added to `default`, starting wasm plugins in
/// `sandbox`.
pub async fn start_sandboxed(plugins: Catalog, sandbox: Sandbox) -> (u16, Arc<ScriptedProvider>) {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let server = start_on_in(store, plugins, Some(sandbox)).await;
    (server.port, server.provider)
}

/// The sandbox of a server whose app data folder is `app_data` (fresh per test: a plugin's
/// data persists there), with the real `papote-plugin-runner`, which cargo builds beside the
/// tests' executables (`target/<profile>/`) when the whole workspace is tested.
pub fn sandbox(app_data: &Path) -> Sandbox {
    let exe = std::env::current_exe().unwrap();
    let runner = runner_beside(exe.parent().unwrap()).unwrap();
    assert!(
        runner.is_file(),
        "{} is missing: run `cargo build -p papote-plugin-runner` (or test the whole          workspace, which builds it)",
        runner.display()
    );
    Sandbox {
        runner,
        app_data: app_data.to_owned(),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    }
}

/// The repository's `plugins/` folder, the demo's component checked to be built.
pub fn repo_plugins() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    let component = dir.join("demo/dist/backend/demo.wasm");
    assert!(
        component.is_file(),
        "{} is missing: build the demo first (`pnpm install` then `pnpm build:plugins` at          the repository root; needs `rustup target add wasm32-wasip2`)",
        component.display()
    );
    dir
}

/// A server started by [`start_on`]: its port, provider, methods' state, and the task that
/// accepts connections (abort it to stop accepting, as a crashed sidecar would).
pub struct Server {
    pub port: u16,
    pub provider: Arc<ScriptedProvider>,
    pub app: Arc<papote_server::methods::App>,
    pub accept: tokio::task::JoinHandle<()>,
}

/// A server over `store` (a file reopened to play a restart), with `plugins`, each valid one
/// added to the workspace `default` (already added ones are kept). Calls `load` and `recover`
/// before serving, as the binary does.
pub async fn start_on(store: Arc<SqliteStore>, plugins: Catalog) -> Server {
    start_on_in(store, plugins, None).await
}

/// [`start_on`], wasm plugins started in `sandbox`.
pub async fn start_on_in(
    store: Arc<SqliteStore>,
    plugins: Catalog,
    sandbox: Option<Sandbox>,
) -> Server {
    start_stores_added(papote_server::Stores::sqlite(store), plugins, sandbox).await
}

/// A server with `plugins`, each valid one added to `default`, its secrets in `secrets`.
pub async fn start_with_secrets(
    plugins: Catalog,
    secrets: Arc<dyn papote_core::secret_store::SecretStore>,
) -> Server {
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.secrets = secrets;
    start_stores_added(stores, plugins, None).await
}

/// A server over `stores` with `plugins`, each valid one added to `default`.
pub async fn start_stores_added(
    stores: papote_server::Stores,
    plugins: Catalog,
    sandbox: Option<Sandbox>,
) -> Server {
    let ids: Vec<String> = plugins
        .entries
        .iter()
        .filter_map(|e| e.manifest.as_ref().ok().map(|m| m.id.to_string()))
        .collect();
    let server = start_stores(stores, plugins, sandbox).await;
    let default = WorkspaceSlug::parse("default").unwrap();
    for id in ids {
        // Added already: earlier (a store reopened), or as another's requirement.
        let plugins = &server.app.plugins;
        let added = match plugins.add_plan(&default, &id).await {
            Ok(plan) => plugins.add(&default, &id, &plan).await,
            Err(e) => Err(e),
        };
        match added {
            Ok(_) | Err(GatewayError::Refused(ChangeRefusal::AlreadyAdded(_))) => {}
            Err(e) => panic!("adding {id}: {e}"),
        }
    }
    server
}

/// Every experimental flag on: for the tests of the features behind them (the remote
/// Marketplace, updates), which `papote_server::Stores::sqlite` leaves off.
pub fn experimental_on() -> Arc<papote_server::experimental::Experimental> {
    Arc::new(papote_server::experimental::Experimental::in_memory(
        papote_core::experimental::ExperimentalFlags::ALL_ON,
    ))
}

/// Every experimental flag off, `updates` too (on by default): for the tests of what stays
/// shut while the features are off, since `updates` alone reads the sources for plugin
/// updates.
#[allow(dead_code)] // each test binary uses its own part of `common`
pub fn experimental_off() -> Arc<papote_server::experimental::Experimental> {
    let off = papote_core::experimental::ExperimentalFlags {
        updates: false,
        ..papote_core::experimental::ExperimentalFlags::default()
    };
    Arc::new(papote_server::experimental::Experimental::in_memory(off))
}

/// A server over `stores` (the installed plugins among them) with `plugins` found and nothing
/// added.
pub async fn start_stores_bare(stores: papote_server::Stores, plugins: Catalog) -> Server {
    start_stores(stores, plugins, None).await
}

/// A server over `store` with `plugins` found and nothing added beyond what the store holds.
pub async fn start_bare(store: Arc<SqliteStore>, plugins: Catalog) -> Server {
    start_bare_in(store, plugins, None).await
}

/// [`start_bare`], wasm plugins started in `sandbox`.
pub async fn start_bare_in(
    store: Arc<SqliteStore>,
    plugins: Catalog,
    sandbox: Option<Sandbox>,
) -> Server {
    start_stores(papote_server::Stores::sqlite(store), plugins, sandbox).await
}

async fn start_stores(
    stores: papote_server::Stores,
    plugins: Catalog,
    sandbox: Option<Sandbox>,
) -> Server {
    let provider = Arc::new(ScriptedProvider::default());
    let app = papote_server::app(
        stores,
        Arc::new(
            ProviderAdmin::fixed(
                Providers::new(provider.clone(), "test-model"),
                Arc::new(SystemClock),
            )
            .await
            .unwrap(),
        ),
        Arc::new(SystemClock),
        Arc::new(UlidIds::default()),
        EngineConfig {
            system_prompt: DEFAULT_SYSTEM_PROMPT.into(),
            max_tokens: 256,
        },
        plugins,
        sandbox,
    );
    app.engine.create_workspace("Default", None).await.unwrap();
    app.activity_writer.start().await.unwrap();
    app.plugins.load().await.unwrap();
    app.settings.load().await.unwrap();
    app.engine.finish_deletions().await.unwrap();
    app.engine.recover().await.unwrap();
    let listener = papote_server::bind(0).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let accept = papote_server::serve(
        listener,
        app.clone(),
        Token::parse(TOKEN).unwrap(),
        vec![ORIGIN.into()],
    )
    .unwrap();
    Server {
        port,
        provider,
        app,
        accept,
    }
}

pub type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub async fn open(port: u16, host: Option<&str>, origin: &str, token: &str) -> Result<Ws, WsError> {
    let mut req = format!("ws://127.0.0.1:{port}")
        .into_client_request()
        .unwrap();
    let h = req.headers_mut();
    h.insert("Origin", HeaderValue::from_str(origin).unwrap());
    let protocols = format!("{PROTOCOL}, {TOKEN_PREFIX}{token}");
    h.insert(
        "Sec-WebSocket-Protocol",
        HeaderValue::from_str(&protocols).unwrap(),
    );
    if let Some(host) = host {
        h.insert("Host", HeaderValue::from_str(host).unwrap());
    }
    tokio_tungstenite::connect_async(req)
        .await
        .map(|(ws, resp)| {
            assert_eq!(resp.headers()["sec-websocket-protocol"], PROTOCOL);
            ws
        })
}

pub fn status(result: Result<Ws, WsError>) -> u16 {
    match result {
        Err(WsError::Http(resp)) => resp.status().as_u16(),
        Err(e) => panic!("unexpected error {e}"),
        Ok(_) => panic!("the connection opened"),
    }
}

pub struct Client {
    pub ws: Ws,
    pub next_id: u64,
    pub notes: VecDeque<Value>,
    pub wait: Duration, // what `recv` waits for the next message: 5 s unless a test sets more
}

impl Client {
    pub async fn connect(port: u16) -> Self {
        Self {
            ws: open(port, None, ORIGIN, TOKEN).await.unwrap(),
            next_id: 0,
            notes: VecDeque::new(),
            wait: Duration::from_secs(5),
        }
    }

    pub async fn recv(&mut self) -> Value {
        self.recv_within(self.wait).await
    }

    /// The next message, waiting at most `wait`.
    pub async fn recv_within(&mut self, wait: Duration) -> Value {
        let msg = tokio::time::timeout(wait, self.ws.next())
            .await
            .expect("timed out")
            .unwrap()
            .unwrap();
        match msg {
            Message::Text(t) => serde_json::from_str(t.as_str()).unwrap(),
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Sends a request and returns its response; notifications received meanwhile are kept.
    pub async fn call(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let req = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.ws
            .send(Message::Text(req.to_string().into()))
            .await
            .unwrap();
        loop {
            let msg = self.recv().await;
            if msg["id"] == id {
                return msg;
            }
            self.notes.push_back(msg);
        }
    }

    /// [`Client::call`] for a request that may take longer than a message usually does (a
    /// browser started cold): each message is waited for at most `wait`.
    pub async fn call_within(&mut self, method: &str, params: Value, wait: Duration) -> Value {
        let id = self.send(method, params).await;
        loop {
            let msg = self.recv_within(wait).await;
            if msg["id"] == id {
                return msg;
            }
            self.notes.push_back(msg);
        }
    }

    /// Sends `text` as is, in one text frame.
    pub async fn send_raw(&mut self, text: &str) {
        self.ws
            .send(Message::Text(text.to_owned().into()))
            .await
            .unwrap();
    }

    /// `hello` with the server's api; panics if it is refused.
    pub async fn hello(&mut self) {
        let ok = self.call("hello", json!({ "api": 1 })).await;
        assert_eq!(ok["result"]["api"], 1, "{ok}");
    }

    /// A new conversation in `default`; returns its id.
    pub async fn create(&mut self) -> String {
        let created = self
            .call("conversation.create", json!({ "workspace": "default" }))
            .await;
        created["result"]["conversation"]["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{created}"))
            .to_owned()
    }

    /// Subscribes to `topic` and forgets the patches of `topic` received before the reply
    /// (the snapshot already holds them). Returns the `sub` result.
    pub async fn resub(&mut self, topic: &str) -> Value {
        let reply = self.call("sub", json!({ "topic": topic })).await;
        self.notes
            .retain(|m| !(m["method"] == "patch" && m["params"]["topic"] == topic));
        reply["result"].clone()
    }

    /// Sends a request without waiting for its response; returns its id.
    pub async fn send(&mut self, method: &str, params: Value) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        let req = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.ws
            .send(Message::Text(req.to_string().into()))
            .await
            .unwrap();
        id
    }

    /// The response to request `id`, received now or kept from before; other messages are kept.
    pub async fn reply(&mut self, id: u64) -> Value {
        if let Some(i) = self.notes.iter().position(|m| m["id"] == id) {
            return self.notes.remove(i).unwrap();
        }
        loop {
            let msg = self.recv().await;
            if msg["id"] == id {
                return msg;
            }
            self.notes.push_back(msg);
        }
    }

    /// The next notification `method` (patches and others received meanwhile are kept).
    pub async fn notification(&mut self, method: &str) -> Value {
        if let Some(i) = self.notes.iter().position(|m| m["method"] == method) {
            return self.notes.remove(i).unwrap();
        }
        loop {
            let msg = self.recv().await;
            if msg["method"] == method {
                return msg;
            }
            self.notes.push_back(msg);
        }
    }

    /// The params of the next `patch` (other messages received meanwhile, such as a
    /// `plugin.event` or a reply, are kept for `notification` and `reply`).
    pub async fn patch(&mut self) -> Value {
        if let Some(i) = self.notes.iter().position(|m| m["method"] == "patch") {
            return self.notes.remove(i).unwrap()["params"].clone();
        }
        loop {
            let msg = self.recv().await;
            if msg["method"] == "patch" {
                return msg["params"].clone();
            }
            self.notes.push_back(msg);
        }
    }

    /// The params of the next `patch` whose first op's path starts at `root` (`messages`,
    /// `conversation`, …), skipping the others: a save also publishes the turn
    /// (`["turns", id]`), which a test about another record looks past.
    pub async fn patch_at(&mut self, root: &str) -> Value {
        loop {
            let p = self.patch().await;
            if p["ops"][0]["path"][0] == root {
                return p;
            }
        }
    }

    /// Patches of `topic` until one satisfies `done`; checks their `seq` follow on from `seq`.
    pub async fn patches_until(
        &mut self,
        topic: &str,
        seq: &mut u64,
        done: impl Fn(&Value) -> bool,
    ) -> Vec<Value> {
        let mut seen = Vec::new();
        loop {
            let p = self.patch().await;
            if p["topic"] != topic {
                continue;
            }
            *seq += 1;
            assert_eq!(p["seq"], *seq, "no gap in seq");
            let stop = p["ops"].as_array().unwrap().iter().any(&done);
            seen.push(p);
            if stop {
                return seen;
            }
        }
    }

    /// Waits until no action holds conversation `conv`, with nothing queued in it. A turn's
    /// end (`your-turn`) is published under a hold, the loop's or a stop's: until it is let
    /// go a send is busy or queued in that turn, and an action that holds it (reject,
    /// setWorkPlace…) is busy. `conversation.sendQueued` answers busy (`-32003`) while an action holds it and,
    /// nothing being queued, refuses at once otherwise.
    pub async fn wait_until_let_go(&mut self, conv: &str) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
        loop {
            let probe = self
                .call("conversation.sendQueued", json!({ "conversation": conv }))
                .await;
            if probe["error"]["code"] != -32003 {
                assert!(probe.get("error").is_some(), "nothing was queued: {probe}");
                return;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "conversation {conv} was never let go"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

/// Whether `op` sets the conversation's header with `state`.
pub fn sets_state(op: &Value, state: &str) -> bool {
    op["path"] == json!(["conversation"]) && op["value"]["state"] == state
}

pub fn appended(patches: &[Value]) -> String {
    patches
        .iter()
        .flat_map(|p| p["ops"].as_array().unwrap().clone())
        .filter(|op| op["op"] == "append")
        .map(|op| op["text"].as_str().unwrap().to_owned())
        .collect()
}
