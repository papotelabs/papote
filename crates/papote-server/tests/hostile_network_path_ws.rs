//! A network path (`\\host\share`) as the folder address of a source: refused before the disk
//! is touched, since Windows would send NTLM credentials to `host`, and nothing is saved.

use crate::hostile_sources_ws::{client, server};

use serde_json::{Value, json};
use std::path::Path;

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
