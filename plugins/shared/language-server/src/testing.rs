//! The fakes the plugins' tests share: a language server that answers from a table, and a host
//! whose workspace is a map of files and whose programs answer from a closure, recording every
//! request.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use papote_plugin_common::host::{Host, Pipe};
use papote_plugin_common::lsp::{Decoder, encode};
use papote_plugin_common::server::Server;
use papote_plugin_common::session::Session;
use papote_plugin_sdk::programs::{Request, RunError, RunOutput};
use serde_json::{Value, json};

/// The project's folder on the host, in the tests.
pub const ROOT: &str = "C:/work/app";
/// The version the fake server gives in `initialize`.
pub const SERVER_VERSION: &str = "1.2.3";

type Respond = Box<dyn FnMut(&Value) -> Vec<Value>>;

/// What the fake server was sent, and what it has to say.
#[derive(Default)]
pub struct Wire {
    pub sent: Vec<Value>,
    pub pending: Vec<u8>,
    pub ended: bool,
}

/// The fake server's pipes.
pub struct FakePipe {
    wire: Rc<RefCell<Wire>>,
    decoder: Decoder,
    respond: Respond,
}

impl Pipe for FakePipe {
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.wire.borrow().ended {
            return Err("ended".to_owned());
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
        // 97 bytes at a time: frames are split anywhere, and the decoder must cope.
        let take = wire.pending.len().min(max as usize).min(97);
        Some(wire.pending.drain(..take).collect())
    }

    fn drain_stderr(&mut self) -> Vec<u8> {
        Vec::new()
    }

    fn ended(&mut self) -> bool {
        self.wire.borrow().ended
    }

    fn kill(&mut self) {
        self.wire.borrow_mut().ended = true;
    }
}

/// A server that answers `initialize`, and each other request with `answers[method]`: `"busy"`
/// answers content-modified, `"silent"` nothing.
pub fn fake(answers: HashMap<&'static str, Value>) -> (FakePipe, Rc<RefCell<Wire>>) {
    let wire = Rc::new(RefCell::new(Wire::default()));
    let respond: Respond = Box::new(move |message| {
        let (Some(id), Some(method)) = (message.get("id"), message.get("method").and_then(Value::as_str)) else {
            return Vec::new();
        };
        if method == "initialize" {
            return vec![json!({ "jsonrpc": "2.0", "id": id, "result": { "capabilities": {}, "serverInfo": { "name": "fake", "version": SERVER_VERSION } } })];
        }
        match answers.get(method) {
            Some(Value::String(code)) if code == "busy" => {
                vec![json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32801, "message": "content modified" } })]
            }
            Some(Value::String(code)) if code == "silent" => Vec::new(),
            Some(result) => vec![json!({ "jsonrpc": "2.0", "id": id, "result": result })],
            None => vec![json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "unknown" } })],
        }
    });
    (FakePipe { wire: Rc::clone(&wire), decoder: Decoder::default(), respond }, wire)
}

/// A session with a fake server answering `answers`, initialised on [`ROOT`] with `config`.
pub fn session<S: Server>(answers: HashMap<&'static str, Value>, config: Value) -> (Session<S>, Rc<RefCell<Wire>>) {
    let (pipe, wire) = fake(answers);
    let mut session = Session::new(Box::new(pipe), ROOT.to_owned(), config);
    session.initialize(Duration::from_secs(1)).expect("initialized");
    (session, wire)
}

/// What the fake server was sent with `method`.
pub fn sent(wire: &Rc<RefCell<Wire>>, method: &str) -> Vec<Value> {
    wire.borrow().sent.iter().filter(|message| message["method"] == method).cloned().collect()
}

/// Queues a message from the server, as if it had written it.
pub fn server_says(wire: &Rc<RefCell<Wire>>, message: Value) {
    wire.borrow_mut().pending.extend(encode(&message));
}

/// What a program printed and how it ended.
pub fn output(exit_code: Option<i32>, stdout: &str) -> Result<RunOutput, RunError> {
    Ok(RunOutput { exit_code, stdout: stdout.as_bytes().to_vec(), ..RunOutput::default() })
}

type Programs = Box<dyn FnMut(&Request) -> Result<RunOutput, RunError>>;

/// What a [`FakeHost`] was asked to run and spawn.
#[derive(Default)]
pub struct Asked {
    pub runs: Vec<Request>,
    pub spawns: Vec<Request>,
}

/// A host whose workspace is `files`, whose programs answer from `programs`, and whose spawns
/// get the fake servers queued in `servers`, in order.
pub struct FakeHost {
    pub files: HashMap<String, String>,
    pub programs: Programs,
    pub servers: Vec<FakePipe>,
    pub env: HashMap<String, String>,
    pub project_file: Option<String>,
    pub asked: Rc<RefCell<Asked>>,
}

impl FakeHost {
    /// A host with `files`, no program and no server.
    pub fn new(files: &[(&str, &str)]) -> FakeHost {
        FakeHost {
            files: files.iter().map(|(path, text)| ((*path).to_owned(), (*text).to_owned())).collect(),
            programs: Box::new(|request| Err(RunError::ProgramMissing(request.program.clone()))),
            servers: Vec::new(),
            env: HashMap::new(),
            project_file: None,
            asked: Rc::default(),
        }
    }

    /// Programs that answer with `programs`.
    pub fn programs(mut self, programs: impl FnMut(&Request) -> Result<RunOutput, RunError> + 'static) -> FakeHost {
        self.programs = Box::new(programs);
        self
    }

    /// One more server to hand a spawn.
    pub fn server(mut self, pipe: FakePipe) -> FakeHost {
        self.servers.push(pipe);
        self
    }
}

impl Host for FakeHost {
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
        self.asked.borrow_mut().runs.push(request.clone());
        (self.programs)(request)
    }

    fn spawn(&mut self, request: &Request) -> Result<Box<dyn Pipe>, RunError> {
        self.asked.borrow_mut().spawns.push(request.clone());
        if self.servers.is_empty() {
            return Err(RunError::ProgramMissing(request.program.clone()));
        }
        Ok(Box::new(self.servers.remove(0)))
    }

    fn read(&self, path: &str) -> Result<String, String> {
        self.files.get(path).cloned().ok_or_else(|| format!("cannot read {path}"))
    }

    fn exists(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    fn env(&self, name: &str) -> Option<String> {
        self.env.get(name).cloned()
    }

    fn project_file(&self) -> Option<String> {
        self.project_file.clone()
    }
}
