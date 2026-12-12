//! Plugins start in parallel, with Node on the PATH: two that each take 2 s to answer
//! `initialize` are both ready in about 2 s, where one after the other would take at least 4.
//!
//! A binary of its own: the wall-clock bound must tell ~2 s from >= 4 s, and among the `host`
//! binary's tests, the dozen Node processes they start at once added about 1 s to these two
//! starts (*measured* 2026-12-05: 2.2 s alone, 3.1 to 3.4 s there, past 3.5 s under any more
//! load).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::view::PluginState;
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// `slow-a` and `slow-b`, added.
fn host() -> Host {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/slow");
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

fn names(tools: &[papote_core::provider::ToolSpec]) -> Vec<String> {
    let mut names: Vec<String> = tools.iter().map(|t| t.name.clone()).collect();
    names.sort();
    names
}

#[tokio::test]
async fn plugins_start_in_parallel_and_a_known_list_outlives_a_restart() {
    // Each fixture takes 2 s to answer `initialize`.
    let host = host();
    let started = Instant::now();
    let tools = host.tools(&ws()).await;
    let took = started.elapsed();
    assert_eq!(names(&tools), ["slow-a__nap", "slow-b__nap"]);
    assert!(took >= Duration::from_secs(2), "{took:?}");
    assert!(
        took < Duration::from_millis(3500),
        "{took:?}: the two starts were added, not run in parallel"
    );

    // While slow-a starts again, a step offers its known list without waiting.
    let restarting = {
        let host = host.clone();
        tokio::spawn(async move { host.restart(&ws(), "slow-a").await })
    };
    let start = Instant::now();
    while host.snapshot(&ws()).get("slow-a").unwrap().state != PluginState::Starting {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "slow-a never restarted"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let started = Instant::now();
    let tools = host.tools(&ws()).await;
    assert!(started.elapsed() < Duration::from_millis(500));
    assert_eq!(names(&tools), ["slow-a__nap", "slow-b__nap"]);
    restarting.await.unwrap().unwrap();
}
