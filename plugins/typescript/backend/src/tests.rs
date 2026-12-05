//! Native tests of what is TypeScript's: the session against a fake typescript-language-server,
//! the tools and the editor's handlers. The LSP framing, the paths and the session's mechanics
//! are tested in `papote-plugin-common`.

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
use crate::{editor, tools};

const ROOT: &str = "C:/work/app";

// ---------- a fake typescript-language-server ----------

type Respond = Box<dyn FnMut(&Value) -> Vec<Value>>;

/// What the fake server was sent, and what it has to say.
#[derive(Default)]
pub(crate) struct Wire {
    sent: Vec<Value>,
    pending: Vec<u8>,
    ended: bool,
}

pub(crate) struct FakePipe {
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
pub(crate) fn fake(answers: HashMap<&'static str, Value>) -> (FakePipe, Rc<RefCell<Wire>>) {
    let wire = Rc::new(RefCell::new(Wire::default()));
    let respond: Respond = Box::new(move |message| {
        let (Some(id), Some(method)) = (message.get("id"), message.get("method").and_then(Value::as_str)) else {
            return Vec::new();
        };
        if method == "initialize" {
            return vec![
                json!({ "jsonrpc": "2.0", "id": id, "result": { "capabilities": {}, "serverInfo": { "name": "typescript-language-server", "version": "4.3.3" } } }),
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

    fn project_file(&self) -> Option<String> {
        let mut paths: Vec<&String> = self.0.keys().filter(|path| paths::is_source(path)).collect();
        paths.sort();
        paths.first().map(|path| (*path).clone())
    }
}

fn files() -> Files {
    Files(HashMap::from([
        ("src/main.ts".to_owned(), "import { parse } from \"./util\";\nfunction main() {\n    const é = parse(\"1\");\n}\n".to_owned()),
        ("src/util.ts".to_owned(), "export function parse(text: string): number {\n    return Number(text);\n}\n".to_owned()),
        ("README.md".to_owned(), "# app\n".to_owned()),
    ]))
}

fn uri(path: &str) -> String {
    paths::uri_of(&format!("{ROOT}/{path}"))
}

fn session(answers: HashMap<&'static str, Value>) -> (Session, Rc<RefCell<Wire>>) {
    let (pipe, wire) = fake(answers);
    let mut session = Session::new(Box::new(pipe), ROOT.to_owned(), server::config_of(&json!({})));
    session.initialize(Duration::from_secs(1)).expect("initialized");
    (session, wire)
}

pub(crate) fn sent(wire: &Rc<RefCell<Wire>>, method: &str) -> Vec<Value> {
    wire.borrow().sent.iter().filter(|message| message["method"] == method).cloned().collect()
}

/// Queues a message from the server, as if it had written it.
fn server_says(wire: &Rc<RefCell<Wire>>, message: Value) {
    wire.borrow_mut().pending.extend(encode(&message));
}

const SHORT: Duration = Duration::from_millis(300);

// ---------- paths (the rest are papote-plugin-common's) ----------

#[test]
fn languages_follow_the_extension() {
    assert_eq!(paths::language_id("src/a.ts"), Some("typescript"));
    assert_eq!(paths::language_id("src/a.d.ts"), Some("typescript"));
    assert_eq!(paths::language_id("src/A.TSX"), Some("typescriptreact"));
    assert_eq!(paths::language_id("a.mjs"), Some("javascript"));
    assert_eq!(paths::language_id("a.jsx"), Some("javascriptreact"));
    assert_eq!(paths::language_id("src/.ts"), None);
    assert_eq!(paths::language_id("a.json"), None);
    assert_eq!(paths::language_id("Makefile"), None);
}

#[test]
fn symbols_are_found_as_whole_words_in_utf16_columns() {
    assert_eq!(paths::find_symbol("const parser = parse(x);", "parse"), Some(15));
    assert_eq!(paths::find_symbol("    const é = parse(\"1\");", "parse"), Some(14));
    // `$` is part of a JavaScript name: `$parse` is not `parse`.
    assert_eq!(paths::find_symbol("$parse(parse)", "parse"), Some(7));
    // The emoji is 4 bytes but 2 UTF-16 units.
    assert_eq!(paths::find_symbol("let 😀 = a;", "a"), Some(9));
    assert_eq!(paths::find_symbol("parsed", "parse"), Some(0));
    assert_eq!(paths::find_symbol("x", "y"), None);
}

#[test]
fn the_root_is_the_folder_node_printed() {
    assert_eq!(paths::root_of_cwd("C:\\work\\app\n").as_deref(), Ok("C:/work/app"));
    assert_eq!(paths::root_of_cwd("/home/me/app/\n").as_deref(), Ok("/home/me/app"));
    assert!(paths::root_of_cwd("").is_err());
}

// ---------- the session ----------

#[test]
fn initialize_then_initialized_with_the_root_the_options_and_the_version() {
    let (session, wire) = session(HashMap::new());
    let init = sent(&wire, "initialize").remove(0);
    assert_eq!(init["params"]["rootUri"], "file:///C:/work/app");
    assert_eq!(init["params"]["initializationOptions"]["disableAutomaticTypingAcquisition"], true);
    assert_eq!(init["params"]["initializationOptions"]["maxTsServerMemory"], 3072);
    assert_eq!(sent(&wire, "initialized").len(), 1);
    assert_eq!(session.server_version(), Some("4.3.3"));
}

#[test]
fn the_memory_setting_is_bounded() {
    assert_eq!(server::config_of(&json!({ "tsserverMemory": 8192 }))["maxTsServerMemory"], 8192);
    assert_eq!(server::config_of(&json!({ "tsserverMemory": 1 }))["maxTsServerMemory"], 512);
}

#[test]
fn the_servers_requests_are_answered() {
    let (mut session, wire) = session(HashMap::new());
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "id": 90, "method": "workspace/configuration", "params": { "items": [{ "section": "typescript" }, { "section": "javascript" }] } }),
    );
    server_says(&wire, json!({ "jsonrpc": "2.0", "id": 91, "method": "window/workDoneProgress/create", "params": { "token": "t" } }));
    server_says(&wire, json!({ "jsonrpc": "2.0", "id": 92, "method": "workspace/applyEdit", "params": {} }));
    session.pump(0);
    let answers: Vec<Value> = wire.borrow().sent.iter().filter(|m| m.get("method").is_none()).cloned().collect();
    assert_eq!(answers[0]["result"], json!([null, null]));
    assert_eq!(answers[1]["result"], Value::Null);
    assert_eq!(answers[2]["result"]["applied"], false);
}

#[test]
fn progress_says_when_it_is_busy() {
    let (mut session, wire) = session(HashMap::new());
    assert!(!session.busy(), "idle until it reports work");
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "p", "value": { "kind": "begin", "title": "Initializing JS/TS language features" } } }),
    );
    server_says(&wire, json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "p", "value": { "kind": "report", "percentage": 40 } } }));
    session.pump(0);
    assert!(session.busy());
    assert_eq!(session.progress().next().and_then(|p| p.percentage), Some(40));
    server_says(&wire, json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "p", "value": { "kind": "end" } } }));
    session.pump(0);
    assert!(!session.busy());
}

#[test]
fn files_are_opened_once_with_their_language_and_changed_when_the_disk_changes() {
    let (mut session, wire) = session(HashMap::new());
    let mut host = files();
    host.0.insert("src/App.tsx".to_owned(), "export const App = () => null;\n".to_owned());
    session.sync(&host, "src/main.ts").expect("opened");
    session.sync(&host, "src/main.ts").expect("same");
    session.sync(&host, "src/App.tsx").expect("opened");
    let opens = sent(&wire, "textDocument/didOpen");
    assert_eq!(opens.len(), 2);
    assert_eq!(opens[0]["params"]["textDocument"]["languageId"], "typescript");
    assert_eq!(opens[1]["params"]["textDocument"]["languageId"], "typescriptreact");
    assert!(sent(&wire, "textDocument/didChange").is_empty());
    host.0.insert("src/main.ts".to_owned(), "main();\n".to_owned());
    session.refresh(&host).expect("refreshed");
    let change = sent(&wire, "textDocument/didChange").remove(0);
    assert_eq!(change["params"]["textDocument"]["version"], 2);
    assert_eq!(sent(&wire, "textDocument/didSave").len(), 1);
    host.0.remove("src/main.ts");
    session.refresh(&host).expect("refreshed");
    assert_eq!(sent(&wire, "textDocument/didClose").len(), 1);
    assert!(session.sync(&host, "README.md").is_err(), "only sources are sent");
}

// ---------- the tools ----------

fn tool(session: &mut Session, name: &str, args: Value) -> Result<Value, String> {
    tools::call(session, &files(), name, &args, SHORT)
}

#[test]
fn definition_by_symbol_sends_the_right_place_and_answers_a_relative_path_with_its_text() {
    let target = json!([{ "targetUri": uri("src/util.ts"), "targetRange": {}, "targetSelectionRange": { "start": { "line": 0, "character": 16 }, "end": { "line": 0, "character": 21 } } }]);
    let (mut session, wire) = session(HashMap::from([("textDocument/definition", target)]));
    let answer = tool(&mut session, "definition", json!({ "path": "src/main.ts", "line": 3, "symbol": "parse" })).expect("answer");
    let asked = sent(&wire, "textDocument/definition").remove(0)["params"].clone();
    assert_eq!(asked["position"], json!({ "line": 2, "character": 14 }));
    assert_eq!(asked["textDocument"]["uri"], uri("src/main.ts"));
    assert_eq!(answer["places"][0], json!({ "path": "src/util.ts", "line": 1, "col": 16, "text": "export function parse(text: string): number {" }));
}

#[test]
fn definition_outside_the_workspace_is_external() {
    let target = json!({ "uri": "file:///C:/npm/typescript/lib/lib.es5.d.ts", "range": { "start": { "line": 9, "character": 0 }, "end": { "line": 9, "character": 1 } } });
    let (mut session, _wire) = session(HashMap::from([("textDocument/typeDefinition", target)]));
    let answer = tool(&mut session, "definition", json!({ "path": "src/main.ts", "line": 3, "col": 10, "kind": "type" })).expect("answer");
    assert_eq!(answer["places"][0], json!({ "path": "C:/npm/typescript/lib/lib.es5.d.ts", "line": 10, "col": 0, "external": true }));
}

#[test]
fn a_symbol_not_on_the_line_or_a_file_not_ts_is_refused() {
    let (mut session, _wire) = session(HashMap::new());
    let error = tool(&mut session, "hover", json!({ "path": "src/main.ts", "line": 2, "symbol": "parse" })).expect_err("refused");
    assert!(error.contains("function main()"), "{error}");
    let error = tool(&mut session, "hover", json!({ "path": "src/main.ts", "line": 1, "symbol": "parse", "extra": 1 })).expect_err("refused");
    assert!(error.contains("unknown argument"), "{error}");
    let error = tool(&mut session, "hover", json!({ "path": "README.md", "line": 1, "col": 0 })).expect_err("refused");
    assert!(error.contains("not a TypeScript or JavaScript file"), "{error}");
}

#[test]
fn references_are_grouped_by_file() {
    let at =
        |path: &str, line: u64| json!({ "uri": uri(path), "range": { "start": { "line": line, "character": 4 }, "end": { "line": line, "character": 9 } } });
    let found = json!([at("src/main.ts", 2), at("src/util.ts", 0), at("src/main.ts", 0)]);
    let (mut session, wire) = session(HashMap::from([("textDocument/references", found)]));
    let answer = tool(&mut session, "references", json!({ "path": "src/util.ts", "line": 1, "symbol": "parse" })).expect("answer");
    assert_eq!(sent(&wire, "textDocument/references")[0]["params"]["context"]["includeDeclaration"], false);
    assert_eq!(answer["count"], 3);
    assert_eq!(answer["files"][0]["path"], "src/main.ts");
    assert_eq!(answer["files"][0]["count"], 2);
    assert_eq!(answer["files"][1]["places"][0]["line"], 1);
}

#[test]
fn hover_is_markdown_and_busy_is_not_an_error() {
    let (mut session, _wire) = session(HashMap::from([(
        "textDocument/hover",
        json!({ "contents": { "kind": "markdown", "value": "```typescript\nfunction parse(text: string): number\n```" } }),
    )]));
    let answer = tool(&mut session, "hover", json!({ "path": "src/util.ts", "line": 1, "symbol": "parse" })).expect("answer");
    assert!(answer["markdown"].as_str().unwrap_or_default().contains("function parse"));

    let (mut session, _wire) = self::session(HashMap::from([("textDocument/hover", json!("busy"))]));
    let answer = tool(&mut session, "hover", json!({ "path": "src/util.ts", "line": 1, "symbol": "parse" })).expect("answer");
    assert_eq!(answer["busy"], true);
}

#[test]
fn symbols_give_a_nested_outline_or_a_search_from_an_opened_file() {
    let outline = json!([{ "name": "Parser", "kind": 5, "detail": "", "range": {}, "selectionRange": { "start": { "line": 4, "character": 13 } },
        "children": [{ "name": "parse", "kind": 6, "selectionRange": { "start": { "line": 5, "character": 4 } } }] }]);
    let search = json!([{ "name": "parse", "kind": 12, "containerName": "\"src/util\"", "location": { "uri": uri("src/util.ts"), "range": { "start": { "line": 0, "character": 16 } } } }]);
    let (mut session, _wire) = session(HashMap::from([("textDocument/documentSymbol", outline), ("workspace/symbol", search.clone())]));
    let answer = tool(&mut session, "symbols", json!({ "path": "src/util.ts" })).expect("outline");
    assert_eq!(answer["symbols"][0], json!({ "name": "Parser", "kind": "class", "line": 5, "depth": 0 }));
    assert_eq!(answer["symbols"][1]["depth"], 1);
    assert_eq!(answer["symbols"][1]["kind"], "method");
    assert!(tool(&mut session, "symbols", json!({})).is_err());

    // A search with no file open opens one first, so tsserver has a project to search.
    let (mut session, wire) = self::session(HashMap::from([("workspace/symbol", search)]));
    let answer = tool(&mut session, "symbols", json!({ "query": "pars" })).expect("search");
    assert_eq!(sent(&wire, "textDocument/didOpen")[0]["params"]["textDocument"]["uri"], uri("src/main.ts"));
    assert_eq!(answer["symbols"][0]["path"], "src/util.ts");
    assert_eq!(answer["symbols"][0]["kind"], "function");
}

#[test]
fn diagnostics_are_by_file_with_counts_and_ts_codes() {
    let (mut session, wire) = session(HashMap::new());
    let diagnostic = json!({ "range": { "start": { "line": 1, "character": 4 }, "end": { "line": 1, "character": 9 } }, "severity": 1, "message": "Type 'string' is not assignable to type 'number'.", "code": 2322, "source": "typescript" });
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri("src/util.ts"), "diagnostics": [diagnostic] } }),
    );
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": "file:///C:/npm/lib.d.ts", "diagnostics": [diagnostic] } }),
    );
    let answer = tool(&mut session, "diagnostics", json!({})).expect("answer");
    assert_eq!(answer["errors"], 1);
    assert_eq!(answer["files"][0]["path"], "src/util.ts");
    assert_eq!(answer["files"][0]["items"][0]["line"], 2);
    assert_eq!(answer["files"][0]["items"][0]["code"], "TS2322");
    assert!(answer["note"].as_str().unwrap_or_default().contains("tsc --noEmit"));
    let answer = tool(&mut session, "diagnostics", json!({ "path": "src/main.ts" })).expect("answer");
    assert_eq!(answer["errors"], 0);
}

#[test]
fn codes_from_other_sources_keep_their_number() {
    assert_eq!(tools::code_of(&json!({ "code": 6133 })).as_deref(), Some("TS6133"));
    assert_eq!(tools::code_of(&json!({ "code": 12, "source": "eslint" })).as_deref(), Some("12"));
    assert_eq!(tools::code_of(&json!({ "code": "no-unused-vars" })).as_deref(), Some("no-unused-vars"));
    assert_eq!(tools::code_of(&json!({})), None);
}

// ---------- the editor ----------

#[test]
fn the_editor_gets_definitions_in_the_workspace_and_diagnostics_with_its_rev() {
    let target = json!([
        { "uri": uri("src/util.ts"), "range": { "start": { "line": 0, "character": 16 } } },
        { "uri": "file:///C:/npm/lib.d.ts", "range": { "start": { "line": 0, "character": 0 } } },
    ]);
    let (mut session, wire) = session(HashMap::from([("textDocument/definition", target)]));
    let params = json!({ "workspace": "w", "slot": "files.editor.definition", "args": { "path": "src/main.ts", "version": "v", "rev": 4, "position": { "line": 3, "col": 14 } } });
    let answer = editor::call(&mut session, &files(), "definition", "src/main.ts", &params).expect("answer");
    assert_eq!(answer, json!({ "items": [{ "path": "src/util.ts", "line": 1, "col": 16 }], "rev": 4 }));

    let diagnostic =
        json!({ "range": { "start": { "line": 1, "character": 4 }, "end": { "line": 1, "character": 9 } }, "severity": 2, "message": "unused", "code": 6133 });
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri("src/main.ts"), "diagnostics": [diagnostic] } }),
    );
    let params = json!({ "slot": "files.editor.diagnostics", "args": { "path": "src/main.ts", "version": "v", "rev": 5 } });
    let answer = editor::call(&mut session, &files(), "diagnostics", "src/main.ts", &params).expect("answer");
    assert_eq!(answer["rev"], 5);
    assert_eq!(answer["items"][0]["from"], json!({ "line": 2, "col": 4 }));
    assert_eq!(answer["items"][0]["severity"], "warning");
    assert_eq!(answer["items"][0]["source"], "typescript-language-server");
    assert_eq!(answer["items"][0]["code"], "TS6133");
}

fn editor_params(slot: &str) -> Value {
    json!({ "workspace": "w", "slot": slot, "args": { "path": "src/main.ts", "version": "v", "rev": 6, "position": { "line": 3, "col": 14 } } })
}

#[test]
fn the_editor_gets_type_definitions_and_implementations_as_links_too() {
    let link = json!({ "targetUri": uri("src/util.ts"), "targetRange": {}, "targetSelectionRange": { "start": { "line": 0, "character": 16 } } });
    let external = json!({ "uri": "file:///C:/npm/lib.d.ts", "range": { "start": { "line": 0, "character": 0 } } });
    let (mut session, wire) =
        session(HashMap::from([("textDocument/typeDefinition", json!([link, external])), ("textDocument/implementation", json!([link]))]));
    let params = editor_params("files.editor.type-definition");
    let answer = editor::call(&mut session, &files(), "typeDefinition", "src/main.ts", &params).expect("answer");
    assert_eq!(answer, json!({ "items": [{ "path": "src/util.ts", "line": 1, "col": 16 }], "rev": 6 }));
    assert_eq!(sent(&wire, "textDocument/typeDefinition")[0]["params"]["position"], json!({ "line": 2, "character": 14 }));
    let params = editor_params("files.editor.implementation");
    let answer = editor::call(&mut session, &files(), "implementation", "src/main.ts", &params).expect("answer");
    assert_eq!(answer, json!({ "items": [{ "path": "src/util.ts", "line": 1, "col": 16 }], "rev": 6 }));
}

#[test]
fn the_editor_gets_references_with_the_declaration_and_line_text() {
    let at = |path: &str, line: u64, col: u64| json!({ "uri": uri(path), "range": { "start": { "line": line, "character": col } } });
    let found =
        json!([at("src/util.ts", 0, 16), { "uri": "file:///C:/npm/lib.d.ts", "range": { "start": { "line": 0, "character": 0 } } }, at("src/main.ts", 2, 14)]);
    let (mut session, wire) = session(HashMap::from([("textDocument/references", found)]));
    let params = editor_params("files.editor.references");
    let answer = editor::call(&mut session, &files(), "references", "src/main.ts", &params).expect("answer");
    assert_eq!(sent(&wire, "textDocument/references")[0]["params"]["context"]["includeDeclaration"], true);
    assert_eq!(
        answer,
        json!({ "items": [
            { "path": "src/main.ts", "line": 3, "col": 14, "text": "const é = parse(\"1\");" },
            { "path": "src/util.ts", "line": 1, "col": 16, "text": "export function parse(text: string): number {" },
        ], "rev": 6 })
    );
}

#[test]
fn only_typescript_and_javascript_files_reach_the_server() {
    let params = json!({ "args": { "path": "README.md", "rev": 1 } });
    assert_eq!(editor::source_path(&params), Ok(None));
    for path in ["src/a.ts", "src/a.tsx", "a.mjs", "b.cjs", "c.jsx"] {
        let params = json!({ "args": { "path": path, "rev": 1 } });
        assert_eq!(editor::source_path(&params).ok().flatten().as_deref(), Some(path));
    }
}
