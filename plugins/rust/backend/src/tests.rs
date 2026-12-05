//! Native tests of what is Rust's: the session against a fake rust-analyzer, the tools and the
//! editor's handlers (cargo's tools: cargo_tests.rs). The LSP framing, the paths and the
//! session's mechanics are tested in `papote-plugin-common`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use papote_plugin_sdk::programs::{Request, RunError, RunOutput};
use serde_json::{Value, json};

use crate::host::{Host, Pipe};
use crate::lsp::{Decoder, encode};
use crate::paths;
use crate::server::{self, Session};
use crate::{cargo, editor, tools};

const ROOT: &str = "C:/work/app";

// ---------- a fake rust-analyzer ----------

type Respond = Box<dyn FnMut(&Value) -> Vec<Value>>;

/// What the fake server was sent, and what it has to say.
#[derive(Default)]
struct Wire {
    sent: Vec<Value>,
    pending: Vec<u8>,
    ended: bool,
}

struct FakePipe {
    wire: Rc<RefCell<Wire>>,
    decoder: Decoder,
    respond: Respond,
}

impl Pipe for FakePipe {
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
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
        Vec::new()
    }

    fn ended(&mut self) -> bool {
        self.wire.borrow().ended
    }

    fn kill(&mut self) {
        self.wire.borrow_mut().ended = true;
    }
}

/// A server that answers `initialize`, and each other request with `answers[method]`.
fn fake(answers: HashMap<&'static str, Value>) -> (FakePipe, Rc<RefCell<Wire>>) {
    let wire = Rc::new(RefCell::new(Wire::default()));
    let respond: Respond = Box::new(move |message| {
        let (Some(id), Some(method)) = (message.get("id"), message.get("method").and_then(Value::as_str)) else {
            return Vec::new();
        };
        if method == "initialize" {
            return vec![
                json!({ "jsonrpc": "2.0", "id": id, "result": { "capabilities": {}, "serverInfo": { "name": "rust-analyzer", "version": "1.2.3" } } }),
            ];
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
    let pipe = FakePipe { wire: wire.clone(), decoder: Decoder::default(), respond };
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
        self.0.get(path).cloned().ok_or_else(|| format!("cannot read {path}"))
    }

    fn exists(&self, path: &str) -> bool {
        self.0.contains_key(path)
    }
}

fn files() -> Files {
    Files(HashMap::from([
        ("src/main.rs".to_owned(), "mod util;\nfn main() {\n    let é = util::parse(\"1\");\n}\n".to_owned()),
        ("src/util.rs".to_owned(), "pub fn parse(text: &str) -> u32 {\n    text.parse().unwrap()\n}\n".to_owned()),
    ]))
}

fn uri(path: &str) -> String {
    paths::uri_of(&format!("{ROOT}/{path}"))
}

fn session(answers: HashMap<&'static str, Value>) -> (Session, Rc<RefCell<Wire>>) {
    let (pipe, wire) = fake(answers);
    let mut session = Session::new(Box::new(pipe), ROOT.to_owned(), json!({ "checkOnSave": true }));
    session.initialize(Duration::from_secs(1)).expect("initialized");
    (session, wire)
}

fn sent(wire: &Rc<RefCell<Wire>>, method: &str) -> Vec<Value> {
    wire.borrow().sent.iter().filter(|message| message["method"] == method).cloned().collect()
}

/// Queues a message from the server, as if it had written it.
fn server_says(wire: &Rc<RefCell<Wire>>, message: Value) {
    wire.borrow_mut().pending.extend(encode(&message));
}

const SHORT: Duration = Duration::from_millis(300);

// ---------- paths (the rest are papote-plugin-common's) ----------

#[test]
fn symbols_are_found_as_whole_words_in_utf16_columns() {
    assert_eq!(paths::find_symbol("let parser = parse(x);", "parse"), Some(13));
    assert_eq!(paths::find_symbol("    let é = util::parse(\"1\");", "parse"), Some(18));
    // The emoji is 4 bytes but 2 UTF-16 units.
    assert_eq!(paths::find_symbol("let 😀 = a;", "a"), Some(9));
    assert_eq!(paths::find_symbol("parsed", "parse"), Some(0));
    assert_eq!(paths::find_symbol("x", "y"), None);
}

#[test]
fn the_root_is_the_manifest_folder() {
    assert_eq!(paths::root_of_manifest("C:\\work\\app\\Cargo.toml\n").as_deref(), Ok("C:/work/app"));
    assert!(paths::root_of_manifest("").is_err());
}

// ---------- the configuration ----------

#[test]
fn build_scripts_proc_macros_and_check_on_save_stay_off_until_trusted() {
    for settings in [json!({}), json!({ "checkOnSave": true }), json!({ "trustBuildScripts": "yes", "checkOnSave": true })] {
        let config = server::config_of(&settings);
        assert_eq!(config["cargo"]["buildScripts"]["enable"], false, "{settings}");
        assert_eq!(config["procMacro"]["enable"], false, "{settings}");
        assert_eq!(config["checkOnSave"], false, "{settings}");
    }
    let config = server::config_of(&json!({ "trustBuildScripts": true }));
    assert_eq!(config["cargo"]["buildScripts"]["enable"], true);
    assert_eq!(config["procMacro"]["enable"], true);
    assert_eq!(config["checkOnSave"], true);
    assert_eq!(server::config_of(&json!({ "trustBuildScripts": true, "checkOnSave": false }))["checkOnSave"], false);
}

// ---------- the session ----------

#[test]
fn initialize_then_initialized_with_the_root_and_the_version() {
    let (session, wire) = session(HashMap::new());
    let init = sent(&wire, "initialize").remove(0);
    assert_eq!(init["params"]["rootUri"], "file:///C:/work/app");
    assert_eq!(init["params"]["initializationOptions"]["checkOnSave"], true);
    assert_eq!(sent(&wire, "initialized").len(), 1);
    assert_eq!(session.server_version(), Some("1.2.3"));
}

#[test]
fn the_servers_requests_are_answered() {
    let (mut session, wire) = session(HashMap::new());
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "id": 90, "method": "workspace/configuration", "params": { "items": [{ "section": "rust-analyzer" }, { "section": "other" }] } }),
    );
    server_says(&wire, json!({ "jsonrpc": "2.0", "id": 91, "method": "window/workDoneProgress/create", "params": { "token": "t" } }));
    server_says(&wire, json!({ "jsonrpc": "2.0", "id": 92, "method": "workspace/applyEdit", "params": {} }));
    session.pump(0);
    let answers: Vec<Value> = wire.borrow().sent.iter().filter(|m| m.get("method").is_none()).cloned().collect();
    assert_eq!(answers[0]["result"], json!([{ "checkOnSave": true }, null]));
    assert_eq!(answers[1]["result"], Value::Null);
    assert_eq!(answers[2]["result"]["applied"], false);
}

#[test]
fn progress_and_status_say_when_it_is_busy() {
    let (mut session, wire) = session(HashMap::new());
    assert!(session.busy(), "busy until it says it is quiescent");
    server_says(&wire, json!({ "jsonrpc": "2.0", "method": "experimental/serverStatus", "params": { "health": "ok", "quiescent": true } }));
    session.pump(0);
    assert!(!session.busy());
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "i", "value": { "kind": "begin", "title": "Indexing", "percentage": 0 } } }),
    );
    server_says(&wire, json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "i", "value": { "kind": "report", "percentage": 40 } } }));
    session.pump(0);
    assert!(session.busy());
    assert_eq!(session.progress().next().and_then(|p| p.percentage), Some(40));
    server_says(&wire, json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "i", "value": { "kind": "end" } } }));
    session.pump(0);
    assert!(!session.busy());
}

// ---------- the tools ----------

fn tool(session: &mut Session, name: &str, args: Value) -> Result<Value, String> {
    tools::call(session, &files(), name, &args, SHORT)
}

#[test]
fn definition_by_symbol_sends_the_right_place_and_answers_a_relative_path_with_its_text() {
    let target = json!([{ "targetUri": uri("src/util.rs"), "targetRange": {}, "targetSelectionRange": { "start": { "line": 0, "character": 7 }, "end": { "line": 0, "character": 12 } } }]);
    let (mut session, wire) = session(HashMap::from([("textDocument/definition", target)]));
    let answer = tool(&mut session, "definition", json!({ "path": "src/main.rs", "line": 3, "symbol": "parse" })).expect("answer");
    let asked = sent(&wire, "textDocument/definition").remove(0)["params"].clone();
    assert_eq!(asked["position"], json!({ "line": 2, "character": 18 }));
    assert_eq!(asked["textDocument"]["uri"], uri("src/main.rs"));
    assert_eq!(answer["places"][0], json!({ "path": "src/util.rs", "line": 1, "col": 7, "text": "pub fn parse(text: &str) -> u32 {" }));
}

#[test]
fn definition_outside_the_workspace_is_external() {
    let target = json!({ "uri": "file:///C:/rust/lib/core/num.rs", "range": { "start": { "line": 9, "character": 0 }, "end": { "line": 9, "character": 1 } } });
    let (mut session, _wire) = session(HashMap::from([("textDocument/typeDefinition", target)]));
    let answer = tool(&mut session, "definition", json!({ "path": "src/main.rs", "line": 3, "col": 8, "kind": "type" })).expect("answer");
    assert_eq!(answer["places"][0], json!({ "path": "C:/rust/lib/core/num.rs", "line": 10, "col": 0, "external": true }));
}

#[test]
fn a_symbol_not_on_the_line_is_refused_with_the_line() {
    let (mut session, _wire) = session(HashMap::new());
    let error = tool(&mut session, "hover", json!({ "path": "src/main.rs", "line": 1, "symbol": "parse" })).expect_err("refused");
    assert!(error.contains("mod util;"), "{error}");
    let error = tool(&mut session, "hover", json!({ "path": "src/main.rs", "line": 1, "symbol": "util", "extra": 1 })).expect_err("refused");
    assert!(error.contains("unknown argument"), "{error}");
}

#[test]
fn references_are_grouped_by_file() {
    let at =
        |path: &str, line: u64| json!({ "uri": uri(path), "range": { "start": { "line": line, "character": 4 }, "end": { "line": line, "character": 9 } } });
    let found = json!([at("src/main.rs", 2), at("src/util.rs", 0), at("src/main.rs", 2)]);
    let (mut session, wire) = session(HashMap::from([("textDocument/references", found)]));
    let answer = tool(&mut session, "references", json!({ "path": "src/util.rs", "line": 1, "symbol": "parse" })).expect("answer");
    assert_eq!(sent(&wire, "textDocument/references")[0]["params"]["context"]["includeDeclaration"], false);
    assert_eq!(answer["count"], 3);
    assert_eq!(answer["files"][0]["path"], "src/main.rs");
    assert_eq!(answer["files"][0]["count"], 2);
    assert_eq!(answer["files"][1]["places"][0]["line"], 1);
}

#[test]
fn hover_is_markdown_and_busy_is_not_an_error() {
    let (mut session, _wire) =
        session(HashMap::from([("textDocument/hover", json!({ "contents": { "kind": "markdown", "value": "```rust\nfn parse(text: &str) -> u32\n```" } }))]));
    let answer = tool(&mut session, "hover", json!({ "path": "src/util.rs", "line": 1, "symbol": "parse" })).expect("answer");
    assert!(answer["markdown"].as_str().unwrap_or_default().contains("fn parse"));

    let (mut session, _wire) = session_busy();
    let answer = tool(&mut session, "hover", json!({ "path": "src/util.rs", "line": 1, "symbol": "parse" })).expect("answer");
    assert_eq!(answer["busy"], true);
}

fn session_busy() -> (Session, Rc<RefCell<Wire>>) {
    session(HashMap::from([("textDocument/hover", json!("busy"))]))
}

#[test]
fn symbols_give_a_nested_outline_or_a_search() {
    let outline = json!([{ "name": "Parser", "kind": 23, "detail": "", "range": {}, "selectionRange": { "start": { "line": 4, "character": 11 } },
        "children": [{ "name": "new", "kind": 6, "detail": "fn() -> Self", "selectionRange": { "start": { "line": 5, "character": 4 } } }] }]);
    let search = json!([{ "name": "parse", "kind": 12, "containerName": "util", "location": { "uri": uri("src/util.rs"), "range": { "start": { "line": 0, "character": 7 } } } }]);
    let (mut session, _wire) = session(HashMap::from([("textDocument/documentSymbol", outline), ("workspace/symbol", search)]));
    let answer = tool(&mut session, "symbols", json!({ "path": "src/util.rs" })).expect("outline");
    assert_eq!(answer["symbols"][0], json!({ "name": "Parser", "kind": "struct", "line": 5, "depth": 0 }));
    assert_eq!(answer["symbols"][1]["depth"], 1);
    assert_eq!(answer["symbols"][1]["kind"], "method");
    let answer = tool(&mut session, "symbols", json!({ "query": "pars" })).expect("search");
    assert_eq!(answer["symbols"][0]["path"], "src/util.rs");
    assert_eq!(answer["symbols"][0]["container"], "util");
    assert!(tool(&mut session, "symbols", json!({})).is_err());
}

#[test]
fn diagnostics_are_by_file_with_counts() {
    let (mut session, wire) = session(HashMap::new());
    let diagnostic = json!({ "range": { "start": { "line": 1, "character": 4 }, "end": { "line": 1, "character": 9 } }, "severity": 1, "message": "mismatched types", "code": "E0308", "source": "rustc" });
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri("src/util.rs"), "diagnostics": [diagnostic] } }),
    );
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": "file:///C:/rust/core.rs", "diagnostics": [diagnostic] } }),
    );
    let answer = tool(&mut session, "diagnostics", json!({})).expect("answer");
    assert_eq!(answer["errors"], 1);
    assert_eq!(answer["files"][0]["path"], "src/util.rs");
    assert_eq!(answer["files"][0]["items"][0]["line"], 2);
    assert_eq!(answer["files"][0]["items"][0]["code"], "E0308");
    let answer = tool(&mut session, "diagnostics", json!({ "path": "src/main.rs" })).expect("answer");
    assert_eq!(answer["errors"], 0);
}

// ---------- the editor ----------

#[test]
fn the_editor_gets_definitions_in_the_workspace_and_diagnostics_with_its_rev() {
    let target = json!([
        { "uri": uri("src/util.rs"), "range": { "start": { "line": 0, "character": 7 } } },
        { "uri": "file:///C:/rust/core.rs", "range": { "start": { "line": 0, "character": 0 } } },
    ]);
    let (mut session, wire) = session(HashMap::from([("textDocument/definition", target)]));
    let params = json!({ "workspace": "w", "slot": "files.editor.definition", "args": { "path": "src/main.rs", "version": "v", "rev": 4, "position": { "line": 3, "col": 18 } } });
    let answer = editor::call(&mut session, &files(), "definition", "src/main.rs", &params).expect("answer");
    assert_eq!(answer, json!({ "items": [{ "path": "src/util.rs", "line": 1, "col": 7 }], "rev": 4 }));

    let diagnostic = json!({ "range": { "start": { "line": 1, "character": 4 }, "end": { "line": 1, "character": 9 } }, "severity": 2, "message": "unused" });
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri("src/main.rs"), "diagnostics": [diagnostic] } }),
    );
    let params = json!({ "slot": "files.editor.diagnostics", "args": { "path": "src/main.rs", "version": "v", "rev": 5 } });
    let answer = editor::call(&mut session, &files(), "diagnostics", "src/main.rs", &params).expect("answer");
    assert_eq!(answer["rev"], 5);
    assert_eq!(answer["items"][0]["from"], json!({ "line": 2, "col": 4 }));
    assert_eq!(answer["items"][0]["severity"], "warning");
    assert_eq!(answer["items"][0]["source"], "rust-analyzer");
}

fn editor_params(slot: &str) -> Value {
    json!({ "workspace": "w", "slot": slot, "args": { "path": "src/main.rs", "version": "v", "rev": 6, "position": { "line": 3, "col": 18 } } })
}

#[test]
fn the_editor_gets_type_definitions_and_implementations_as_links_too() {
    let link = json!({ "targetUri": uri("src/util.rs"), "targetRange": {}, "targetSelectionRange": { "start": { "line": 0, "character": 7 } } });
    let external = json!({ "uri": "file:///C:/rust/core.rs", "range": { "start": { "line": 0, "character": 0 } } });
    let (mut session, wire) =
        session(HashMap::from([("textDocument/typeDefinition", json!([link, external])), ("textDocument/implementation", json!([link]))]));
    let params = editor_params("files.editor.type-definition");
    let answer = editor::call(&mut session, &files(), "typeDefinition", "src/main.rs", &params).expect("answer");
    assert_eq!(answer, json!({ "items": [{ "path": "src/util.rs", "line": 1, "col": 7 }], "rev": 6 }));
    assert_eq!(sent(&wire, "textDocument/typeDefinition")[0]["params"]["position"], json!({ "line": 2, "character": 18 }));
    let params = editor_params("files.editor.implementation");
    let answer = editor::call(&mut session, &files(), "implementation", "src/main.rs", &params).expect("answer");
    assert_eq!(answer, json!({ "items": [{ "path": "src/util.rs", "line": 1, "col": 7 }], "rev": 6 }));
}

#[test]
fn the_editor_gets_references_with_the_declaration_and_line_text() {
    let at = |path: &str, line: u64, col: u64| json!({ "uri": uri(path), "range": { "start": { "line": line, "character": col } } });
    let found =
        json!([at("src/util.rs", 0, 7), { "uri": "file:///C:/rust/core.rs", "range": { "start": { "line": 0, "character": 0 } } }, at("src/main.rs", 2, 17)]);
    let (mut session, wire) = session(HashMap::from([("textDocument/references", found)]));
    let params = editor_params("files.editor.references");
    let answer = editor::call(&mut session, &files(), "references", "src/main.rs", &params).expect("answer");
    assert_eq!(sent(&wire, "textDocument/references")[0]["params"]["context"]["includeDeclaration"], true);
    assert_eq!(
        answer,
        json!({ "items": [
            { "path": "src/main.rs", "line": 3, "col": 17, "text": "let é = util::parse(\"1\");" },
            { "path": "src/util.rs", "line": 1, "col": 7, "text": "pub fn parse(text: &str) -> u32 {" },
        ], "rev": 6 })
    );
}

#[test]
fn the_manifest_declares_the_tools_the_backend_serves() {
    let served: Vec<String> = tools::tools().as_array().expect("a list").iter().map(|tool| tool["name"].as_str().unwrap_or_default().to_owned()).collect();
    for name in tools::NAMES.iter().chain(cargo::NAMES.iter()) {
        assert!(served.iter().any(|served| served == name), "{name} is not served");
    }
    assert_eq!(served.len(), tools::NAMES.len() + cargo::NAMES.len());
}

#[test]
fn only_rust_files_reach_the_server() {
    let params = json!({ "args": { "path": "README.md", "rev": 1 } });
    assert_eq!(editor::rust_path(&params), Ok(None));
    let params = json!({ "args": { "path": "src/a.rs", "rev": 1 } });
    assert_eq!(editor::rust_path(&params).ok().flatten().as_deref(), Some("src/a.rs"));
}
