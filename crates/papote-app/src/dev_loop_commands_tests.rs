//! The dev loop's commands as the shell calls them: refused to any window but the main one,
//! and refused outside the loop. Nothing here exits the app or opens a file.

use super::*;
use crate::MAIN;
use crate::mock_ipc::{invoke, window};
use serde_json::json;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};

fn app(dev_loop: DevLoop) -> tauri::App<MockRuntime> {
    mock_builder()
        .plugin(tauri_plugin_opener::init())
        .manage(dev_loop)
        .invoke_handler(tauri::generate_handler![
            dev_loop_status,
            dev_restart,
            dev_open_build_log
        ])
        .build(mock_context(noop_assets()))
        .unwrap_or_else(|e| panic!("{e}"))
}

fn active(dir: &Path, failed: bool) -> DevLoop {
    let log = dir.join("build.log");
    std::fs::write(&log, "\u{1b}[31merror\u{1b}[0m: it broke\n").unwrap_or_default();
    DevLoop {
        request: Some(dir.join("missing-folder").join("request")),
        build_failed_log: failed.then_some(log),
        first_error: Arc::default(),
    }
}

#[test]
fn only_the_main_window_may_use_them() {
    let app = app(DevLoop::default());
    let other = window(&app, "plugin-view");
    for (cmd, what) in [
        ("dev_loop_status", "follow Papote's dev loop"),
        ("dev_restart", "restart Papote"),
        ("dev_open_build_log", "open the build log"),
    ] {
        assert_eq!(
            invoke(&other, cmd, json!({})),
            Err(json!(format!("Only Papote's main window may {what}."))),
            "{cmd}"
        );
    }
}

#[test]
fn outside_the_loop_nothing_restarts_and_no_log_opens() {
    let app = app(DevLoop::default());
    let main = window(&app, MAIN);
    assert_eq!(
        invoke(&main, "dev_loop_status", json!({})),
        Ok(json!({ "active": false }))
    );
    assert_eq!(
        invoke(&main, "dev_restart", json!({})),
        Err(json!(NOT_ACTIVE))
    );
    assert_eq!(
        invoke(&main, "dev_open_build_log", json!({})),
        Err(json!(
            "Papote is not running in its dev loop, so there is no build log."
        ))
    );
}

#[test]
fn in_the_loop_the_status_tells_the_failed_build_and_an_unwritable_request_keeps_the_app() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let app = app(active(dir.path(), true));
    let main = window(&app, MAIN);
    let status = invoke(&main, "dev_loop_status", json!({})).unwrap_or_default();
    assert_eq!(status["active"], true);
    assert_eq!(status["firstError"], "error: it broke");
    // The request's folder does not exist: the write fails, and the app does not exit.
    let refused = invoke(&main, "dev_restart", json!({}));
    let message = refused.err().unwrap_or_default();
    assert!(
        message
            .as_str()
            .is_some_and(|m| m.starts_with("The restart request ")),
        "{message}"
    );

    let app = self::app(active(dir.path(), false));
    let main = window(&app, MAIN);
    assert_eq!(
        invoke(&main, "dev_open_build_log", json!({})),
        Err(json!(
            "The last rebuild did not fail, so there is no build log to open."
        ))
    );
}
