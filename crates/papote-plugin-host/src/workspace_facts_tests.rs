//! The `workspaceHas` facts are read from the disk once per folder and path, then served from
//! what is kept; a read in the background brings a change in.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use crate::catalog::Catalog;
use crate::host::Host;
use papote_core::fakes::RecordingSink;
use papote_core::plugin::manifest;
use serde_json::json;
use std::sync::Arc;

#[test]
fn a_view_built_again_reads_the_kept_facts_not_the_disk() {
    let m = json!({ "id": "files", "name": "Files", "version": "1.0.0", "api": 1,
        "contribute": { "shell.tab": [{ "id": "files", "title": "Files", "view": "v.js",
            "when": { "workspaceHas": ["Cargo.toml", "src/"] } }] } });
    let m = manifest::parse(&m.to_string()).unwrap();
    let host = Host::new(
        Catalog::default(),
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
    );
    let work = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(work.path().join("src")).unwrap();

    let first = host.workspace_facts(&m, Some(work.path()));
    assert_eq!(first.get("src/"), Some(&true));
    assert_eq!(first.get("Cargo.toml"), Some(&false));
    // Made since: a sync view build does not stat again (no runtime here, so no background
    // read either); the kept fact is served.
    std::fs::write(work.path().join("Cargo.toml"), b"").unwrap();
    let again = host.workspace_facts(&m, Some(work.path()));
    assert_eq!(again.get("Cargo.toml"), Some(&false));
    // Another folder is read on its own.
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("Cargo.toml"), b"").unwrap();
    let elsewhere = host.workspace_facts(&m, Some(other.path()));
    assert_eq!(elsewhere.get("Cargo.toml"), Some(&true));
    // No folder: every path is missing.
    let none = host.workspace_facts(&m, None);
    assert_eq!(none.values().filter(|has| **has).count(), 0);
}

#[tokio::test]
async fn a_change_on_disk_is_brought_in_by_the_background_read() {
    let m = json!({ "id": "files", "name": "Files", "version": "1.0.0", "api": 1,
        "contribute": { "shell.tab": [{ "id": "files", "title": "Files", "view": "v.js",
            "when": { "workspaceHas": ["Cargo.toml"] } }] } });
    let m = manifest::parse(&m.to_string()).unwrap();
    let host = Host::new(
        Catalog::default(),
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
    );
    let work = tempfile::tempdir().unwrap();
    assert_eq!(
        host.workspace_facts(&m, Some(work.path()))
            .get("Cargo.toml"),
        Some(&false)
    );
    std::fs::write(work.path().join("Cargo.toml"), b"").unwrap();
    // Past the interval, a build serves the kept fact and starts a read in the background.
    tokio::time::sleep(super::REFRESH_EVERY + std::time::Duration::from_millis(100)).await;
    let _ = host.workspace_facts(&m, Some(work.path()));
    let mut seen = false;
    for _ in 0..100 {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        if host
            .workspace_facts(&m, Some(work.path()))
            .get("Cargo.toml")
            == Some(&true)
        {
            seen = true;
            break;
        }
    }
    assert!(seen, "the background read brought the new file in");
}
