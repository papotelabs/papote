//! The backend: the server started on first use and again after it stopped, the timer kept in
//! step with it, and the calls a plugin forwards.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use papote_plugin_sdk::Outbox;
use papote_plugin_sdk::outbox::TimerChange;
use serde_json::{Value, json};

use super::*;
use crate::backend::{Backend, TIMER};

/// A server the backend starts through the host, as a plugin's does.
struct Launched;

impl Server for Launched {
    const NAME: &'static str = "launched-server";
    const BUSY: &'static str = "warming up";
    const PLUGIN: &'static str = "Launch";
    const CONFIG_SECTION: Option<&'static str> = Some("launched");

    fn start(host: &mut dyn Host, settings: &Value) -> Result<Session<Self>, String> {
        Session::launch(
            host,
            &["--stdio"],
            ROOT.to_owned(),
            Self::config_of(settings),
        )
    }

    fn config_of(settings: &Value) -> Value {
        settings.get("server").cloned().unwrap_or(Value::Null)
    }

    fn workspace_capabilities() -> Value {
        json!({})
    }

    fn language_id(path: &str) -> Result<&'static str, String> {
        Plain::language_id(path)
    }

    fn is_source(path: &str) -> bool {
        Plain::is_source(path)
    }
}

/// The servers each spawn starts, in turn, and the requests it was asked to spawn.
#[derive(Default)]
struct Spawns {
    servers: VecDeque<Result<FakePipe, RunError>>,
    asked: Vec<Request>,
}

/// A host whose `spawn` hands out the servers of a shared [`Spawns`].
struct Spawning {
    files: Files,
    spawns: Rc<RefCell<Spawns>>,
}

impl Host for Spawning {
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
        self.files.run(request)
    }

    fn spawn(&mut self, request: &Request) -> Result<Box<dyn Pipe>, RunError> {
        let mut spawns = self.spawns.borrow_mut();
        spawns.asked.push(request.clone());
        match spawns.servers.pop_front() {
            Some(Ok(pipe)) => Ok(Box::new(pipe)),
            Some(Err(error)) => Err(error),
            None => Err(RunError::Failed("no more servers".to_owned())),
        }
    }

    fn read(&self, path: &str) -> Result<String, String> {
        self.files.read(path)
    }

    fn exists(&self, path: &str) -> bool {
        self.files.exists(path)
    }
}

fn backend() -> (Backend<Launched>, Rc<RefCell<Spawns>>) {
    let spawns = Rc::new(RefCell::new(Spawns::default()));
    let host = Spawning {
        files: files(),
        spawns: spawns.clone(),
    };
    (Backend::new(Box::new(host)), spawns)
}

/// Queues a server for the next spawn, answering `answers`; its wire.
fn next_server(
    spawns: &Rc<RefCell<Spawns>>,
    answers: HashMap<&'static str, Value>,
) -> Rc<RefCell<Wire>> {
    let (pipe, wire) = fake(answers);
    spawns.borrow_mut().servers.push_back(Ok(pipe));
    wire
}

fn timer_on(out: &Outbox) -> Option<bool> {
    out.timer_changes().last().map(|change| match change {
        TimerChange::Every { id, .. } => id == TIMER,
        TimerChange::Stop { .. } => false,
    })
}

#[test]
fn an_unknown_tool_starts_nothing() {
    let (mut backend, spawns) = backend();
    let mut out = Outbox::default();
    let error = backend
        .call_tool("rm", &json!({}), &mut out)
        .expect_err("unknown");
    assert_eq!(error, "Unknown tool rm.");
    assert!(spawns.borrow().asked.is_empty());
    assert!(out.timer_changes().is_empty());
}

#[test]
fn the_first_tool_starts_the_server_in_the_workspace_and_sets_the_timer() {
    let (mut backend, spawns) = backend();
    let wire = next_server(&spawns, HashMap::new());
    backend.settings(&json!({ "server": { "a": 1 } }));
    let mut out = Outbox::default();
    let answer = backend
        .call_tool("status", &json!({}), &mut out)
        .expect("status");
    assert_eq!(answer["running"], true);
    assert_eq!(timer_on(&out), Some(true));
    assert_eq!(spawns.borrow().asked[0].program, "launched-server");
    assert_eq!(spawns.borrow().asked[0].args, ["--stdio"]);
    assert_eq!(
        sent(&wire, "initialize")[0]["params"]["initializationOptions"],
        json!({ "a": 1 })
    );
    // Running: the next call starts nothing.
    backend
        .call_tool("status", &json!({}), &mut out)
        .expect("status");
    assert_eq!(spawns.borrow().asked.len(), 1);
}

#[test]
fn a_server_that_stopped_is_started_again_on_the_next_call() {
    let (mut backend, spawns) = backend();
    let first = next_server(&spawns, HashMap::new());
    let mut out = Outbox::default();
    backend
        .call_tool("status", &json!({}), &mut out)
        .expect("status");
    first.borrow_mut().ended = true;
    backend.timer(TIMER, &mut out);
    assert_eq!(timer_on(&out), Some(false), "the timer stops with it");

    next_server(&spawns, HashMap::new());
    backend
        .call_tool("status", &json!({}), &mut out)
        .expect("status");
    assert_eq!(spawns.borrow().asked.len(), 2);
    assert_eq!(timer_on(&out), Some(true));
}

#[test]
fn a_server_that_cannot_start_is_the_tools_error_and_keeps_the_timer_off() {
    let (mut backend, spawns) = backend();
    spawns
        .borrow_mut()
        .servers
        .push_back(Err(RunError::NotGranted("launched-server".to_owned())));
    let mut out = Outbox::default();
    let error = backend
        .call_tool("status", &json!({}), &mut out)
        .expect_err("not granted");
    // The page that cures it is named by the plugin's title, not its id.
    assert_eq!(
        error,
        "launched-server is not granted to Launch: press Grant again beside \
         program:launched-server under What it may touch in Settings › Plugins › Launch \
         (Unblock first if it is blocked)"
    );
    assert_eq!(timer_on(&out), Some(false));

    // One that answers `initialize` with an error is stopped, and says so.
    let wire = next_server(&spawns, HashMap::from([("initialize", json!("busy"))]));
    let error = backend
        .call_tool("status", &json!({}), &mut out)
        .expect_err("did not start");
    assert!(
        error.starts_with("launched-server did not start: launched-server is busy"),
        "{error}"
    );
    assert!(wire.borrow().ended, "killed");
}

#[test]
fn editor_handlers_ask_only_about_the_servers_files() {
    let (mut backend, spawns) = backend();
    let mut out = Outbox::default();
    let error = backend
        .handle("nothing", &json!({}), &mut out)
        .expect_err("no such handler");
    assert_eq!(error.code, papote_plugin_sdk::RpcError::no_method("x").code);

    let readme = json!({ "args": { "path": "README.md", "rev": 3 } });
    let answer = backend.handle("hover", &readme, &mut out).expect("nothing");
    assert_eq!(answer, json!({ "items": [], "rev": 3 }));
    assert!(spawns.borrow().asked.is_empty(), "nothing started for it");

    let outside = json!({ "args": { "path": "../secret.plain", "rev": 3 } });
    let error = backend
        .handle("hover", &outside, &mut out)
        .expect_err("refused");
    assert_eq!(
        error.code,
        papote_plugin_sdk::RpcError::invalid_params("x").code
    );

    next_server(&spawns, HashMap::new());
    let main = json!({ "args": { "path": "src/main.plain", "rev": 4 } });
    let answer = backend
        .handle("diagnostics", &main, &mut out)
        .expect("diagnostics");
    assert_eq!(answer["rev"], 4);
    assert_eq!(timer_on(&out), Some(true));

    // A handler on a server that cannot start is a failure, not a panic.
    let (mut backend, _spawns) = self::backend();
    let error = backend
        .handle("diagnostics", &main, &mut out)
        .expect_err("cannot start");
    assert!(error.message.contains("no more servers"), "{error:?}");
}

#[test]
fn the_timer_reads_the_servers_notifications_and_other_timers_only_keep_it_in_step() {
    let (mut backend, spawns) = backend();
    let mut out = Outbox::default();
    backend.timer(TIMER, &mut out);
    assert_eq!(timer_on(&out), Some(false), "no server, no timer");

    let wire = next_server(&spawns, HashMap::new());
    backend
        .call_tool("status", &json!({}), &mut out)
        .expect("status");
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": 1, "value": { "kind": "begin", "title": "Loading" } } }),
    );
    backend.timer("other", &mut out);
    backend.timer(TIMER, &mut out);
    let answer = backend
        .call_tool("status", &json!({}), &mut out)
        .expect("status");
    assert_eq!(answer["working"][0]["title"], "Loading");
}

#[test]
fn new_settings_reach_the_running_server() {
    let (mut backend, spawns) = backend();
    let wire = next_server(&spawns, HashMap::new());
    let mut out = Outbox::default();
    backend
        .call_tool("status", &json!({}), &mut out)
        .expect("status");
    backend.settings(&json!({ "server": { "b": 2 }, "requestTimeout": 0 }));
    assert_eq!(sent(&wire, "workspace/didChangeConfiguration").len(), 1);
    // A request timeout out of range is clamped, never zero: the hover still gets its answer.
    backend.settings(&json!({ "server": { "b": 2 }, "requestTimeout": u64::MAX }));
    assert_eq!(sent(&wire, "workspace/didChangeConfiguration").len(), 1);
    let error = backend
        .call_tool(
            "hover",
            &json!({ "path": "src/main.plain", "line": 1, "col": 0 }),
            &mut out,
        )
        .expect_err("the fake answers no hover");
    assert!(error.contains("answered an error"), "{error}");
}

#[test]
fn the_host_is_lent_to_the_plugin() {
    let (mut backend, spawns) = backend();
    let request = Request::new("git", ["status"]);
    assert!(backend.host_mut().run(&request).is_err());
    assert!(backend.host_mut().spawn(&request).is_err());
    assert_eq!(spawns.borrow().asked.len(), 1);
}

#[test]
fn stop_kills_the_server_and_the_next_call_starts_another() {
    let (mut backend, spawns) = backend();
    let mut out = Outbox::default();
    assert!(!backend.stop(&mut out), "none runs yet");
    assert_eq!(backend.session_root(), None);
    let first = next_server(&spawns, HashMap::new());
    backend
        .call_tool("status", &json!({}), &mut out)
        .expect("status");
    assert_eq!(backend.session_root(), Some(ROOT));
    let mut out = Outbox::default();
    assert!(backend.stop(&mut out));
    assert!(first.borrow().ended, "killed");
    assert_eq!(timer_on(&out), Some(false), "the timer stops with it");
    assert_eq!(backend.session_root(), None);
    next_server(&spawns, HashMap::new());
    backend
        .call_tool("status", &json!({}), &mut out)
        .expect("status");
    assert_eq!(spawns.borrow().asked.len(), 2);
}
