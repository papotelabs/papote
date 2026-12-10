//! Settings kept on this computer (an absolute folder): resolved with the file's values,
//! applied without a workspace folder, never read from the file, forgotten when the plugin is
//! removed.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::catalog::Catalog;
use crate::host::Host;
use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::settings::{LocalSetting, SettingIssueKind};
use papote_core::time::Timestamp;
use serde_json::json;
use std::sync::Arc;

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

#[tokio::test]
async fn a_local_folder_applies_with_or_without_a_folder_and_goes_with_the_plugin() {
    let dir = tempfile::tempdir().unwrap();
    let plugin = dir.path().join("plugins/repos");
    std::fs::create_dir_all(&plugin).unwrap();
    let m = json!({ "id": "repos", "name": "Repos", "version": "1.0.0", "api": 1,
        "settings": {
            "reposDir": { "type": "string", "format": "path", "pathMode": "folder",
                          "pathScope": "absolute", "pathAccess": "read" },
            "depth": { "type": "integer", "default": 1 } } });
    std::fs::write(plugin.join("plugin.json"), m.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.path().join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    let grant = PluginGrant::of(&host.found().valid[0], Timestamp(0));
    host.set_added(&ws(), vec![grant.clone()]);
    let work = dir.path().join("work");
    std::fs::create_dir_all(work.join(".papote/settings")).unwrap();
    host.set_workspace_folder(&ws(), Some(work.clone()));

    // The file cannot name the folder.
    let elsewhere = dir.path().join("elsewhere").to_str().unwrap().to_owned();
    std::fs::write(
        work.join(".papote/settings/repos.json"),
        json!({ "reposDir": elsewhere, "depth": 2 }).to_string(),
    )
    .unwrap();
    host.inner.clone().watch_settings_once();
    let page = host.settings(&ws(), "repos").unwrap();
    assert!(!page.settings.values.contains_key("reposDir"));
    assert_eq!(page.settings.values["depth"], 2);
    assert_eq!(page.settings.issues[0].kind, SettingIssueKind::Unknown);

    // This computer's value applies, beside the file's.
    let chosen = dir.path().join("repos").to_str().unwrap().to_owned();
    let local = LocalSetting {
        plugin: "repos".into(),
        key: "reposDir".into(),
        value: json!(chosen),
    };
    host.set_local_settings(&ws(), vec![local.clone()]);
    let page = host.settings(&ws(), "repos").unwrap();
    assert_eq!(page.settings.values["reposDir"], json!(chosen));
    assert_eq!(page.settings.values["depth"], 2);

    // Without a workspace folder it still applies (it never came from the folder).
    host.set_workspace_folder(&ws(), None);
    let page = host.settings(&ws(), "repos").unwrap();
    assert_eq!(page.settings.values["reposDir"], json!(chosen));

    // Removed, then added again: the host has forgotten it.
    host.set_added(&ws(), vec![]);
    host.set_added(&ws(), vec![grant]);
    let page = host.settings(&ws(), "repos").unwrap();
    assert!(!page.settings.values.contains_key("reposDir"));
}
