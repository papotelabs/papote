//! Hostile input to installing from a file (`plugin.installPlan`, `plugin.install`,
//! `plugin.undoInstall`, `plugin.uninstall`) over the WebSocket: params of the wrong shape, paths
//! that climb out, name a device or nothing, zips that are not zips, slip out of their folder,
//! hold a link or are over the caps, plan ids forged, reused and raced, plugin ids that are
//! paths. Each is refused with its reason, nothing is installed, no candidate folder is left,
//! and the connection keeps serving.

use crate::common;

use common::{Client, start_stores_bare};
use papote_plugin_host::installed::{Incoming, Limits};
use papote_plugin_host::{Catalog, InstalledStore};
use papote_server::installed_methods::InstalledPlugins;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use zip::write::SimpleFileOptions;

/// A server whose installs go to `data`, read under `limits`.
pub(crate) async fn server(data: &Path, limits: Limits) -> common::Server {
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.installed = Some(InstalledPlugins {
        store: Arc::new(InstalledStore::new(data)),
        local: Default::default(),
        incoming: Arc::new(Incoming::with_limits(data, limits)),
    });
    start_stores_bare(stores, Catalog::default()).await
}

pub(crate) async fn client(port: u16) -> Client {
    let mut c = Client::connect(port).await;
    c.hello().await;
    c
}

fn manifest(id: &str) -> String {
    json!({ "id": id, "name": id, "version": "1.0.0", "api": 1 }).to_string()
}

/// A zip at `path` holding `entries` (name, bytes) as written, nothing checked.
fn zip_of(path: &Path, entries: &[(&str, &[u8])]) {
    let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, bytes) in entries {
        w.start_file(*name, SimpleFileOptions::default()).unwrap();
        w.write_all(bytes).unwrap();
    }
    w.finish().unwrap();
}

async fn plan(c: &mut Client, path: &str) -> Value {
    c.call(
        "plugin.installPlan",
        json!({ "path": path, "mode": "copy" }),
    )
    .await
}

/// The refusal's `data`, checked to be a `-32002`.
fn refusal(reply: &Value) -> &Value {
    assert_eq!(reply["error"]["code"], -32002, "{reply}");
    &reply["error"]["data"]
}

/// Whether no candidate is left in `plugin-incoming/` (dropped off the async threads: waits).
async fn nothing_incoming(data: &Path) -> bool {
    for _ in 0..100 {
        let empty = std::fs::read_dir(data.join("plugin-incoming"))
            .map_or(true, |mut d| d.next().is_none());
        if empty {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}

async fn nothing_installed(c: &mut Client) {
    let installed = c.call("plugin.installed", json!({})).await;
    assert_eq!(installed["result"]["plugins"], json!([]), "{installed}");
}

#[tokio::test]
async fn a_network_path_is_refused_before_the_disk_is_touched() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let server = server(&data, Limits::default()).await;
    let mut c = client(server.port).await;
    for path in [
        r"\\host\share\x.zip",
        r"\\?\UNC\host\share\x.zip",
        r"\\.\NUL",
        r"\\.\CON",
        "//host/share/x.zip",
    ] {
        let reply = plan(&mut c, path).await;
        assert_eq!(reply["error"]["code"], -32602, "{path}: {reply}");
        let message = reply["error"]["message"].as_str().unwrap_or("");
        assert!(message.contains("network (UNC)"), "{path}: {reply}");
    }
    nothing_installed(&mut c).await;
    assert!(nothing_incoming(&data).await);
}

#[tokio::test]
async fn install_params_of_the_wrong_shape_are_invalid_params() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(&tmp.path().join("data"), Limits::default()).await;
    let mut c = client(server.port).await;
    let huge = "x".repeat(64 * 1024);
    let cases = [
        ("plugin.installPlan", json!({})),
        ("plugin.installPlan", json!({ "path": 42, "mode": "copy" })),
        (
            "plugin.installPlan",
            json!({ "path": "/x", "mode": "steal" }),
        ),
        ("plugin.installPlan", json!({ "path": "/x" })),
        (
            "plugin.installPlan",
            json!({ "path": "/x", "mode": "copy", "force": true }),
        ),
        ("plugin.installPlan", json!("just a string")),
        ("plugin.install", json!({})),
        ("plugin.install", json!({ "planId": 7 })),
        ("plugin.install", json!({ "planId": "not-a-plan" })),
        ("plugin.install", json!({ "planId": huge })),
        (
            "plugin.install",
            json!({ "plan_id": "i_01J00000000000000000000000" }),
        ),
        ("plugin.undoInstall", json!({})),
        ("plugin.undoInstall", json!({ "plugin": null })),
        (
            "plugin.undoInstall",
            json!({ "plugin": "notes", "to": "0.1.0" }),
        ),
        ("plugin.uninstall", json!({ "plugin": ["notes"] })),
        (
            "plugin.uninstall",
            json!({ "plugin": "notes", "keepData": 1 }),
        ),
    ];
    for (method, params) in cases {
        let reply = c.call(method, params.clone()).await;
        assert_eq!(reply["error"]["code"], -32602, "{method} {params}: {reply}");
    }
    // By position (JSON-RPC allows it): read in the fields' order, so a path that is not there.
    let gone = tmp.path().join("gone").display().to_string();
    let r = c.call("plugin.installPlan", json!([gone, "copy"])).await;
    assert_eq!(refusal(&r)["reason"], "not-found", "{r}");
    // The connection lives on.
    nothing_installed(&mut c).await;
}

#[tokio::test]
async fn paths_that_name_nothing_a_device_or_climb_out_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let server = server(&data, Limits::default()).await;
    let mut c = client(server.port).await;

    let missing = tmp
        .path()
        .join("nowhere")
        .join("..")
        .join("..")
        .join("gone");
    let r = plan(&mut c, &missing.display().to_string()).await;
    assert_eq!(refusal(&r)["reason"], "not-found", "{r}");
    let r = plan(&mut c, "").await;
    assert!(r["error"].is_object(), "{r}");
    let r = plan(&mut c, &"a/".repeat(20_000)).await;
    assert!(r["error"].is_object(), "{r}");

    // A device is neither a folder nor a zip; it is never read as one (reading `CON` would wait
    // on the console for ever).
    let devices: &[&str] = if cfg!(windows) {
        // (`\\.\NUL` forms are refused earlier as network paths: see the test of those.)
        &["NUL", "CON", "COM1", r"C:\x\..\NUL"]
    } else {
        &["/dev/null", "/dev/zero", "/dev/tty"]
    };
    for device in devices {
        let r = tokio::time::timeout(Duration::from_secs(10), plan(&mut c, device))
            .await
            .unwrap_or_else(|_| panic!("{device}: never answered"));
        // A bare device name is relative: refused before anything reads it.
        if r["error"]["code"] == -32602 {
            continue;
        }
        assert_eq!(r["error"]["code"], -32002, "{device}: {r}");
        let why = r["error"]["data"]["reason"].as_str().unwrap();
        assert!(
            ["not-a-package", "not-found", "unreadable", "bad-zip"].contains(&why),
            "{device}: {r}"
        );
    }
    assert!(nothing_incoming(&data).await);
    nothing_installed(&mut c).await;
}

#[tokio::test]
async fn zips_that_slip_out_hold_a_link_or_are_not_zips_are_refused_and_nothing_is_left() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let server = server(&data, Limits::default()).await;
    let mut c = client(server.port).await;
    let m = manifest("notes");
    let at = |name: &str| tmp.path().join(name);

    // Not a zip: a text file, an empty file, a zip cut in half.
    std::fs::write(at("text.zip"), "PK? not really").unwrap();
    std::fs::write(at("empty.zip"), "").unwrap();
    zip_of(&at("whole.zip"), &[("plugin.json", m.as_bytes())]);
    let whole = std::fs::read(at("whole.zip")).unwrap();
    std::fs::write(at("cut.zip"), &whole[..whole.len() / 2]).unwrap();
    for name in ["text.zip", "empty.zip", "cut.zip"] {
        let r = plan(&mut c, &at(name).display().to_string()).await;
        assert_eq!(refusal(&r)["reason"], "bad-zip", "{name}: {r}");
    }

    // Zip-slip, an absolute entry, a drive, a device name.
    let slips: &[(&str, &str, &str)] = &[
        ("slip.zip", "../../evil.txt", "outside"),
        ("deep.zip", "a/../../evil.txt", "outside"),
        // A backslash is no separator in a zip: a name no file may have.
        ("back.zip", r"..\..\evil.txt", "bad-name"),
        ("abs.zip", "/etc/evil.txt", "outside"),
        ("drive.zip", "C:/evil.txt", "outside"),
        ("device.zip", "CON", "bad-name"),
    ];
    for (name, entry, kind) in slips {
        zip_of(
            &at(name),
            &[("plugin.json", m.as_bytes()), (entry, b"pwned".as_slice())],
        );
        let r = plan(&mut c, &at(name).display().to_string()).await;
        let data = refusal(&r);
        assert_eq!(data["reason"], "unsafe-entry", "{name}: {r}");
        assert_eq!(data["kind"], *kind, "{name}: {r}");
    }
    assert!(!tmp.path().join("evil.txt").exists());
    assert!(!data.join("evil.txt").exists());

    // A symbolic link entry, pointing out of the package.
    let mut w = zip::ZipWriter::new(std::fs::File::create(at("link.zip")).unwrap());
    w.start_file("plugin.json", SimpleFileOptions::default())
        .unwrap();
    w.write_all(m.as_bytes()).unwrap();
    w.add_symlink("up", "../../..", SimpleFileOptions::default())
        .unwrap();
    w.finish().unwrap();
    let r = plan(&mut c, &at("link.zip").display().to_string()).await;
    assert_eq!(refusal(&r)["reason"], "unsafe-entry", "{r}");
    assert_eq!(refusal(&r)["kind"], "link", "{r}");

    // A manifest that is not one, and an id that is a path.
    zip_of(&at("bad.zip"), &[("plugin.json", b"{ nope".as_slice())]);
    let r = plan(&mut c, &at("bad.zip").display().to_string()).await;
    assert_eq!(refusal(&r)["reason"], "manifest", "{r}");
    let climbing = manifest("../../evil");
    zip_of(&at("id.zip"), &[("plugin.json", climbing.as_bytes())]);
    let r = plan(&mut c, &at("id.zip").display().to_string()).await;
    assert_eq!(refusal(&r)["reason"], "manifest", "{r}");

    assert!(nothing_incoming(&data).await);
    nothing_installed(&mut c).await;
}

#[tokio::test]
async fn a_package_over_the_caps_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let limits = Limits {
        bytes: 4096,
        entries: 8,
    };
    let server = server(&data, limits).await;
    let mut c = client(server.port).await;
    let m = manifest("notes");

    // Big unpacked, though it compresses to almost nothing (a zip bomb in small).
    let zeros = vec![0u8; 64 * 1024];
    let bomb = tmp.path().join("bomb.zip");
    zip_of(
        &bomb,
        &[("plugin.json", m.as_bytes()), ("zeros.bin", &zeros)],
    );
    assert!(std::fs::metadata(&bomb).unwrap().len() < 4096);
    let r = plan(&mut c, &bomb.display().to_string()).await;
    assert_eq!(
        refusal(&r),
        &json!({ "reason": "too-large", "limit": 4096 })
    );

    // Too many entries.
    let names: Vec<String> = (0..20).map(|i| format!("f{i}.txt")).collect();
    let mut entries: Vec<(&str, &[u8])> = vec![("plugin.json", m.as_bytes())];
    entries.extend(names.iter().map(|n| (n.as_str(), b"x".as_slice())));
    let many = tmp.path().join("many.zip");
    zip_of(&many, &entries);
    let r = plan(&mut c, &many.display().to_string()).await;
    assert_eq!(
        refusal(&r),
        &json!({ "reason": "too-many-entries", "limit": 8 })
    );

    assert!(nothing_incoming(&data).await);
    nothing_installed(&mut c).await;
}

/// A plugin folder `id` under `dir`.
fn folder(dir: &Path, id: &str) -> PathBuf {
    let path = dir.join(id);
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(path.join("plugin.json"), manifest(id)).unwrap();
    path
}

#[tokio::test]
async fn plan_ids_are_used_once_whatever_races_for_them() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let server = server(&data, Limits::default()).await;
    let mut c = client(server.port).await;
    let mut other = client(server.port).await;

    // A forged id of the right shape: expired, as one that never was.
    let forged = c
        .call(
            "plugin.install",
            json!({ "planId": "i_01J00000000000000000000000" }),
        )
        .await;
    assert_eq!(refusal(&forged)["reason"], "plan-expired", "{forged}");

    // One plan, confirmed many times at once from two connections: installed once.
    let path = folder(tmp.path(), "notes").display().to_string();
    let planned = plan(&mut c, &path).await;
    let plan_id = planned["result"]["planId"].clone();
    assert!(plan_id.is_string(), "{planned}");
    let mut sent = Vec::new();
    for _ in 0..4 {
        sent.push(c.send("plugin.install", json!({ "planId": plan_id })).await);
    }
    let theirs = other
        .send("plugin.install", json!({ "planId": plan_id }))
        .await;
    let mut replies = Vec::new();
    for id in sent {
        replies.push(c.reply(id).await);
    }
    replies.push(other.reply(theirs).await);
    let done = replies.iter().filter(|r| r["result"].is_object()).count();
    assert_eq!(done, 1, "{replies:?}");
    for r in replies.iter().filter(|r| r["error"].is_object()) {
        assert_eq!(r["error"]["data"]["reason"], "plan-expired", "{r}");
    }
    let installed = c.call("plugin.installed", json!({})).await;
    let plugins = installed["result"]["plugins"].as_array().unwrap();
    assert_eq!(plugins.len(), 1, "{installed}");

    // Two plans of one plugin confirmed at once: one change at a time, both answered.
    let p1 = plan(&mut c, &path).await["result"]["planId"].clone();
    let p2 = plan(&mut c, &path).await["result"]["planId"].clone();
    let a = c.send("plugin.install", json!({ "planId": p1 })).await;
    let b = other.send("plugin.install", json!({ "planId": p2 })).await;
    let (a, b) = (c.reply(a).await, other.reply(b).await);
    assert!(
        a.get("result").is_some() || a["error"]["code"] == -32002,
        "{a}"
    );
    assert!(
        b.get("result").is_some() || b["error"]["code"] == -32002,
        "{b}"
    );
    assert!(nothing_incoming(&data).await);
}

#[tokio::test]
async fn plugin_ids_that_are_paths_are_never_found() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let server = server(&data, Limits::default()).await;
    let mut c = client(server.port).await;
    let path = folder(tmp.path(), "notes").display().to_string();
    let planned = plan(&mut c, &path).await;
    let done = c
        .call(
            "plugin.install",
            json!({ "planId": planned["result"]["planId"] }),
        )
        .await;
    assert!(done["result"].is_object(), "{done}");
    // A file beside the store that a climbing id would reach.
    std::fs::write(data.join("keep.txt"), "mine").unwrap();

    let long = "a".repeat(10_000);
    for id in [
        "../keep.txt",
        "..",
        ".",
        "notes/../notes",
        r"..\plugins",
        "NOTES",
        "CON",
        "",
        long.as_str(),
    ] {
        let r = c.call("plugin.uninstall", json!({ "plugin": id })).await;
        assert_eq!(refusal(&r)["reason"], "not-installed", "{id}: {r}");
        let r = c.call("plugin.undoInstall", json!({ "plugin": id })).await;
        assert_eq!(r["error"]["code"], -32002, "{id}: {r}");
    }
    assert_eq!(
        std::fs::read_to_string(data.join("keep.txt")).unwrap(),
        "mine"
    );
    let installed = c.call("plugin.installed", json!({})).await;
    assert_eq!(
        installed["result"]["plugins"][0]["id"], "notes",
        "{installed}"
    );

    // The real one: no earlier version to go back to, then removed.
    let r = c
        .call("plugin.undoInstall", json!({ "plugin": "notes" }))
        .await;
    assert_eq!(refusal(&r)["reason"], "no-previous", "{r}");
    let r = c
        .call("plugin.uninstall", json!({ "plugin": "notes" }))
        .await;
    assert!(r["result"].is_object(), "{r}");
    nothing_installed(&mut c).await;
}
