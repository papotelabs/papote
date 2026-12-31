//! A fake rust-analyzer that does what 1.88 does on a project that is not trusted (seen in its
//! LSP traffic): it asks for a manual reload once its first load scanned the files, answers
//! `reloadWorkspace` and does nothing, loads only when a pull of its configuration turns
//! `cargo.autoreload` on, and pulls the configuration again as soon as it is told it changed.
//! Its flags make it misbehave the ways the plugin must survive. With the plugin on a workspace
//! whose files a test changes while it runs (`reload_tests.rs`, `reload_lend_tests.rs`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use papote_plugin_common::backend::TIMER;
use papote_plugin_common::host::{Host, Pipe};
use papote_plugin_common::lsp::{Decoder, encode};
use papote_plugin_sdk::programs::{Request, RunError, RunOutput};
use papote_plugin_sdk::{Outbox, Plugin, ToolCall};
use serde_json::{Value, json};

use crate::plugin::RustPlugin;

pub const ASKS: &str = "Auto-reloading is disabled and the workspace has changed, a manual workspace reload is required.";
pub const MAIN: &str = "fn main() {\n    let s = String::new();\n}\n";

/// What the fake rust-analyzer heard and does.
#[derive(Default)]
pub struct Analyzer {
    pub heard: Vec<Value>,
    pub pending: Vec<u8>,
    pub ended: bool,
    /// Its message when its first load is done; `None`: it loads at once (trusted).
    pub at_start: Option<&'static str>,
    /// It asks again after every reload.
    pub keeps_asking: bool,
    /// Its first load is not done: it says nothing more at `initialized` than that it works.
    pub scans: bool,
    /// It does not pull when told the configuration changed, until [`Analyzer::pull`].
    pub deaf: bool,
    /// It does not pull the kept configuration back after a lent one.
    pub keeps_lent: bool,
    /// Told the configuration changed, it first writes that many other messages, one per read.
    pub chatter: usize,
    /// A lent load runs until [`Analyzer::finish_load`].
    pub slow_load: bool,
    /// The health and message of its status when a load ends, and with its ask for a reload;
    /// `None`: ok. An `error` one leaves the project unloaded.
    pub troubled: Option<(&'static str, &'static str)>,
    /// Told the configuration changed for a lend, it first says its trouble again, quiescent: a
    /// status it wrote before it read the change.
    pub stale_status: bool,
    /// A lent load says it works only once the kept configuration was pulled back.
    pub late_busy: bool,
    /// A lent pull starts no load, and it says nothing of it.
    pub inert: bool,
    /// A lent load was started and has not said so yet ([`Analyzer::late_busy`]).
    pub starting: bool,
    pub held: Option<Value>,
    pub chatting: usize,
    pub queued: bool,
    pub loaded: bool,
    pub pulls: i64,
    /// `cargo.autoreload` in each answer to its pulls.
    pub autoreload: Vec<Value>,
}

impl Analyzer {
    fn say(&mut self, message: &Value) {
        self.pending.extend(encode(message));
    }

    pub fn status(&mut self, message: Option<&str>, quiescent: bool) {
        let (health, message) = match (message, self.troubled) {
            (Some(asks), Some((health, trouble))) => (health, Some(format!("{asks}\n\n{trouble}"))),
            (Some(words), None) => ("warning", Some(words.to_owned())),
            (None, Some((health, trouble))) => (health, Some(trouble.to_owned())),
            (None, None) => ("ok", None),
        };
        self.say(
            &json!({ "jsonrpc": "2.0", "method": "experimental/serverStatus", "params": { "health": health, "quiescent": quiescent, "message": message } }),
        );
    }

    fn reply(&mut self, id: &Value, result: Value) {
        self.say(&json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    /// Pulls its configuration, as it does when told it changed.
    pub fn pull(&mut self) {
        self.pulls += 1;
        let pull =
            json!({ "jsonrpc": "2.0", "id": 1000 + self.pulls, "method": "workspace/configuration", "params": { "items": [{ "section": "rust-analyzer" }] } });
        if self.chatter > 0 {
            self.held = Some(pull);
            self.chatting = self.chatter;
        } else {
            self.say(&pull);
        }
    }

    /// The lent load of a [`Analyzer::slow_load`] is done.
    pub fn finish_load(&mut self) {
        self.loaded = self.troubled.is_none_or(|(health, _)| health != "error");
        self.status(None, true);
    }

    fn hear(&mut self, message: &Value) {
        let method = message["method"].as_str().map(str::to_owned);
        match (method.as_deref(), message.get("id")) {
            (Some("initialize"), Some(id)) => self.reply(id, json!({ "capabilities": {}, "serverInfo": { "name": "rust-analyzer", "version": "1.88.0" } })),
            (Some("initialized"), None) => {
                self.status(None, false);
                match self.at_start {
                    _ if self.scans => self.queued = true,
                    Some(words) => {
                        self.queued = true;
                        self.status(Some(words), false);
                        self.status(Some(words), true);
                    }
                    None => {
                        self.loaded = true;
                        self.status(None, true);
                    }
                }
            }
            (Some("workspace/didChangeConfiguration"), None) => {
                let keeps = self.keeps_lent && self.autoreload.last() == Some(&json!(true));
                if self.stale_status && self.queued {
                    self.status(None, true);
                }
                if !(self.deaf || keeps) {
                    self.pull();
                }
            }
            (Some("textDocument/hover"), Some(id)) => {
                let answer = if self.loaded { json!({ "contents": { "kind": "plaintext", "value": "alloc::string::String" } }) } else { Value::Null };
                self.reply(id, answer);
            }
            // `rust-analyzer/reloadWorkspace` too: queued, and not started with autoreload off.
            (Some(_), Some(id)) => self.reply(id, Value::Null),
            (Some(_), None) => {}
            (None, Some(_)) => self.pulled(message),
            (None, None) => {}
        }
    }

    /// The plugin's answer to its pull: a queued reload starts while autoreload is on.
    fn pulled(&mut self, answer: &Value) {
        let autoreload = answer["result"][0]["cargo"]["autoreload"].clone();
        self.autoreload.push(autoreload.clone());
        if autoreload != true && self.starting {
            self.starting = false;
            self.status(None, false);
            if !self.slow_load {
                self.finish_load();
            }
            return;
        }
        if autoreload != true || !self.queued || self.inert {
            return;
        }
        self.queued = false;
        if self.late_busy {
            self.starting = true;
            return;
        }
        self.status(None, false);
        if self.keeps_asking {
            self.queued = true;
            self.status(Some(ASKS), false);
            self.status(Some(ASKS), true);
        } else if !self.slow_load {
            self.finish_load();
        }
    }

    pub fn lent(&self) -> usize {
        self.autoreload.iter().filter(|value| **value == true).count()
    }

    /// What it reads next: one message of chatter while it holds a pull back, else all it said.
    fn next_read(&mut self, max: usize) -> Vec<u8> {
        if self.chatting > 0 {
            self.chatting -= 1;
            self.say(&json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "chatter", "value": { "kind": "report", "message": "busy" } } }));
            if self.chatting == 0
                && let Some(pull) = self.held.take()
            {
                self.say(&pull);
            }
        }
        let take = self.pending.len().min(max);
        self.pending.drain(..take).collect()
    }
}

struct AnalyzerPipe {
    analyzer: Rc<RefCell<Analyzer>>,
    decoder: Decoder,
}

impl Pipe for AnalyzerPipe {
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut analyzer = self.analyzer.borrow_mut();
        if analyzer.ended {
            return Err("ended".to_owned());
        }
        self.decoder.push(bytes);
        while let Some(message) = self.decoder.take_message() {
            let message = message?;
            analyzer.hear(&message);
            analyzer.heard.push(message);
        }
        Ok(())
    }

    fn read(&mut self, max: u32, _wait_ms: u32) -> Option<Vec<u8>> {
        let mut analyzer = self.analyzer.borrow_mut();
        if analyzer.ended && analyzer.pending.is_empty() {
            return None;
        }
        Some(analyzer.next_read(max as usize))
    }

    fn drain_stderr(&mut self) -> Vec<u8> {
        Vec::new()
    }

    fn ended(&mut self) -> bool {
        self.analyzer.borrow().ended
    }

    fn kill(&mut self) {
        self.analyzer.borrow_mut().ended = true;
    }
}

pub type Files = Rc<RefCell<HashMap<String, String>>>;

/// A program the plugin ran, with what the first rust-analyzer had been answered by then.
pub struct Ran {
    pub args: Vec<String>,
    pub autoreload: Vec<Value>,
}

/// A workspace whose files the test changes while the plugin runs, and whose spawns get the
/// fake rust-analyzers queued, in order.
struct Workspace {
    files: Files,
    analyzers: Vec<Rc<RefCell<Analyzer>>>,
    first: Option<Rc<RefCell<Analyzer>>>,
    spawns: Rc<RefCell<Vec<Request>>>,
    ran: Rc<RefCell<Vec<Ran>>>,
}

impl Host for Workspace {
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
        let autoreload = self.first.as_ref().map(|first| first.borrow().autoreload.clone()).unwrap_or_default();
        self.ran.borrow_mut().push(Ran { args: request.args.clone(), autoreload });
        Ok(RunOutput { exit_code: Some(0), stdout: b"C:/work/app/Cargo.toml\n".to_vec(), ..RunOutput::default() })
    }

    fn spawn(&mut self, request: &Request) -> Result<Box<dyn Pipe>, RunError> {
        self.spawns.borrow_mut().push(request.clone());
        if self.analyzers.is_empty() {
            return Err(RunError::ProgramMissing(request.program.clone()));
        }
        Ok(Box::new(AnalyzerPipe { analyzer: self.analyzers.remove(0), decoder: Decoder::default() }))
    }

    fn read(&self, path: &str) -> Result<String, String> {
        self.files.borrow().get(path).cloned().ok_or_else(|| format!("cannot read {path}"))
    }

    fn exists(&self, path: &str) -> bool {
        self.files.borrow().contains_key(path)
    }
}

pub struct Run {
    pub plugin: RustPlugin,
    pub files: Files,
    pub analyzers: Vec<Rc<RefCell<Analyzer>>>,
    pub spawns: Rc<RefCell<Vec<Request>>>,
    pub ran: Rc<RefCell<Vec<Ran>>>,
    pub out: Outbox,
}

/// The plugin with `settings`, on a project with `files` and `analyzers` to start, in order.
pub fn run(settings: Value, files: &[(&str, &str)], analyzers: Vec<Analyzer>) -> Run {
    let files: Files = Rc::new(RefCell::new(files.iter().map(|(path, text)| ((*path).to_owned(), (*text).to_owned())).collect()));
    let analyzers: Vec<_> = analyzers.into_iter().map(|analyzer| Rc::new(RefCell::new(analyzer))).collect();
    let spawns = Rc::default();
    let ran = Rc::default();
    let host = Workspace {
        files: Rc::clone(&files),
        analyzers: analyzers.clone(),
        first: analyzers.first().cloned(),
        spawns: Rc::clone(&spawns),
        ran: Rc::clone(&ran),
    };
    let mut plugin = RustPlugin::new(Box::new(host));
    let mut out = Outbox::default();
    plugin.settings(&settings, &mut out);
    Run { plugin, files, analyzers, spawns, ran, out }
}

pub fn untrusted() -> Value {
    json!({ "requestTimeout": 1 })
}

pub fn project(toolchain: &'static str) -> Vec<(&'static str, &'static str)> {
    vec![("Cargo.toml", "[package]\nname = \"app\"\n"), ("src/main.rs", MAIN), ("rust-toolchain", toolchain)]
}

pub fn asks() -> Analyzer {
    Analyzer { at_start: Some(ASKS), ..Analyzer::default() }
}

/// One still scanning: it says what its first load wants only when the test makes it
/// (`status`), so a file can change between its start and its ask.
pub fn scans() -> Analyzer {
    Analyzer { scans: true, ..asks() }
}

impl Run {
    pub fn call(&mut self, name: &str, arguments: Value) -> Result<Value, String> {
        let call = ToolCall { name, arguments: &arguments, meta: &Value::Null };
        self.plugin.call_tool(call, &mut self.out).map(|result| serde_json::from_str(&result.text).unwrap_or(Value::Null))
    }

    pub fn hover(&mut self) -> Result<Value, String> {
        self.call("hover", json!({ "path": "src/main.rs", "line": 2, "symbol": "String" }))
    }

    /// An editor's call of slot handler `method` about `src/main.rs`, with `args` added.
    pub fn editor(&mut self, method: &str, args: Value) -> Value {
        let mut params = json!({ "workspace": "w", "slot": method, "args": { "path": "src/main.rs", "version": "v1", "rev": 3 } });
        if let Value::Object(more) = args {
            for (key, value) in more {
                params["args"][key] = value;
            }
        }
        self.plugin_handle(method, params)
    }

    /// The plugin's handler `method` called with `params`; an error as `{ error }`.
    pub fn plugin_handle(&mut self, method: &str, params: Value) -> Value {
        self.plugin.handle(method, &params, &mut self.out).unwrap_or_else(|error| json!({ "error": format!("{error:?}") }))
    }

    pub fn tick(&mut self) {
        self.plugin.timer(TIMER, &mut self.out);
    }

    pub fn heard(&self, which: usize, method: &str) -> Vec<Value> {
        self.analyzers[which].borrow().heard.iter().filter(|message| message["method"] == method).cloned().collect()
    }

    /// The first rust-analyzer's state, borrowed.
    pub fn first(&self) -> std::cell::Ref<'_, Analyzer> {
        self.analyzers[0].borrow()
    }
}
