//! A `backend.kind: "wasm"` plugin through the host end to end: the host starts
//! `papote-plugin-runner` through `papote-process`, hands it the start configuration computed
//! from the recorded grant, and talks the usual channel to the component
//! (`tests/fixtures/test-plugin.wasm`).
//!
//! These tests live in the runner's package, not the host's, so that cargo builds the runner
//! binary before running them (`CARGO_BIN_EXE_papote-plugin-runner`): `cargo test -p
//! papote-plugin-runner` alone runs them with a runner that is there and up to date.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::host_lab;

use host_lab::{Lab, built_runner, id, ws};
use papote_core::plugin::unusable::{UnusableReason, UnusableRoot};
use papote_core::plugin::view::PluginState;
use papote_core::plugin::{PluginError, PluginHost};
use papote_plugin_host::Host;
use papote_plugin_host::sandbox::runner_file_name;
use serde_json::json;
use std::time::Duration;

#[tokio::test]
async fn a_wasm_plugin_runs_in_the_runner_end_to_end() {
    let lab = Lab::new();
    let host = lab.host(built_runner());

    // The tool list comes through the runner's relay, as a native plugin's would.
    let tools = host.tools(&ws()).await;
    let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
    assert!(names.contains(&"sandboxed__count"), "{names:?}");
    assert_eq!(
        host.snapshot(&ws()).get("sandboxed").unwrap().state,
        PluginState::Running
    );

    // A tool call, twice: the component keeps its state between calls.
    for expected in ["1", "2"] {
        let out = host
            .call_tool(&ws(), &id(), "count", &json!({}))
            .await
            .unwrap();
        assert!(!out.is_error, "{out:?}");
        assert_eq!(out.content, expected);
    }

    // The component sees the configuration the host computed: its own environment, and
    // `${data}` pre-opened as `/data`, in the app's data folder for this workspace.
    let env = host
        .call_tool(&ws(), &id(), "env", &json!({}))
        .await
        .unwrap();
    assert!(env.content.starts_with("sandboxed|dev|"), "{}", env.content);
    let wrote = host
        .call_tool(
            &ws(),
            &id(),
            "write",
            &json!({ "path": "/data/note.txt", "text": "kept" }),
        )
        .await
        .unwrap();
    assert!(!wrote.is_error, "{wrote:?}");
    let data = lab.app_data().join("plugin-data/dev/sandboxed/note.txt");
    assert_eq!(std::fs::read_to_string(data).unwrap(), "kept");
    // Nothing else of the disk exists for it.
    let outside = host
        .call_tool(
            &ws(),
            &id(),
            "read",
            &json!({ "path": "/app/../plugin.json" }),
        )
        .await
        .unwrap();
    assert!(outside.is_error, "{outside:?}");
    // The compiled code is cached per plugin in the app's data folder.
    assert!(lab.app_data().join("compiled/sandboxed").is_dir());

    // Restart works on the runner as on any plugin process.
    host.restart(&ws(), "sandboxed").await.unwrap();
    let out = host
        .call_tool(&ws(), &id(), "count", &json!({}))
        .await
        .unwrap();
    assert_eq!(out.content, "1", "a new runner starts the component afresh");
}

#[tokio::test]
async fn a_missing_runner_fails_the_plugin_and_says_where_it_was_looked_for() {
    let lab = Lab::new();
    let missing = lab.dir.path().join(runner_file_name());
    let host = lab.host(missing.clone());
    let err = host
        .call_tool(&ws(), &id(), "count", &json!({}))
        .await
        .unwrap_err();
    let PluginError::Unavailable(why) = err else {
        panic!("{err:?}");
    };
    assert!(why.contains("plugin runner"), "{why}");
    assert!(why.contains(&missing.display().to_string()), "{why}");
    let snap = host.snapshot(&ws());
    assert_eq!(snap.get("sandboxed").unwrap().state, PluginState::Failed);
}

/// Calls `read` on `path` until it gives `text`: a folder change restarts the plugin in the
/// background.
async fn read_until(host: &Host, path: &str, text: &str) {
    for _ in 0..600 {
        let out = host
            .call_tool(&ws(), &id(), "read", &json!({ "path": path }))
            .await;
        if out.is_ok_and(|o| !o.is_error && o.content == text) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{path} never read {text:?}");
}

#[tokio::test]
async fn the_workspace_folder_is_needed_by_a_grant_that_names_it_and_a_change_restarts() {
    let lab = Lab::with_permissions(json!({ "files": { "read": ["${workspace}"] } }));
    let host = lab.host(built_runner());

    // No folder yet: the plugin fails, saying what to do.
    let err = host
        .call_tool(&ws(), &id(), "count", &json!({}))
        .await
        .unwrap_err();
    let PluginError::Unavailable(why) = err else {
        panic!("{err:?}");
    };
    assert!(why.contains("set the workspace's folder"), "{why}");
    assert_eq!(
        host.snapshot(&ws()).get("sandboxed").unwrap().state,
        PluginState::Failed
    );

    // Setting it clears the failure; the next call starts the plugin on it.
    let (a, b) = (lab.dir.path().join("ws-a"), lab.dir.path().join("ws-b"));
    for (dir, text) in [(&a, "from a"), (&b, "from b")] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("note.txt"), text).unwrap();
    }
    host.set_workspace_folder(&ws(), Some(a));
    read_until(&host, "/workspace/note.txt", "from a").await;

    // Another folder restarts the running plugin on it.
    host.set_workspace_folder(&ws(), Some(b));
    read_until(&host, "/workspace/note.txt", "from b").await;
}

#[tokio::test]
async fn a_home_around_the_app_data_is_flagged_and_refused_at_start_read_only_included() {
    // The lab's folder plays the home: the app data (`<lab>/app`) lies inside it.
    let lab = Lab::with_permissions(json!({ "files": { "read": ["${home}"] } }));
    let host = lab.host_with_home(built_runner(), Some(lab.dir.path().to_path_buf()));
    let flagged = [UnusableRoot {
        root: "${home}".into(),
        reason: UnusableReason::AppData,
    }];
    assert_eq!(
        host.snapshot(&ws()).get("sandboxed").unwrap().unusable_here,
        flagged,
        "the settings page can say why before it fails"
    );
    assert_eq!(
        host.details("sandboxed").await.unwrap().unusable_here,
        flagged
    );
    let err = host
        .call_tool(&ws(), &id(), "count", &json!({}))
        .await
        .unwrap_err();
    let PluginError::Unavailable(why) = err else {
        panic!("{err:?}");
    };
    assert!(why.contains("Papote's own data folder"), "{why}");
    assert!(!why.starts_with("its grant"), "said as is: {why}");
}

/// A folder change while the plugin is still starting (compiling the component): the start
/// under way is dropped and the plugin starts again on the new folder.
#[tokio::test]
async fn a_folder_change_during_a_start_restarts_it_on_the_new_folder() {
    let lab = Lab::with_permissions(json!({ "files": { "read": ["${workspace}"] } }));
    let host = lab.host(built_runner());
    let (a, b) = (lab.dir.path().join("ws-a"), lab.dir.path().join("ws-b"));
    for (dir, text) in [(&a, "from a"), (&b, "from b")] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("note.txt"), text).unwrap();
    }
    host.set_workspace_folder(&ws(), Some(a));

    // A first call starts it; the first start compiles the component, which takes a while.
    let caller = host.clone();
    let first = tokio::spawn(async move {
        caller
            .call_tool(
                &ws(),
                &id(),
                "read",
                &json!({ "path": "/workspace/note.txt" }),
            )
            .await
    });
    let mut seen_starting = false;
    for _ in 0..2000 {
        if host.snapshot(&ws()).get("sandboxed").unwrap().state == PluginState::Starting {
            seen_starting = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(seen_starting, "the plugin was never seen starting");
    host.set_workspace_folder(&ws(), Some(b));

    // The call made during the start ends, whatever it got; the plugin then reads the new
    // folder.
    let _ = tokio::time::timeout(Duration::from_secs(180), first)
        .await
        .expect("the call made during the start never ended");
    read_until(&host, "/workspace/note.txt", "from b").await;
}

/// A plugin whose grant does not name `${workspace}` keeps running, its state with it, when
/// the folder changes.
#[tokio::test]
async fn a_folder_change_leaves_a_plugin_not_using_the_workspace_running() {
    let lab = Lab::new();
    let host = lab.host(built_runner());
    for expected in ["1", "2"] {
        let out = host
            .call_tool(&ws(), &id(), "count", &json!({}))
            .await
            .unwrap();
        assert_eq!(out.content, expected);
    }
    let folder = lab.dir.path().join("ws-a");
    std::fs::create_dir_all(&folder).unwrap();
    host.set_workspace_folder(&ws(), Some(folder));
    // A restart would run in the background: give it time to happen, were it to.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        host.snapshot(&ws()).get("sandboxed").unwrap().state,
        PluginState::Running
    );
    let out = host
        .call_tool(&ws(), &id(), "count", &json!({}))
        .await
        .unwrap();
    assert_eq!(
        out.content, "3",
        "not restarted: its in-memory count is kept"
    );
}

/// An answer too long for the host's line limit is refused by the runner for that call only:
/// the plugin keeps running with its state.
#[tokio::test]
async fn an_answer_over_the_line_limit_fails_that_call_and_not_the_plugin() {
    let lab = Lab::new();
    let host = lab.host(built_runner());
    let count = |expected: &'static str| {
        let host = host.clone();
        async move {
            let out = host
                .call_tool(&ws(), &id(), "count", &json!({}))
                .await
                .unwrap();
            assert_eq!(out.content, expected);
        }
    };
    count("1").await;
    let err = host
        .call_tool(
            &ws(),
            &id(),
            "big",
            &json!({ "bytes": papote_core::plugin::mcp::MAX_LINE }),
        )
        .await
        .unwrap_err();
    assert!(
        matches!(&err, PluginError::Remote { code: -32005, message, .. } if message.contains("protocol")),
        "{err:?}"
    );
    assert_eq!(
        host.snapshot(&ws()).get("sandboxed").unwrap().state,
        PluginState::Running
    );
    count("2").await;
}
