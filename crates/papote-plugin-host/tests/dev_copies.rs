//! Dev copies (wiki: Updates and distribution › Local folders), with a Node plugin (Node must
//! be on the PATH): a plugin from a local folder runs from a copy under the app data folder, so
//! its folder can be rebuilt while it runs; Reload starts a new copy and the old one goes once
//! its process is gone.

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Sandbox, Timeouts};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// The copies of `plugin` under `app_data`.
fn copies(app_data: &Path, plugin: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(app_data.join("plugin-dev").join(plugin)) else {
        return Vec::new();
    };
    entries.flatten().map(|e| e.path()).collect()
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < end, "{what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_local_plugin_runs_from_a_copy_and_reload_makes_a_new_one() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("plugins/teller");
    std::fs::create_dir_all(&source).unwrap();
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/events/teller");
    std::fs::copy(fixture.join("main.mjs"), source.join("main.mjs")).unwrap();
    let manifest = json!({ "id": "teller", "name": "Teller", "version": "0.0.1", "api": 1,
        "power": true, "backend": { "kind": "native", "run": ["node", "main.mjs"] },
        "permissions": { "programs": { "always": ["node"] } } });
    std::fs::write(source.join("plugin.json"), manifest.to_string()).unwrap();
    let app_data = dir.path().join("app");
    // A leftover of a server that is gone, swept when the host starts.
    let leftover = app_data.join("plugin-dev/teller/4294967290-0");
    std::fs::create_dir_all(&leftover).unwrap();

    let (catalog, warnings) = Catalog::load(&[dir.path().join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sandbox = Sandbox {
        runner: dir.path().join("no-runner"),
        app_data: app_data.clone(),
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
    let grants = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    host.set_added(&ws(), grants);
    until("the leftover copy is swept", || !leftover.exists()).await;

    host.call_handler(&ws(), "teller", "sleep", json!({ "ms": 1 }))
        .await
        .unwrap();
    let first = copies(&app_data, "teller");
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(first[0].join("main.mjs").is_file());
    assert!(first[0].join("plugin.json").is_file());

    // The folder is rebuilt while the plugin runs: nothing of it is held.
    std::fs::remove_file(source.join("main.mjs")).unwrap();
    std::fs::copy(fixture.join("main.mjs"), source.join("main.mjs")).unwrap();
    let moved = dir.path().join("plugins/teller-moved");
    std::fs::rename(&source, &moved).unwrap();
    std::fs::rename(&moved, &source).unwrap();

    // Reload: a new copy runs; the old one goes with its process.
    host.restart(&ws(), "teller").await.unwrap();
    host.call_handler(&ws(), "teller", "sleep", json!({ "ms": 1 }))
        .await
        .unwrap();
    until("the first copy is removed", || !first[0].exists()).await;
    let second = copies(&app_data, "teller");
    assert_eq!(second.len(), 1, "{second:?}");
    assert_ne!(second[0], first[0]);
}
