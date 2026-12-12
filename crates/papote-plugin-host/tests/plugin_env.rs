//! A plugin's environment: empty but for the OS essentials and `PAPOTE_*` variables, whatever
//! the server's own holds (wiki: Plugin runtime, As built in the MVP: the plugin host). Alone in
//! its test binary because it sets process variables.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

/// Set in the server's environment, and never to reach a plugin.
const ABSENT: [&str; 4] = ["GITHUB_TOKEN", "OPENAI_API_KEY", "my_secret_thing", "FOO"];

/// What a plugin may see besides `PAPOTE_*` and `LC_*` (both OSes' lists, upper case).
const ESSENTIALS: [&str; 11] = [
    "PATH",
    "PATHEXT",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "TEMP",
    "TMP",
    "COMSPEC",
    "HOME",
    "TMPDIR",
    "LANG",
];

#[test]
// `set_var` is unsafe in edition 2024; the SAFETY comment below says why this use is sound.
#[allow(unsafe_code)]
fn only_the_essentials_and_papote_variables_reach_a_plugin() {
    for name in ABSENT.iter().chain(&["PAPOTE_TEST_HARMLESS"]) {
        // SAFETY: this binary holds this one test, and the variables are set before the
        // runtime below starts any thread, so nothing reads the environment meanwhile.
        unsafe { std::env::set_var(name, "planted") };
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hostile/rogue");
        let (catalog, warnings) = Catalog::load(&[dir]);
        assert!(warnings.is_empty(), "{warnings:?}");
        let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
        let ws = WorkspaceSlug::parse("dev").unwrap();
        let grants = host
            .found()
            .valid
            .iter()
            .map(|m| PluginGrant::of(m, Timestamp(0)))
            .collect();
        host.set_added(&ws, grants);
        let names = host
            .call_handler(&ws, "rogue", "env", json!({}))
            .await
            .unwrap();
        let names: Vec<String> = serde_json::from_value(names).unwrap();
        let upper: Vec<String> = names.iter().map(|n| n.to_ascii_uppercase()).collect();
        for gone in ABSENT {
            assert!(
                !upper.contains(&gone.to_ascii_uppercase()),
                "{gone} reached the plugin: {names:?}"
            );
        }
        for kept in [
            "PAPOTE_TEST_HARMLESS",
            "PAPOTE_WORKSPACE",
            "PAPOTE_PLUGIN",
            "PATH",
        ] {
            assert!(
                upper.contains(&kept.to_owned()),
                "{kept} is missing: {names:?}"
            );
        }
        let extra: Vec<&String> = upper
            .iter()
            .filter(|n| {
                !(n.starts_with("PAPOTE_")
                    || n.starts_with("LC_")
                    || ESSENTIALS.contains(&n.as_str()))
            })
            .collect();
        assert!(extra.is_empty(), "outside the allow-list: {extra:?}");
    });
}
