//! The idle stop (wiki: Plugin runtime › Process lifecycle), with a delay of a few hundred
//! milliseconds and a Node plugin (Node must be on the PATH): a plugin with nothing under way is
//! stopped and shows `stopped-idle`; a call under way or an open view keeps it up; its tool list
//! is still offered without starting it; its next call starts it again; `keepAlive` and a delay
//! of "never" keep it up.

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::view::PluginState;
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const DELAY: Duration = Duration::from_millis(400);

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn host_over(dir: &Path) -> Host {
    let (catalog, warnings) = Catalog::load(&[dir.to_owned()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    let grants = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    host.set_added(&ws(), grants);
    host.set_idle_stop(&ws(), Some(DELAY));
    host
}

fn teller() -> Host {
    host_over(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/events"))
}

fn state(host: &Host, plugin: &str) -> PluginState {
    host.snapshot(&ws()).get(plugin).unwrap().state
}

/// Waits up to 10 s for `plugin` to be in `want`.
async fn until(host: &Host, plugin: &str, want: PluginState) {
    let end = Instant::now() + Duration::from_secs(10);
    while state(host, plugin) != want {
        assert!(
            Instant::now() < end,
            "{plugin} is {:?}, not {want:?}",
            state(host, plugin)
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn sleep_call(host: &Host, ms: u64) {
    host.call_handler(&ws(), "teller", "sleep", json!({ "ms": ms }))
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_idle_plugin_is_stopped_and_starts_again_on_its_next_call() {
    let host = teller();
    // A call longer than the delay: not idle while it runs.
    sleep_call(&host, 3 * DELAY.as_millis() as u64).await;
    assert_eq!(state(&host, "teller"), PluginState::Running);
    until(&host, "teller", PluginState::StoppedIdle).await;

    // Its tools are still offered, and asking for them does not start it.
    let tools = host.tools(&ws()).await;
    assert!(tools.iter().any(|t| t.name == "teller__wait"), "{tools:?}");
    assert_eq!(state(&host, "teller"), PluginState::StoppedIdle);

    // Its next call starts it again.
    sleep_call(&host, 1).await;
    assert_eq!(state(&host, "teller"), PluginState::Running);
    until(&host, "teller", PluginState::StoppedIdle).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_open_view_keeps_it_up_until_it_closes() {
    let host = teller();
    host.view_opened(&ws(), "teller");
    sleep_call(&host, 1).await;
    tokio::time::sleep(3 * DELAY).await;
    assert_eq!(
        state(&host, "teller"),
        PluginState::Running,
        "a view is open"
    );
    host.view_closed(&ws(), "teller");
    until(&host, "teller", PluginState::StoppedIdle).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn never_and_keep_alive_keep_it_up() {
    let host = teller();
    host.set_idle_stop(&ws(), None);
    sleep_call(&host, 1).await;
    tokio::time::sleep(3 * DELAY).await;
    assert_eq!(state(&host, "teller"), PluginState::Running, "never");
    // A shorter delay set while it runs applies to it.
    host.set_idle_stop(&ws(), Some(DELAY));
    until(&host, "teller", PluginState::StoppedIdle).await;

    let dir = tempfile::tempdir().unwrap();
    let plugin = dir.path().join("keeper");
    std::fs::create_dir_all(&plugin).unwrap();
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/events/teller");
    std::fs::copy(fixtures.join("main.mjs"), plugin.join("main.mjs")).unwrap();
    let manifest = json!({ "id": "keeper", "name": "Keeper", "version": "0.0.1", "api": 1,
        "power": true, "backend": { "kind": "native", "run": ["node", "main.mjs"], "keepAlive": true },
        "permissions": { "programs": { "always": ["node"] } } });
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
    let host = host_over(dir.path());
    host.call_handler(&ws(), "keeper", "sleep", json!({ "ms": 1 }))
        .await
        .unwrap();
    tokio::time::sleep(3 * DELAY).await;
    assert_eq!(state(&host, "keeper"), PluginState::Running, "keepAlive");
    // The shell is told, to mark it as one that keeps running.
    assert!(host.snapshot(&ws()).get("keeper").unwrap().keep_alive);
    assert!(!teller().snapshot(&ws()).get("teller").unwrap().keep_alive);
}
