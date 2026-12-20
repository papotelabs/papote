//! What the Dashboard's Diagnostics panel shows of the server, read without asking it anything.
//!
//! The panel must neither start the language server (rust-analyzer or tsserver: often gigabytes)
//! by being on screen, nor keep it from its idle stop by asking every few seconds: every call
//! through the shared driver does one or the other. So the host the driver is given is
//! [`Watched`]: it hands the driver the server's pipes as they are, and reads, as they pass, the
//! messages the server writes (`publishDiagnostics`, `$/progress`, `experimental/serverStatus`)
//! and the root the client gives it in `initialize`. [`Watch`] answers from what it saw: whether
//! the server runs, is busy, did not start (and whether because a program is missing), and its
//! errors and warnings, errors first.
//!
//! What it keeps is bounded: per file, its counts and its first [`KEPT`] errors and warnings,
//! each message cut at [`MESSAGE_CHARS`]; at most [`MAX_PROGRESS`] pieces of work under way.
//!
//! Shared by the Rust and the TypeScript plugins, as the panel's handlers' names ([`PANEL`],
//! [`START`]) and its event ([`CHANGED`]) are; each plugin gives its server's name and what it
//! does while busy.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use papote_plugin_common::host::{Host, Pipe};
use papote_plugin_common::lsp::Decoder;
use papote_plugin_common::paths;
use papote_plugin_sdk::Outbox;
use papote_plugin_sdk::programs::{Request, RunError, RunOutput};
use serde_json::{Value, json};

mod work;

/// The panel's read: the server's state, its counts and first problems.
pub const PANEL: &str = "diagnosticsPanel";
/// The panel's Start: starts the server when it does not run, then answers as [`PANEL`].
pub const START: &str = "startServer";
/// The event the views hear when the panel's answer changed; its data is that answer.
pub const CHANGED: &str = "diagnostics.changed";

/// The problems the panel lists.
pub const SHOWN: usize = 5;
/// The errors, and the warnings, kept per file: enough for [`SHOWN`] whatever the files.
const KEPT: usize = SHOWN;
/// The longest message kept, in characters.
const MESSAGE_CHARS: usize = 300;
/// The pieces of work under way kept at most.
const MAX_PROGRESS: usize = 64;
/// The shortest time between two events while the state stays the same.
const EVENT_GAP: Duration = Duration::from_secs(1);

/// An error or a warning, as the panel lists it.
#[derive(Debug, Clone, PartialEq)]
struct Problem {
    /// From 1.
    line: u64,
    message: String,
}

/// What a server published for one file.
#[derive(Debug, Default)]
struct Published {
    errors: usize,
    warnings: usize,
    first_errors: Vec<Problem>,
    first_warnings: Vec<Problem>,
}

/// Why the last start failed.
#[derive(Debug, Clone)]
struct Failure {
    missing: bool,
    reason: String,
}

/// What was seen of the server spawned last.
#[derive(Default)]
struct Seen {
    /// Whether it reports its state with `experimental/serverStatus` (rust-analyzer).
    server_status: bool,
    /// Counts the spawns: a pipe of an older one changes nothing.
    generation: u64,
    running: bool,
    root: Option<String>,
    incoming: Decoder,
    /// What the client writes, read until its `initialize` gave the root.
    outgoing: Option<Decoder>,
    /// The server's stream could not be read on from some point: nothing more is read from it.
    lost: bool,
    published: BTreeMap<String, Published>,
    progress: BTreeSet<String>,
    /// What that work says of itself, for the status bar's tray.
    work: work::Work,
    quiescent: bool,
    health: Option<String>,
    failure: Option<Failure>,
    /// A program was missing during the call under way.
    missing: bool,
    changed: bool,
    last_event: Option<(Instant, &'static str)>,
}

impl Seen {
    fn spawned(&mut self) -> u64 {
        self.generation += 1;
        self.running = true;
        self.root = None;
        self.incoming = Decoder::default();
        self.outgoing = Some(Decoder::default());
        self.lost = false;
        self.published.clear();
        self.progress.clear();
        self.work = work::Work::default();
        self.quiescent = !self.server_status;
        self.health = None;
        self.failure = None;
        self.changed = true;
        self.generation
    }

    fn ended(&mut self) {
        if self.running {
            self.running = false;
            self.published.clear();
            self.progress.clear();
            self.work = work::Work::default();
            self.changed = true;
        }
    }

    fn wrote(&mut self, bytes: &[u8]) {
        let Some(decoder) = self.outgoing.as_mut() else { return };
        decoder.push(bytes);
        while let Some(message) = decoder.take_message() {
            let Ok(message) = message else {
                self.outgoing = None;
                return;
            };
            if message["method"] == "initialize" {
                self.root = message.pointer("/params/rootUri").and_then(Value::as_str).and_then(paths::path_of_uri);
                self.outgoing = None;
                return;
            }
        }
    }

    fn read(&mut self, bytes: &[u8]) {
        if self.lost {
            return;
        }
        self.incoming.push(bytes);
        while let Some(message) = self.incoming.take_message() {
            match message {
                Ok(message) => self.saw(&message),
                Err(_) => {
                    // The session stops a server whose stream is out of step.
                    self.lost = true;
                    self.incoming = Decoder::default();
                    return;
                }
            }
        }
    }

    fn saw(&mut self, message: &Value) {
        if message.get("id").is_some() {
            return;
        }
        let params = message.get("params").unwrap_or(&Value::Null);
        match message.get("method").and_then(Value::as_str) {
            Some("textDocument/publishDiagnostics") => self.diagnostics(params),
            Some("$/progress") => self.progressed(params),
            Some("experimental/serverStatus") if self.server_status => {
                let busy_before = self.busy();
                self.quiescent = params.get("quiescent").and_then(Value::as_bool).unwrap_or(true);
                let health = params.get("health").and_then(Value::as_str).unwrap_or("ok");
                self.health = (health != "ok").then(|| match params.get("message").and_then(Value::as_str).map(str::trim) {
                    Some(text) if !text.is_empty() => format!("{health}: {}", cut(text)),
                    _ => health.to_owned(),
                });
                self.changed |= busy_before != self.busy();
            }
            _ => {}
        }
    }

    fn diagnostics(&mut self, params: &Value) {
        let Some(uri) = params.get("uri").and_then(Value::as_str) else { return };
        let items = params.get("diagnostics").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        let mut file = Published::default();
        for item in items {
            let problem = || Problem {
                line: item.pointer("/range/start/line").and_then(Value::as_u64).unwrap_or(0).saturating_add(1),
                message: cut(item.get("message").and_then(Value::as_str).unwrap_or_default()),
            };
            // As the agent's tool reads it: no severity is an error.
            match item.get("severity").and_then(Value::as_u64) {
                Some(1) | None => {
                    file.errors += 1;
                    if file.first_errors.len() < KEPT {
                        file.first_errors.push(problem());
                    }
                }
                Some(2) => {
                    file.warnings += 1;
                    if file.first_warnings.len() < KEPT {
                        file.first_warnings.push(problem());
                    }
                }
                _ => {}
            }
        }
        let had = self.published.remove(uri).is_some();
        if file.errors + file.warnings > 0 {
            self.published.insert(uri.to_owned(), file);
            self.changed = true;
        } else if had {
            self.changed = true;
        }
    }

    fn progressed(&mut self, params: &Value) {
        let token = match params.get("token") {
            Some(Value::String(text)) => text.clone(),
            Some(other) => other.to_string(),
            None => return,
        };
        let busy_before = self.busy();
        self.work.note(&token, params.get("value").unwrap_or(&Value::Null));
        match params.pointer("/value/kind").and_then(Value::as_str) {
            Some("begin") if self.progress.len() < MAX_PROGRESS => {
                self.progress.insert(token);
            }
            Some("end") => {
                self.progress.remove(&token);
            }
            _ => {}
        }
        self.changed |= busy_before != self.busy();
    }

    fn busy(&self) -> bool {
        !self.quiescent || !self.progress.is_empty()
    }

    fn state(&self) -> &'static str {
        match (&self.failure, self.running) {
            (_, true) if self.busy() => "busy",
            (_, true) => "running",
            (Some(failure), false) if failure.missing => "missing",
            (Some(_), false) => "failed",
            (None, false) => "notRunning",
        }
    }
}

/// `text` cut at [`MESSAGE_CHARS`] characters, with an ellipsis when cut.
fn cut(text: &str) -> String {
    match text.char_indices().nth(MESSAGE_CHARS) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// The plugin's hold on what [`Watched`] saw.
#[derive(Clone)]
pub struct Watch(Rc<RefCell<Seen>>);

impl Watch {
    /// `host`, watched; `server_status` when the server reports `experimental/serverStatus`.
    pub fn host(host: Box<dyn Host>, server_status: bool) -> (Watched, Watch) {
        let seen = Rc::new(RefCell::new(Seen { server_status, quiescent: !server_status, ..Seen::default() }));
        (Watched { inner: host, seen: Rc::clone(&seen) }, Watch(seen))
    }

    /// Whether the server runs.
    pub fn running(&self) -> bool {
        self.0.borrow().running
    }

    /// Before a call that may start the server.
    pub fn before_call(&self) {
        self.0.borrow_mut().missing = false;
    }

    /// The call under way found a program missing by itself (a probe that found no server).
    pub fn note_missing(&self) {
        self.0.borrow_mut().missing = true;
    }

    /// After it: a failure while no server runs is why it did not start.
    pub fn after_call<T>(&self, answer: &Result<T, String>) {
        let mut seen = self.0.borrow_mut();
        if let Err(reason) = answer
            && !seen.running
        {
            let missing = seen.missing;
            seen.failure = Some(Failure { missing, reason: reason.clone() });
            seen.changed = true;
        }
    }

    /// The panel's answer: the server's state, the counts, and the first [`SHOWN`] problems,
    /// errors first, each with its path relative to the workspace and its line. `server` names
    /// the server, `busy` says what it does while busy.
    pub fn panel(&self, server: &str, busy: &str) -> Value {
        let seen = self.0.borrow();
        let root = seen.root.as_deref().unwrap_or_default();
        let mut files = Vec::new();
        let (mut errors, mut warnings) = (0, 0);
        for (uri, file) in &seen.published {
            let (path, external) = paths::place(root, uri);
            if external {
                continue;
            }
            errors += file.errors;
            warnings += file.warnings;
            files.push((path, file));
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let listed = |pick: fn(&Published) -> &Vec<Problem>, severity: &str| -> Vec<Value> {
            files
                .iter()
                .flat_map(|(path, file)| pick(file).iter().map(move |p| json!({ "path": path, "line": p.line, "severity": severity, "message": p.message })))
                .collect()
        };
        let mut problems = listed(|f| &f.first_errors, "error");
        problems.extend(listed(|f| &f.first_warnings, "warning"));
        problems.truncate(SHOWN);
        let reason = seen.failure.as_ref().filter(|_| !seen.running).map(|f| f.reason.clone());
        json!({
            "server": server,
            "state": seen.state(),
            "busy": busy,
            "reason": reason,
            "health": seen.health.clone().filter(|_| seen.running),
            "errors": errors,
            "warnings": warnings,
            "files": files.len(),
            "problems": problems,
        })
    }

    /// Whether to tell the views now: something changed, and the state did, or the last event
    /// is [`EVENT_GAP`] old. A change held back is told at a later call.
    pub fn should_tell(&self, now: Instant) -> bool {
        let mut seen = self.0.borrow_mut();
        if !seen.changed {
            return false;
        }
        let state = seen.state();
        let due = seen.last_event.is_none_or(|(at, told)| told != state || now.saturating_duration_since(at) >= EVENT_GAP);
        if due {
            seen.changed = false;
            seen.last_event = Some((now, state));
        }
        due
    }

    /// Tells the views the panel's answer ([`Watch::panel`] of `server` and `busy`) when
    /// [`Watch::should_tell`] says so.
    pub fn tell(&self, out: &mut Outbox, server: &str, busy: &str) {
        if self.should_tell(Instant::now()) {
            out.event(CHANGED, self.panel(server, busy));
        }
    }
}

/// A host whose server is watched.
pub struct Watched {
    inner: Box<dyn Host>,
    seen: Rc<RefCell<Seen>>,
}

impl Watched {
    fn note(&self, error: &RunError) {
        if error.is_missing() {
            self.seen.borrow_mut().missing = true;
        }
    }
}

impl Host for Watched {
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
        let answer = self.inner.run(request);
        if let Err(error) = &answer {
            self.note(error);
        }
        answer
    }

    fn spawn(&mut self, request: &Request) -> Result<Box<dyn Pipe>, RunError> {
        match self.inner.spawn(request) {
            Ok(pipe) => {
                let generation = self.seen.borrow_mut().spawned();
                Ok(Box::new(WatchedPipe { pipe, seen: Rc::clone(&self.seen), generation }))
            }
            Err(error) => {
                self.note(&error);
                Err(error)
            }
        }
    }

    fn read(&self, path: &str) -> Result<String, String> {
        self.inner.read(path)
    }

    fn exists(&self, path: &str) -> bool {
        self.inner.exists(path)
    }

    fn env(&self, name: &str) -> Option<String> {
        self.inner.env(name)
    }

    fn project_file(&self) -> Option<String> {
        self.inner.project_file()
    }
}

/// The server's pipes, read as they pass.
struct WatchedPipe {
    pipe: Box<dyn Pipe>,
    seen: Rc<RefCell<Seen>>,
    generation: u64,
}

impl WatchedPipe {
    /// `f` on what was seen, when this pipe is the server spawned last.
    fn current(&self, f: impl FnOnce(&mut Seen)) {
        let mut seen = self.seen.borrow_mut();
        if seen.generation == self.generation {
            f(&mut seen);
        }
    }
}

impl Pipe for WatchedPipe {
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let answer = self.pipe.write(bytes);
        match answer {
            Ok(()) => self.current(|seen| seen.wrote(bytes)),
            Err(_) => self.current(Seen::ended),
        }
        answer
    }

    fn read(&mut self, max: u32, wait_ms: u32) -> Option<Vec<u8>> {
        let bytes = self.pipe.read(max, wait_ms);
        match &bytes {
            Some(bytes) => self.current(|seen| seen.read(bytes)),
            None => self.current(Seen::ended),
        }
        bytes
    }

    fn drain_stderr(&mut self) -> Vec<u8> {
        self.pipe.drain_stderr()
    }

    fn ended(&mut self) -> bool {
        let ended = self.pipe.ended();
        if ended {
            self.current(Seen::ended);
        }
        ended
    }

    fn kill(&mut self) {
        self.pipe.kill();
        self.current(Seen::ended);
    }
}

impl Drop for WatchedPipe {
    fn drop(&mut self) {
        self.current(Seen::ended);
    }
}
