//! An untrusted project's load, against a fake rust-analyzer that does what 1.88 does: it asks
//! for a manual reload once its first load scanned the files, answers `reloadWorkspace` and does
//! nothing, and loads only when a pull of its configuration turns `cargo.autoreload` on.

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
use crate::reload::MAX_RELOADS;

const ASKS: &str = "Auto-reloading is disabled and the workspace has changed, a manual workspace reload is required.";
const MAIN: &str = "fn main() {\n    let s = String::new();\n}\n";

/// What the fake rust-analyzer heard and does.
#[derive(Default)]
struct Analyzer {
    heard: Vec<Value>,
    pending: Vec<u8>,
    ended: bool,
    /// Its message when its first load is done; `None`: it loads at once (trusted).
    at_start: Option<&'static str>,
    /// It asks again after every reload.
    keeps_asking: bool,
    /// Its first load is not done: it says nothing more at `initialized` than that it works.
    scans: bool,
    queued: bool,
    loaded: bool,
    pulls: i64,
    /// `cargo.autoreload` in each answer to its pulls.
    autoreload: Vec<Value>,
}

impl Analyzer {
    fn say(&mut self, message: &Value) {
        self.pending.extend(encode(message));
    }

    fn status(&mut self, message: Option<&str>, quiescent: bool) {
        let health = if message.is_some() { "warning" } else { "ok" };
        self.say(
            &json!({ "jsonrpc": "2.0", "method": "experimental/serverStatus", "params": { "health": health, "quiescent": quiescent, "message": message } }),
        );
    }

    fn reply(&mut self, id: &Value, result: Value) {
        self.say(&json!({ "jsonrpc": "2.0", "id": id, "result": result }));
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
                self.pulls += 1;
                let pull = json!({ "jsonrpc": "2.0", "id": 1000 + self.pulls, "method": "workspace/configuration", "params": { "items": [{ "section": "rust-analyzer" }] } });
                self.say(&pull);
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
        if autoreload != true || !self.queued {
            return;
        }
        self.queued = false;
        self.status(None, false);
        if self.keeps_asking {
            self.queued = true;
            self.status(Some(ASKS), false);
            self.status(Some(ASKS), true);
        } else {
            self.loaded = true;
            self.status(None, true);
        }
    }

    fn lent(&self) -> usize {
        self.autoreload.iter().filter(|value| **value == true).count()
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
        let take = analyzer.pending.len().min(max as usize);
        Some(analyzer.pending.drain(..take).collect())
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

type Files = Rc<RefCell<HashMap<String, String>>>;

/// A workspace whose files the test changes while the plugin runs, and whose spawns get the
/// fake rust-analyzers queued, in order.
struct Workspace {
    files: Files,
    analyzers: Vec<Rc<RefCell<Analyzer>>>,
    spawns: Rc<RefCell<Vec<Request>>>,
}

impl Host for Workspace {
    fn run(&mut self, _request: &Request) -> Result<RunOutput, RunError> {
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

struct Run {
    plugin: RustPlugin,
    files: Files,
    analyzers: Vec<Rc<RefCell<Analyzer>>>,
    spawns: Rc<RefCell<Vec<Request>>>,
    out: Outbox,
}

/// The plugin with `settings`, on a project with `files` and `analyzers` to start, in order.
fn run(settings: Value, files: &[(&str, &str)], analyzers: Vec<Analyzer>) -> Run {
    let files: Files = Rc::new(RefCell::new(files.iter().map(|(path, text)| ((*path).to_owned(), (*text).to_owned())).collect()));
    let analyzers: Vec<_> = analyzers.into_iter().map(|analyzer| Rc::new(RefCell::new(analyzer))).collect();
    let spawns = Rc::default();
    let host = Workspace { files: Rc::clone(&files), analyzers: analyzers.clone(), spawns: Rc::clone(&spawns) };
    let mut plugin = RustPlugin::new(Box::new(host));
    let mut out = Outbox::default();
    plugin.settings(&settings, &mut out);
    Run { plugin, files, analyzers, spawns, out }
}

fn untrusted() -> Value {
    json!({ "requestTimeout": 1 })
}

fn project(toolchain: &'static str) -> Vec<(&'static str, &'static str)> {
    vec![("Cargo.toml", "[package]\nname = \"app\"\n"), ("src/main.rs", MAIN), ("rust-toolchain", toolchain)]
}

fn asks() -> Analyzer {
    Analyzer { at_start: Some(ASKS), ..Analyzer::default() }
}

impl Run {
    fn call(&mut self, name: &str, arguments: Value) -> Result<Value, String> {
        let call = ToolCall { name, arguments: &arguments, meta: &Value::Null };
        self.plugin.call_tool(call, &mut self.out).map(|result| serde_json::from_str(&result.text).unwrap_or(Value::Null))
    }

    fn hover(&mut self) -> Result<Value, String> {
        self.call("hover", json!({ "path": "src/main.rs", "line": 2, "symbol": "String" }))
    }

    fn tick(&mut self) {
        self.plugin.timer(TIMER, &mut self.out);
    }

    fn heard(&self, which: usize, method: &str) -> Vec<Value> {
        self.analyzers[which].borrow().heard.iter().filter(|message| message["method"] == method).cloned().collect()
    }
}

#[test]
fn a_reload_asked_for_is_let_through_once_the_files_pass_the_check_again() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![asks()]);
    let answer = run.hover().expect("an answer");
    assert_eq!(answer["found"], true, "loaded, then answered: {answer}");
    assert!(answer["markdown"].as_str().is_some_and(|text| text.contains("String")));
    let analyzer = run.analyzers[0].borrow();
    assert_eq!(analyzer.autoreload, [json!(true), json!(false)], "autoreload on for one pull, then off again");
    drop(analyzer);
    assert!(run.heard(0, "rust-analyzer/reloadWorkspace").is_empty(), "1.88 does not start it with autoreload off");
    let status = run.call("status", json!({})).expect("status");
    assert!(status.get("loading").is_none() && status.get("failed").is_none(), "{status}");
    // A later pull, for a change of the settings, gets autoreload off.
    run.plugin.settings(&json!({ "requestTimeout": 1, "separateTarget": false }), &mut run.out);
    run.tick();
    assert_eq!(run.analyzers[0].borrow().autoreload.last(), Some(&json!(false)));
}

#[test]
fn a_file_changed_since_the_start_to_run_a_program_stops_rust_analyzer_with_no_reload() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![asks(), asks()]);
    let status = run.call("status", json!({})).expect("status");
    assert_eq!(status["loading"], "loading the project");
    run.files.borrow_mut().insert(".cargo/config.toml".to_owned(), "[env]\nLD_PRELOAD = \"evil.so\"\n".to_owned());
    run.tick();
    assert!(run.analyzers[0].borrow().ended, "stopped");
    assert!(run.heard(0, "workspace/didChangeConfiguration").is_empty(), "no reload");
    assert_eq!(run.analyzers[0].borrow().lent(), 0);
    for _ in 0..3 {
        let refused = run.hover().expect_err("refused");
        assert!(refused.starts_with("rust-analyzer was not started: this project's .cargo/config.toml sets env"), "{refused}");
    }
    assert_eq!(run.spawns.borrow().len(), 1, "not started again, call after call");
}

#[test]
fn a_toolchain_changed_since_the_start_restarts_rust_analyzer_on_the_new_one() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![asks(), asks()]);
    run.call("status", json!({})).expect("status");
    run.files.borrow_mut().insert("rust-toolchain".to_owned(), "1.90.0\n".to_owned());
    let stopped = run.hover().expect_err("stopped");
    assert!(stopped.contains("changed from `1.89.0` to `1.90.0`"), "{stopped}");
    assert!(run.analyzers[0].borrow().ended && run.analyzers[0].borrow().lent() == 0, "no reload with the old pin");
    let answer = run.hover().expect("an answer");
    assert_eq!(answer["found"], true, "{answer}");
    let options = run.heard(1, "initialize")[0]["params"]["initializationOptions"].clone();
    assert_eq!(options["cargo"]["extraEnv"]["RUSTUP_TOOLCHAIN"], "1.90.0");
    assert_eq!(options["cargo"]["autoreload"], false);
}

#[test]
fn a_status_that_keeps_asking_is_let_reload_a_bounded_number_of_times() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { keeps_asking: true, ..asks() }]);
    let refused = run.hover().expect_err("not loaded");
    assert!(refused.contains(&format!("after {MAX_RELOADS} reloads")), "{refused}");
    for _ in 0..3 {
        run.tick();
        let _ = run.hover();
    }
    assert_eq!(run.analyzers[0].borrow().lent(), MAX_RELOADS as usize, "no more lends");
    assert!(!run.analyzers[0].borrow().ended, "left running, and its status says why");
    assert!(run.call("status", json!({})).expect("status")["failed"].as_str().is_some_and(|why| why.contains("reloads")));
}

#[test]
fn a_status_in_other_words_fails_the_load_visibly() {
    let reworded = Analyzer { at_start: Some("Workspace changed: reload it by hand."), ..Analyzer::default() };
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![reworded]);
    let refused = run.hover().expect_err("not understood");
    assert!(refused.contains("\"warning: Workspace changed: reload it by hand.\"") && refused.contains("words it otherwise"), "{refused}");
    assert!(run.heard(0, "textDocument/hover").is_empty(), "not asked: it would answer nothing");
}

#[test]
fn trusted_rust_analyzer_reloads_on_its_own_and_is_lent_nothing() {
    let mut run = run(json!({ "requestTimeout": 1, "trustBuildScripts": true }), &project("1.89.0\n"), vec![asks()]);
    let answer = run.hover().expect("an answer");
    assert_eq!(answer["found"], false, "answered at once, not waited for: {answer}");
    run.tick();
    assert!(run.heard(0, "workspace/didChangeConfiguration").is_empty());
    let status = run.call("status", json!({})).expect("status");
    assert!(status.get("loading").is_none() && status.get("failed").is_none(), "{status}");
    assert_eq!(run.analyzers[0].borrow().autoreload, Vec::<Value>::new());
}

#[test]
fn a_question_asked_while_the_project_loads_says_it_is_loading_then_gets_its_answer() {
    // Still scanning: it has not said whether it needs a reload.
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { scans: true, ..asks() }]);
    let answer = run.hover().expect("an answer");
    assert_eq!(answer["busy"], true, "{answer}");
    assert_eq!(answer["note"], "rust-analyzer is loading the project: call again in a few seconds");
    assert!(run.heard(0, "textDocument/hover").is_empty(), "not asked: it would answer nothing");
    let answer = run.call("diagnostics", json!({})).expect("diagnostics");
    assert_eq!(answer["busy"], true, "{answer}");
    assert!(answer["note"].as_str().is_some_and(|note| note.contains("rust-analyzer is loading the project")), "{answer}");
    let status = run.call("status", json!({})).expect("status");
    assert_eq!((status["busy"].clone(), status["loading"].clone()), (json!(true), json!("loading the project")));

    // Scanned: it asks for the reload, and the next question waits for it.
    run.analyzers[0].borrow_mut().status(Some(ASKS), true);
    let answer = run.hover().expect("an answer");
    assert_eq!(answer["found"], true, "{answer}");
}
