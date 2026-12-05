//! Over the WebSocket: the saved plugin sources (`plugin.sources`, `plugin.sourceUpdate`,
//! `plugin.sourceMove`, `plugin.sourceRemove`, `plugin.updateSettings`), written to
//! `plugins/sources.json`, every window told `plugin.sourcesChanged`.

use crate::common;

use common::{Client, start_stores_bare};
use papote_core::plugin::install::InstallOrigin;
use papote_core::plugin::install_plan::InstallScope;
use papote_core::plugin::sources_view::CatalogueConfig;
use papote_plugin_host::installed::{Candidate, Incoming};
use papote_plugin_host::{Catalog, InstalledStore, SourcesStore};
use papote_server::installed_methods::InstalledPlugins;
use papote_server::sources_methods::PluginSources;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

fn acme() -> Value {
    json!({ "id": "acme", "kind": "company-copy", "name": "Acme internal",
            "address": "https://plugins.acme.example/papote", "rootFingerprint": "4f9a 33c1",
            "badge": "Acme", "lastChecked": 5 })
}

/// Installs `id` 1.0.0 into `store`, as if from the source `source`.
fn install_from(store: &InstalledStore, tmp: &Path, id: &str, source: &str) {
    let dir = tmp.join(format!("unpacked-{id}"));
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1 });
    std::fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
    let candidate = Candidate {
        dir,
        origin: InstallOrigin::Source {
            id: source.into(),
            key_fingerprint: "4f9a".into(),
        },
        package_sha256: Some("00ff".into()),
    };
    let (found, local) = (Default::default(), Default::default());
    let scope = InstallScope {
        found: &found,
        local: &local,
        papote_version: "0.1.0",
        papote_range: None,
    };
    let plan = store.plan(&candidate, &scope).unwrap();
    store
        .apply(&candidate, &plan, &scope, papote_core::time::Timestamp(7))
        .unwrap();
}

async fn server(data: &Path) -> common::Server {
    let installed = Arc::new(InstalledStore::new(data));
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.installed = Some(InstalledPlugins {
        store: installed,
        local: Default::default(),
        incoming: Arc::new(Incoming::new(data)),
    });
    stores.experimental = common::experimental_on();
    stores.sources = Some(PluginSources::new(
        Arc::new(SourcesStore::new(data)),
        CatalogueConfig::default(),
    ));
    start_stores_bare(stores, Catalog::default()).await
}

#[tokio::test]
async fn sources_are_listed_changed_moved_and_removed_and_every_window_is_told() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    std::fs::create_dir_all(data.join("plugins")).unwrap();
    let file = json!({ "version": 1, "sources": [acme()] });
    std::fs::write(data.join("plugins/sources.json"), file.to_string()).unwrap();
    install_from(&InstalledStore::new(&data), tmp.path(), "notes", "acme");
    let state = data.join("plugin-sources/acme");
    std::fs::create_dir_all(&state).unwrap();
    let server = server(&data).await;
    let mut c = Client::connect(server.port).await;
    c.call("hello", json!({ "api": 1 })).await;
    let mut other = Client::connect(server.port).await;
    other.call("hello", json!({ "api": 1 })).await;

    // Listed in priority order, the catalogue added last, not configured in this build.
    let listed = c.call("plugin.sources", json!({})).await;
    let r = &listed["result"];
    assert_eq!(
        r["updates"],
        json!({ "policy": "ask", "checkAtStart": true, "checkDaily": true })
    );
    assert_eq!(r["sources"][0]["id"], "acme", "{listed}");
    assert_eq!(r["sources"][0]["state"], "ok");
    assert_eq!(r["sources"][0]["builtIn"], false);
    assert_eq!(r["sources"][1]["id"], "papote");
    assert_eq!(r["sources"][1]["badge"], "Papote");
    assert_eq!(r["sources"][1]["state"], "not-configured");
    assert_eq!(
        r["sources"][1]["message"],
        "This build has no catalogue address."
    );

    // A new badge asks for confirmation; nothing changes until it is given.
    let badge = json!({ "id": "acme", "badge": "Acme Corp" });
    let refused = c.call("plugin.sourceUpdate", badge).await;
    assert_eq!(refused["error"]["code"], -32002, "{refused}");
    assert_eq!(
        refused["error"]["data"]["reason"],
        "badge-needs-confirmation"
    );
    let changed = c
        .call(
            "plugin.sourceUpdate",
            json!({ "id": "acme", "badge": "Acme Corp", "confirmBadge": true, "channel": "beta" }),
        )
        .await;
    assert_eq!(changed["result"]["badge"], "Acme Corp", "{changed}");
    assert_eq!(changed["result"]["channel"], "beta");
    other.notification("plugin.sourcesChanged").await;

    // The catalogue turns off but is neither renamed nor removed.
    let off = c
        .call(
            "plugin.sourceUpdate",
            json!({ "id": "papote", "enabled": false }),
        )
        .await;
    assert_eq!(off["result"]["state"], "off", "{off}");
    let rename = json!({ "id": "papote", "name": "Mine" });
    let refused = c.call("plugin.sourceUpdate", rename).await;
    assert_eq!(refused["error"]["data"]["reason"], "built-in");
    let refused = c
        .call("plugin.sourceRemove", json!({ "id": "papote" }))
        .await;
    assert_eq!(refused["error"]["data"]["reason"], "built-in");
    let refused = c.call("plugin.sourceRemove", json!({ "id": "nope" })).await;
    assert_eq!(
        refused["error"]["data"],
        json!({ "reason": "unknown-source", "id": "nope" })
    );

    // Moved: the order is the priority.
    let moved = c
        .call(
            "plugin.sourceMove",
            json!({ "id": "papote", "before": "acme" }),
        )
        .await;
    assert_eq!(
        moved["result"]["order"],
        json!(["papote", "acme"]),
        "{moved}"
    );

    // Update settings: only what is given changes.
    let set = c
        .call(
            "plugin.updateSettings",
            json!({ "policy": "patch-security" }),
        )
        .await;
    assert_eq!(
        set["result"],
        json!({ "policy": "patch-security", "checkAtStart": true, "checkDaily": true })
    );

    // All of it on disk.
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(data.join("plugins/sources.json")).unwrap())
            .unwrap();
    assert_eq!(saved["updates"]["policy"], "patch-security");
    assert_eq!(saved["sources"][0]["id"], "papote");
    assert_eq!(saved["sources"][0]["enabled"], false);
    assert_eq!(saved["sources"][1]["badge"], "Acme Corp");

    // Removed: its state goes, the plugins installed from it stay and are named.
    let removed = c.call("plugin.sourceRemove", json!({ "id": "acme" })).await;
    assert_eq!(
        removed["result"]["installedFrom"],
        json!(["notes"]),
        "{removed}"
    );
    assert!(!state.exists());
    let listed = c.call("plugin.sources", json!({})).await;
    assert_eq!(listed["result"]["sources"].as_array().unwrap().len(), 1);
    let installed = c.call("plugin.installed", json!({})).await;
    assert_eq!(installed["result"]["plugins"][0]["id"], "notes");
}
