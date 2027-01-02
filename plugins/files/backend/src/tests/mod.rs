//! Tests of the four tools, natively, on temp folders: the component's logic without the
//! runner. `rg` is faked (missing, or canned output) and, when installed, run for real.

#![allow(clippy::unwrap_used)]

mod apply_edits_tests;
mod bound_tests;
mod decoration_tests;
mod edit_tests;
mod extend_save_tests;
mod extend_tests;
mod find_tests;
mod fix_tests;
mod hostile_tests;
mod image_tests;
mod lines_tests;
mod link_tests;
mod long_line_tests;
mod owners_tests;
mod pdf_tests;
mod range_tests;
mod read_tests;
mod rebase_tests;
mod review_tests;
mod search_tests;
mod sent_tests;
mod slot_tests;
mod symbol_tests;
mod tab_tests;
mod trash_tests;
mod unit_tests;
mod view_tests;
mod view_worktree_tests;
mod walk_search_tests;
mod worktree_tests;
mod write_tests;

use crate::plugin::Files;
use crate::rg::{Programs, RunOutput};
use crate::workspace::Workspace;
use papote_plugin_sdk::Server;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

/// A new empty folder under the system's temp folder, unique to this process and call.
pub fn temp_dir(name: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("papote-files-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `rg` as the runner answers when nothing is recorded for it. Clones share the count.
#[derive(Clone, Default)]
pub struct NoRg {
    pub calls: Rc<Cell<usize>>,
}

impl Programs for NoRg {
    fn run(&mut self, _: &std::path::Path, program: &str, _: &[String], _: Option<u32>) -> Result<RunOutput, String> {
        self.calls.set(self.calls.get() + 1);
        Err(format!("program-missing: {program}"))
    }
}

/// `rg` answering canned output, one per call, and keeping the arguments it got. Clones share
/// both, so a test keeps a handle after giving one to the plugin.
#[derive(Clone)]
pub struct CannedRg {
    outputs: Rc<RefCell<Vec<&'static str>>>,
    pub args: Rc<RefCell<Vec<Vec<String>>>>,
}

impl CannedRg {
    pub fn new(outputs: Vec<&'static str>) -> CannedRg {
        CannedRg {
            outputs: Rc::new(RefCell::new(outputs)),
            args: Rc::default(),
        }
    }
}

impl Programs for CannedRg {
    fn run(&mut self, _: &std::path::Path, _: &str, args: &[String], _: Option<u32>) -> Result<RunOutput, String> {
        self.args.borrow_mut().push(args.to_vec());
        let out = if self.outputs.borrow().is_empty() {
            ""
        } else {
            self.outputs.borrow_mut().remove(0)
        };
        let code = if out.is_empty() { 1 } else { 0 };
        Ok(RunOutput {
            exit_code: Some(code),
            stdout: out.as_bytes().to_vec(),
            ..RunOutput::default()
        })
    }
}

/// The real `rg`, in the folder the call gives, when it is on the PATH.
#[derive(Clone)]
pub struct RealRg;

impl RealRg {
    pub fn installed() -> bool {
        std::process::Command::new("rg").arg("--version").output().is_ok()
    }
}

impl Programs for RealRg {
    fn run(&mut self, cwd: &std::path::Path, program: &str, args: &[String], _: Option<u32>) -> Result<RunOutput, String> {
        let out = std::process::Command::new(program)
            .args(args)
            .current_dir(cwd)
            .output()
            .map_err(|e| format!("failed: {e}"))?;
        Ok(RunOutput {
            exit_code: out.status.code(),
            stdout: out.stdout,
            ..RunOutput::default()
        })
    }
}

/// A workspace with files, and a plugin on it.
pub struct Ws {
    pub root: PathBuf,
    /// The plugin's own data folder (`/data` in the component).
    pub data: PathBuf,
    pub server: Server<Files>,
}

impl Ws {
    pub fn new(name: &str, files: &[(&str, &[u8])]) -> Ws {
        let root = temp_dir(name);
        for (path, content) in files {
            let p = root.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, content).unwrap();
        }
        let data = temp_dir(&format!("{name}-data"));
        Ws {
            server: Server::new(Files::new(Workspace::new(&root), &data)),
            root,
            data,
        }
    }

    /// Sends a message with `programs` as the runner: its answer, none for a notification.
    pub fn send_with(&mut self, msg: &Value, programs: impl Programs + 'static) -> Option<String> {
        self.server.plugin.programs = Box::new(programs);
        self.server.handle(&msg.to_string())
    }

    /// Sends a message to a runner that has no program.
    pub fn send(&mut self, msg: &Value) -> Option<String> {
        self.send_with(msg, NoRg::default())
    }

    /// Takes Papote's settings, as `settings.changed` brings them.
    pub fn settings(&mut self, settings: &Value) {
        let msg = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "settings": settings } });
        assert!(self.send(&msg).is_none());
    }

    /// The notifications sent since the last look, parsed.
    pub fn notes(&mut self) -> Vec<Value> {
        self.server.outbox().take().iter().map(|n| serde_json::from_str(n).unwrap()).collect()
    }

    /// Calls a tool through `tools/call`: its text and whether it is an error.
    pub fn call_with(&mut self, tool: &str, args: Value, programs: impl Programs + 'static) -> (String, bool) {
        self.tools_call(json!({ "name": tool, "arguments": args }), programs)
    }

    /// Sends `tools/call` with `params`: the tool's text and whether it is an error.
    fn tools_call(&mut self, params: Value, programs: impl Programs + 'static) -> (String, bool) {
        let msg = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": params });
        let answer: Value = serde_json::from_str(&self.send_with(&msg, programs).unwrap()).unwrap();
        assert_eq!(answer["id"], 7);
        let r = &answer["result"];
        (r["content"][0]["text"].as_str().unwrap().to_owned(), r["isError"] == true)
    }

    pub fn call(&mut self, tool: &str, args: Value) -> (String, bool) {
        self.call_with(tool, args, NoRg::default())
    }

    /// Calls a tool as a conversation whose working folder is the host path `folder`
    /// (`_meta["papote/workingFolder"]`).
    pub fn call_in(&mut self, folder: &str, tool: &str, args: Value, programs: impl Programs + 'static) -> (String, bool) {
        self.tools_call(
            json!({ "name": tool, "arguments": args, "_meta": { "papote/workingFolder": folder } }),
            programs,
        )
    }

    /// A call that must succeed, its text parsed as JSON.
    pub fn ok_json(&mut self, tool: &str, args: Value) -> Value {
        let (text, err) = self.call(tool, args);
        assert!(!err, "{tool} failed: {text}");
        serde_json::from_str(&text).unwrap_or_else(|_| panic!("not JSON: {text}"))
    }

    /// A call that must fail; its text.
    pub fn err(&mut self, tool: &str, args: Value) -> String {
        let (text, err) = self.call(tool, args);
        assert!(err, "{tool} should have failed: {text}");
        text
    }

    /// Calls a handler of the Files tab: its result, or its error message.
    pub fn handler(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let msg = json!({ "jsonrpc": "2.0", "id": 9, "method": method, "params": params });
        let answer: Value = serde_json::from_str(&self.send(&msg).unwrap()).unwrap();
        assert_eq!(answer["id"], 9);
        match answer.get("error") {
            Some(e) => Err(e["message"].as_str().unwrap().to_owned()),
            None => Ok(answer["result"].clone()),
        }
    }

    pub fn file(&self, path: &str) -> String {
        String::from_utf8(std::fs::read(self.root.join(path)).unwrap()).unwrap()
    }

    /// The version a read answers.
    pub fn version(&mut self, path: &str) -> String {
        let (text, err) = self.call("read", json!({ "path": path, "outline": true }));
        assert!(!err, "{text}");
        let v: Value = serde_json::from_str(&text).unwrap();
        v["version"].as_str().unwrap().to_owned()
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
}

impl Drop for Ws {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
        let _ = std::fs::remove_dir_all(&self.data);
    }
}
