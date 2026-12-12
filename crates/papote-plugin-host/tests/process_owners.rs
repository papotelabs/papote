//! A plugin's process is registered as its plugin's in its workspace while it runs, and a
//! native plugin learns who owns Papote's processes with `processes.owners` (wiki: Monitor
//! plugin). Node must be on the PATH: the plugin is the `rogue` fixture, which relays any
//! request to the core.

use papote_core::fakes::{FakeClock, RecordingSink};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::process_owners::{PROCESSES_OWNERS, ProcessOwner, ProcessOwners};
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, snapshot_of};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

#[tokio::test]
async fn a_native_plugins_process_is_its_own_and_it_can_ask_who_owns_each() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hostile/rogue");
    let (catalog, warnings) = Catalog::load(&[dir]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    let owners = ProcessOwners::new(Arc::new(FakeClock::default()));
    host.set_process_owners(owners.clone(), snapshot_of(owners.clone()));
    let grants: Vec<PluginGrant> = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    host.set_added(&ws(), grants);

    let ask = json!({ "method": PROCESSES_OWNERS, "params": {} });
    let dev = ws();
    let call = host.call_handler(&dev, "rogue", "ask_core", ask);
    let reply = tokio::time::timeout(Duration::from_secs(20), call)
        .await
        .expect("answered in time")
        .unwrap();
    let rows = owners.snapshot();
    assert_eq!(rows.len(), 1, "{rows:?}");
    let expected = ProcessOwner::Plugin {
        id: papote_core::plugin::names::PluginId::parse("rogue").unwrap(),
        workspace: Some(ws()),
    };
    assert_eq!(rows[0].owner, expected);
    assert_eq!(
        reply["result"],
        json!({ "processes": [{
            "pid": rows[0].pid,
            "owner": { "kind": "plugin", "id": "rogue", "workspace": "dev" },
            "since": rows[0].since.0
        }] }),
        "{reply}"
    );

    // Removed from the workspace: its process is stopped and its row goes with it.
    host.set_added(&ws(), Vec::new());
    let start = Instant::now();
    while !owners.snapshot().is_empty() {
        assert!(start.elapsed() < Duration::from_secs(10), "the row stayed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
