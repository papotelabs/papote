//! `unusableHere` on an added plugin follows the backend kind its grant recorded (the manifest's
//! when not added; none without a backend in the manifest): only a
//! `wasm` backend starts in the sandbox that refuses the roots, so a native plugin or one with
//! no backend lists none, whatever its grant asks. Nothing is started: no runner needed.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::manifest::BackendKind;
use papote_core::plugin::unusable::{UnusableReason, UnusableRoot};
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Sandbox, Timeouts};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// Three plugins asking for `${home}`, the home holding the app data: `wasm`, `native`, and
/// `bare` (no backend), all added to `dev`.
fn host(dir: &Path) -> Host {
    host_with_home(dir, Some(dir.to_path_buf()))
}

/// [`host`] on a machine whose home is `home` (`None`: it has none).
fn host_with_home(dir: &Path, home: Option<PathBuf>) -> Host {
    let plugins = dir.join("plugins");
    let write = |id: &str, backend: Option<Value>| {
        let folder = plugins.join(id);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("backend.wasm"), b"\0asm").unwrap();
        // A native argv must name a file of the plugin for its manifest to load.
        std::fs::create_dir_all(folder.join("bin")).unwrap();
        std::fs::write(folder.join("bin").join("tool"), b"").unwrap();
        // `power` on all three, so that each may be swapped to a native backend.
        let mut m = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1, "power": true,
            "permissions": { "files": { "read": ["${home}"] } } });
        if let Some(backend) = backend {
            m["backend"] = backend;
        }
        std::fs::write(folder.join("plugin.json"), m.to_string()).unwrap();
    };
    write(
        "wasm",
        Some(json!({ "kind": "wasm", "component": "backend.wasm" })),
    );
    write(
        "native",
        Some(json!({ "kind": "native", "run": ["./bin/tool"] })),
    );
    write("bare", None);
    let (catalog, warnings) = Catalog::load(&[plugins]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sandbox = Sandbox {
        runner: dir.join("no-runner"),
        app_data: dir.join("app"),
        home,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let sink = Arc::new(RecordingSink::default());
    let host = Host::with_sandbox(
        catalog,
        sink,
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
    host
}

#[tokio::test]
async fn only_an_added_wasm_plugin_lists_roots_it_could_not_start_with() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path());
    let snapshot = host.snapshot(&ws());
    let flagged = [UnusableRoot {
        root: "${home}".into(),
        reason: UnusableReason::AppData,
    }];
    assert!(snapshot.get("wasm").unwrap().added.is_some());
    assert_eq!(snapshot.get("wasm").unwrap().unusable_here, flagged);
    assert_eq!(host.details("wasm").await.unwrap().unusable_here, flagged);
    for id in ["native", "bare"] {
        assert!(snapshot.get(id).unwrap().added.is_some(), "{id} is added");
        assert!(
            snapshot.get(id).unwrap().unusable_here.is_empty(),
            "{id} starts unsandboxed or not at all"
        );
        assert!(host.details(id).await.unwrap().unusable_here.is_empty());
    }
}

fn flagged(reason: UnusableReason) -> [UnusableRoot; 1] {
    [UnusableRoot {
        root: "${home}".into(),
        reason,
    }]
}

#[tokio::test]
async fn on_a_machine_without_a_home_a_wasm_plugin_lists_its_home_root_as_no_home() {
    let dir = tempfile::tempdir().unwrap();
    let host = host_with_home(dir.path(), None);
    let snapshot = host.snapshot(&ws());
    assert_eq!(
        snapshot.get("wasm").unwrap().unusable_here,
        flagged(UnusableReason::NoHome)
    );
    assert_eq!(
        host.details("wasm").await.unwrap().unusable_here,
        flagged(UnusableReason::NoHome)
    );
    for id in ["native", "bare"] {
        assert!(snapshot.get(id).unwrap().unusable_here.is_empty(), "{id}");
    }
}

/// Re-adds every plugin of `host` with its grant's backend kind replaced by `kind`, as if the
/// manifest had switched kind since it was added.
fn regrant(host: &Host, kind: BackendKind) {
    let grants = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant {
            backend: kind,
            ..PluginGrant::of(m, Timestamp(0))
        })
        .collect();
    host.set_added(&ws(), grants);
}

#[tokio::test]
async fn an_added_plugin_is_judged_on_the_kind_its_grant_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path());
    // Added as wasm, the manifest now says native: the grant's kind is what a start allows.
    regrant(&host, BackendKind::Wasm);
    let snapshot = host.snapshot(&ws());
    assert_eq!(
        snapshot.get("native").unwrap().unusable_here,
        flagged(UnusableReason::AppData)
    );
    // No backend in the manifest: nothing starts, whatever the grant recorded.
    assert!(snapshot.get("bare").unwrap().unusable_here.is_empty());
    // Added as native, the manifest now says wasm: not judged.
    regrant(&host, BackendKind::Native);
    assert!(
        host.snapshot(&ws())
            .get("wasm")
            .unwrap()
            .unusable_here
            .is_empty()
    );
}
