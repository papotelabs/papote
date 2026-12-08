//! A network path (`\\host\share`) as the folder address of a source: refused before the disk
//! is touched, since Windows would send NTLM credentials to `host`, and nothing is saved.

use crate::hostile_sources_ws::{client, server};

use crate::common;
use papote_core::plugin::sources_view::CatalogueConfig;
use papote_plugin_host::{Catalog, SourcesStore};
use papote_server::sources_methods::PluginSources;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn reason(reply: &Value) -> &str {
    assert_eq!(reply["error"]["code"], -32002, "{reply}");
    reply["error"]["data"]["reason"]
        .as_str()
        .unwrap_or_default()
}

fn saved(data: &Path) -> String {
    std::fs::read_to_string(data.join("plugins/sources.json")).unwrap()
}

#[tokio::test]
async fn a_network_path_as_a_folder_address_is_refused_before_the_disk_is_touched() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let server = server(&data, json!([]), true).await;
    let mut c = client(server.port).await;
    let before = saved(&data);
    for address in [
        r"\\host\share\repo",
        r"\\?\UNC\host\share\repo",
        r"\\.\NUL",
        "//host/share/repo",
    ] {
        for kind in ["local-folder", "offline-export"] {
            let mut calls = vec![(
                "plugin.sourceAdd",
                json!({ "kind": kind, "name": "Net", "address": address }),
            )];
            if kind == "offline-export" {
                calls.push((
                    "plugin.sourceProbe",
                    json!({ "kind": kind, "address": address }),
                ));
            }
            for (method, params) in calls {
                let reply = c.call(method, params.clone()).await;
                assert_eq!(reason(&reply), "bad-address", "{method} {params}: {reply}");
                let message = reply["error"]["data"]["message"].as_str().unwrap_or("");
                assert!(message.contains("network (UNC)"), "{params}: {reply}");
            }
        }
    }
    assert_eq!(saved(&data), before, "sources.json changed");
}

#[tokio::test]
async fn a_plugin_folder_written_as_a_network_path_is_never_read() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    std::fs::create_dir_all(data.join("plugins")).unwrap();
    // The core sets aside a `sources.json` holding one, so the folder comes from the command
    // line here; a saved one goes through the same readers. `.invalid` never resolves, so a
    // read that slips through fails fast rather than hang.
    let mut sources = PluginSources::new(
        Arc::new(SourcesStore::new(&data)),
        CatalogueConfig::default(),
    );
    sources.command_line = vec![PathBuf::from(r"\\papote.invalid\share\plugins")];
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.experimental = common::experimental_on();
    stores.sources = Some(sources);
    let server = common::start_stores_bare(stores, Catalog::default()).await;
    let mut c = client(server.port).await;

    let rows = c.call("plugin.sources", json!({})).await;
    let row = rows["result"]["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "command-line")
        .unwrap_or_else(|| panic!("no row: {rows}"))
        .clone();
    assert_eq!(row["state"], "unreachable", "{row}");
    let message = row["message"].as_str().unwrap_or_default();
    assert!(message.contains("network (UNC)"), "{row}");

    let reply = c
        .call("plugin.sourceReload", json!({ "id": "command-line" }))
        .await;
    assert_eq!(reason(&reply), "bad-address", "{reply}");
}
