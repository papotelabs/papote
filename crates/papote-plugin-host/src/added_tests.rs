//! A plugin removed from a workspace leaves nothing of its own behind there: added again, it
//! starts with no **Allow once** loan and its settings read anew.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use crate::catalog::Catalog;
use crate::host::{Host, lock};
use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::live_grant::Allowances;
use papote_core::time::Timestamp;
use serde_json::json;
use std::sync::Arc;

#[test]
fn a_removed_plugin_loses_its_loans_and_cached_settings() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("plugins/notes");
    std::fs::create_dir_all(&folder).unwrap();
    let m = json!({ "id": "notes", "name": "Notes", "version": "1.0.0", "api": 1 });
    std::fs::write(folder.join("plugin.json"), m.to_string()).unwrap();
    let (catalog, _) = Catalog::load(&[dir.path().join("plugins")]);
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    let ws = WorkspaceSlug::parse("dev").unwrap();
    let manifest = host.found().valid[0].clone();
    let grant = PluginGrant::of(&manifest, Timestamp(0));
    host.set_added(&ws, vec![grant.clone()]);
    let lent = Allowances {
        network: vec!["example.com".into()],
        ..Allowances::default()
    };
    host.set_allowed_once(&ws, &manifest.id, lent);
    let _ = host.snapshot(&ws); // reads and keeps its settings
    let key = (ws.clone(), "notes".to_owned());
    assert!(lock(&host.inner.lent).contains_key(&key));
    assert!(lock(&host.inner.settings).contains_key(&key));

    host.set_added(&ws, Vec::new());
    assert!(!lock(&host.inner.lent).contains_key(&key));
    assert!(!lock(&host.inner.settings).contains_key(&key));
    host.set_added(&ws, vec![grant]);
    let widened = host.inner.widened_grant(&ws, "notes").unwrap();
    assert!(widened.permissions.network.is_empty(), "{widened:?}");
}
