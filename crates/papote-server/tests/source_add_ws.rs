//! Over the WebSocket: `plugin.sourceProbe` reads a repository's root and says what adding it
//! would grant, saving nothing; `plugin.sourceAdd` saves it only with the fingerprint the
//! person confirmed and its badge confirmed, keeps its root, tells every window and checks it.
//! A local folder has no root and never a badge. The repositories are offline exports made
//! with `papote-publish`'s own operations (`source_check_ws::repository`).

use crate::common;
use crate::source_check_ws::repository;

use common::{Client, start_stores_bare};
use papote_artifacts::client::root_fingerprint;
use papote_core::plugin::sources_view::CatalogueConfig;
use papote_plugin_host::{Catalog, SourcesStore};
use papote_server::sources_methods::PluginSources;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

fn reason(reply: &Value) -> &str {
    reply["error"]["data"]["reason"]
        .as_str()
        .unwrap_or_default()
}

fn folder(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[tokio::test]
async fn a_source_is_probed_then_added_with_its_root_and_badge_confirmed() {
    let tmp = tempfile::tempdir().unwrap();
    // `papote` is a copy of the catalogue (its root is this build's); `globex` is another.
    std::fs::create_dir_all(tmp.path().join("papote")).unwrap();
    std::fs::create_dir_all(tmp.path().join("globex")).unwrap();
    let (papote_repo, papote_root) = repository(&tmp.path().join("papote")).await;
    let (globex_repo, globex_root) = repository(&tmp.path().join("globex")).await;
    let globex_print = root_fingerprint(&globex_root).unwrap();
    let mine = tmp.path().join("mine");
    std::fs::create_dir_all(&mine).unwrap();
    let data = tmp.path().join("data");
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.experimental = common::experimental_on();
    stores.sources = Some(PluginSources::new(
        Arc::new(SourcesStore::new(&data)),
        CatalogueConfig {
            addresses: Vec::new(),
            root: Some(papote_root.clone()),
        },
    ));
    let server = start_stores_bare(stores, Catalog::default()).await;
    let mut c = Client::connect(server.port).await;
    c.call("hello", json!({ "api": 1 })).await;

    // Probe: fetched from the folder, verified, no badge of its own; nothing saved.
    let probe = json!({ "kind": "offline-export", "address": folder(&globex_repo) });
    let probed = c.call("plugin.sourceProbe", probe).await;
    let p = &probed["result"];
    assert_eq!(p["fingerprint"], globex_print.as_str(), "{probed}");
    assert_eq!(p["fetched"], true);
    assert_eq!(p["rootVersion"], 1);
    assert!(p["rootExpires"].as_i64().unwrap() > 0);
    assert_eq!(p["suggestedName"], "repo");
    assert_eq!(p["badge"], Value::Null);
    assert_eq!(p["problem"], Value::Null);
    assert_eq!(p["pluginCount"], 1);
    assert!(!data.join("plugins/sources.json").exists());
    assert!(!data.join("plugin-sources").exists());

    // A root given as text is read as given; the catalogue's root grants "Papote".
    let given = String::from_utf8(papote_root.clone()).unwrap();
    let probe = json!({ "kind": "offline-export", "address": folder(&papote_repo),
                        "root": given });
    let probed = c.call("plugin.sourceProbe", probe).await;
    assert_eq!(probed["result"]["fetched"], false, "{probed}");
    assert_eq!(probed["result"]["badge"], "Papote");

    // A root of another repository: the fingerprint is shown, the load is refused.
    let crossed = json!({ "kind": "offline-export", "address": folder(&globex_repo),
                          "root": String::from_utf8(papote_root.clone()).unwrap() });
    let crossed = c.call("plugin.sourceProbe", crossed).await;
    assert_eq!(crossed["result"]["problem"], "untrusted", "{crossed}");
    assert!(crossed["result"]["message"].is_string());

    // What cannot be probed.
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    for (params, why) in [
        (
            json!({ "kind": "local-folder", "address": folder(&mine) }),
            "not-a-repository",
        ),
        (
            json!({ "kind": "offline-export", "address": folder(&mine) }),
            "not-a-repository",
        ),
        (
            json!({ "kind": "offline-export", "address": folder(&tmp.path().join("gone")) }),
            "bad-address",
        ),
        (
            json!({ "kind": "company-copy", "address": "http://plugins.example" }),
            "bad-address",
        ),
        (
            json!({ "kind": "company-copy", "address": format!("https://127.0.0.1:{port}/repo") }),
            "source-unreachable",
        ),
        (
            json!({ "kind": "offline-export", "address": folder(&globex_repo), "root": "{}" }),
            "not-a-repository",
        ),
    ] {
        let refused = c.call("plugin.sourceProbe", params.clone()).await;
        assert_eq!(reason(&refused), why, "{params}: {refused}");
    }
    let catalogue = json!({ "kind": "papote-catalogue", "address": "https://x.example" });
    let refused = c.call("plugin.sourceProbe", catalogue).await;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");

    // Add: the fingerprint must still be the one confirmed, the badge confirmed.
    let add = |extra: Value| {
        let mut params = json!({ "kind": "offline-export", "name": "Globex",
            "address": folder(&globex_repo), "rootFingerprint": globex_print });
        for (k, v) in extra.as_object().unwrap() {
            params[k] = v.clone();
        }
        params
    };
    let changed = c
        .call(
            "plugin.sourceAdd",
            add(json!({ "rootFingerprint": "0000 1111" })),
        )
        .await;
    assert_eq!(reason(&changed), "root-changed", "{changed}");
    assert_eq!(
        changed["error"]["data"]["fingerprint"],
        globex_print.as_str()
    );
    let unconfirmed = c
        .call("plugin.sourceAdd", add(json!({ "badge": "Globex" })))
        .await;
    assert_eq!(reason(&unconfirmed), "badge-needs-confirmation");
    let reserved = c
        .call("plugin.sourceAdd", add(json!({ "name": "Built in" })))
        .await;
    assert_eq!(reason(&reserved), "name-reserved");
    assert!(!data.join("plugin-sources").exists(), "nothing kept");

    let added = c
        .call(
            "plugin.sourceAdd",
            add(json!({ "badge": "Globex", "confirmBadge": true, "channel": "beta" })),
        )
        .await;
    let view = &added["result"];
    assert_eq!(view["id"], "globex", "{added}");
    assert_eq!(view["badge"], "Globex");
    assert_eq!(view["channel"], "beta");
    assert_eq!(view["rootFingerprint"], globex_print.as_str());
    c.notification("plugin.sourcesChanged").await;
    assert_eq!(
        std::fs::read(data.join("plugin-sources/globex/root.json")).unwrap(),
        globex_root
    );
    let duplicate = c
        .call("plugin.sourceAdd", add(json!({ "name": "Again" })))
        .await;
    assert_eq!(reason(&duplicate), "duplicate");
    assert_eq!(duplicate["error"]["data"]["id"], "globex");

    // A copy of the catalogue: its root grants "Papote", which needs the confirmation too.
    let copy = json!({ "kind": "offline-export", "name": "Office copy",
        "address": folder(&papote_repo),
        "rootFingerprint": root_fingerprint(&papote_root).unwrap() });
    let refused = c.call("plugin.sourceAdd", copy.clone()).await;
    assert_eq!(reason(&refused), "badge-needs-confirmation");
    assert_eq!(refused["error"]["data"]["badge"], "Papote");
    let mut confirmed = copy;
    confirmed["confirmBadge"] = json!(true);
    let added = c.call("plugin.sourceAdd", confirmed).await;
    assert_eq!(added["result"]["badge"], "Papote", "{added}");

    // A local folder: no root, never a badge, first in the order.
    let local = json!({ "kind": "local-folder", "name": "My plugins", "address": folder(&mine),
                        "badge": "Mine", "confirmBadge": true });
    let refused = c.call("plugin.sourceAdd", local.clone()).await;
    assert_eq!(reason(&refused), "badge-not-allowed", "{refused}");
    let mut plain = local;
    plain.as_object_mut().unwrap().remove("badge");
    let added = c.call("plugin.sourceAdd", plain).await;
    assert_eq!(added["result"]["id"], "my-plugins", "{added}");
    assert_eq!(added["result"]["badge"], Value::Null);
    let rebadge = json!({ "id": "my-plugins", "badge": "Mine", "confirmBadge": true });
    let refused = c.call("plugin.sourceUpdate", rebadge).await;
    assert_eq!(reason(&refused), "badge-not-allowed", "{refused}");
    let listed = c.call("plugin.sources", json!({})).await;
    let order: Vec<&str> = listed["result"]["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(order, ["my-plugins", "papote", "globex", "office-copy"]);

    // The first check of the new source runs by itself.
    for _ in 0..200 {
        let listed = c.call("plugin.sources", json!({})).await;
        let globex = listed["result"]["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == "globex")
            .unwrap()
            .clone();
        if globex["state"] == "ok" {
            assert_eq!(
                globex["pluginCount"], 1,
                "beta is offered stable too: {globex}"
            );
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the new source was never checked");
}
