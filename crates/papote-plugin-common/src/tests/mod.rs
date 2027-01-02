//! Native tests of the shared code, against a fake server and two made-up kinds of server: one
//! that pulls its configuration and reports its status (as rust-analyzer does), one that does
//! neither.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use papote_plugin_sdk::programs::{Request, RunError, RunOutput};
use serde_json::{Value, json};

use crate::host::{Host, Pipe};
use crate::lsp::{Decoder, encode};
use crate::server::Server;
use crate::session::{Failure, Session};
use crate::{editor, paths, tools};

const ROOT: &str = "C:/work/app";
const SHORT: Duration = Duration::from_millis(300);

/// A server that pulls its configuration, sends its status, and forgets closed files' diagnostics.
struct Pulling;

impl Server for Pulling {
    const NAME: &'static str = "pulling-server";
    const BUSY: &'static str = "indexing";
    const PLUGIN: &'static str = "Pull";
    const CONFIG_SECTION: Option<&'static str> = Some("pulling");
    const SERVER_STATUS: bool = true;

    fn start(_host: &mut dyn Host, _settings: &Value) -> Result<Session<Self>, String> {
        Err("not in tests".to_owned())
    }

    fn config_of(settings: &Value) -> Value {
        settings.clone()
    }

    fn workspace_capabilities() -> Value {
        json!({ "configuration": true })
    }

    fn language_id(_path: &str) -> Result<&'static str, String> {
        Ok("pull")
    }

    fn is_source(path: &str) -> bool {
        path.ends_with(".pull")
    }
}

/// A server that reads its options once, is busy only on progress, and handles `.plain` files.
struct Plain;

impl Server for Plain {
    const NAME: &'static str = "plain-server";
    const BUSY: &'static str = "loading";
    const PLUGIN: &'static str = "Plain";
    const FORGET_CLOSED_DIAGNOSTICS: bool = true;

    fn start(_host: &mut dyn Host, _settings: &Value) -> Result<Session<Self>, String> {
        Err("not in tests".to_owned())
    }

    fn config_of(settings: &Value) -> Value {
        settings.clone()
    }

    fn workspace_capabilities() -> Value {
        json!({ "symbol": {} })
    }

    fn language_id(path: &str) -> Result<&'static str, String> {
        if Self::is_source(path) {
            Ok("plain")
        } else {
            Err(format!("{path} is not a plain file"))
        }
    }

    fn is_source(path: &str) -> bool {
        path.ends_with(".plain")
    }

    fn tool_path(path: &str) -> Result<String, String> {
        let path = paths::checked(path)?;
        if Self::is_source(&path) {
            Ok(path)
        } else {
            Err(format!("{path} is not a plain file"))
        }
    }

    fn is_ident(c: char) -> bool {
        c.is_alphanumeric() || c == '$'
    }

    fn code_of(item: &Value) -> Option<String> {
        item.get("code").map(|code| format!("P{code}"))
    }

    fn prepare_symbol_search(session: &mut Session<Self>, host: &dyn Host) -> Result<(), Failure> {
        if !session.has_opened() {
            let first = host
                .project_file()
                .ok_or_else(|| Failure::Error("no file to search from".to_owned()))?;
            session.sync(host, &first)?;
        }
        Ok(())
    }

    fn diagnostics_note(only_file: bool) -> Option<&'static str> {
        (!only_file).then_some("only opened files are checked")
    }
}

// ---------- a fake server ----------

type Respond = Box<dyn FnMut(&Value) -> Vec<Value>>;

/// What the fake server was sent, and what it has to say.
#[derive(Default)]
struct Wire {
    sent: Vec<Value>,
    pending: Vec<u8>,
    stderr: Vec<u8>,
    ended: bool,
    /// Whether writing fails, as when its input is closed.
    closed: bool,
}

struct FakePipe {
    wire: Rc<RefCell<Wire>>,
    decoder: Decoder,
    respond: Respond,
}

impl Pipe for FakePipe {
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.wire.borrow().closed {
            return Err("broken pipe".to_owned());
        }
        self.decoder.push(bytes);
        while let Some(message) = self.decoder.take_message() {
            let message = message?;
            let replies = (self.respond)(&message);
            let mut wire = self.wire.borrow_mut();
            wire.sent.push(message);
            for reply in replies {
                wire.pending.extend(encode(&reply));
            }
        }
        Ok(())
    }

    fn read(&mut self, max: u32, _wait_ms: u32) -> Option<Vec<u8>> {
        let mut wire = self.wire.borrow_mut();
        if wire.ended && wire.pending.is_empty() {
            return None;
        }
        let take = wire.pending.len().min(max as usize).min(97);
        // 97 bytes at a time: frames are split anywhere, and the decoder must cope.
        Some(wire.pending.drain(..take).collect())
    }

    fn drain_stderr(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.wire.borrow_mut().stderr)
    }

    fn ended(&mut self) -> bool {
        self.wire.borrow().ended
    }

    fn kill(&mut self) {
        self.wire.borrow_mut().ended = true;
    }
}

/// A server that answers `initialize` (unless `answers` says otherwise), each other request
/// with `answers[method]`, and a notification with the message `answers["after <method>"]`.
fn fake(answers: HashMap<&'static str, Value>) -> (FakePipe, Rc<RefCell<Wire>>) {
    let wire = Rc::new(RefCell::new(Wire::default()));
    let respond: Respond = Box::new(move |message| {
        let method = message.get("method").and_then(Value::as_str);
        let (Some(id), Some(method)) = (message.get("id"), method) else {
            let after = method.and_then(|method| answers.get(format!("after {method}").as_str()));
            return after.cloned().into_iter().collect();
        };
        if method == "initialize" && !answers.contains_key("initialize") {
            return vec![
                json!({ "jsonrpc": "2.0", "id": id, "result": { "capabilities": {}, "serverInfo": { "name": "fake", "version": "1.2.3" } } }),
            ];
        }
        match answers.get(method) {
            Some(Value::String(code)) if code == "busy" => vec![
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32801, "message": "content modified" } }),
            ],
            Some(Value::String(code)) if code == "silent" => Vec::new(),
            Some(result) => vec![json!({ "jsonrpc": "2.0", "id": id, "result": result })],
            None => vec![
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "unknown" } }),
            ],
        }
    });
    let pipe = FakePipe {
        wire: wire.clone(),
        decoder: Decoder::default(),
        respond,
    };
    (pipe, wire)
}

/// The workspace's files.
#[derive(Default)]
struct Files(HashMap<String, String>);

impl Host for Files {
    fn run(&mut self, _request: &Request) -> Result<RunOutput, RunError> {
        Err(RunError::ProgramMissing("not in tests".into()))
    }

    fn spawn(&mut self, _request: &Request) -> Result<Box<dyn Pipe>, RunError> {
        Err(RunError::ProgramMissing("not in tests".into()))
    }

    fn read(&self, path: &str) -> Result<String, String> {
        self.0
            .get(path)
            .cloned()
            .ok_or_else(|| format!("cannot read {path}"))
    }

    fn exists(&self, path: &str) -> bool {
        self.0.contains_key(path)
    }

    fn project_file(&self) -> Option<String> {
        let mut names: Vec<&String> = self
            .0
            .keys()
            .filter(|name| Plain::is_source(name))
            .collect();
        names.sort();
        names.first().map(|name| (*name).clone())
    }
}

fn files() -> Files {
    Files(HashMap::from([
        (
            "src/main.plain".to_owned(),
            "import parse\nrun $parse(parse)\n".to_owned(),
        ),
        ("src/util.plain".to_owned(), "def parse(text)\n".to_owned()),
        ("README.md".to_owned(), "# app\n".to_owned()),
    ]))
}

fn uri(path: &str) -> String {
    paths::uri_of(&format!("{ROOT}/{path}"))
}

fn started<S: Server>(
    answers: HashMap<&'static str, Value>,
    config: Value,
) -> (Session<S>, Rc<RefCell<Wire>>) {
    let (pipe, wire) = fake(answers);
    let mut session = Session::<S>::new(Box::new(pipe), ROOT.to_owned(), config);
    session
        .initialize(Duration::from_secs(1))
        .expect("initialized");
    (session, wire)
}

fn sent(wire: &Rc<RefCell<Wire>>, method: &str) -> Vec<Value> {
    wire.borrow()
        .sent
        .iter()
        .filter(|message| message["method"] == method)
        .cloned()
        .collect()
}

/// Queues a message from the server, as if it had written it.
fn server_says(wire: &Rc<RefCell<Wire>>, message: Value) {
    wire.borrow_mut().pending.extend(encode(&message));
}

mod agent_tools;
mod editor_outline;
mod editor_refactor;
mod editor_slots;
mod hostile;
mod lsp_session;
mod readiness;
mod started_backend;
