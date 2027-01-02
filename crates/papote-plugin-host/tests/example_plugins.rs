//! The worked example agents copy (`plugins/examples/json-editor`, inlined in the guide
//! `papote.guide { plugin: "papote" }` serves): its manifest passes the reader, every view it
//! names exists, and its native backend, run by Node as Papote runs it, reads and writes the
//! workspace's `data/items.json` for its tab's and its Dashboard panel's calls. Node must be on
//! the PATH.

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::manifest::{BackendKind, parse};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::view_ref::ViewRef;
use papote_core::plugin::{PluginError, PluginHost};
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Sandbox, Timeouts};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/examples")
}

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

#[test]
fn the_json_editor_manifest_reads_and_its_views_exist() {
    let dir = examples().join("json-editor");
    let text = std::fs::read_to_string(dir.join("plugin.json")).unwrap();
    let m = parse(&text).unwrap_or_else(|e| panic!("{e}"));
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    assert!(m.power);
    assert_eq!(m.backend_kind(), Some(BackendKind::Native));
    let views = m.contribute.views();
    assert_eq!(
        views.iter().copied().collect::<Vec<_>>(),
        ["views/editor.js", "views/summary.js"]
    );
    for view in views {
        assert!(dir.join(view).is_file(), "{view} is missing");
    }
    // Both run in the page: the tab and the panel lent to the Dashboard.
    let claims = m.ui_claims().expect("page views are claimed");
    assert_eq!(
        claims.page_views,
        ["shell.tab:json-editor", "dashboard.panel:items"]
    );
}

/// The JSON block that follows `heading` in `guide`, parsed.
fn json_block_after(guide: &str, heading: &str) -> Value {
    let after = guide.split(heading).nth(1).expect("the heading is there");
    let body = after
        .split("```json\n")
        .nth(1)
        .expect("a json block follows");
    let text = body.split("\n```").next().expect("the block ends");
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{heading}: {e}"))
}

/// The guide agents read (`papote.guide { plugin: "papote" }`) inlines the example whole, but for
/// its Dashboard panel, which is in the Dashboard's own guide: each file is there as it is in the
/// folder, so what it tells agents to copy is what these tests run.
#[test]
fn the_plugin_authoring_guide_holds_the_example_as_it_is() {
    let unix = |text: String| text.replace("\r\n", "\n");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let guide = unix(
        std::fs::read_to_string(root.join("crates/papote-core/src/plugin_authoring.md")).unwrap(),
    );
    let panel_guide =
        unix(std::fs::read_to_string(root.join("plugins/dashboard/GUIDE.md")).unwrap());
    let dir = examples().join("json-editor");
    for file in ["backend.mjs", "views/editor.js"] {
        let text = unix(std::fs::read_to_string(dir.join(file)).unwrap());
        assert!(
            guide.contains(&text),
            "the guide does not hold {file} as it is"
        );
    }
    assert!(
        !guide.to_lowercase().contains("dashboard"),
        "the plugin guide names the Dashboard plugin: its sections are in the Dashboard's guide"
    );
    // The panel's file, and its manifest entry, are the Dashboard guide's.
    let summary = unix(std::fs::read_to_string(dir.join("views/summary.js")).unwrap());
    assert!(
        panel_guide.contains(&summary),
        "the Dashboard guide does not hold views/summary.js as it is"
    );
    // The manifest in the guide is the example's, without its panel and its words about it.
    let mut manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("plugin.json")).unwrap()).unwrap();
    let panel = manifest["contribute"]
        .as_object_mut()
        .and_then(|c| c.remove("dashboard.panel"))
        .expect("the example lends a panel");
    let shown = json_block_after(&guide, "`plugin.json`:");
    manifest["description"] = shown["description"].clone();
    assert_eq!(
        shown, manifest,
        "the guide's plugin.json is not the example's"
    );
    let entry = panel_guide
        .split("```json\n")
        .nth(1)
        .and_then(|b| b.split("\n```").next())
        .expect("the Dashboard guide shows the panel entry");
    let lent: Value = serde_json::from_str(&format!("{{{entry}}}")).unwrap();
    assert_eq!(
        lent["dashboard.panel"], panel,
        "the panel entry is not the example's"
    );
}

/// A host running the example in workspace `dev`, whose folder is `work`.
fn host_with(app: PathBuf, work: PathBuf) -> Host {
    let (catalog, warnings) = Catalog::load(&[examples()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sandbox = Sandbox {
        runner: app.join("no-runner"),
        app_data: app,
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
    host.set_workspace_folder(&ws(), Some(work));
    let grants: Vec<PluginGrant> = host
        .found()
        .valid
        .iter()
        .filter(|m| m.id.as_str() == "json-editor")
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    assert_eq!(grants.len(), 1, "the example is found and valid");
    host.set_added(&ws(), grants);
    host
}

/// `handler` called as the view `view` calls it (`plugin.call`).
async fn call(host: &Host, view: &str, handler: &str, args: Value) -> Result<Value, PluginError> {
    let (view, ws) = (ViewRef::parse(view).unwrap(), ws());
    let call = host.call_view(&ws, "json-editor", Some(&view), handler, args);
    tokio::time::timeout(Duration::from_secs(30), call)
        .await
        .expect("answered in time")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_json_editor_reads_and_writes_the_workspace_file() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    let host = host_with(dir.path().join("app"), work.clone());
    let tab = "shell.tab:json-editor";

    // No file yet: an empty list, and a save creates it.
    let first = call(&host, tab, "load", json!({})).await.unwrap();
    assert_eq!(first["exists"], false);
    assert_eq!(first["items"], json!([]));
    let items = json!([{ "name": "Milk", "qty": 2, "done": false }, { "name": "Eggs", "qty": 12, "done": true }]);
    let saved = call(
        &host,
        tab,
        "save",
        json!({ "items": items, "version": first["version"] }),
    )
    .await
    .unwrap();
    assert_eq!(saved["count"], 2);
    let file = work.join("data").join("items.json");
    let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(on_disk, items);

    // Read back as written.
    let again = call(&host, tab, "load", json!({})).await.unwrap();
    assert_eq!(again["items"], items);
    assert_eq!(again["version"], saved["version"]);

    // A save on a version the file no longer has is refused, and the file is kept.
    let stale = call(
        &host,
        tab,
        "save",
        json!({ "items": [], "version": first["version"] }),
    )
    .await;
    match stale {
        Err(PluginError::Remote { code, message, .. }) => {
            assert_eq!(code, 1);
            assert!(message.contains("changed since it was loaded"), "{message}");
        }
        other => panic!("a stale save was not refused: {other:?}"),
    }
    assert_eq!(
        again["items"],
        call(&host, tab, "load", json!({})).await.unwrap()["items"]
    );

    // A file that is not a list of flat objects is said so, by name.
    std::fs::write(&file, "{ not json").unwrap();
    match call(&host, tab, "load", json!({})).await {
        Err(PluginError::Remote { message, .. }) => {
            assert!(
                message.starts_with("data/items.json is not valid JSON"),
                "{message}"
            );
        }
        other => panic!("a broken file was read: {other:?}"),
    }
    std::fs::write(&file, serde_json::to_string(&items).unwrap()).unwrap();

    // The Dashboard panel's call, named as the shell names a lent view.
    let summary = call(&host, "dashboard.panel:items", "summary", json!({}))
        .await
        .unwrap();
    assert_eq!(
        summary,
        json!({ "file": "data/items.json", "exists": true, "count": 2, "done": 1 })
    );

    // The same summary as an agent tool.
    let (plugin, ws, input) = (PluginId::parse("json-editor").unwrap(), ws(), json!({}));
    let tool = host.call_tool(&ws, &plugin, "summary", &input);
    let outcome = tokio::time::timeout(Duration::from_secs(30), tool)
        .await
        .expect("answered in time")
        .unwrap();
    assert!(!outcome.is_error, "{}", outcome.content);
    assert_eq!(
        serde_json::from_str::<Value>(&outcome.content).unwrap(),
        summary
    );
}
