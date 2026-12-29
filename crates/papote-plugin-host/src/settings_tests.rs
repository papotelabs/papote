//! Settings against real files: the page's write, a hand edit seen by the watcher, an invalid
//! file, a gone folder and an approval, each reaching the topic.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::catalog::Catalog;
use crate::host::Host;
use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::settings::{
    ReadOnlyReason, SettingApproval, SettingIssueKind, SettingsError, SettingsRefusal, value_hash,
};
use papote_core::time::Timestamp;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;

pub(super) fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// A plugin `tidy` with no backend (nothing starts), added to `dev` whose folder is `folder`.
pub(super) fn host(dir: &Path, folder: &Path) -> (Host, Arc<RecordingSink>) {
    let m = json!({ "id": "tidy", "name": "Tidy", "version": "1.0.0", "api": 1,
        "settings": {
            "maxKB": { "type": "integer", "minimum": 1, "default": 256 },
            "run": { "type": "string", "sensitive": true, "default": "" } } });
    host_of(dir, folder, &m.to_string())
}

/// [`host`] with `tidy`'s `plugin.json` written as `manifest`, byte for byte.
fn host_of(dir: &Path, folder: &Path, manifest: &str) -> (Host, Arc<RecordingSink>) {
    let plugin = dir.join("plugins/tidy");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::write(plugin.join("plugin.json"), manifest).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sink = Arc::new(RecordingSink::default());
    let host = Host::new(catalog, sink.clone(), "0.0.0-test");
    let grant = PluginGrant::of(&host.found().valid[0], Timestamp(0));
    host.set_added(&ws(), vec![grant]);
    host.set_workspace_folder(&ws(), Some(folder.to_path_buf()));
    (host, sink)
}

/// How many times the topic got the plugin's `settings`.
fn settings_patches(sink: &RecordingSink) -> usize {
    sink.ops()
        .iter()
        .filter(|(_, op)| {
            let op = serde_json::to_value(op).unwrap();
            op["path"] == json!(["plugins", "tidy", "settings"])
        })
        .count()
}

#[tokio::test]
async fn the_file_is_written_watched_and_held_while_the_folder_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    let (host, sink) = host(dir.path(), &folder);
    let file = folder.join(".papote/settings/tidy.json");

    // Defaults, served in the view too.
    let page = host.settings(&ws(), "tidy").unwrap();
    assert_eq!(page.settings.values["maxKB"], 256);
    let snap = host.snapshot(&ws());
    let view = snap.get("tidy").unwrap();
    assert_eq!(view.settings.as_ref().unwrap().values["maxKB"], 256);

    // Telling the folder already patched it (no longer `noFolder`): count from here.
    let base = settings_patches(&sink);

    // The page's write: overrides only, sorted, then read back and published.
    let page = host
        .write_setting(&ws(), "tidy", "maxKB", Some(json!(512)))
        .await
        .unwrap();
    assert_eq!(page.settings.values["maxKB"], 512);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "{\n  \"maxKB\": 512\n}\n"
    );
    assert_eq!(settings_patches(&sink), base + 1);

    // A hand edit: seen by the watcher's next look.
    std::fs::write(&file, r#"{ "maxKB": 64, "run": "make fmt" }"#).unwrap();
    host.inner.clone().watch_settings_once();
    let page = host.settings(&ws(), "tidy").unwrap();
    assert_eq!(page.settings.values["maxKB"], 64);
    assert_eq!(page.settings.values["run"], "");
    assert_eq!(
        page.settings.issues[0].kind,
        SettingIssueKind::NeedsApproval
    );
    assert_eq!(settings_patches(&sink), base + 2);

    // Approved: it applies, and the topic hears of it.
    let approval = SettingApproval {
        plugin: "tidy".into(),
        key: "run".into(),
        hash: value_hash(&json!("make fmt")),
    };
    host.set_setting_approvals(&ws(), vec![approval]);
    assert_eq!(
        host.settings(&ws(), "tidy").unwrap().settings.values["run"],
        "make fmt"
    );
    assert_eq!(settings_patches(&sink), base + 3);

    // An invalid file: its values are ignored, and the page cannot write over it.
    std::fs::write(&file, "{ \"maxKB\": ").unwrap();
    host.inner.clone().watch_settings_once();
    let page = host.settings(&ws(), "tidy").unwrap();
    assert!(page.settings.file_error.is_some());
    assert_eq!(page.settings.values["maxKB"], 256);
    let refused = host
        .write_setting(&ws(), "tidy", "maxKB", Some(json!(9)))
        .await;
    assert!(matches!(
        refused,
        Err(SettingsError::Refused {
            reason: SettingsRefusal::FileInvalid,
            ..
        })
    ));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ \"maxKB\": ");

    // Folder gone: the last values stay, read-only.
    std::fs::write(&file, r#"{ "maxKB": 32 }"#).unwrap();
    host.inner.clone().watch_settings_once();
    std::fs::remove_dir_all(&folder).unwrap();
    host.inner.clone().watch_settings_once();
    let page = host.settings(&ws(), "tidy").unwrap();
    assert_eq!(page.settings.values["maxKB"], 32);
    assert_eq!(page.settings.read_only, Some(ReadOnlyReason::FolderGone));
    let refused = host.write_setting(&ws(), "tidy", "maxKB", None).await;
    assert!(matches!(
        refused,
        Err(SettingsError::Refused {
            reason: SettingsRefusal::FolderGone,
            ..
        })
    ));
}

#[tokio::test]
async fn the_page_lists_the_settings_in_the_order_plugin_json_writes_them() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    // Written by hand, not through a `Value`, which would sort the keys.
    let manifest = r#"{ "id": "tidy", "name": "Tidy", "version": "1.0.0", "api": 1,
        "settings": {
            "run": { "type": "string", "default": "" },
            "maxKB": { "type": "integer", "minimum": 1, "default": 256 },
            "exclude": { "type": "string", "default": "" } } }"#;
    let (host, _) = host_of(dir.path(), &folder, manifest);
    let page = host.settings(&ws(), "tidy").unwrap();
    assert_eq!(page.order, ["run", "maxKB", "exclude"]);
    // The answer of a write carries it too.
    let page = host
        .write_setting(&ws(), "tidy", "maxKB", Some(json!(8)))
        .await
        .unwrap();
    assert_eq!(page.order, ["run", "maxKB", "exclude"]);
}

#[tokio::test]
async fn without_a_folder_the_defaults_apply_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let (host, _) = host(dir.path(), &dir.path().join("work"));
    host.set_workspace_folder(&ws(), None);
    let page = host.settings(&ws(), "tidy").unwrap();
    assert_eq!(page.settings.read_only, Some(ReadOnlyReason::NoFolder));
    assert_eq!(page.settings.values["maxKB"], 256);
    let refused = host
        .write_setting(&ws(), "tidy", "maxKB", Some(json!(2)))
        .await;
    assert!(matches!(
        refused,
        Err(SettingsError::Refused {
            reason: SettingsRefusal::NoFolder,
            ..
        })
    ));
}
