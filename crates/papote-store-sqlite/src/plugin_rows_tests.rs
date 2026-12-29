// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use papote_core::plugin::added::PluginGrant;
use papote_core::store::Store;
use serde_json::json;

fn slug(s: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(s).unwrap()
}

fn grant(plugin: &str) -> PluginGrant {
    serde_json::from_value(json!({
        "plugin": plugin, "version": "1.0.0", "permissions": {}, "programPaths": {},
        "backend": "wasm", "componentSha256": "00", "addedAt": 0
    }))
    .unwrap()
}

#[tokio::test]
async fn a_grant_keeps_whether_it_pins_updates() {
    let store = SqliteStore::open_in_memory().unwrap();
    let dev = slug("dev");
    // Saved before the field: read as not pinning.
    let old = grant("files");
    assert!(!old.pins_updates);
    let mut new = grant("repos");
    new.pins_updates = true;
    store
        .set_added_plugins(&dev, vec![old.clone(), new.clone()])
        .await
        .unwrap();
    let read = store.added_plugins(&dev).await.unwrap();
    assert_eq!(read, [old, new]);
    assert_eq!(
        read.iter().map(|g| g.pins_updates).collect::<Vec<_>>(),
        [false, true]
    );
}

#[tokio::test]
async fn a_grant_keeps_the_copy_it_was_given_to() {
    use papote_core::plugin::grant_place::GrantPlace;
    let store = SqliteStore::open_in_memory().unwrap();
    let dev = slug("dev");
    // Saved before the field: read as not placed yet, for the load to place it once.
    let old = grant("files");
    assert_eq!(old.place, None);
    let mut new = grant("repos");
    new.place = Some(GrantPlace::Folder {
        path: "C:/plugins/repos".into(),
    });
    store
        .set_added_plugins(&dev, vec![old.clone(), new.clone()])
        .await
        .unwrap();
    assert_eq!(store.added_plugins(&dev).await.unwrap(), [old, new]);
}
#[tokio::test]
async fn view_state_round_trips_per_workspace_and_plugin() {
    let store = SqliteStore::open_in_memory().unwrap();
    let (dev, other) = (slug("dev"), slug("other"));
    store
        .set_view_state(&dev, "files", "tab", Some("\"tree\"".into()))
        .await
        .unwrap();
    store
        .set_view_state(&dev, "files", "tab", Some("\"list\"".into()))
        .await
        .unwrap();
    store
        .set_view_state(&dev, "git", "tab", Some("1".into()))
        .await
        .unwrap();
    store
        .set_view_state(&other, "files", "tab", Some("2".into()))
        .await
        .unwrap();
    let files = store.view_state(&dev, "files").await.unwrap();
    assert_eq!(files, BTreeMap::from([("tab".into(), "\"list\"".into())]));
    assert_eq!(store.view_state(&other, "files").await.unwrap()["tab"], "2");
    store
        .set_view_state(&dev, "files", "tab", None)
        .await
        .unwrap();
    assert!(store.view_state(&dev, "files").await.unwrap().is_empty());
    assert_eq!(store.view_state(&dev, "git").await.unwrap().len(), 1);
}

#[tokio::test]
async fn local_settings_round_trip_as_json() {
    let store = SqliteStore::open_in_memory().unwrap();
    let dev = slug("dev");
    let path = json!(r"C:\Users\ben\repos");
    store
        .set_local_setting(&dev, "repos", "reposDir", Some(path.clone()))
        .await
        .unwrap();
    let list = store.local_settings(&dev).await.unwrap();
    assert_eq!(
        list,
        [LocalSetting {
            plugin: "repos".into(),
            key: "reposDir".into(),
            value: path
        }]
    );
    store
        .set_local_setting(&dev, "repos", "reposDir", None)
        .await
        .unwrap();
    assert!(store.local_settings(&dev).await.unwrap().is_empty());
}

#[tokio::test]
async fn removing_a_plugin_drops_its_rows_and_keeps_the_others() {
    let store = SqliteStore::open_in_memory().unwrap();
    let (dev, other) = (slug("dev"), slug("other"));
    for ws in [&dev, &other] {
        store
            .set_added_plugins(ws, vec![grant("files"), grant("repos")])
            .await
            .unwrap();
        for plugin in ["files", "repos"] {
            store
                .set_view_state(ws, plugin, "tab", Some("1".into()))
                .await
                .unwrap();
            store
                .set_local_setting(ws, plugin, "dir", Some(json!("/x")))
                .await
                .unwrap();
        }
    }
    // A grant change that keeps the plugin keeps its rows.
    store
        .set_added_plugins(&dev, vec![grant("files"), grant("repos")])
        .await
        .unwrap();
    assert_eq!(store.view_state(&dev, "repos").await.unwrap().len(), 1);
    // Removed from `dev`: its rows there go, not in `other`, not another plugin's.
    store
        .set_added_plugins(&dev, vec![grant("files")])
        .await
        .unwrap();
    assert!(store.view_state(&dev, "repos").await.unwrap().is_empty());
    let local: Vec<String> = store
        .local_settings(&dev)
        .await
        .unwrap()
        .into_iter()
        .map(|l| l.plugin)
        .collect();
    assert_eq!(local, ["files"]);
    assert_eq!(store.view_state(&dev, "files").await.unwrap().len(), 1);
    assert_eq!(store.view_state(&other, "repos").await.unwrap().len(), 1);
    assert_eq!(store.local_settings(&other).await.unwrap().len(), 2);
    // Added again, it starts empty.
    store
        .set_added_plugins(&dev, vec![grant("files"), grant("repos")])
        .await
        .unwrap();
    assert!(store.view_state(&dev, "repos").await.unwrap().is_empty());
}
