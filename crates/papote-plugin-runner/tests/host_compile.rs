//! A wasm plugin's component is compiled when the plugin is added (or loaded as added), by the
//! runner's compile-only mode, before any start; starts then load the compiled code. The grant
//! records the backend kind and the component's hash; a changed component starts when read
//! from a local folder, and an installed one does not until its digest is recorded again.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::host_lab;

use host_lab::{Lab, built_runner, id, slow_timeouts, ws};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::view::PluginState;
use papote_core::plugin::{PluginError, PluginHost};
use papote_core::time::Timestamp;
use papote_plugin_host::Host;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

async fn count(host: &Host, ws: &WorkspaceSlug) -> String {
    host.call_tool(ws, &id(), "count", &json!({}))
        .await
        .unwrap()
        .content
}

/// Waits for the compiled code to appear; its one file and when it was written.
async fn compiled_once(lab: &Lab) -> (PathBuf, SystemTime) {
    for _ in 0..1200 {
        if let [file] = lab.compiled().as_slice() {
            let written = std::fs::metadata(file).unwrap().modified().unwrap();
            return (file.clone(), written);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the component was never compiled: {:?}", lab.compiled());
}

#[tokio::test]
async fn the_component_is_compiled_when_added_and_starts_use_the_cache() {
    let lab = Lab::new();
    let host = lab.host(built_runner());
    // Nothing called: the compile at add time fills the cache on its own.
    let (file, written) = compiled_once(&lab).await;
    assert_eq!(
        host.snapshot(&ws()).get("sandboxed").unwrap().state,
        PluginState::Idle,
        "compiled without starting"
    );

    assert_eq!(count(&host, &ws()).await, "1");
    host.restart(&ws(), "sandboxed").await.unwrap();
    assert_eq!(count(&host, &ws()).await, "1");
    // Neither start compiled again.
    assert_eq!(lab.compiled(), std::slice::from_ref(&file));
    assert_eq!(
        std::fs::metadata(&file).unwrap().modified().unwrap(),
        written
    );
}

#[tokio::test]
async fn starts_in_two_workspaces_during_the_compile_share_it() {
    let lab = Lab::new();
    let host = lab.host(built_runner());
    let other = WorkspaceSlug::parse("other").unwrap();
    let grants = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant {
            component_sha256: Some(host_lab::sha256_hex(&lab.component())),
            ..PluginGrant::of(m, Timestamp(0))
        })
        .collect();
    host.set_added(&other, grants);
    // Both start at once, while the compile at add time is under way.
    let dev = ws();
    let (a, b) = tokio::join!(count(&host, &dev), count(&host, &other));
    assert_eq!((a.as_str(), b.as_str()), ("1", "1"));
    assert_eq!(lab.compiled().len(), 1);
}

#[tokio::test]
async fn a_component_that_does_not_compile_fails_the_plugin_saying_so() {
    let lab = Lab::new();
    std::fs::write(lab.component(), b"\0asm not a component").unwrap();
    let host = lab.host(built_runner());
    let err = host
        .call_tool(&ws(), &id(), "count", &json!({}))
        .await
        .unwrap_err();
    let PluginError::Unavailable(why) = err else {
        panic!("{err:?}");
    };
    assert!(why.contains("could not compile its component"), "{why}");
    let snap = host.snapshot(&ws());
    let view = snap.get("sandboxed").unwrap();
    assert_eq!(view.state, PluginState::Failed);
}

#[tokio::test]
async fn the_digest_is_the_components_sha256() {
    let lab = Lab::new();
    let host = lab.host(built_runner());
    let bytes = std::fs::read(lab.component()).unwrap();
    let hex: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(host.component_digest("sandboxed").await, Some(hex));
}

#[tokio::test]
async fn a_wasm_grant_without_a_component_hash_does_not_start() {
    let lab = Lab::new();
    let host = lab.host_with(built_runner(), None, slow_timeouts(), |g| {
        g.component_sha256 = None;
    });
    let err = host
        .call_tool(&ws(), &id(), "count", &json!({}))
        .await
        .unwrap_err();
    let PluginError::Unavailable(why) = err else {
        panic!("{err:?}");
    };
    assert!(why.contains("add it again"), "{why}");
    assert!(lab.compiled().is_empty(), "refused before compiling");
}

#[tokio::test]
async fn an_installed_component_changed_since_its_grant_recorded_it_does_not_start() {
    let lab = Lab::new();
    let host = lab.host_installed(built_runner(), |g| {
        g.component_sha256 = Some("0".repeat(64));
    });
    let err = host
        .call_tool(&ws(), &id(), "count", &json!({}))
        .await
        .unwrap_err();
    let PluginError::Unavailable(why) = err else {
        panic!("{err:?}");
    };
    assert!(
        why.contains("changed since its grant recorded them")
            && why.contains("Reload it in Settings › Plugins"),
        "{why}"
    );
    // Recorded again, as an update or a Reload records it, it starts.
    let host = lab.host_installed(built_runner(), |_| {});
    assert_eq!(count(&host, &ws()).await, "1");
}

#[tokio::test]
async fn a_local_component_rebuilt_since_its_grant_recorded_it_starts() {
    // The dev loop rebuilds a local folder's plugins in place: logged, never refused.
    let lab = Lab::new();
    let host = lab.host_with(built_runner(), None, slow_timeouts(), |g| {
        g.component_sha256 = Some("0".repeat(64));
    });
    assert_eq!(count(&host, &ws()).await, "1");
}

#[tokio::test]
async fn the_compile_only_mode_prints_the_sha256_it_compiled() {
    let lab = Lab::new();
    let cache = lab.dir.path().join("compiled-here");
    let spec = papote_process::Spec::new(built_runner())
        .arg("--compile")
        .arg(lab.component())
        .arg(&cache);
    let limits = papote_process::Limits {
        timeout: Duration::from_secs(600),
        max_output: 64 * 1024,
    };
    let done = papote_process::run(&spec, limits).await.unwrap();
    assert!(
        done.status.is_some_and(|s| s.success()),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let printed = String::from_utf8(done.stdout).unwrap();
    let expected = host_lab::sha256_hex(&lab.component());
    assert_eq!(printed.trim_end(), expected);
    // The cache file is named by the same digest.
    let cached = std::fs::read_dir(&cache).unwrap().next().unwrap().unwrap();
    assert!(cached.file_name().to_string_lossy().starts_with(&expected));
}
