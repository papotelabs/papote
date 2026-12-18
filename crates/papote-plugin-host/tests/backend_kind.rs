//! The backend kind comes from the recorded grant, never from the manifest on disk: a plugin
//! added as `wasm` (or without a backend, recorded as `wasm`) whose `plugin.json` now says
//! `native` does not start, and says to add it again. The refusal comes before any process is
//! spawned.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::manifest::BackendKind;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::view::PluginState;
use papote_core::plugin::{PluginError, PluginHost};
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Sandbox, Timeouts};
use serde_json::json;
use std::path::Path;
use std::sync::Arc;

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// A plugin `edited` whose manifest now says `native`, running a program that would leave a
/// mark if it ran; added to `dev` with its grant's kind set to `recorded`.
fn host(dir: &Path, recorded: BackendKind) -> Host {
    let folder = dir.join("plugins/edited");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("tool"), b"").unwrap();
    let m = json!({ "id": "edited", "name": "Edited", "version": "1.0.0", "api": 1,
        "power": true, "backend": { "kind": "native", "run": ["./tool"] } });
    std::fs::write(folder.join("plugin.json"), m.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sandbox = Sandbox {
        runner: dir.join("no-runner"),
        app_data: dir.join("app"),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let host = Host::with_sandbox(
        catalog,
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
        Timeouts::default(),
        Some(sandbox),
    );
    let mut grant = PluginGrant::of(&host.found().valid[0], Timestamp(0));
    grant.backend = recorded;
    host.set_added(&ws(), vec![grant]);
    host
}

async fn refusal(host: &Host) -> String {
    let id = PluginId::parse("edited").unwrap();
    let err = host
        .call_tool(&ws(), &id, "any", &json!({}))
        .await
        .unwrap_err();
    let PluginError::Unavailable(why) = err else {
        panic!("{err:?}");
    };
    let snap = host.snapshot(&ws());
    let view = snap.get("edited").unwrap();
    assert_eq!(view.state, PluginState::Failed);
    assert_eq!(view.error.as_deref(), Some(why.as_str()));
    why
}

#[tokio::test]
async fn a_plugin_added_as_wasm_does_not_start_once_its_manifest_says_native() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path(), BackendKind::Wasm);
    let why = refusal(&host).await;
    assert!(why.contains("changed from wasm to native"), "{why}");
    assert!(why.contains("add it again"), "{why}");
}

#[tokio::test]
async fn a_plugin_added_as_native_starts_as_native() {
    // The control: the same plugin with its kind recorded gets past the kind check (it then
    // fails on its empty program, not on the grant).
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path(), BackendKind::Native);
    let why = refusal(&host).await;
    assert!(!why.contains("add it again"), "{why}");
}
