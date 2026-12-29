//! A restart during a compile returns at once; the start that follows waits for the compile,
//! then starts from the grant and folder as they are then. With a fake compile held open, so
//! the order is the test's, not the machine's speed.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::catalog::Catalog;
use crate::compile::{Outcome, Stamp, finished};
use crate::host::{Host, Timeouts, lock};
use crate::sandbox::Sandbox;
use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::manifest::BackendKind;
use papote_core::plugin::view::PluginState;
use papote_core::time::Timestamp;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::oneshot;

pub(crate) fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// A wasm plugin `boxed`, added to `dev`. The runner is an empty file: the test puts its own
/// compile in place before the one at add time runs, and a start that gets past the compile
/// fails at the spawn.
pub(crate) fn host(dir: &Path) -> (Host, PathBuf) {
    let folder = dir.join("plugins/boxed");
    std::fs::create_dir_all(&folder).unwrap();
    let component = folder.join("backend.wasm");
    std::fs::write(&component, b"\0asm").unwrap();
    let m = json!({ "id": "boxed", "name": "Boxed", "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "backend.wasm" } });
    std::fs::write(folder.join("plugin.json"), m.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let runner = dir.join("runner.exe");
    std::fs::write(&runner, b"").unwrap();
    let sandbox = Sandbox {
        runner,
        app_data: dir.join("app"),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let host = Host::with_sandbox(
        catalog,
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
        Timeouts::default(),
        Some(sandbox),
    );
    host.set_added(&ws(), vec![grant(&host, BackendKind::Wasm)]);
    (host, component)
}

fn grant(host: &Host, kind: BackendKind) -> PluginGrant {
    PluginGrant {
        component_sha256: Some("0".repeat(64)),
        backend: kind,
        ..PluginGrant::of(&host.found().valid[0], Timestamp(0))
    }
}

/// Puts a compile of `component` under way that ends with `outcome` when the sender fires.
pub(crate) fn hold(
    host: &Host,
    component: &Path,
    outcome: Outcome,
    runs: &Arc<AtomicUsize>,
) -> oneshot::Sender<()> {
    let (release, wait) = oneshot::channel::<()>();
    let runs = runs.clone();
    let stamp = Stamp::of(component).unwrap();
    host.inner.compiles.get_or_start("boxed", stamp, move || {
        runs.fetch_add(1, Ordering::SeqCst);
        async move {
            let _ = wait.await;
            outcome
        }
    });
    release
}

pub(crate) fn phase(host: &Host) -> (PluginState, Option<String>) {
    let slot = host.inner.existing(&ws(), "boxed").unwrap();
    let st = lock(&slot.state);
    (st.phase, st.error.clone())
}

/// How many times the plugin's start or reset began: a reset moves it on.
fn generation(host: &Host) -> u64 {
    lock(&host.inner.existing(&ws(), "boxed").unwrap().state).generation
}

/// Returns once the plugin is in `state`, a turn of the runtime at a time: the start runs in
/// a task of its own.
pub(crate) async fn reaches(host: &Host, state: PluginState) {
    while phase(host).0 != state {
        tokio::task::yield_now().await;
    }
}

/// `test`, failed rather than left hanging when the wait it checks never ends.
pub(crate) async fn bounded<T>(test: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(30), test)
        .await
        .expect("the wait never ended")
}

/// Waits until the plugin leaves `Starting` and `Idle`; its phase and error then.
async fn settled(host: &Host) -> (PluginState, Option<String>) {
    bounded(async {
        loop {
            let now = phase(host);
            if !matches!(now.0, PluginState::Starting | PluginState::Idle) {
                return now;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
}

#[tokio::test]
async fn a_restart_during_a_compile_returns_and_the_start_waits_for_the_compile() {
    let dir = tempfile::tempdir().unwrap();
    let (host, component) = host(dir.path());
    // Its grant reads the workspace's folder: a change of folder restarts it.
    let mut reads_the_folder = grant(&host, BackendKind::Wasm);
    reads_the_folder.permissions.files.read = vec!["${workspace}".to_owned()];
    host.set_added(&ws(), vec![reads_the_folder]);
    let runs = Arc::new(AtomicUsize::new(0));
    let release = hold(&host, &component, Ok("0".repeat(64)), &runs);

    // A first call starts the plugin: it waits for the compile.
    let slot = host.inner.slot(&ws(), "boxed").unwrap();
    let first = host.inner.start_in_background(slot);
    // Starting: compiling.
    bounded(reaches(&host, PluginState::Starting)).await;

    // Reload, during the compile: it returns at once.
    let restarted = tokio::time::timeout(Duration::from_secs(2), host.restart(&ws(), "boxed"))
        .await
        .expect("a restart during a compile returns at once");
    assert!(restarted.is_ok(), "{restarted:?}");
    // The restart's own start waits for the compile.
    bounded(reaches(&host, PluginState::Starting)).await;
    // A folder change during the compile restarts it too, without waiting either: its task
    // resets the plugin (a new generation), then starts it again, which waits for the compile.
    let before = generation(&host);
    host.set_workspace_folder(&ws(), Some(dir.path().to_owned()));
    let reset = tokio::time::timeout(Duration::from_secs(30), async {
        while generation(&host) == before {
            tokio::task::yield_now().await;
        }
        reaches(&host, PluginState::Starting).await;
    })
    .await;
    assert!(
        reset.is_ok(),
        "no reset then start: {:?} at generation {} (was {before})",
        phase(&host),
        generation(&host)
    );
    assert_eq!(runs.load(Ordering::SeqCst), 1, "still the one compile");

    // The grant changes during the compile: the start that follows uses the new one.
    host.set_added(&ws(), vec![grant(&host, BackendKind::Native)]);
    release.send(()).unwrap();
    first.await.unwrap();
    let (state, error) = settled(&host).await;
    assert_eq!(state, PluginState::Failed);
    let error = error.unwrap_or_default();
    assert!(
        error.contains("add it again"),
        "used the latest grant: {error}"
    );
    assert_eq!(runs.load(Ordering::SeqCst), 1, "compiled once");
}

#[tokio::test]
async fn the_start_after_a_restart_starts_once_the_compile_ends() {
    let dir = tempfile::tempdir().unwrap();
    let (host, component) = host(dir.path());
    // What the runner prints: the SHA-256 of the bytes it compiled, so a dev copy of them
    // needs no compile of its own.
    let digest = crate::compile::sha256_file(&component).unwrap();
    let runs = Arc::new(AtomicUsize::new(0));
    let release = hold(&host, &component, Ok(digest.clone()), &runs);
    let slot = host.inner.slot(&ws(), "boxed").unwrap();
    let _first = host.inner.start_in_background(slot);
    bounded(reaches(&host, PluginState::Starting)).await;

    tokio::time::timeout(Duration::from_secs(2), host.restart(&ws(), "boxed"))
        .await
        .expect("a restart during a compile returns at once")
        .unwrap();
    // The restart's start waits for the compile, held here.
    bounded(reaches(&host, PluginState::Starting)).await;
    assert_eq!(runs.load(Ordering::SeqCst), 1, "still the one compile");

    release.send(()).unwrap();
    let (state, error) = settled(&host).await;
    // Past the compile it spawned the runner, an empty file here: the start was tried.
    assert_eq!(state, PluginState::Failed);
    let error = error.unwrap_or_default();
    assert!(!error.contains("compile"), "{error}");
    assert_eq!(runs.load(Ordering::SeqCst), 1, "compiled once");
    // The compile, done, is the one the starts used.
    let stamp = Stamp::of(&component).unwrap();
    let rx = host.inner.compiles.get_or_start("boxed", stamp, || async {
        Err("not compiled again".to_owned())
    });
    assert_eq!(finished(rx).await, Ok(digest));
}
