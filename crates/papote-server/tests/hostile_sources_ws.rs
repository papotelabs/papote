//! Hostile input to the plugin sources (`plugin.sources`, `.sourceUpdate`, `.sourceMove`,
//! `.sourceRemove`, `.sourceCheck`, `.sourceReload`, `.sourceProbe`, `.sourceAdd`,
//! `.updateSettings`, `.sourcePlan`, `.remoteLogo`) over the WebSocket: params of the wrong
//! shape, ids that are paths, device names or huge, addresses that are not https or not
//! folders, roots that are not roots, and remotes that answer garbage or never. Each is refused
//! with its reason, `sources.json` is unchanged, nothing is written outside the data folder,
//! and the connection keeps serving meanwhile.

use crate::common;
use crate::source_check_ws::repository;

use common::{Client, start_stores_bare};
use futures_util::StreamExt;
use papote_artifacts::client::root_fingerprint;
use papote_core::plugin::sources_view::CatalogueConfig;
use papote_plugin_host::installed::Incoming;
use papote_plugin_host::{Catalog, InstalledStore, SourcesStore};
use papote_server::installed_methods::InstalledPlugins;
use papote_server::sources_methods::PluginSources;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

/// A data folder with `sources` saved, and a server over it with every flag `on` or off.
pub(crate) async fn server(data: &Path, sources: Value, on: bool) -> common::Server {
    std::fs::create_dir_all(data.join("plugins")).unwrap();
    let file = json!({ "version": 1, "sources": sources });
    std::fs::write(data.join("plugins/sources.json"), file.to_string()).unwrap();
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.installed = Some(InstalledPlugins {
        store: Arc::new(InstalledStore::new(data)),
        local: Default::default(),
        incoming: Arc::new(Incoming::new(data)),
    });
    stores.experimental = match on {
        true => common::experimental_on(),
        // Every flag off, `updates` too: it alone reads the sources for plugin updates.
        false => common::experimental_off(),
    };
    stores.sources = Some(PluginSources::new(
        Arc::new(SourcesStore::new(data)),
        CatalogueConfig::default(),
    ));
    start_stores_bare(stores, Catalog::default()).await
}

pub(crate) async fn client(port: u16) -> Client {
    let mut c = Client::connect(port).await;
    c.hello().await;
    c
}

fn local(id: &str, folder: &Path) -> Value {
    json!({ "id": id, "kind": "local-folder", "name": id, "address": folder.to_string_lossy() })
}

fn reason(reply: &Value) -> &str {
    assert_eq!(reply["error"]["code"], -32002, "{reply}");
    reply["error"]["data"]["reason"]
        .as_str()
        .unwrap_or_default()
}

fn saved(data: &Path) -> String {
    std::fs::read_to_string(data.join("plugins/sources.json")).unwrap()
}

/// Ids a hostile client may name: paths, device names, the reserved, huge, odd characters.
fn hostile_ids() -> Vec<String> {
    let mut ids: Vec<String> = [
        "..",
        "../plugins",
        r"..\..\windows",
        "/etc/passwd",
        r"C:\Windows",
        "CON",
        "nul",
        "com1",
        "",
        " ",
        "dev/../dev",
        "DEV",
        "dev\0",
        "-dev-",
        "dév",
        "builtin",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    ids.push("a".repeat(100_000));
    ids
}

#[tokio::test]
async fn source_params_of_the_wrong_shape_are_invalid_params() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let server = server(&data, json!([local("dev", tmp.path())]), true).await;
    let mut c = client(server.port).await;
    let before = saved(&data);
    let cases = [
        ("plugin.sources", json!({ "all": true })),
        ("plugin.sourceUpdate", json!({})),
        ("plugin.sourceUpdate", json!({ "id": 1 })),
        (
            "plugin.sourceUpdate",
            json!({ "id": "dev", "enabled": "yes" }),
        ),
        (
            "plugin.sourceUpdate",
            json!({ "id": "dev", "channel": "nightly" }),
        ),
        (
            "plugin.sourceUpdate",
            json!({ "id": "dev", "address": "/elsewhere" }),
        ),
        (
            "plugin.sourceUpdate",
            json!({ "id": "dev", "confirmBadge": 1 }),
        ),
        ("plugin.sourceMove", json!({ "before": "dev" })),
        ("plugin.sourceMove", json!({ "id": "dev", "before": 3 })),
        ("plugin.sourceRemove", json!({ "id": ["dev"] })),
        ("plugin.sourceRemove", json!({ "id": "dev", "force": true })),
        ("plugin.sourceCheck", json!({ "id": 7 })),
        ("plugin.sourceReload", json!({})),
        ("plugin.updateSettings", json!({ "policy": "always" })),
        ("plugin.updateSettings", json!({ "checkDaily": "no" })),
        ("plugin.updateSettings", json!({ "checkHourly": true })),
        (
            "plugin.sourceProbe",
            json!({ "address": "https://a.example" }),
        ),
        (
            "plugin.sourceProbe",
            json!({ "kind": "ftp", "address": "x" }),
        ),
        ("plugin.sourceProbe", json!({ "kind": "company-copy" })),
        (
            "plugin.sourceAdd",
            json!({ "kind": "local-folder", "address": "/x" }),
        ),
        (
            "plugin.sourceAdd",
            json!({ "kind": "local-folder", "name": "x", "address": "/x", "trust": true }),
        ),
        ("plugin.sourcePlan", json!({ "source": "dev" })),
        ("plugin.sourcePlan", json!({ "source": "dev", "plugin": 1 })),
        ("plugin.remoteList", json!({ "source": "dev" })),
        (
            "plugin.remoteLogo",
            json!({ "source": "dev", "plugin": "x" }),
        ),
    ];
    for (method, params) in cases {
        let reply = c.call(method, params.clone()).await;
        assert_eq!(reply["error"]["code"], -32602, "{method} {params}: {reply}");
    }
    // The Papote catalogue is built in: never probed or added.
    for method in ["plugin.sourceProbe", "plugin.sourceAdd"] {
        let params = json!({ "kind": "papote-catalogue", "name": "Papote",
            "address": "https://plugins.papote.example" });
        let reply = c.call(method, params).await;
        assert_eq!(reply["error"]["code"], -32602, "{method}: {reply}");
    }
    assert_eq!(saved(&data), before);
    let rows = c.call("plugin.sources", json!({})).await;
    assert!(rows["result"]["sources"].is_array(), "{rows}");
}

#[tokio::test]
async fn ids_that_are_paths_or_device_names_are_unknown_and_touch_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let dev = tmp.path().join("dev-plugins");
    std::fs::create_dir_all(&dev).unwrap();
    let server = server(&data, json!([local("dev", &dev)]), true).await;
    let mut c = client(server.port).await;
    let before = saved(&data);
    let keep = tmp.path().join("keep.txt");
    std::fs::write(&keep, "mine").unwrap();

    for id in hostile_ids() {
        let shown = id.chars().take(20).collect::<String>();
        let calls = [
            ("plugin.sourceUpdate", json!({ "id": id, "enabled": false })),
            (
                "plugin.sourceUpdate",
                json!({ "id": id, "name": "Renamed" }),
            ),
            ("plugin.sourceRemove", json!({ "id": id })),
            ("plugin.sourceMove", json!({ "id": id })),
            ("plugin.sourceMove", json!({ "id": "dev", "before": id })),
            ("plugin.sourceCheck", json!({ "id": id })),
            ("plugin.sourceReload", json!({ "id": id })),
            (
                "plugin.sourcePlan",
                json!({ "source": id, "plugin": "notes" }),
            ),
        ];
        for (method, params) in calls {
            let reply = c.call(method, params).await;
            let code = reply["error"]["code"].as_i64();
            assert!(
                matches!(code, Some(-32002 | -32602)),
                "{method} {shown:?}: {reply}"
            );
            // Unknown: the id is never taken for another, nor as a path.
            if code == Some(-32002) {
                let why = reply["error"]["data"]["reason"]
                    .as_str()
                    .unwrap_or_default();
                assert!(
                    ["unknown-source", "built-in"].contains(&why),
                    "{method} {shown:?}: {reply}"
                );
            }
        }
        // A logo of an unknown source: unknown, never a file read.
        let logo = json!({ "source": id, "plugin": "../../keep", "version": "../.." });
        let reply = c.call("plugin.remoteLogo", logo).await;
        assert_eq!(reply["error"]["code"], -32002, "{shown:?}: {reply}");
    }
    assert_eq!(saved(&data), before, "sources.json changed");
    assert_eq!(std::fs::read_to_string(&keep).unwrap(), "mine");
    assert!(
        !data
            .join("plugin-sources")
            .join("..")
            .join("keep.txt")
            .exists()
    );
    let rows = c.call("plugin.sources", json!({})).await;
    let ids: Vec<&str> = rows["result"]["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["dev", "papote"], "{rows}");
}

#[tokio::test]
async fn addresses_and_roots_that_are_not_a_repository_are_refused_and_nothing_is_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    std::fs::create_dir_all(tmp.path().join("acme")).unwrap();
    let (repo, root) = repository(&tmp.path().join("acme")).await;
    let fingerprint = root_fingerprint(&root).unwrap();
    let server = server(&data, json!([]), true).await;
    let mut c = client(server.port).await;
    let before = saved(&data);
    let a_file = tmp.path().join("a-file");
    std::fs::write(&a_file, "not a folder").unwrap();
    let long = format!("https://{}.example/", "a".repeat(70_000));
    let probe = |kind: &str, address: &str| json!({ "kind": kind, "address": address });

    // Not https, not a URL, a folder that is a file, a device or not absolute.
    let bad = [
        probe("company-copy", "http://plugins.example"),
        probe("company-copy", "file:///C:/Windows"),
        probe("company-copy", "javascript:alert(1)"),
        probe("company-copy", "https://"),
        probe("company-copy", "https:// spaced.example"),
        probe("company-copy", "plugins.example"),
        probe("company-copy", ""),
        probe("offline-export", "relative/folder"),
        probe("offline-export", "CON"),
        probe("offline-export", &a_file.display().to_string()),
        probe(
            "offline-export",
            &tmp.path().join("gone").display().to_string(),
        ),
    ];
    for params in bad {
        let reply = c.call("plugin.sourceProbe", params.clone()).await;
        assert_eq!(reason(&reply), "bad-address", "{params}: {reply}");
        let mut add = params;
        add["name"] = json!("Hostile");
        add["rootFingerprint"] = json!(fingerprint);
        let reply = c.call("plugin.sourceAdd", add.clone()).await;
        assert_eq!(reason(&reply), "bad-address", "{add}: {reply}");
    }
    let reply = c
        .call("plugin.sourceProbe", probe("company-copy", &long))
        .await;
    assert!(reply["error"].is_object(), "a 70 kB address");
    if cfg!(windows) {
        let reply = c
            .call("plugin.sourceProbe", probe("offline-export", r"\\.\NUL"))
            .await;
        assert_eq!(reason(&reply), "bad-address", "{reply}");
    }

    // A folder that holds no repository; a local folder has no root to probe.
    let empty = tmp.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let folder = empty.display().to_string();
    let reply = c
        .call("plugin.sourceProbe", probe("offline-export", &folder))
        .await;
    assert_eq!(reason(&reply), "not-a-repository", "{reply}");
    let reply = c
        .call("plugin.sourceProbe", probe("local-folder", &folder))
        .await;
    assert_eq!(reason(&reply), "not-a-repository", "{reply}");

    // A root given as text that is not a root: garbage, empty, huge, another JSON.
    let repo_at = repo.display().to_string();
    for given in [
        "garbage".to_owned(),
        String::new(),
        "{".repeat(200_000),
        json!({ "signed": { "_type": "targets" }, "signatures": [] }).to_string(),
    ] {
        let mut p = probe("offline-export", &repo_at);
        p["root"] = json!(given);
        let reply = c.call("plugin.sourceProbe", p).await;
        assert_eq!(reason(&reply), "not-a-repository", "{reply}");
    }

    // A root whose fingerprint is not the one confirmed: refused with the one found.
    let add = json!({ "kind": "offline-export", "name": "Acme", "address": repo_at,
        "rootFingerprint": "0000 1111 2222" });
    let reply = c.call("plugin.sourceAdd", add.clone()).await;
    assert_eq!(reason(&reply), "root-changed", "{reply}");
    assert!(
        root_fingerprint(&root).unwrap().contains(
            reply["error"]["data"]["fingerprint"]
                .as_str()
                .unwrap()
                .split_whitespace()
                .next()
                .unwrap()
        ),
        "{reply}"
    );
    let mut missing = add;
    missing.as_object_mut().unwrap().remove("rootFingerprint");
    let reply = c.call("plugin.sourceAdd", missing).await;
    assert_eq!(reply["error"]["code"], -32602, "{reply}");
    assert_eq!(saved(&data), before, "sources.json changed");
    assert!(!data.join("plugin-sources").exists());
}

/// A remote on 127.0.0.1 that answers every connection with `answer` (nothing if empty) and
/// then holds it open; its https address.
async fn remote(answer: &'static [u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("https://{}/repo/", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((mut socket, _)) = listener.accept().await {
            if !answer.is_empty() {
                let _ = socket.write_all(answer).await;
            }
            held.push(socket);
        }
    });
    address
}

/// The response to request `id` within `wait`; other messages are dropped.
async fn reply_within(c: &mut Client, id: u64, wait: Duration) -> Value {
    let deadline = Instant::now() + wait;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let msg = tokio::time::timeout(left, c.ws.next())
            .await
            .expect("no answer in time")
            .unwrap()
            .unwrap();
        if let Message::Text(text) = msg {
            let v: Value = serde_json::from_str(text.as_str()).unwrap();
            if v["id"] == id {
                return v;
            }
        }
    }
}

#[tokio::test]
async fn a_remote_that_answers_garbage_or_never_is_unreachable_and_blocks_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let server = server(&data, json!([]), true).await;
    let mut c = client(server.port).await;
    let before = saved(&data);

    // Garbage instead of TLS: unreachable, mostly at once, sometimes only at the transport's
    // limit of 15 s (one run in five on Windows), so the wait is longer than that limit.
    let garbage = remote(b"HTTP/1.1 200 OK\r\n\r\n\x00\xff garbage \xfe").await;
    let probe = json!({ "kind": "company-copy", "address": garbage });
    let waiting = c.send("plugin.sourceProbe", probe).await;
    let reply = reply_within(&mut c, waiting, Duration::from_secs(60)).await;
    assert_eq!(reason(&reply), "source-unreachable", "{reply}");

    // Never a word: the probe waits for the transport's limit, and meanwhile the connection
    // answers everything else.
    let silent = remote(b"").await;
    let started = Instant::now();
    let probe = json!({ "kind": "company-copy", "address": silent });
    let waiting = c.send("plugin.sourceProbe", probe).await;
    let add = json!({ "kind": "company-copy", "name": "Silent", "address": silent,
        "rootFingerprint": "0000" });
    let adding = c.send("plugin.sourceAdd", add).await;
    for _ in 0..3 {
        let rows = c.call("plugin.sources", json!({})).await;
        assert!(rows["result"]["sources"].is_array(), "{rows}");
    }
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "blocked by the probe"
    );
    let reply = reply_within(&mut c, waiting, Duration::from_secs(60)).await;
    assert_eq!(reason(&reply), "source-unreachable", "{reply}");
    let reply = reply_within(&mut c, adding, Duration::from_secs(60)).await;
    assert_eq!(reason(&reply), "source-unreachable", "{reply}");
    assert_eq!(saved(&data), before, "sources.json changed");
}

#[tokio::test]
async fn while_the_marketplace_is_off_no_hostile_call_reaches_a_remote_source() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let dev = tmp.path().join("dev-plugins");
    std::fs::create_dir_all(&dev).unwrap();
    let far = json!({ "id": "far", "kind": "company-copy", "name": "Far",
        "address": "https://plugins.far.example", "rootFingerprint": "4f9a" });
    let server = server(&data, json!([local("dev", &dev), far]), false).await;
    let mut c = client(server.port).await;
    let before = saved(&data);
    let off = |reply: &Value| {
        assert_eq!(reply["error"]["code"], -32008, "{reply}");
    };

    off(&c
        .call(
            "plugin.sourceUpdate",
            json!({ "id": "far", "enabled": true }),
        )
        .await);
    off(&c.call("plugin.sourceRemove", json!({ "id": "far" })).await);
    off(&c.call("plugin.sourceCheck", json!({})).await);
    off(&c.call("plugin.sourceCheck", json!({ "id": "far" })).await);
    // Smuggled in the second id of a move, or in a field of the wrong type.
    off(&c
        .call("plugin.sourceMove", json!({ "id": "dev", "before": "far" }))
        .await);
    off(&c.call("plugin.sourceUpdate", json!({ "id": 42 })).await);
    off(&c
        .call(
            "plugin.updateSettings",
            json!({ "policy": "all-compatible" }),
        )
        .await);
    let plan = json!({ "source": "far", "plugin": "notes" });
    off(&c.call("plugin.sourcePlan", plan).await);
    let logo = json!({ "source": "far", "plugin": "notes", "version": "1.0.0" });
    off(&c.call("plugin.remoteLogo", logo).await);
    for kind in ["company-copy", "public", "\u{0}", "local-folder\u{0}"] {
        let probe = json!({ "kind": kind, "address": "https://a.example" });
        off(&c.call("plugin.sourceProbe", probe).await);
    }
    assert_eq!(saved(&data), before);

    // The folder still works: listed, reloaded, moved.
    let rows = c.call("plugin.sources", json!({})).await;
    let ids: Vec<&str> = rows["result"]["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["dev"], "{rows}");
    let reloaded = c.call("plugin.sourceReload", json!({ "id": "dev" })).await;
    assert_eq!(reloaded["result"]["plugins"], json!([]), "{reloaded}");
    let list = c.call("plugin.remoteList", json!({})).await;
    assert_eq!(list["result"]["plugins"], json!([]), "{list}");
    let updates = c.call("plugin.updates", json!({})).await;
    assert_eq!(updates["result"]["settled"], true, "{updates}");
}
