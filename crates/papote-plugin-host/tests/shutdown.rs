//! The server stops (wiki: Updates and distribution › Stopping the server): every plugin process
//! is stopped and waited for, a call under way fails, and no plugin starts again. A Node plugin
//! (Node must be on the PATH).

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::{PluginError, PluginHost};
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn teller() -> Host {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/events");
    let (catalog, warnings) = Catalog::load(&[dir]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    let grants = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    host.set_added(&ws(), grants);
    host
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_stops_the_running_processes_and_starts_none_again() {
    let host = teller();
    let caller = host.clone();
    // A call that would outlast the stop by far.
    let long = tokio::spawn(async move {
        caller
            .call_handler(&ws(), "teller", "sleep", json!({ "ms": 60_000 }))
            .await
    });
    // Running once a short call answers.
    host.call_handler(&ws(), "teller", "sleep", json!({ "ms": 0 }))
        .await
        .unwrap();

    let began = Instant::now();
    host.shutdown().await;
    // Within its grace (5 s on Unix; Windows kills at once), not the call's minute.
    assert!(
        began.elapsed() < Duration::from_secs(6),
        "{:?}",
        began.elapsed()
    );
    let cut = tokio::time::timeout(Duration::from_secs(5), long)
        .await
        .expect("the call under way ends with its process")
        .unwrap();
    assert!(cut.is_err(), "{cut:?}");

    let refused = host
        .call_handler(&ws(), "teller", "sleep", json!({ "ms": 0 }))
        .await
        .unwrap_err();
    assert!(
        matches!(&refused, PluginError::Unavailable(why) if why == "Papote is stopping"),
        "{refused:?}"
    );
}
