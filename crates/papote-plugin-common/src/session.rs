//! One language server and the client's side of LSP with it: requests matched to their replies
//! with a deadline, the server's own requests answered, its notifications (diagnostics,
//! progress, status) kept, and the files it was asked about kept in step with the disk.
//!
//! A component runs only inside a call, and a call that waits past its limit has its component
//! started again, which kills the server. So nothing here waits long: a request that is not
//! answered in time is cancelled and answered [`Failure::Busy`], and the agent asks again.

mod config;
mod documents;
mod incoming;
mod readiness;

pub use config::{Lend, RETURN_WITHIN, pinned_over};
pub use readiness::Readiness;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::marker::PhantomData;
use std::time::{Duration, Instant};

use papote_plugin_sdk::programs::Request;
use serde_json::{Value, json};

use crate::host::{Host, Pipe};
use crate::lsp::{Decoder, encode};
use crate::paths::{self, WORKSPACE};
use crate::server::Server;

/// The longest wait for the server's answer to `initialize`.
const INITIALIZE_TIMEOUT: Duration = Duration::from_secs(20);
/// The server's own lifetime limit: as long as the runner allows (the idle stop ends it first).
const SERVER_TIMEOUT_MS: u32 = u32::MAX;
/// How much of the server's standard error is kept, for when it stops.
const STDERR_KEPT: usize = 8 * 1024;
/// The reads of one pump at most, so a server that never stops writing cannot hold a call.
const READS_PER_PUMP: usize = 64;
/// The pieces of work in progress kept at most: a server that begins work it never ends cannot
/// fill the memory (it stays busy all the same).
pub(crate) const MAX_PROGRESS: usize = 256;

/// Why a request got no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Not answered in time, or cancelled by the server (it is busy, or the file changed).
    Busy,
    /// The server stopped, with why.
    Ended(String),
    /// It answered an error, or the request could not be made.
    Error(String),
}

impl Failure {
    /// What to tell the agent, for server `S`.
    pub fn message<S: Server>(&self) -> String {
        match self {
            Failure::Busy => format!(
                "{} is busy ({}): call again in a few seconds",
                S::NAME,
                S::BUSY
            ),
            Failure::Ended(why) => {
                format!("{} stopped: {why}. The next call starts it again.", S::NAME)
            }
            Failure::Error(why) => why.clone(),
        }
    }
}

/// A piece of work the server reports (`$/progress`): indexing, loading, checking.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    /// What it is doing.
    pub title: String,
    /// The latest word on it.
    pub message: Option<String>,
    /// How far it is, in percent.
    pub percentage: Option<u64>,
}

/// A file the server was told about (`didOpen`): its URI, version, and the hash of the text it
/// was sent.
#[derive(Debug, Clone)]
struct Opened {
    uri: String,
    version: i64,
    hash: u64,
}

/// A started server `S` and what it has said.
pub struct Session<S: Server> {
    pipe: Box<dyn Pipe>,
    decoder: Decoder,
    next_id: i64,
    replies: HashMap<i64, Result<Value, (i64, String)>>,
    diagnostics: BTreeMap<String, Vec<Value>>,
    progress: BTreeMap<String, Progress>,
    quiescent: bool,
    health: Option<String>,
    opened: BTreeMap<String, Opened>,
    /// The URIs the server published diagnostics for since their text last changed.
    fresh: BTreeSet<String>,
    root: String,
    config: Value,
    /// What [`Session::pin_config`] fixed over every configuration; null: nothing.
    pinned: Value,
    /// What [`Session::lend_config`] lent for one pull, until [`Session::end_lend`].
    lent: Option<config::Lent>,
    /// The configurations lent since the project was last [`Readiness::Ready`].
    lends: u32,
    /// The `experimental/serverStatus` notifications it sent.
    statuses: u64,
    readiness: Readiness,
    server_version: Option<String>,
    stderr: String,
    ended: Option<String>,
    server: PhantomData<fn() -> S>,
}

impl<S: Server> Session<S> {
    /// Starts program [`Server::NAME`] with `args` in the workspace, and initialises it on
    /// `root` (the project's folder on the host, `/`-separated) with `config`. A server that
    /// cannot start says so with the SDK's sentence, naming the page that cures it by
    /// [`Server::PLUGIN`] (Settings › Plugins › `Rust`), never by the plugin's id. On failure
    /// the server is stopped and the `Err` says why, for the agent.
    pub fn launch(
        host: &mut dyn Host,
        args: &[&str],
        root: String,
        config: Value,
    ) -> Result<Session<S>, String> {
        let spawn = Request::new(S::NAME, args.iter().copied())
            .cwd(WORKSPACE)
            .timeout_ms(SERVER_TIMEOUT_MS);
        let pipe = host
            .spawn(&spawn)
            .map_err(|error| error.sentence(S::NAME, S::PLUGIN, WORKSPACE))?;
        let mut session = Session::new(pipe, root, config);
        match session.initialize(INITIALIZE_TIMEOUT) {
            Ok(()) => Ok(session),
            Err(failure) => {
                session.stop();
                Err(format!(
                    "{} did not start: {}",
                    S::NAME,
                    failure.message::<S>()
                ))
            }
        }
    }

    /// A session over the server's `pipe`, not yet initialised.
    pub fn new(pipe: Box<dyn Pipe>, root: String, config: Value) -> Session<S> {
        Session {
            pipe,
            decoder: Decoder::default(),
            next_id: 0,
            replies: HashMap::new(),
            diagnostics: BTreeMap::new(),
            progress: BTreeMap::new(),
            quiescent: !S::SERVER_STATUS,
            health: None,
            opened: BTreeMap::new(),
            fresh: BTreeSet::new(),
            root,
            config,
            pinned: Value::Null,
            lent: None,
            lends: 0,
            statuses: 0,
            readiness: Readiness::Ready,
            server_version: None,
            stderr: String::new(),
            ended: None,
            server: PhantomData,
        }
    }

    /// The project's root on the host, `/`-separated.
    pub fn root(&self) -> &str {
        &self.root
    }

    /// The version the server gave in `initialize`.
    pub fn server_version(&self) -> Option<&str> {
        self.server_version.as_deref()
    }

    /// Why it stopped, once it has.
    pub fn ended(&self) -> Option<&str> {
        self.ended.as_deref()
    }

    /// Whether it says it is still working (indexing, loading, checking), or the plugin says the
    /// project is still loading ([`Readiness::Loading`]).
    pub fn busy(&self) -> bool {
        !self.quiescent || !self.progress.is_empty() || self.readiness.is_loading()
    }

    /// What it is working on.
    pub fn progress(&self) -> impl Iterator<Item = &Progress> {
        self.progress.values()
    }

    /// Its own word on its health, when not fine (`experimental/serverStatus`).
    pub fn health(&self) -> Option<&str> {
        self.health.as_deref()
    }

    /// The relative paths of the files it was told about.
    pub fn opened(&self) -> impl Iterator<Item = &str> {
        self.opened.keys().map(String::as_str)
    }

    /// Whether it was told about any file yet.
    pub fn has_opened(&self) -> bool {
        !self.opened.is_empty()
    }

    /// The diagnostics it published, by URI.
    pub fn diagnostics(&self) -> &BTreeMap<String, Vec<Value>> {
        &self.diagnostics
    }

    /// `initialize`, then `initialized`.
    pub fn initialize(&mut self, timeout: Duration) -> Result<(), Failure> {
        let uri = paths::uri_of(&self.root);
        let mut params = json!({
            "processId": null,
            "clientInfo": { "name": "Papote" },
            "rootUri": uri,
            "workspaceFolders": [{ "uri": uri, "name": "workspace" }],
            "initializationOptions": self.config,
            "capabilities": {
                "general": { "positionEncodings": ["utf-16"] },
                "window": { "workDoneProgress": true },
                "workspace": S::workspace_capabilities(),
                "textDocument": {
                    "synchronization": { "didSave": true },
                    "hover": { "contentFormat": ["markdown", "plaintext"] },
                    "definition": { "linkSupport": true },
                    "typeDefinition": { "linkSupport": true },
                    "implementation": { "linkSupport": true },
                    "references": {},
                    "completion": {
                        "contextSupport": true,
                        "completionItem": {
                            "snippetSupport": true,
                            "documentationFormat": ["markdown", "plaintext"],
                            "insertReplaceSupport": false,
                            "deprecatedSupport": false,
                            "labelDetailsSupport": true,
                        },
                        "completionItemKind": { "valueSet": (1..=25).collect::<Vec<u32>>() },
                    },
                    "signatureHelp": {
                        "contextSupport": true,
                        "signatureInformation": {
                            "documentationFormat": ["markdown", "plaintext"],
                            "parameterInformation": { "labelOffsetSupport": true },
                            "activeParameterSupport": true,
                        },
                    },
                    "rename": { "prepareSupport": true, "prepareSupportDefaultBehavior": 1 },
                    "codeAction": {
                        "codeActionLiteralSupport": { "codeActionKind": { "valueSet": [
                            "", "quickfix", "refactor", "refactor.extract", "refactor.inline",
                            "refactor.rewrite", "source", "source.organizeImports", "source.fixAll",
                        ] } },
                        "isPreferredSupport": true,
                        "disabledSupport": true,
                        "dataSupport": true,
                        "resolveSupport": { "properties": ["edit"] },
                    },
                    "documentSymbol": {
                        "hierarchicalDocumentSymbolSupport": true,
                        "symbolKind": { "valueSet": (1..=26).collect::<Vec<u32>>() },
                    },
                    "documentHighlight": {},
                    "formatting": {},
                    "rangeFormatting": {},
                    "inlayHint": {},
                    "foldingRange": { "lineFoldingOnly": true },
                    "publishDiagnostics": { "relatedInformation": false },
                },
            },
        });
        // Edits as text edits in documents: no file is created, renamed or deleted by a server.
        params["capabilities"]["workspace"]["workspaceEdit"] =
            json!({ "documentChanges": true, "resourceOperations": [] });
        params["capabilities"]["workspace"]["symbol"] =
            json!({ "symbolKind": { "valueSet": (1..=26).collect::<Vec<u32>>() } });
        if S::SERVER_STATUS {
            params["capabilities"]["experimental"] = json!({ "serverStatusNotification": true });
        }
        let answer = self.request("initialize", params, timeout)?;
        self.server_version = answer
            .pointer("/serverInfo/version")
            .and_then(Value::as_str)
            .map(str::to_owned);
        self.notify("initialized", json!({}))
    }

    /// Sends a request and waits for its answer, at most `timeout`.
    pub fn request(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, Failure> {
        if let Some(why) = &self.ended {
            return Err(Failure::Ended(why.clone()));
        }
        // Requests are made one at a time: a reply kept from before is stale.
        self.replies.clear();
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        let deadline = Instant::now() + timeout;
        loop {
            match self.replies.remove(&id) {
                // ContentModified and RequestCancelled: asked while it was busy.
                Some(Err((-32801 | -32800, _))) => return Err(Failure::Busy),
                Some(Err((_, message))) => {
                    return Err(Failure::Error(format!(
                        "{} answered an error to {method}: {message}",
                        S::NAME
                    )));
                }
                Some(Ok(value)) => return Ok(value),
                None => {}
            }
            if let Some(why) = &self.ended {
                return Err(Failure::Ended(why.clone()));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                let _ = self.notify("$/cancelRequest", json!({ "id": id }));
                return Err(Failure::Busy);
            }
            self.pump(u32::try_from(left.as_millis().min(200)).unwrap_or(200));
        }
    }

    /// Sends a notification.
    pub fn notify(&mut self, method: &str, params: Value) -> Result<(), Failure> {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }

    fn send(&mut self, message: &Value) -> Result<(), Failure> {
        if let Some(why) = &self.ended {
            return Err(Failure::Ended(why.clone()));
        }
        self.pipe.write(&encode(message)).map_err(|error| {
            self.end(&format!("its input closed ({error})"));
            Failure::Ended(self.ended.clone().unwrap_or_default())
        })
    }

    /// Reads what the server wrote, waiting at most `wait_ms` for the first bytes, and handles
    /// every whole message.
    pub fn pump(&mut self, wait_ms: u32) {
        if self.ended.is_some() {
            return;
        }
        let mut wait = wait_ms;
        for _ in 0..READS_PER_PUMP {
            match self.pipe.read(1 << 20, wait) {
                None => {
                    self.end("its output closed");
                    break;
                }
                Some(bytes) if bytes.is_empty() => break,
                Some(bytes) => {
                    self.decoder.push(&bytes);
                    wait = 0;
                }
            }
        }
        self.keep_stderr();
        while let Some(message) = self.decoder.take_message() {
            match message {
                Ok(message) => self.dispatch(message),
                Err(error) => {
                    self.end(&format!("its output could not be read: {error}"));
                    self.pipe.kill();
                    return;
                }
            }
        }
        if self.ended.is_none() && self.pipe.ended() {
            self.end("it exited");
        }
    }

    fn keep_stderr(&mut self) {
        let bytes = self.pipe.drain_stderr();
        if bytes.is_empty() {
            return;
        }
        self.stderr.push_str(&String::from_utf8_lossy(&bytes));
        if self.stderr.len() > STDERR_KEPT {
            let mut cut = self.stderr.len() - STDERR_KEPT;
            while !self.stderr.is_char_boundary(cut) {
                cut += 1;
            }
            self.stderr.drain(..cut);
        }
    }

    fn end(&mut self, why: &str) {
        if self.ended.is_some() {
            return;
        }
        let last = self
            .stderr
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .map(str::trim);
        self.ended = Some(match last {
            Some(line) => format!("{why}; its last words: {line}"),
            None => why.to_owned(),
        });
    }

    /// Kills it.
    pub fn stop(&mut self) {
        self.stop_because("stopped by the plugin");
    }

    /// Kills it, with why, which [`Session::ended`] then says.
    pub fn stop_because(&mut self, why: &str) {
        self.pipe.kill();
        self.end(why);
    }
}

#[cfg(test)]
impl<S: Server> Session<S> {
    /// How many replies and bytes of standard error are kept: what the hostile tests bound.
    pub(crate) fn kept(&self) -> (usize, usize) {
        (self.replies.len(), self.stderr.len())
    }
}
