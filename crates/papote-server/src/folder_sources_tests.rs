// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

//! The real [`LateFolderSources`] bound to an [`App`] with a sources store in a temporary
//! folder: a plugin folder added is saved in `sources.json`, its brand-new plugin is in the
//! first read, and the source is then listed so a second add is a duplicate.

use super::*;
use crate::provider_admin::ProviderAdmin;
use crate::sources_methods::PluginSources;
use crate::system::{SystemClock, UlidIds};
use papote_core::engine::{DEFAULT_SYSTEM_PROMPT, EngineConfig};
use papote_core::fakes::ScriptedProvider;
use papote_core::plugin::sources_view::CatalogueConfig;
use papote_core::providers::Providers;
use papote_plugin_host::SourcesStore;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};

async fn app(data: &Path) -> Arc<App> {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let provider = Providers::new(Arc::new(ScriptedProvider::default()), "test-model");
    let providers = ProviderAdmin::fixed(provider, Arc::new(SystemClock))
        .await
        .unwrap();
    let mut stores = crate::Stores::sqlite(store);
    stores.sources = Some(PluginSources::new(
        Arc::new(SourcesStore::new(data)),
        CatalogueConfig::default(),
    ));
    let app = crate::app(
        stores,
        Arc::new(providers),
        Arc::new(SystemClock),
        Arc::new(UlidIds::default()),
        EngineConfig {
            system_prompt: DEFAULT_SYSTEM_PROMPT.into(),
            max_tokens: 256,
        },
        papote_plugin_host::Catalog::default(),
        None,
    );
    app.plugins.load().await.unwrap();
    app
}

#[tokio::test]
async fn a_folder_added_is_saved_reports_its_new_plugin_and_is_then_a_duplicate() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let plugin = tmp.path().join("my site").join(".papote").join("plugin");
    std::fs::create_dir_all(&plugin).unwrap();
    let manifest = json!({ "id": "site-tools", "name": "Site tools", "description": "D.",
        "version": "0.1.0", "api": 1 });
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();

    let app = app(&data).await;
    let sources = LateFolderSources::default();
    sources.bind(&app);

    // The folder as the engine gives it: canonical, without `\\?\`.
    let found = sources.canonical(&plugin).await.unwrap().unwrap();
    assert!(found.is_dir);
    assert!(
        !found.path.to_string_lossy().starts_with(r"\\"),
        "{}",
        found.path.display()
    );
    let text = sources.manifest_text(&found.path).await.unwrap().unwrap();
    assert_eq!(text, manifest.to_string());
    let before = sources.sources().await.unwrap();
    assert!(!before.iter().any(|s| s.local_folder), "{before:?}");

    let (id, read) = sources.add_folder("Site tools", &found.path).await.unwrap();
    assert_eq!(id, "site-tools");
    let read_ids: Vec<(&str, &str)> = read
        .plugins
        .iter()
        .map(|p| (p.plugin.as_str(), p.version.as_str()))
        .collect();
    assert_eq!(
        read_ids,
        [("site-tools", "0.1.0")],
        "a new plugin is reported"
    );
    assert!(read.refused.is_empty(), "{:?}", read.refused);

    // Saved in sources.json, as a local folder reading that address.
    let file = data.join("plugins").join("sources.json");
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let address = found.path.display().to_string();
    let row = saved["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id.as_str())
        .unwrap_or_else(|| panic!("no source {id}: {saved}"));
    assert_eq!(row["address"], address.as_str(), "{saved}");
    assert_eq!(row["name"], "Site tools", "{saved}");

    // Listed: the engine finds it reading the folder, so a second add is a duplicate.
    let listed = sources.sources().await.unwrap();
    let entry = listed.iter().find(|s| s.id == id).unwrap();
    assert!(
        entry.local_folder && entry.enabled && !entry.derived,
        "{entry:?}"
    );
    assert!(
        papote_core::add_plugin_source::same_folder(entry.address.as_deref().unwrap(), &address),
        "{entry:?}"
    );
    let again = sources.add_folder("Another", &found.path).await;
    assert!(again.is_err(), "{again:?}");
    assert_eq!(
        sources
            .sources()
            .await
            .unwrap()
            .iter()
            .filter(|s| s.local_folder)
            .count(),
        1
    );

    // Read again after the plugin changed: its new version.
    let manifest = json!({ "id": "site-tools", "name": "Site tools", "description": "D.",
        "version": "0.2.0", "api": 1 });
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
    let read = sources.reload(&id).await.unwrap();
    let read_ids: Vec<(&str, &str)> = read
        .plugins
        .iter()
        .map(|p| (p.plugin.as_str(), p.version.as_str()))
        .collect();
    assert_eq!(read_ids, [("site-tools", "0.2.0")]);
}

#[tokio::test]
async fn before_binding_every_source_call_is_refused_and_disk_reads_still_work() {
    let tmp = tempfile::tempdir().unwrap();
    let sources = LateFolderSources::default();
    let refused = sources.sources().await.unwrap_err();
    assert_eq!(refused, "plugin sources are not available yet");
    assert!(sources.add_folder("x", tmp.path()).await.is_err());
    assert!(sources.reload("x").await.is_err());
    assert!(sources.canonical(tmp.path()).await.unwrap().unwrap().is_dir);
    assert_eq!(
        sources.canonical(&tmp.path().join("gone")).await.unwrap(),
        None
    );
    assert_eq!(sources.manifest_text(tmp.path()).await.unwrap(), None);
}

#[tokio::test]
async fn a_network_path_is_never_touched() {
    let sources = LateFolderSources::default();
    let e = sources
        .canonical(Path::new(r"\\server\share\plugin"))
        .await
        .unwrap_err();
    assert!(e.contains("network (UNC)"), "{e}");
    let e = sources
        .manifest_text(Path::new("//server/share"))
        .await
        .unwrap_err();
    assert!(e.contains("network (UNC)"), "{e}");
}

#[test]
fn the_verbatim_prefix_is_dropped_before_a_drive_only() {
    assert_eq!(plain(PathBuf::from(r"\\?\C:\x")), PathBuf::from(r"C:\x"));
    assert_eq!(
        plain(PathBuf::from(r"\\?\UNC\host\share")),
        PathBuf::from(r"\\?\UNC\host\share")
    );
    assert_eq!(plain(PathBuf::from("/a/b")), PathBuf::from("/a/b"));
}
