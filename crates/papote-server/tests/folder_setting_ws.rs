//! An absolute folder setting over the socket: `plugin.settings.set` refused `needs-grant`
//! with the item and its size until sent again with `grant: true`, which grants the item and
//! saves the resolved folder; bad, missing and too-wide folders as `-32602`; the value kept out
//! of the workspace's settings file; **Reset to default** clearing it.
//! The plugin is a manifest without a backend: nothing starts.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};
use std::path::PathBuf;

fn catalog(dir: &std::path::Path) -> Catalog {
    let plugin = dir.join("plugins/repos");
    std::fs::create_dir_all(&plugin).unwrap();
    let m = json!({ "id": "repos", "name": "Repos", "version": "1.0.0", "api": 1,
        "settings": { "reposDir": { "type": "string", "format": "path", "pathMode": "folder",
            "pathScope": "absolute", "pathAccess": "write", "title": "Repositories folder" } } });
    std::fs::write(plugin.join("plugin.json"), m.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

fn repos(extra: Value) -> Value {
    let mut p = json!({ "workspace": "default", "plugin": "repos" });
    p.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    p
}

/// The plugin's Granted list.
async fn granted(c: &mut Client) -> Vec<String> {
    let got = c.call("plugin.permissions", repos(json!({}))).await;
    let list = got["result"]["granted"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    list.iter()
        .map(|g| {
            g.get("item")
                .and_then(Value::as_str)
                .or_else(|| g.as_str())
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}

#[tokio::test]
async fn a_folder_is_saved_only_once_its_grant_is_given() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, _) = start_with(catalog(tmp.path())).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let work = tmp.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    let folder = json!({ "workspace": "default", "settings": { "folder": work } });
    assert!(c.call("settings.set", folder).await.get("error").is_none());
    let dir = tmp.path().join("Repos");
    std::fs::create_dir_all(&dir).unwrap();
    let chosen = dir.to_str().unwrap();

    // Refused until granted: the item to show on the card, and its size.
    let ask = repos(json!({ "key": "reposDir", "value": chosen }));
    let refused = c.call("plugin.settings.set", ask.clone()).await;
    assert_eq!(refused["error"]["code"], -32002, "{refused}");
    let data = &refused["error"]["data"];
    assert_eq!(data["reason"], "needs-grant", "{refused}");
    let item = data["item"].as_str().unwrap().to_owned();
    assert!(item.starts_with("files.write:"), "{item}");
    assert!(item.to_lowercase().ends_with("/repos"), "{item}");
    assert_eq!(data["size"], "large", "{refused}");
    assert!(!granted(&mut c).await.contains(&item));
    let page = c.call("plugin.settings", repos(json!({}))).await;
    assert!(
        page["result"]["settings"]["values"]
            .get("reposDir")
            .is_none(),
        "{page}"
    );

    // Accepted: granted, then saved as the folder resolved.
    let mut accepted = ask.clone();
    accepted["grant"] = json!(true);
    let saved = c.call("plugin.settings.set", accepted).await;
    let value = saved["result"]["settings"]["values"]["reposDir"]
        .as_str()
        .unwrap_or_else(|| panic!("{saved}"))
        .to_owned();
    assert_eq!(
        PathBuf::from(&value).canonicalize().unwrap(),
        dir.canonicalize().unwrap()
    );
    assert!(granted(&mut c).await.contains(&item), "{item}");
    // Kept on this computer, not in the workspace's settings file.
    assert!(!work.join(".papote/settings/repos.json").exists());

    // Saved again: no card needed now.
    let again = c.call("plugin.settings.set", ask).await;
    assert!(again.get("error").is_none(), "{again}");

    // Reset to default: the value goes; the grant stays for the person to revoke.
    let reset = c
        .call("plugin.settings.reset", repos(json!({ "key": "reposDir" })))
        .await;
    assert!(
        reset["result"]["settings"]["values"]
            .get("reposDir")
            .is_none(),
        "{reset}"
    );
    assert!(granted(&mut c).await.contains(&item));
}

#[tokio::test]
async fn bad_missing_and_too_wide_folders_are_refused_in_words() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, _) = start_with(catalog(tmp.path())).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let root = if cfg!(windows) { r"C:\" } else { "/" };
    let gone = tmp.path().join("gone");
    let file = tmp.path().join("a.txt");
    std::fs::write(&file, "x").unwrap();
    for (value, words) in [
        (json!("relative/dir"), "not an absolute path"),
        (json!(gone.to_str().unwrap()), "cannot be read"),
        (json!(file.to_str().unwrap()), "not a folder"),
        (json!(root), "root"),
        (json!(r"\\host\share"), "network"),
        (json!(7), "not a string"),
    ] {
        let p = repos(json!({ "key": "reposDir", "value": value, "grant": true }));
        let r = c.call("plugin.settings.set", p).await;
        assert_eq!(r["error"]["code"], -32602, "{value}: {r}");
        let message = r["error"]["message"].as_str().unwrap();
        assert!(message.contains(words), "{value}: {message}");
    }
}
