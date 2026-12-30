//! The backend files a grant pins, checked at each start: a native plugin read from a local
//! folder starts once rebuilt; an installed one whose files changed some other way does not, and
//! says how to accept the change; once the digest is recorded again (as an update or a Reload
//! records it) it starts. A grant that pinned files whose manifest names none any more does not
//! start either.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::install::{InstallOrigin, PluginOrigin};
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

fn id() -> PluginId {
    PluginId::parse("pinned").unwrap()
}

/// A node backend whose one tool, `which`, answers `said`.
fn server(said: &str) -> String {
    format!(
        r#"import {{ createInterface }} from "node:readline";
const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
createInterface({{ input: process.stdin }}).on("line", (line) => {{
  const {{ id, method }} = JSON.parse(line);
  if (method === "initialize") write({{ jsonrpc: "2.0", id, result: {{ protocolVersion: "2025-06-18", capabilities: {{ tools: {{}} }}, serverInfo: {{ name: "pinned", version: "1.0.0" }} }} }});
  else if (method === "tools/list") write({{ jsonrpc: "2.0", id, result: {{ tools: [{{ name: "which", inputSchema: {{ type: "object" }} }}] }} }});
  else if (method === "tools/call") write({{ jsonrpc: "2.0", id, result: {{ content: [{{ type: "text", text: "{said}" }}] }} }});
}});
"#
    )
}

/// The plugin's folder under `dir`: `plugin.json` running `run`, and `main.mjs` saying `said`.
fn plugin(dir: &Path, run: serde_json::Value, said: &str) -> std::path::PathBuf {
    let folder = dir.join("plugins/pinned");
    std::fs::create_dir_all(&folder).unwrap();
    let m = json!({ "id": "pinned", "name": "Pinned", "version": "1.0.0", "api": 1,
        "power": true, "backend": { "kind": "native", "run": run },
        "permissions": { "programs": { "always": ["node"] } } });
    std::fs::write(folder.join("plugin.json"), m.to_string()).unwrap();
    std::fs::write(folder.join("main.mjs"), server(said)).unwrap();
    folder
}

/// A host over `dir`'s plugins, each entry read as installed when `installed`.
fn host(dir: &Path, installed: bool) -> Host {
    let (mut catalog, warnings) = Catalog::load(&[dir.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    if installed {
        catalog.entries = (catalog.entries.iter())
            .map(|e| {
                let mut e = (**e).clone();
                e.origin = PluginOrigin::Installed {
                    origin: InstallOrigin::Recovered,
                    installed_at: Timestamp(0),
                    previous: None,
                };
                Arc::new(e)
            })
            .collect();
    }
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
    Host::with_sandbox(
        catalog,
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
        Timeouts::default(),
        Some(sandbox),
    )
}

/// Adds the plugin to `dev` with `digest` recorded, as the gateway records it.
fn add(host: &Host, digest: Option<String>) {
    let mut grant = PluginGrant::of(&host.found().valid[0], Timestamp(0));
    grant.component_sha256 = digest;
    host.set_added(&ws(), vec![grant]);
}

async fn which(host: &Host) -> Result<String, PluginError> {
    host.call_tool(&ws(), &id(), "which", &json!({}))
        .await
        .map(|r| r.content)
}

/// The refusal of a start, the plugin shown failed with it.
async fn refusal(host: &Host) -> String {
    let err = which(host).await.unwrap_err();
    let PluginError::Unavailable(why) = err else {
        panic!("{err:?}");
    };
    let snap = host.snapshot(&ws());
    let view = snap.get("pinned").unwrap();
    assert_eq!(view.state, PluginState::Failed);
    why
}

#[tokio::test]
async fn a_rebuilt_local_plugin_starts() {
    let dir = tempfile::tempdir().unwrap();
    let folder = plugin(dir.path(), json!(["node", "main.mjs"]), "one");
    let host = host(dir.path(), false);
    add(&host, host.component_digest("pinned").await);
    // Rebuilt in place, as the dev loop does: logged, and it starts.
    std::fs::write(folder.join("main.mjs"), server("two")).unwrap();
    assert_eq!(which(&host).await.unwrap(), "two");
}

#[tokio::test]
async fn an_installed_plugin_changed_on_disk_does_not_start_until_recorded_again() {
    let dir = tempfile::tempdir().unwrap();
    let folder = plugin(dir.path(), json!(["node", "main.mjs"]), "one");
    let host = host(dir.path(), true);
    let before = host.component_digest("pinned").await;
    assert!(before.is_some(), "node main.mjs pins main.mjs");
    add(&host, before.clone());
    std::fs::write(folder.join("main.mjs"), server("tampered")).unwrap();

    let why = refusal(&host).await;
    assert!(
        why.contains("changed since its grant recorded them"),
        "{why}"
    );
    assert!(why.contains("Reload it in Settings › Plugins"), "{why}");

    // An update or a Reload records the files as they are now: it starts.
    let now = host.component_digest("pinned").await;
    assert_ne!(now, before);
    add(&host, now);
    host.restart(&ws(), "pinned").await.unwrap();
    assert_eq!(which(&host).await.unwrap(), "tampered");
}

#[tokio::test]
async fn a_version_bumped_in_plugin_json_with_changed_files_does_not_start() {
    let dir = tempfile::tempdir().unwrap();
    let folder = plugin(dir.path(), json!(["node", "main.mjs"]), "one");
    let pinned = host(dir.path(), true).component_digest("pinned").await;
    // Replaced outside Papote, its version bumped: no update, no Reload.
    let manifest = folder.join("plugin.json");
    let mut m: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest).unwrap()).unwrap();
    m["version"] = json!("9.9.9");
    std::fs::write(&manifest, m.to_string()).unwrap();
    std::fs::write(folder.join("main.mjs"), server("tampered")).unwrap();

    let host = host(dir.path(), true);
    let mut grant = PluginGrant::of(&host.found().valid[0], Timestamp(0));
    // The grant as it was: the old version and digest, pinning updates.
    grant.version = "1.0.0".into();
    grant.component_sha256 = pinned;
    assert!(grant.pins_updates);
    host.set_added(&ws(), vec![grant]);
    let why = refusal(&host).await;
    assert!(
        why.contains("changed since its grant recorded them"),
        "{why}"
    );
    assert!(why.contains("Reload it in Settings › Plugins"), "{why}");
}

#[tokio::test]
async fn an_installed_plugin_whose_manifest_names_no_file_any_more_does_not_start() {
    let dir = tempfile::tempdir().unwrap();
    // Its plugin.json now runs an inline script: nothing of the plugin's to hash.
    plugin(dir.path(), json!(["node", "-e", "0"]), "one");
    let host = host(dir.path(), true);
    assert_eq!(host.component_digest("pinned").await, None);
    add(&host, Some("ab".repeat(32)));
    let why = refusal(&host).await;
    assert!(why.contains("names no file of its own to run"), "{why}");
}

#[tokio::test]
async fn a_native_grant_that_recorded_no_digest_pins_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let folder = plugin(dir.path(), json!(["node", "main.mjs"]), "one");
    let host = host(dir.path(), true);
    add(&host, None);
    std::fs::write(folder.join("main.mjs"), server("two")).unwrap();
    assert_eq!(which(&host).await.unwrap(), "two");
}
