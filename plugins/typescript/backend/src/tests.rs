//! Native tests of what is TypeScript's: its languages and names, its options, its files, its
//! symbol search, its diagnostic codes, the tools it serves, and a settings change on a running
//! server. The tools and the editor's handlers themselves are tested in `papote-plugin-common`;
//! the start in `server_tests.rs`.

use std::collections::HashMap;
use std::time::Duration;

use papote_language_server_plugin::testing::{FakeHost, ROOT, SERVER_VERSION, fake, output, sent, session};
use papote_plugin_common::paths::{find_symbol, uri_of};
use papote_plugin_common::server::Server;
use papote_plugin_common::session::Session;
use papote_plugin_common::{editor, tools as common_tools};
use papote_plugin_sdk::{Outbox, Plugin, ToolCall};
use serde_json::{Value, json};

use crate::paths;
use crate::plugin::TypeScriptPlugin;
use crate::server::{self, TypeScriptServer};
use crate::tools;

const SHORT: Duration = Duration::from_millis(300);

fn files() -> FakeHost {
    let mut host = FakeHost::new(&[
        ("src/main.ts", "import { parse } from \"./util\";\nfunction main() {\n    const é = parse(\"1\");\n}\n"),
        ("src/util.ts", "export function parse(text: string): number {\n    return Number(text);\n}\n"),
        ("README.md", "# app\n"),
    ]);
    host.project_file = Some("src/main.ts".to_owned());
    host
}

fn uri(path: &str) -> String {
    uri_of(&format!("{ROOT}/{path}"))
}

fn ts_session(
    answers: HashMap<&'static str, Value>,
) -> (Session<TypeScriptServer>, std::rc::Rc<std::cell::RefCell<papote_language_server_plugin::testing::Wire>>) {
    session::<TypeScriptServer>(answers, server::config_of(&json!({})))
}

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
fn a_javascript_name_holds_dollars() {
    let find = |line: &str, symbol: &str| find_symbol(line, symbol, TypeScriptServer::is_ident);
    assert_eq!(find("const parser = parse(x);", "parse"), Some(15));
    // `$` is part of a JavaScript name: `$parse` is not `parse`.
    assert_eq!(find("$parse(parse)", "parse"), Some(7));
}

#[test]
fn the_root_is_the_folder_node_printed() {
    assert_eq!(paths::root_of("C:\\work\\app\n").as_deref(), Ok("C:/work/app"));
    assert_eq!(paths::root_of("/home/me/app/\n").as_deref(), Ok("/home/me/app"));
    assert!(paths::root_of("").is_err());
}

#[test]
fn initialize_carries_the_options_and_the_memory_is_bounded() {
    let (session, wire) = ts_session(HashMap::new());
    let options = sent(&wire, "initialize").remove(0)["params"]["initializationOptions"].clone();
    assert_eq!(options, json!({ "hostInfo": "papote", "disableAutomaticTypingAcquisition": true, "maxTsServerMemory": 3072 }));
    assert_eq!(session.server_version(), Some(SERVER_VERSION));
    assert_eq!(server::config_of(&json!({ "tsserverMemory": 8192 }))["maxTsServerMemory"], 8192);
    assert_eq!(server::config_of(&json!({ "tsserverMemory": 1 }))["maxTsServerMemory"], 512);
}

#[test]
fn files_are_opened_with_their_language_and_only_sources() {
    let (mut session, wire) = ts_session(HashMap::new());
    let mut host = files();
    host.files.insert("src/App.tsx".to_owned(), "export const App = () => null;\n".to_owned());
    session.sync(&host, "src/main.ts").expect("opened");
    session.sync(&host, "src/App.tsx").expect("opened");
    let opens = sent(&wire, "textDocument/didOpen");
    assert_eq!(opens[0]["params"]["textDocument"]["languageId"], "typescript");
    assert_eq!(opens[1]["params"]["textDocument"]["languageId"], "typescriptreact");
    assert!(session.sync(&host, "README.md").is_err(), "only sources are sent");
}

#[test]
fn a_symbol_search_with_no_file_open_opens_the_project_file_first() {
    let search = json!([{ "name": "parse", "kind": 12, "location": { "uri": uri("src/util.ts"), "range": { "start": { "line": 0, "character": 16 } } } }]);
    let (mut session, wire) = ts_session(HashMap::from([("workspace/symbol", search)]));
    let answer = common_tools::call(&mut session, &files(), "symbols", &json!({ "query": "pars" }), SHORT).expect("search");
    assert_eq!(sent(&wire, "textDocument/didOpen")[0]["params"]["textDocument"]["uri"], uri("src/main.ts"));
    assert_eq!(answer["symbols"][0]["path"], "src/util.ts");
}

#[test]
fn diagnostics_carry_ts_codes_and_say_only_opened_files_are_checked() {
    let (mut session, wire) = ts_session(HashMap::new());
    let diagnostic = json!({ "range": { "start": { "line": 1, "character": 4 }, "end": { "line": 1, "character": 9 } }, "severity": 1, "message": "Type 'string' is not assignable to type 'number'.", "code": 2322, "source": "typescript" });
    papote_language_server_plugin::testing::server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri("src/util.ts"), "diagnostics": [diagnostic] } }),
    );
    let answer = common_tools::call(&mut session, &files(), "diagnostics", &json!({}), SHORT).expect("answer");
    assert_eq!(answer["files"][0]["items"][0]["code"], "TS2322");
    assert!(answer["note"].as_str().unwrap_or_default().contains("tsc --noEmit"));
    assert_eq!(tools::code_of(&json!({ "code": 6133 })).as_deref(), Some("TS6133"));
    assert_eq!(tools::code_of(&json!({ "code": 12, "source": "eslint" })).as_deref(), Some("12"));
    assert_eq!(tools::code_of(&json!({ "code": "no-unused-vars" })).as_deref(), Some("no-unused-vars"));
    assert_eq!(tools::code_of(&json!({})), None);
}

#[test]
fn the_manifest_declares_the_tools_the_backend_serves() {
    let served: Vec<String> = tools::tools().as_array().expect("a list").iter().map(|tool| tool["name"].as_str().unwrap_or_default().to_owned()).collect();
    assert_eq!(served, common_tools::NAMES.to_vec());
    let manifest: Value = serde_json::from_str(include_str!("../../plugin.json")).expect("plugin.json");
    let mut declared: Vec<String> = manifest["tools"].as_object().expect("tools").keys().cloned().collect();
    let mut served = served;
    declared.sort();
    served.sort();
    assert_eq!(declared, served);
}

#[test]
fn only_typescript_and_javascript_files_reach_the_server() {
    assert_eq!(editor::source_path::<TypeScriptServer>(&json!({ "args": { "path": "README.md", "rev": 1 } })), Ok(None));
    for path in ["src/a.ts", "src/a.tsx", "a.mjs", "b.cjs", "c.jsx"] {
        let params = json!({ "args": { "path": path, "rev": 1 } });
        assert_eq!(editor::source_path::<TypeScriptServer>(&params).ok().flatten().as_deref(), Some(path));
    }
}

/// The probe's answer: a global install of the server and of TypeScript.
fn probe_answer() -> String {
    json!({ "root": "C:\\work\\app", "server": "C:/npm/node_modules/typescript-language-server/lib/cli.mjs", "tsserver": "C:/npm/node_modules/typescript/lib/tsserver.js" })
        .to_string()
}

fn call(plugin: &mut TypeScriptPlugin, out: &mut Outbox) {
    let call = ToolCall { name: "status", arguments: &json!({}), meta: &Value::Null };
    plugin.call_tool(call, out).expect("status");
}

#[test]
fn turning_off_the_projects_typescript_stops_the_server_that_runs_it() {
    let (first, one) = fake(HashMap::new());
    let (second, two) = fake(HashMap::new());
    let answer = probe_answer();
    let host = FakeHost::new(&[]).programs(move |_| output(Some(0), &answer)).server(first).server(second);
    let asked = std::rc::Rc::clone(&host.asked);
    let mut plugin = TypeScriptPlugin::new(Box::new(host));
    let mut out = Outbox::default();

    plugin.settings(&json!({ "useProjectTypescript": true }), &mut out);
    call(&mut plugin, &mut out);
    assert_eq!(sent(&one, "initialize")[0]["params"]["initializationOptions"].get("tsserver"), None, "the project's TypeScript");

    plugin.settings(&json!({ "useProjectTypescript": false }), &mut out);
    assert!(one.borrow().ended, "the server running the project's TypeScript is stopped");
    call(&mut plugin, &mut out);
    assert_eq!(asked.borrow().spawns.len(), 2);
    let options = sent(&two, "initialize")[0]["params"]["initializationOptions"].clone();
    assert_eq!(options["tsserver"]["path"], "C:/npm/node_modules/typescript/lib/tsserver.js");

    plugin.settings(&json!({ "useProjectTypescript": false, "tsserverMemory": 4096 }), &mut out);
    assert!(two.borrow().ended, "a new memory limit needs a new server too");
}
