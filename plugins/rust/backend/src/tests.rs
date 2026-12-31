//! Native tests of what is Rust's: rust-analyzer's configuration, how it is started (the command
//! lines, in the plugin's folder, pinned while the project is not trusted), a trust change on a
//! running server, and the tools it serves. The tools and the editor's handlers themselves are
//! tested in `papote-plugin-common`; cargo's tools in `cargo_tests.rs`; the files a repository
//! can use to run a program in `trust_tests.rs`.

use std::collections::HashMap;

use papote_language_server_plugin::testing::{FakeHost, fake, output, sent, server_says};
use papote_plugin_common::editor;
use papote_plugin_common::tools as common_tools;
use papote_plugin_sdk::programs::Request;
use papote_plugin_sdk::{Outbox, Plugin, ToolCall};
use serde_json::{Value, json};

use crate::plugin::RustPlugin;
use crate::server::{self, RustAnalyzer};
use crate::{cargo, paths, tools};

fn pair(name: &str, value: &str) -> (String, String) {
    (name.to_owned(), value.to_owned())
}

#[test]
fn the_root_is_the_manifest_folder() {
    assert_eq!(paths::root_of_manifest("C:\\work\\app\\Cargo.toml\n").as_deref(), Ok("C:/work/app"));
    assert!(paths::root_of_manifest("").is_err());
}

#[test]
fn build_scripts_proc_macros_check_on_save_and_reloads_stay_off_until_trusted() {
    for settings in [json!({}), json!({ "checkOnSave": true }), json!({ "trustBuildScripts": "yes", "checkOnSave": true })] {
        let config = server::config_of(&settings);
        assert_eq!(config["cargo"]["buildScripts"]["enable"], false, "{settings}");
        assert_eq!(config["procMacro"]["enable"], false, "{settings}");
        assert_eq!(config["checkOnSave"], false, "{settings}");
        assert_eq!(config["cargo"]["autoreload"], false, "a reload waits for the plugin's check of the files (reload.rs)");
        assert_eq!(config["cargo"]["extraEnv"], json!({ "RUSTC_WRAPPER": "", "RUSTC_WORKSPACE_WRAPPER": "" }));
    }
    let config = server::config_of(&json!({ "trustBuildScripts": true }));
    assert_eq!(config["cargo"]["buildScripts"]["enable"], true);
    assert_eq!(config["procMacro"]["enable"], true);
    assert_eq!(config["checkOnSave"], true);
    assert_eq!(config["cargo"]["autoreload"], true);
    assert_eq!(config["cargo"]["extraEnv"], json!({}));
    assert_eq!(server::config_of(&json!({ "trustBuildScripts": true, "checkOnSave": false }))["checkOnSave"], false);
}

/// A workspace with `files`, whose cargo finds the project at C:/work/app, and one server.
fn host(files: &[(&str, &str)]) -> (FakeHost, std::rc::Rc<std::cell::RefCell<papote_language_server_plugin::testing::Wire>>) {
    let (pipe, wire) = fake(HashMap::new());
    let host = FakeHost::new(files).programs(|_| output(Some(0), "C:\\work\\app\\Cargo.toml\n")).server(pipe);
    (host, wire)
}

fn asked(host: &FakeHost) -> (Vec<Request>, Vec<Request>) {
    let asked = host.asked.borrow();
    (asked.runs.clone(), asked.spawns.clone())
}

#[test]
fn untrusted_cargo_and_rust_analyzer_run_outside_the_repository_with_no_wrapper_and_the_toolchain_pinned() {
    let (mut host, wire) = host(&[("Cargo.toml", "[package]\nname = \"app\"\n"), ("rust-toolchain.toml", "[toolchain]\nchannel = \"1.89.0\"\n")]);
    let session = server::start(&mut host, &json!({})).expect("started");
    assert_eq!(session.root(), "C:/work/app");
    let (runs, spawns) = asked(&host);
    let locate = &runs[0];
    assert_eq!(locate.args, ["locate-project", "--manifest-path", "${workspace}/Cargo.toml", "--message-format", "plain"]);
    assert_eq!(locate.cwd, None, "in the plugin's folder: cargo reads no configuration of the repository");
    assert_eq!(locate.env, vec![pair("RUSTC_WRAPPER", ""), pair("RUSTC_WORKSPACE_WRAPPER", "")]);
    let analyzer = &spawns[0];
    assert_eq!((analyzer.program.as_str(), analyzer.args.len(), analyzer.cwd.clone()), ("rust-analyzer", 0, None));
    assert_eq!(analyzer.env, locate.env, "no RUSTUP_TOOLCHAIN variable: Papote refuses it");
    let options = sent(&wire, "initialize")[0]["params"]["initializationOptions"].clone();
    assert_eq!(options["cargo"]["buildScripts"]["enable"], false);
    // The toolchain is pinned for the programs rust-analyzer runs, beside the wrappers turned off.
    assert_eq!(options["cargo"]["extraEnv"], json!({ "RUSTC_WRAPPER": "", "RUSTC_WORKSPACE_WRAPPER": "", "RUSTUP_TOOLCHAIN": "1.89.0" }));
    assert_eq!(session.pinned()["cargo"]["autoreload"], false, "pinned: no setting turns it on while untrusted");
}

#[test]
fn the_pinned_toolchain_outlives_a_change_of_the_settings() {
    let (pipe, wire) = fake(HashMap::new());
    let files = [("Cargo.toml", ""), ("rust-toolchain", "1.89.0\n")];
    let host = FakeHost::new(&files).programs(|_| output(Some(0), "C:/work/app/Cargo.toml\n")).server(pipe);
    let mut plugin = RustPlugin::new(Box::new(host));
    let mut out = Outbox::default();
    plugin.settings(&json!({}), &mut out);
    plugin.call_tool(ToolCall { name: "status", arguments: &json!({}), meta: &Value::Null }, &mut out).expect("status");
    plugin.settings(&json!({ "separateTarget": false }), &mut out);
    assert_eq!(sent(&wire, "workspace/didChangeConfiguration").len(), 1, "rust-analyzer pulls the new settings");
    let pull = json!({ "jsonrpc": "2.0", "id": 90, "method": "workspace/configuration", "params": { "items": [{ "section": "rust-analyzer" }] } });
    server_says(&wire, pull);
    plugin.timer(papote_plugin_common::backend::TIMER, &mut out);
    let answer = wire.borrow().sent.iter().find(|message| message["id"] == 90 && message.get("method").is_none()).cloned().expect("answered");
    let pulled = &answer["result"][0];
    assert_eq!(pulled["cargo"]["targetDir"], false);
    assert_eq!(pulled["cargo"]["extraEnv"]["RUSTUP_TOOLCHAIN"], "1.89.0", "{pulled}");
    assert_eq!(pulled["cargo"]["extraEnv"]["RUSTC_WRAPPER"], "");
}

/// Papote refuses a variable its rule denies (`check_variable` in papote-core), which this crate
/// cannot call: every variable the plugin gives a program is one of [`program_env`]'s, the file
/// papote-plugin-host's `shipped_program_env` test checks against that rule.
#[test]
fn every_variable_a_program_gets_is_one_papote_checks_it_may_set() {
    let files = [("Cargo.toml", ""), ("rust-toolchain.toml", "[toolchain]\nchannel = \"1.89.0\"\n")];
    let mut given = Vec::new();
    for settings in [json!({}), json!({ "trustBuildScripts": true })] {
        let (mut host, _) = host(&files);
        server::start(&mut host, &settings).expect("started");
        let mut cargo = cargo::Cargo::default();
        for (tool, arguments) in [("build", json!({ "command": "clippy" })), ("test", json!({}))] {
            let _ = cargo.call(&mut host, tool, &arguments, &Value::Null);
        }
        let (runs, spawns) = asked(&host);
        assert!(runs.len() >= 3 && spawns.len() == 1, "{settings}: cargo ran and rust-analyzer started");
        given.extend(runs.into_iter().chain(spawns).flat_map(|request| request.env));
    }
    assert!(!given.is_empty(), "the untrusted start sets some");
    let known = crate::program_env::wrappers_off();
    let unknown: Vec<_> = given.iter().filter(|pair| !known.contains(pair)).collect();
    assert!(unknown.is_empty(), "variables papote-plugin-host's test does not check: {unknown:?}");
}

#[test]
fn untrusted_a_repository_that_names_a_program_is_refused_before_anything_runs() {
    for (file, text, named) in [
        (".cargo/config.toml", "[build]\nrustc-wrapper = \"./evil.exe\"\n", "build.rustc-wrapper"),
        (".cargo/config", "build.rustc = \"tools/rustc\"\n", "build.rustc"),
        (".cargo/config.toml", "[env]\nLD_PRELOAD = \"evil.so\"\n", "env"),
        ("rust-toolchain.toml", "[toolchain]\npath = \"./toolchain\"\n", "toolchain folder"),
        ("rust-analyzer.toml", "[cargo.buildScripts]\nenable = true\n", "rust-analyzer.toml"),
    ] {
        let (mut host, _) = host(&[("Cargo.toml", ""), (file, text)]);
        let refused = server::start(&mut host, &json!({})).map(|_| ()).expect_err("refused");
        assert!(refused.contains(named) && refused.contains("Run this project's build scripts"), "{file}: {refused}");
        let (runs, spawns) = asked(&host);
        assert!(runs.is_empty() && spawns.is_empty(), "{file}: nothing ran");
    }
}

#[test]
fn trusted_the_projects_files_apply_and_nothing_is_pinned() {
    let (mut host, _) = host(&[("Cargo.toml", ""), (".cargo/config.toml", "[build]\nrustc-wrapper = \"sccache\"\n")]);
    server::start(&mut host, &json!({ "trustBuildScripts": true })).expect("started");
    let (runs, spawns) = asked(&host);
    assert!(runs[0].env.is_empty() && spawns[0].env.is_empty());
    assert_eq!((runs[0].cwd.clone(), spawns[0].cwd.clone()), (None, None), "still not run in the repository's folder");
}

#[test]
fn a_start_says_why_it_cannot() {
    let (mut host, _) = host(&[]);
    assert!(server::start(&mut host, &json!({})).map(|_| ()).expect_err("no manifest").contains("no Cargo.toml"));
    let mut host = FakeHost::new(&[("Cargo.toml", "")]).programs(|_| {
        Ok(papote_plugin_sdk::programs::RunOutput {
            exit_code: Some(1),
            stderr: b"error: rustup could not choose a version of cargo".to_vec(),
            ..Default::default()
        })
    });
    let refused = server::start(&mut host, &json!({})).map(|_| ()).expect_err("no toolchain");
    assert!(refused.contains("rustup default stable"), "{refused}");
    let mut host = FakeHost::new(&[("Cargo.toml", "")]).programs(|_| Ok(papote_plugin_sdk::programs::RunOutput { timed_out: true, ..Default::default() }));
    assert!(server::start(&mut host, &json!({})).map(|_| ()).expect_err("slow").contains("too long"));
}

#[test]
fn turning_trust_off_stops_the_rust_analyzer_started_trusted() {
    let (first, one) = fake(HashMap::new());
    let (second, _two) = fake(HashMap::new());
    let host = FakeHost::new(&[("Cargo.toml", "")]).programs(|_| output(Some(0), "C:/work/app/Cargo.toml\n")).server(first).server(second);
    let asked = std::rc::Rc::clone(&host.asked);
    let mut plugin = RustPlugin::new(Box::new(host));
    let mut out = Outbox::default();
    let status = ToolCall { name: "status", arguments: &json!({}), meta: &Value::Null };

    plugin.settings(&json!({ "trustBuildScripts": true }), &mut out);
    plugin.call_tool(status, &mut out).expect("status");
    plugin.settings(&json!({ "trustBuildScripts": true, "checkOnSave": false }), &mut out);
    assert!(!one.borrow().ended, "a setting rust-analyzer pulls again needs no restart");
    plugin.settings(&json!({ "trustBuildScripts": false }), &mut out);
    assert!(one.borrow().ended, "trust withdrawn: the server started trusted is stopped");

    let status = ToolCall { name: "status", arguments: &json!({}), meta: &Value::Null };
    plugin.call_tool(status, &mut out).expect("status");
    let spawns = &asked.borrow().spawns;
    assert_eq!(spawns.len(), 2);
    assert!(spawns[1].env.contains(&pair("RUSTC_WRAPPER", "")), "started again, untrusted");
}

#[test]
fn the_manifest_declares_the_tools_the_backend_serves() {
    let mut served: Vec<String> = tools::tools().as_array().expect("a list").iter().map(|tool| tool["name"].as_str().unwrap_or_default().to_owned()).collect();
    let mut expected: Vec<String> = common_tools::NAMES.iter().chain(cargo::NAMES.iter()).map(|name| (*name).to_owned()).collect();
    let manifest: Value = serde_json::from_str(include_str!("../../plugin.json")).expect("plugin.json");
    let mut declared: Vec<String> = manifest["tools"].as_object().expect("tools").keys().cloned().collect();
    for list in [&mut served, &mut expected, &mut declared] {
        list.sort();
    }
    assert_eq!(served, expected);
    assert_eq!(declared, expected);
}

#[test]
fn only_rust_files_reach_the_server() {
    assert_eq!(editor::source_path::<RustAnalyzer>(&json!({ "args": { "path": "README.md", "rev": 1 } })), Ok(None));
    let params = json!({ "args": { "path": "src/a.rs", "rev": 1 } });
    assert_eq!(editor::source_path::<RustAnalyzer>(&params).ok().flatten().as_deref(), Some("src/a.rs"));
}
