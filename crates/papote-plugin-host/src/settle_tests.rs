//! The wait for the starts a call caused ([`Host::starts_settled`]), with a fake compile held
//! open ([`hold`]): the test decides when the compile ends, so nothing here depends on how
//! long a real one takes. A start that gets past the compile fails at the spawn (the runner is
//! an empty file), which ends the wait as a start that succeeds does.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::host::Host;
use crate::start::restart_tests::{hold, host, phase, ws};
use papote_core::plugin::view::PluginState;
use std::collections::BTreeSet;
use std::future::Future;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn only(plugin: &str) -> BTreeSet<String> {
    BTreeSet::from([plugin.to_owned()])
}

/// Returns once the plugin is in `state`, a turn of the runtime at a time: the start runs in
/// a task of its own.
async fn reaches(host: &Host, state: PluginState) {
    while phase(host).0 != state {
        tokio::task::yield_now().await;
    }
}

/// `test`, failed rather than left hanging when the wait it checks never ends.
async fn bounded<T>(test: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(30), test)
        .await
        .expect("the wait never ended")
}

#[tokio::test]
async fn a_plugin_never_started_is_waited_for_until_its_compile_and_its_start_end() {
    let dir = tempfile::tempdir().unwrap();
    let (host, component) = host(dir.path());
    let digest = crate::compile::sha256_file(&component).unwrap();
    let release = hold(&host, &component, Ok(digest), &Arc::default());
    // Just added, never started: its start is due.
    assert_eq!(host.unsettled_in(&ws()), only("boxed"));

    let order = Mutex::new(Vec::new());
    let none = BTreeSet::new();
    let settled = async {
        host.starts_settled(&ws(), &none).await;
        order.lock().unwrap().push("settled");
    };
    let compiled = async {
        // The wait started it: it is compiling.
        reaches(&host, PluginState::Starting).await;
        assert!(host.step_tools(&ws()).await.is_empty(), "a step moves on");
        order.lock().unwrap().push("compiled");
        release.send(()).unwrap();
    };
    bounded(async { tokio::join!(settled, compiled) }).await;

    assert_eq!(*order.lock().unwrap(), ["compiled", "settled"]);
    // Past the compile the start was tried, and failed at the spawn: the wait ended with it.
    let (state, error) = phase(&host);
    assert_eq!(state, PluginState::Failed, "{error:?}");
    assert!(host.unsettled_in(&ws()).is_empty(), "failed is settled");
    // Nothing left to wait for: it returns at once, and the plugin stays failed.
    bounded(host.starts_settled(&ws(), &none)).await;
    assert_eq!(phase(&host).0, PluginState::Failed);
}

#[tokio::test]
async fn a_compile_that_fails_ends_the_wait() {
    let dir = tempfile::tempdir().unwrap();
    let (host, component) = host(dir.path());
    let failure = Err("could not compile its component: no memory".to_owned());
    let release = hold(&host, &component, failure, &Arc::default());

    let (dev, none) = (ws(), BTreeSet::new());
    let compiled = async {
        reaches(&host, PluginState::Starting).await;
        release.send(()).unwrap();
    };
    bounded(async { tokio::join!(host.starts_settled(&dev, &none), compiled) }).await;

    let (state, error) = phase(&host);
    assert_eq!(state, PluginState::Failed);
    let error = error.unwrap_or_default();
    assert!(
        error.contains("no memory"),
        "the compile's failure: {error}"
    );
}

#[tokio::test]
async fn a_plugin_left_out_is_not_waited_for_while_it_compiles() {
    let dir = tempfile::tempdir().unwrap();
    let (host, component) = host(dir.path());
    let runs = Arc::new(AtomicUsize::new(0));
    let _held = hold(&host, &component, Ok("0".repeat(64)), &runs);
    // Something else started it before the call: it is compiling.
    let slot = host.inner.slot(&ws(), "boxed").unwrap();
    let _start = host.inner.start_in_background(slot);
    bounded(reaches(&host, PluginState::Starting)).await;
    let starting = host.unsettled_in(&ws());
    assert_eq!(starting, only("boxed"));

    // The compile never ends here: only leaving the plugin out ends the wait.
    bounded(host.starts_settled(&ws(), &starting)).await;
    assert_eq!(phase(&host).0, PluginState::Starting, "still compiling");
    assert!(host.step_tools(&ws()).await.is_empty());
}

#[tokio::test]
async fn dropping_the_wait_leaves_the_start_to_go_on() {
    let dir = tempfile::tempdir().unwrap();
    let (host, component) = host(dir.path());
    let digest = crate::compile::sha256_file(&component).unwrap();
    let release = hold(&host, &component, Ok(digest), &Arc::default());

    let (dev, none) = (ws(), BTreeSet::new());
    // The person stops the turn while the plugin compiles: the engine drops the wait.
    bounded(async {
        tokio::select! {
            biased;
            () = host.starts_settled(&dev, &none) => panic!("the compile is held"),
            () = reaches(&host, PluginState::Starting) => {}
        }
    })
    .await;
    release.send(()).unwrap();
    // The start was in a task of its own: it goes on to its end.
    bounded(reaches(&host, PluginState::Failed)).await;
}
