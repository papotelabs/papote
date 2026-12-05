//! `PluginHost::guide`, for `papote.guide`: the file the manifest's `guide` names, read from
//! the plugin's folder, only for a plugin added to the workspace, never outside its folder.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::{PluginError, PluginHost};
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("papote-guide-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A plugin with no backend; `guide` as given, `None` for none.
fn put(root: &Path, id: &str, guide: Option<&str>) {
    let dir = root.join(id);
    std::fs::create_dir_all(dir.join("docs")).unwrap();
    let mut m = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1 });
    if let Some(g) = guide {
        m["guide"] = json!(g);
    }
    std::fs::write(dir.join("plugin.json"), m.to_string()).unwrap();
    std::fs::write(dir.join("docs/guide.md"), format!("# {id}\nUse it well.")).unwrap();
}

fn ws(slug: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(slug).unwrap()
}

#[tokio::test]
async fn the_guide_of_an_added_plugin_is_read_from_its_folder() {
    let root = folder();
    put(&root, "wiki", Some("docs/guide.md"));
    put(&root, "bare", None);
    put(&root, "sneaky", Some("../wiki/docs/guide.md"));
    std::fs::write(root.join("secret.md"), "not yours").unwrap();
    let (catalog, _) = Catalog::load(std::slice::from_ref(&root));
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    let grants = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    host.set_added(&ws("dev"), grants);

    let guide = host.guide(&ws("dev"), "wiki").await.unwrap();
    assert_eq!(guide.as_deref(), Some("# wiki\nUse it well."));
    assert_eq!(host.guide(&ws("dev"), "bare").await.unwrap(), None);
    let outside = host.guide(&ws("dev"), "sneaky").await;
    assert!(
        matches!(outside, Err(PluginError::Invalid(_))),
        "{outside:?}"
    );
    let not_added = host.guide(&ws("other"), "wiki").await;
    assert!(
        matches!(not_added, Err(PluginError::NotFound { .. })),
        "{not_added:?}"
    );
    let unknown = host.guide(&ws("dev"), "nowhere").await;
    assert!(
        matches!(unknown, Err(PluginError::NotFound { .. })),
        "{unknown:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
