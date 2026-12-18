//! The file selector's methods over the socket: `fs.list` and `fs.stat` in the shell's scope
//! (the whole machine) and in a plugin's (its granted folders): escapes by `..`, a path
//! outside, a junction or link inside, all refused, and the same answer whether the path
//! exists or not. The plugin is a manifest without a backend granted `${workspace}`; its
//! roots are resolved with a sandbox whose runner is never started.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::{Catalog, Sandbox};
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

/// Makes `link` a junction (Windows) or a symbolic link to `target`.
async fn link_to(link: &Path, target: &Path) {
    #[cfg(windows)]
    {
        let spec = papote_process::Spec::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link)
            .arg(target);
        let status = papote_process::spawn(&spec).unwrap().wait().await.unwrap();
        assert!(status.success(), "mklink /J failed");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

async fn server(tmp: &Path) -> u16 {
    let dir = tmp.join("plugins/picker");
    std::fs::create_dir_all(&dir).unwrap();
    let m = json!({ "id": "picker", "name": "Picker", "version": "1.0.0", "api": 1,
        "permissions": { "files": { "read": ["${workspace}"] } } });
    std::fs::write(dir.join("plugin.json"), m.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[tmp.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sandbox = Sandbox {
        runner: tmp.join("no-runner"),
        app_data: tmp.join("app"),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    start_on_in(store, catalog, Some(sandbox)).await.port
}

fn scoped(path: Option<&Path>) -> Value {
    let mut p = json!({ "workspace": "default", "plugin": "picker" });
    if let Some(path) = path {
        p["path"] = json!(path);
    }
    p
}

fn reason(reply: &Value) -> &Value {
    assert_eq!(reply["error"]["code"], -32007, "{reply}");
    &reply["error"]["data"]["reason"]
}

#[tokio::test]
async fn the_shell_browses_the_whole_machine() {
    let tmp = tempfile::tempdir().unwrap();
    let port = server(tmp.path()).await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    let top = c.call("fs.list", json!({})).await;
    assert_eq!(top["result"]["path"], "", "{top}");
    assert_eq!(top["result"]["parent"], Value::Null);
    assert!(!top["result"]["entries"].as_array().unwrap().is_empty());

    let work = tmp.path().join("work");
    std::fs::create_dir_all(work.join("sub")).unwrap();
    std::fs::write(work.join("a.txt"), "abc").unwrap();
    let listed = c.call("fs.list", json!({ "path": work })).await;
    let r = &listed["result"];
    assert_eq!(r["path"], json!(work), "{listed}");
    assert_eq!(r["parent"], json!(tmp.path()));
    assert_eq!(r["access"], "write");
    assert_eq!(r["more"], 0);
    assert_eq!(r["entries"][0]["name"], "sub");
    assert_eq!(r["entries"][0]["kind"], "folder");
    assert_eq!(r["entries"][1]["size"], 3);

    let stat = c
        .call("fs.stat", json!({ "path": work.join("a.txt") }))
        .await;
    assert_eq!(stat["result"]["kind"], "file", "{stat}");
    let gone = c
        .call("fs.stat", json!({ "path": work.join("gone") }))
        .await;
    assert_eq!(reason(&gone), "not-found");
    let file = c
        .call("fs.list", json!({ "path": work.join("a.txt") }))
        .await;
    assert_eq!(reason(&file), "not-a-folder");

    for bad in [
        json!({ "path": "relative/path" }),
        json!({ "path": format!("{}/../x", work.display()) }),
        json!({ "path": format!("{}\u{0}", work.display()) }),
        json!({ "path": "x".repeat(5000) }),
        json!({ "path": r"\\host\share" }),
        json!({ "path": "//host/share" }),
        json!({ "path": r"\\?\UNC\host\share\x" }),
        json!({ "plugin": "picker" }),
        json!({ "workspace": "default" }),
        json!({ "path": work, "colour": "red" }),
    ] {
        let r = c.call("fs.list", bad.clone()).await;
        assert_eq!(r["error"]["code"], -32602, "{bad}: {r}");
    }
    for path in [r"\\host\share", "//host/share", r"\\?\UNC\host\share\x"] {
        let r = c.call("fs.stat", json!({ "path": path })).await;
        assert_eq!(r["error"]["code"], -32602, "{path}: {r}");
        assert!(
            r["error"]["message"].as_str().unwrap_or("").contains("UNC"),
            "{r}"
        );
        let set = json!({ "workspace": "default", "settings": { "folder": path } });
        let r = c.call("settings.set", set).await;
        assert_eq!(r["error"]["code"], -32602, "settings.set {path}: {r}");
        let create = json!({ "name": "Remote", "folder": path });
        let r = c.call("workspace.create", create).await;
        assert_eq!(r["error"]["code"], -32602, "workspace.create {path}: {r}");
    }
}

#[tokio::test]
async fn a_plugin_browses_only_its_granted_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let port = server(tmp.path()).await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    // No workspace folder: the grant's `${workspace}` resolves to nothing.
    let none = c.call("fs.list", scoped(None)).await;
    assert_eq!(reason(&none), "no-roots");
    let unknown = json!({ "workspace": "default", "plugin": "nope" });
    let unknown = c.call("fs.list", unknown).await;
    assert_eq!(unknown["error"]["code"], -32001, "{unknown}");
    assert_eq!(unknown["error"]["data"]["reason"], "unknown-plugin");

    let work = tmp.path().join("work");
    let outside = tmp.path().join("outside");
    std::fs::create_dir_all(work.join("src")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "x").unwrap();
    link_to(&work.join("door"), &outside).await;
    let folder = json!({ "workspace": "default", "settings": { "folder": work } });
    assert!(c.call("settings.set", folder).await.get("error").is_none());

    // The top is the only granted folder, opened at once.
    let top = c.call("fs.list", scoped(None)).await;
    let r = &top["result"];
    assert_eq!(r["path"], json!(work), "{top}");
    assert_eq!(r["parent"], Value::Null);
    assert_eq!(r["access"], "read");
    let door = r["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "door")
        .unwrap();
    assert_eq!(
        (&door["kind"], &door["link"]),
        (&json!("other"), &json!(true))
    );

    let src = c.call("fs.list", scoped(Some(&work.join("src")))).await;
    assert_eq!(src["result"]["parent"], json!(work), "{src}");
    let stat = c.call("fs.stat", scoped(Some(&work.join("src")))).await;
    assert_eq!(stat["result"]["kind"], "folder", "{stat}");

    // Outside, through the link, existing or not: one and the same answer.
    let mut refusals = Vec::new();
    for path in [
        outside.clone(),
        outside.join("secret.txt"),
        tmp.path().join("nothing-here"),
        work.join("door"),
        work.join("door").join("secret.txt"),
        work.join("door").join("nothing-here"),
    ] {
        for method in ["fs.list", "fs.stat"] {
            let r = c.call(method, scoped(Some(&path))).await;
            assert_eq!(reason(&r), "outside-grant", "{method} {}", path.display());
            refusals.push(r["error"].clone());
        }
    }
    assert!(refusals.windows(2).all(|w| w[0] == w[1]), "{refusals:?}");

    // `..` is refused before anything is read, existing or not.
    for tail in ["../outside", "../nothing-here", "src/../../outside"] {
        let path = format!("{}/{tail}", work.display());
        let mut p = scoped(None);
        p["path"] = json!(path);
        let r = c.call("fs.list", p).await;
        assert_eq!(r["error"]["code"], -32602, "{tail}: {r}");
    }
}
