//! A deleted workspace's plugin files: its data and cache folders go, another workspace's and
//! the shared compiled caches stay.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::catalog::Catalog;
use crate::host::{Host, Timeouts};
use crate::sandbox::Sandbox;
use crate::workspace_files::STOP_WAIT;
use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

fn slug(s: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(s).unwrap()
}

/// A host of no plugin whose app data folder is `app`.
fn host(app: &Path) -> Host {
    let (catalog, _) = Catalog::load(&[]);
    let sandbox = Sandbox {
        runner: app.join("runner.exe"),
        app_data: app.to_path_buf(),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    Host::with_sandbox(
        catalog,
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
        Timeouts::default(),
        Some(sandbox),
    )
}

/// Writes `text` at `path`, its folders made.
fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[tokio::test]
async fn the_workspaces_data_and_cache_go_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    let host = host(app);
    let layout = app.join("plugin-data/qa/terminal/layout.json");
    let cache = app.join("plugin-cache/qa/git/index.bin");
    let other = app.join("plugin-data/qa-2/terminal/layout.json");
    let compiled = app.join("compiled/terminal/backend.cwasm");
    for path in [&layout, &cache, &other, &compiled] {
        put(path, "{}");
    }

    host.forget_workspace_files(&slug("qa")).await.unwrap();

    assert!(
        !app.join("plugin-data/qa").exists(),
        "its data folder is gone"
    );
    assert!(
        !app.join("plugin-cache/qa").exists(),
        "its cache folder is gone"
    );
    assert!(other.is_file(), "another workspace's data stays");
    assert!(
        compiled.is_file(),
        "the compiled caches are shared: they stay"
    );
}

#[tokio::test]
async fn a_workspace_that_kept_nothing_is_fine() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path());
    host.forget_workspace_files(&slug("never")).await.unwrap();
    assert!(!dir.path().join("plugin-data").exists(), "nothing made");
}

#[tokio::test]
async fn a_host_without_a_sandbox_keeps_no_files() {
    let (catalog, _) = Catalog::load(&[]);
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    host.forget_workspace_files(&slug("qa")).await.unwrap();
}

/// Its workspace `qa` with a file in its data folder, and a stopped process of `qa` that ends
/// when the sender says so.
fn stopping(app: &Path) -> (Host, std::path::PathBuf, tokio::sync::watch::Sender<bool>) {
    let host = host(app);
    let layout = app.join("plugin-data/qa/terminal/layout.json");
    put(&layout, "{}");
    let (tx, rx) = tokio::sync::watch::channel(false);
    host.inner.stopping.add(&slug("qa"), rx);
    (host, layout, tx)
}

#[tokio::test(start_paused = true)]
async fn the_removal_waits_for_the_stopped_processes_of_the_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let (host, layout, tx) = stopping(dir.path());
    // The process is gone 3 s after its stop.
    let ends = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(3)).await;
        tx.send(true).unwrap();
    });
    let start = tokio::time::Instant::now();
    host.forget_workspace_files(&slug("qa")).await.unwrap();
    let waited = start.elapsed();
    assert!(
        waited >= Duration::from_secs(3) && waited < STOP_WAIT,
        "{waited:?}"
    );
    assert!(!layout.exists());
    ends.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_process_that_never_ends_holds_the_removal_back_only_so_long() {
    let dir = tempfile::tempdir().unwrap();
    let (host, layout, _tx) = stopping(dir.path());
    let start = tokio::time::Instant::now();
    host.forget_workspace_files(&slug("qa")).await.unwrap();
    assert!(start.elapsed() >= STOP_WAIT);
    assert!(!layout.exists(), "removed all the same");
    // Another workspace's processes are not waited for.
    let start = tokio::time::Instant::now();
    host.forget_workspace_files(&slug("qa-2")).await.unwrap();
    assert!(start.elapsed() < STOP_WAIT);
}

#[cfg(unix)]
#[tokio::test]
async fn a_workspace_folder_that_is_a_link_goes_alone() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    let host = host(&app);
    let outside = dir.path().join("outside/keep.txt");
    put(&outside, "mine");
    std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o444)).unwrap();
    std::fs::create_dir_all(app.join("plugin-data")).unwrap();
    std::os::unix::fs::symlink(dir.path().join("outside"), app.join("plugin-data/qa")).unwrap();

    host.forget_workspace_files(&slug("qa")).await.unwrap();

    assert!(
        std::fs::symlink_metadata(app.join("plugin-data/qa")).is_err(),
        "the link is gone"
    );
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "mine");
    let mode = std::fs::metadata(&outside).unwrap().permissions().mode();
    assert_eq!(mode & 0o222, 0, "what it points to is never made writable");
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_inside_is_removed_not_followed() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    let host = host(&app);
    let outside = dir.path().join("outside/keep.txt");
    put(&outside, "mine");
    let data = app.join("plugin-data/qa/terminal");
    std::fs::create_dir_all(&data).unwrap();
    std::os::unix::fs::symlink(dir.path().join("outside"), data.join("link")).unwrap();

    host.forget_workspace_files(&slug("qa")).await.unwrap();

    assert!(!app.join("plugin-data/qa").exists());
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "mine");
}
