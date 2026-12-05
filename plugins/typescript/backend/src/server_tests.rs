//! Which TypeScript the server runs: the one beside typescript-language-server unless the person
//! allows the project's own, so a repository's `node_modules/typescript` (and the tsconfig
//! `plugins` tsserver loads from beside it) never runs on open.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use papote_plugin_sdk::programs::{Request, RunError, RunOutput};
use serde_json::{Value, json};

use crate::host::{Host, Pipe};
use crate::server;
use crate::tests::{FakePipe, Wire, fake, sent};

const GLOBAL: &str = "C:/Users/me/AppData/Roaming/npm/node_modules/typescript/lib/tsserver.js";

/// A host whose `node` prints the workspace's folder, then `find` for the tsserver search.
struct Programs {
    find: (Option<i32>, &'static str),
    runs: Rc<RefCell<Vec<Request>>>,
    pipe: Option<FakePipe>,
}

impl Host for Programs {
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
        self.runs.borrow_mut().push(request.clone());
        let (exit_code, stdout) = if request.args.first().is_some_and(|arg| arg == "-p") { (Some(0), "C:\\work\\app\n") } else { self.find };
        Ok(RunOutput { exit_code, stdout: stdout.as_bytes().to_vec(), ..RunOutput::default() })
    }

    fn spawn(&mut self, _request: &Request) -> Result<Box<dyn Pipe>, RunError> {
        Ok(Box::new(self.pipe.take().expect("spawned once")))
    }

    fn read(&self, path: &str) -> Result<String, String> {
        Err(format!("cannot read {path}"))
    }

    fn exists(&self, _path: &str) -> bool {
        false
    }

    fn project_file(&self) -> Option<String> {
        None
    }
}

fn start(settings: Value, find: (Option<i32>, &'static str)) -> (Result<Value, String>, Vec<Request>) {
    let (pipe, wire): (FakePipe, Rc<RefCell<Wire>>) = fake(HashMap::new());
    let runs = Rc::default();
    let mut host = Programs { find, runs: Rc::clone(&runs), pipe: Some(pipe) };
    let started = server::start(&mut host, &settings).map(|_| sent(&wire, "initialize").remove(0)["params"]["initializationOptions"].clone());
    let runs = runs.borrow().clone();
    (started, runs)
}

#[test]
fn by_default_the_server_runs_the_typescript_beside_it_never_the_projects() {
    let (options, runs) = start(json!({}), (Some(0), "C:/Users/me/AppData/Roaming/npm/node_modules/typescript/lib/tsserver.js\n"));
    let options = options.unwrap();
    assert_eq!(options["tsserver"], json!({ "path": GLOBAL }));
    assert_eq!(options["disableAutomaticTypingAcquisition"], true);
    assert_eq!(options.get("plugins"), None, "no global tsserver plugin is asked for");
    let find = runs.iter().find(|run| run.args.first().is_some_and(|arg| arg == "-e")).expect("searched");
    assert_eq!(find.program, "node");
    assert_eq!(find.cwd, None, "searched from /data, not the workspace");
    assert!(find.args[1].contains("typescript/lib/tsserver.js") && !find.args[1].contains("cwd"));
}

#[test]
fn without_a_typescript_beside_the_server_it_does_not_start() {
    for find in [(Some(3), ""), (Some(0), ""), (Some(0), "a\nb\n"), (None, GLOBAL)] {
        let (options, _) = start(json!({}), find);
        assert!(options.unwrap_err().contains("npm install -g typescript-language-server typescript"), "{find:?}");
    }
}

#[test]
fn the_projects_own_typescript_only_once_the_person_allows_it() {
    let (options, runs) = start(json!({ "useProjectTypescript": true }), (Some(3), ""));
    assert_eq!(options.unwrap().get("tsserver"), None);
    assert!(runs.iter().all(|run| run.args.first().is_none_or(|arg| arg != "-e")), "no search: {runs:?}");
    for value in [json!("true"), json!(1), Value::Null] {
        assert!(!server::uses_project_typescript(&json!({ "useProjectTypescript": value })));
    }
    assert_eq!(server::initialization_options(&json!({}), Some(GLOBAL))["tsserver"]["path"], GLOBAL);
}
