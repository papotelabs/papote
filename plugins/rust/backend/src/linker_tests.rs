//! Native tests of the linker given by its path outside Windows (linker.rs): rust-analyzer gets it
//! only while the project is trusted, and an untrusted start is as it was. cargo's tools get it
//! on every run (`cargo_tests.rs`).

use std::collections::HashMap;

use papote_language_server_plugin::testing::{FakeHost, fake, output, sent, server_says};
use papote_plugin_sdk::{Outbox, Plugin, ToolCall};
use serde_json::{Value, json};

use crate::plugin::RustPlugin;
use crate::program_env::wrappers_off;
use crate::server;
use crate::trust::Pins;

const LINKER_ARGS: [&str; 4] = ["--config", "target.'cfg(all())'.linker='/usr/bin/cc'", "--config", "env.COMPILER_PATH='/usr/bin'"];

/// The `initializationOptions` and the session's pins of a start at `manifest` (cargo's
/// `locate-project` answer) with `settings`, and the variables of its two programs.
fn started(manifest: &'static str, settings: &Value) -> (Value, Value, Vec<(String, String)>) {
    let (pipe, wire) = fake(HashMap::new());
    let mut host = FakeHost::new(&[("Cargo.toml", "[package]\nname = \"app\"\n")]).programs(move |_| output(Some(0), manifest)).server(pipe);
    let session = server::start(&mut host, settings).expect("started");
    let options = sent(&wire, "initialize")[0]["params"]["initializationOptions"].clone();
    let asked = host.asked.borrow();
    let env = asked.runs.iter().chain(&asked.spawns).flat_map(|request| request.env.clone()).collect();
    (options, session.pinned().clone(), env)
}

#[test]
fn trusted_on_linux_rust_analyzer_links_with_cc_by_its_path() {
    let (options, pinned, env) = started("/work/app/Cargo.toml\n", &json!({ "trustBuildScripts": true }));
    assert_eq!(options["cargo"]["extraArgs"], json!(LINKER_ARGS), "{options}");
    assert_eq!(options["cargo"]["buildScripts"]["enable"], true);
    assert_eq!(pinned["cargo"]["extraArgs"], json!(LINKER_ARGS), "kept over the settings");
    assert_eq!(Pins::of_session(&pinned), None, "still a trusted session: no reload is held back");
    assert!(env.is_empty(), "no variable: the PATH stays the granted programs' folders: {env:?}");
}

#[test]
fn trusted_on_windows_nothing_is_added() {
    let (options, pinned, _) = started("C:\\work\\app\\Cargo.toml\n", &json!({ "trustBuildScripts": true }));
    assert!(options["cargo"].get("extraArgs").is_none(), "{options}");
    assert_eq!(pinned, Value::Null);
}

#[test]
fn untrusted_on_linux_rust_analyzer_gets_no_linker_and_the_same_pins_and_variables() {
    let (options, pinned, env) = started("/work/app/Cargo.toml\n", &json!({}));
    assert!(options["cargo"].get("extraArgs").is_none(), "nothing links untrusted: {options}");
    assert_eq!(options["cargo"]["buildScripts"]["enable"], false);
    assert_eq!(pinned, Pins::default().config(), "the untrusted pins alone");
    let wrappers = wrappers_off();
    assert_eq!(env, [wrappers.clone(), wrappers].concat(), "cargo locate-project's and rust-analyzer's, as before");
}

#[test]
fn the_linker_outlives_a_change_of_the_settings() {
    let (pipe, wire) = fake(HashMap::new());
    let host = FakeHost::new(&[("Cargo.toml", "")]).programs(|_| output(Some(0), "/work/app/Cargo.toml\n")).server(pipe);
    let mut plugin = RustPlugin::new(Box::new(host));
    let mut out = Outbox::default();
    plugin.settings(&json!({ "trustBuildScripts": true }), &mut out);
    plugin.call_tool(ToolCall { name: "status", arguments: &json!({}), meta: &Value::Null }, &mut out).expect("status");
    plugin.settings(&json!({ "trustBuildScripts": true, "checkOnSave": false }), &mut out);
    let pull = json!({ "jsonrpc": "2.0", "id": 91, "method": "workspace/configuration", "params": { "items": [{ "section": "rust-analyzer" }] } });
    server_says(&wire, pull);
    plugin.timer(papote_plugin_common::backend::TIMER, &mut out);
    let answer = wire.borrow().sent.iter().find(|message| message["id"] == 91 && message.get("method").is_none()).cloned().expect("answered");
    let pulled = &answer["result"][0];
    assert_eq!(pulled["checkOnSave"], false);
    assert_eq!(pulled["cargo"]["extraArgs"], json!(LINKER_ARGS), "{pulled}");
}
