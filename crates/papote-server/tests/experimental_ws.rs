//! Over the WebSocket: the experimental flags (Settings › Experimental). Only `updates` is on by
//! default (the servers here start with it off, but for the test of the defaults);
//! `experimental.set` saves one to `experimental.json` and tells every window
//! `experimental.changed`; while `remoteMarketplace` is off the sources' methods refuse
//! (`-32008`) for network sources but work for saved local folders and offline-export sources
//! (both read a folder), the remote listing holds only the offline-export sources' plugins,
//! the update offers are empty, and no network source is checked until the flag is turned on.

use crate::common;

use common::{Client, start_stores_bare};
use papote_core::experimental::FILE_NAME;
use papote_core::plugin::sources_view::CatalogueConfig;
use papote_plugin_host::installed::Incoming;
use papote_plugin_host::{Catalog, InstalledStore, SourcesStore};
use papote_server::experimental::Experimental;
use papote_server::installed_methods::InstalledPlugins;
use papote_server::sources_methods::PluginSources;
use papote_store_sqlite::SqliteStore;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// A server over `data` whose flags are its `experimental.json`, every flag off (`updates`
/// too, which alone reads the sources for plugin updates), with one network source, `acme`
/// (a company copy over https at a port nothing listens on; no root is kept for it, so a check
/// records it untrusted before any request), and a saved local folder, `dev`.
async fn server(data: &Path) -> common::Server {
    server_with(data, Vec::new()).await
}

/// [`server`] with `extra` sources saved after `dev`.
async fn server_with(data: &Path, extra: Vec<serde_json::Value>) -> common::Server {
    std::fs::create_dir_all(data).unwrap();
    std::fs::write(data.join(FILE_NAME), "{\"updates\": false}").unwrap();
    server_as_is(data, extra).await
}

/// [`server_with`] over the flags `data` holds already (none: the defaults).
async fn server_as_is(data: &Path, extra: Vec<serde_json::Value>) -> common::Server {
    std::fs::create_dir_all(data.join("plugins")).unwrap();
    std::fs::create_dir_all(data.join("dev-plugins")).unwrap();
    let mut saved = vec![
        json!({ "id": "acme", "kind": "company-copy", "name": "Acme copy",
          "address": "https://127.0.0.1:9/repo", "rootFingerprint": "00" }),
        json!({ "id": "dev", "kind": "local-folder", "name": "Dev plugins",
          "address": data.join("dev-plugins").to_string_lossy() }),
    ];
    saved.extend(extra);
    let sources = json!({ "version": 1, "sources": saved });
    std::fs::write(data.join("plugins/sources.json"), sources.to_string()).unwrap();
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    let (experimental, warning) = Experimental::load(data);
    assert_eq!(warning, None);
    stores.experimental = Arc::new(experimental);
    stores.installed = Some(InstalledPlugins {
        store: Arc::new(InstalledStore::new(data)),
        local: Default::default(),
        incoming: Arc::new(Incoming::new(data)),
    });
    stores.sources = Some(PluginSources::new(
        Arc::new(SourcesStore::new(data)),
        CatalogueConfig::default(),
    ));
    start_stores_bare(stores, Catalog::default()).await
}

async fn client(port: u16) -> Client {
    let mut c = Client::connect(port).await;
    c.hello().await;
    c
}

/// Whether a check of any source was recorded in `sources.json` (a rewritten file holds
/// `"lastChecked": null` for those never checked).
fn checked(data: &Path) -> bool {
    let text = std::fs::read_to_string(data.join("plugins/sources.json")).unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let sources = file["sources"].as_array().cloned().unwrap_or_default();
    sources.iter().any(|s| !s["lastChecked"].is_null())
}

#[tokio::test]
async fn only_updates_is_on_until_set_and_a_set_is_saved_and_told_to_every_window() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server_as_is(tmp.path(), Vec::new()).await;
    let mut c = client(server.port).await;
    let mut other = client(server.port).await;

    let flags = c.call("experimental.get", json!({})).await;
    assert_eq!(
        flags["result"],
        json!({ "remoteMarketplace": false, "updates": true, "experimentalPlugins": false,
            "mcpServers": false, "connectedAccounts": false, "remoteBackend": false })
    );

    let set = c
        .call(
            "experimental.set",
            json!({ "flag": "updates", "enabled": false }),
        )
        .await;
    let on = json!({ "remoteMarketplace": false, "updates": false, "experimentalPlugins": false,
        "mcpServers": false, "connectedAccounts": false, "remoteBackend": false });
    assert_eq!(set["result"], on, "{set}");
    let told = other.notification("experimental.changed").await;
    assert_eq!(told["params"], on);
    assert_eq!(c.notification("experimental.changed").await["params"], on);

    // Saved: a server started again over the same folder reads it.
    let (again, warning) = Experimental::load(tmp.path());
    assert_eq!(warning, None);
    assert!(!again.now().updates && !again.now().remote_marketplace);

    let unknown = c
        .call(
            "experimental.set",
            json!({ "flag": "teleport", "enabled": true }),
        )
        .await;
    assert_eq!(unknown["error"]["code"], -32602, "{unknown}");
}

#[tokio::test]
async fn the_remote_marketplace_off_refuses_remote_sources_and_lists_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let mut c = client(server.port).await;

    let remote_add = json!({ "kind": "company-copy", "name": "Globex",
        "address": "https://127.0.0.1:9/repo", "rootFingerprint": "00" });
    for (method, params) in [
        ("plugin.sourceCheck", json!({})),
        ("plugin.sourceCheck", json!({ "id": "acme" })),
        ("plugin.sourceRemove", json!({ "id": "acme" })),
        (
            "plugin.sourceUpdate",
            json!({ "id": "acme", "enabled": false }),
        ),
        ("plugin.sourceMove", json!({ "id": "acme" })),
        (
            "plugin.sourceMove",
            json!({ "id": "dev", "before": "acme" }),
        ),
        ("plugin.updateSettings", json!({})),
        (
            "plugin.sourcePlan",
            json!({ "source": "acme", "plugin": "notes" }),
        ),
        (
            "plugin.sourceProbe",
            json!({ "kind": "company-copy", "address": "https://127.0.0.1:9/repo" }),
        ),
        ("plugin.sourceAdd", remote_add),
        (
            "plugin.remoteLogo",
            json!({ "source": "acme", "plugin": "notes", "version": "1.0.0" }),
        ),
    ] {
        let refused = c.call(method, params).await;
        assert_eq!(refused["error"]["code"], -32008, "{method}: {refused}");
        assert_eq!(
            refused["error"]["data"],
            json!({ "flag": "remoteMarketplace" }),
            "{method}"
        );
    }
    let listed = c.call("plugin.remoteList", json!({})).await;
    assert_eq!(listed["result"], json!({ "plugins": [] }), "{listed}");
    // Installed plugins are not behind the flag.
    let installed = c.call("plugin.installed", json!({})).await;
    assert!(installed.get("error").is_none(), "{installed}");
    // The remote source is still saved, untouched.
    let text = std::fs::read_to_string(tmp.path().join("plugins/sources.json")).unwrap();
    assert!(text.contains("\"acme\""), "{text}");
}

/// The ids of the rows `plugin.sources` answers, in order.
async fn listed(c: &mut Client) -> Vec<String> {
    let rows = c.call("plugin.sources", json!({})).await;
    let sources = rows["result"]["sources"].as_array();
    let sources = sources.unwrap_or_else(|| panic!("{rows}"));
    sources
        .iter()
        .map(|s| s["id"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn local_folders_stay_usable_while_the_remote_marketplace_is_off() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let mut c = client(server.port).await;

    // Listed alone: the remote source and the built-in catalogue are left out.
    assert_eq!(listed(&mut c).await, ["dev"]);

    let more = tmp.path().join("more-plugins");
    std::fs::create_dir_all(&more).unwrap();
    let added = c
        .call(
            "plugin.sourceAdd",
            json!({ "kind": "local-folder", "name": "More", "address": more.to_string_lossy() }),
        )
        .await;
    let more_id = added["result"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{added}"));
    let more_id = more_id.to_owned();
    c.notification("plugin.sourcesChanged").await;
    // Added first, as any new source.
    assert_eq!(listed(&mut c).await, [more_id.as_str(), "dev"]);

    let probed = c
        .call(
            "plugin.sourceProbe",
            json!({ "kind": "local-folder", "address": more.to_string_lossy() }),
        )
        .await;
    // As with the flag on: a local folder has no root to probe.
    assert_eq!(
        probed["error"]["data"]["reason"], "not-a-repository",
        "{probed}"
    );

    let renamed = c
        .call(
            "plugin.sourceUpdate",
            json!({ "id": "dev", "name": "Mine" }),
        )
        .await;
    assert_eq!(renamed["result"]["name"], "Mine", "{renamed}");
    let moved = c
        .call(
            "plugin.sourceMove",
            json!({ "id": "dev", "before": more_id }),
        )
        .await;
    assert!(moved.get("error").is_none(), "{moved}");
    assert_eq!(listed(&mut c).await, ["dev", more_id.as_str()]);
    let rescan = c.call("plugin.sourceCheck", json!({ "id": "dev" })).await;
    assert_eq!(rescan["result"], json!({}), "{rescan}");

    // Installing from it goes past the gate to what the flag on answers: a local folder is run
    // in place, not offered for install.
    let plan = c
        .call(
            "plugin.sourcePlan",
            json!({ "source": "dev", "plugin": "notes" }),
        )
        .await;
    assert_ne!(plan["error"]["code"], -32008, "{plan}");
    assert!(plan["error"].to_string().contains("not-offered"), "{plan}");

    let removed = c.call("plugin.sourceRemove", json!({ "id": "dev" })).await;
    assert!(removed.get("error").is_none(), "{removed}");
    assert_eq!(listed(&mut c).await, [more_id.as_str()]);
    assert!(!checked(tmp.path()), "a source was checked while off");
}

/// An offline-export source, `copy`, over a real repository (`notes` with a logo, `later`),
/// with its root kept as `plugin-sources/copy/root.json`; returns the server, the repository
/// folder and its root fingerprint.
async fn with_copy(tmp: &Path) -> (common::Server, std::path::PathBuf, String) {
    let (repo, root) = crate::remote_list_ws::repository(tmp).await;
    let fingerprint = papote_artifacts::client::root_fingerprint(&root).unwrap();
    let data = tmp.join("data");
    let state = data.join("plugin-sources/copy");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("root.json"), &root).unwrap();
    let copy = json!({ "id": "copy", "kind": "offline-export", "name": "Office copy",
        "address": repo.to_string_lossy(), "rootFingerprint": fingerprint });
    (server_with(&data, vec![copy]).await, repo, fingerprint)
}

#[tokio::test]
async fn an_offline_export_source_stays_usable_while_the_remote_marketplace_is_off() {
    let tmp = tempfile::tempdir().unwrap();
    let (server, repo, fingerprint) = with_copy(tmp.path()).await;
    let mut c = client(server.port).await;

    // Listed with the local folder; the network source is left out.
    assert_eq!(listed(&mut c).await, ["dev", "copy"]);
    // No index before a check, so nothing to list.
    let before = c.call("plugin.remoteList", json!({})).await;
    assert_eq!(before["result"], json!({ "plugins": [] }), "{before}");

    // Check by its id reads the folder (no network: the repository is a path) and the listing
    // gets its plugins; Check now over every source stays refused.
    let checked_one = c.call("plugin.sourceCheck", json!({ "id": "copy" })).await;
    assert_eq!(checked_one["result"], json!({}), "{checked_one}");
    let mut plugins = Vec::new();
    for _ in 0..200 {
        let list = c.call("plugin.remoteList", json!({})).await;
        plugins = list["result"]["plugins"].as_array().cloned().unwrap();
        if !plugins.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let ids: Vec<_> = plugins.iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["later", "notes"], "{plugins:?}");
    assert!(plugins.iter().all(|p| p["source"] == "copy"), "{plugins:?}");
    // The network source was not touched by the check.
    let text = std::fs::read_to_string(tmp.path().join("data/plugins/sources.json")).unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let rows = file["sources"].as_array().unwrap();
    let acme = rows.iter().find(|s| s["id"] == "acme").unwrap();
    assert!(acme["lastChecked"].is_null(), "{acme}");
    let remote_check = c.call("plugin.sourceCheck", json!({})).await;
    assert_eq!(remote_check["error"]["code"], -32008, "{remote_check}");
    let named = c.call("plugin.sourceCheck", json!({ "id": "acme" })).await;
    assert_eq!(named["error"]["code"], -32008, "{named}");

    // Its logo is read from the folder; a network source's is refused.
    let logo = c
        .call(
            "plugin.remoteLogo",
            json!({ "source": "copy", "plugin": "notes", "version": "1.0.0" }),
        )
        .await;
    assert_eq!(logo["result"]["mime"], "image/png", "{logo}");
    let refused = c
        .call(
            "plugin.remoteLogo",
            json!({ "source": "acme", "plugin": "notes", "version": "1.0.0" }),
        )
        .await;
    assert_eq!(refused["error"]["code"], -32008, "{refused}");

    // Installing from it plans as with the flag on (no flag refusal).
    let plan = c
        .call(
            "plugin.sourcePlan",
            json!({ "source": "copy", "plugin": "notes" }),
        )
        .await;
    assert!(plan.get("error").is_none(), "{plan}");

    // Probe and add of the same kind.
    let probe = json!({ "kind": "offline-export", "address": repo.to_string_lossy() });
    let probed = c.call("plugin.sourceProbe", probe).await;
    assert_eq!(probed["result"]["fingerprint"], fingerprint.as_str());
    let other = tmp.path().join("other-copy");
    crate::remote_list_ws::copy_dir(&repo, &other);
    let add = json!({ "kind": "offline-export", "name": "Second copy",
        "address": other.to_string_lossy(), "rootFingerprint": fingerprint });
    let added = c.call("plugin.sourceAdd", add).await;
    let second = added["result"]["id"].as_str();
    let second = second.unwrap_or_else(|| panic!("{added}")).to_owned();

    // Update, move, remove.
    let renamed = c
        .call(
            "plugin.sourceUpdate",
            json!({ "id": "copy", "name": "Renamed" }),
        )
        .await;
    assert_eq!(renamed["result"]["name"], "Renamed", "{renamed}");
    let moved = c
        .call(
            "plugin.sourceMove",
            json!({ "id": "copy", "before": "dev" }),
        )
        .await;
    assert!(moved.get("error").is_none(), "{moved}");
    let removed = c.call("plugin.sourceRemove", json!({ "id": second })).await;
    assert!(removed.get("error").is_none(), "{removed}");

    // Still gated while `updates` is off too: the settings.
    let settings = c.call("plugin.updateSettings", json!({})).await;
    assert_eq!(settings["error"]["code"], -32008, "{settings}");
    c.call(
        "experimental.set",
        json!({ "flag": "updates", "enabled": true }),
    )
    .await;
    // `updates` alone opens what plugin updates need: the settings, and the offers (none
    // here, as no source was read yet).
    let settings = c.call("plugin.updateSettings", json!({})).await;
    assert!(settings.get("error").is_none(), "{settings}");
    let updates = c.call("plugin.updates", json!({})).await;
    assert_eq!(updates["result"]["offers"], json!([]), "{updates}");
    // Installing a plugin not installed from a remote source stays behind the marketplace.
    let plan = c
        .call(
            "plugin.sourcePlan",
            json!({ "source": "acme", "plugin": "notes" }),
        )
        .await;
    assert_eq!(plan["error"]["code"], -32008, "{plan}");
}

#[tokio::test]
async fn plugin_updates_are_empty_while_updates_is_off() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let mut c = client(server.port).await;
    let empty = json!({ "offers": [], "withdrawn": [], "checkedAt": null, "settled": true });

    let off = c.call("plugin.updates", json!({})).await;
    assert_eq!(off["result"], empty, "{off}");
    c.call(
        "experimental.set",
        json!({ "flag": "updates", "enabled": true }),
    )
    .await;
    // On, with the marketplace still off: plugin updates are on, the offers read from the
    // sources (none read yet here, so none offered).
    let updates_only = c.call("plugin.updates", json!({})).await;
    assert!(updates_only.get("error").is_none(), "{updates_only}");
    assert_eq!(
        updates_only["result"]["offers"],
        json!([]),
        "{updates_only}"
    );
}

#[tokio::test]
async fn no_source_is_checked_until_the_remote_marketplace_is_turned_on() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let mut c = client(server.port).await;

    // As the binary does once serving: `checkAtStart` is on by default.
    server.app.start_source_checks().await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!checked(tmp.path()), "a source was checked while off");

    c.call(
        "experimental.set",
        json!({ "flag": "remoteMarketplace", "enabled": true }),
    )
    .await;
    c.notification("plugin.sourcesChanged").await;
    assert!(checked(tmp.path()), "turning it on did not check");
    let rows = c.call("plugin.sources", json!({})).await;
    assert_eq!(rows["result"]["sources"][0]["id"], "acme", "{rows}");
    assert_eq!(rows["result"]["sources"][0]["state"], "untrusted", "{rows}");
}

#[tokio::test]
async fn turning_updates_on_checks_the_sources_without_the_remote_marketplace() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let mut c = client(server.port).await;

    server.app.start_source_checks().await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!checked(tmp.path()), "a source was checked while off");

    c.call(
        "experimental.set",
        json!({ "flag": "updates", "enabled": true }),
    )
    .await;
    c.notification("plugin.sourcesChanged").await;
    assert!(checked(tmp.path()), "turning updates on did not check");
    let flags = c.call("experimental.get", json!({})).await;
    assert_eq!(flags["result"]["remoteMarketplace"], false, "{flags}");
    // Check now over every source, refused while both were off, goes through.
    let check = c.call("plugin.sourceCheck", json!({})).await;
    assert!(check.get("error").is_none(), "{check}");
}
