//! The `update_*` commands as the shell calls them: the main window only, nothing while the
//! `updates` flag is off, and each refusal of a move the state does not allow. No call here
//! reaches the network or installs.

use super::*;
use crate::mock_ipc::{invoke, window};
use crate::update_commands::*;
use serde_json::{Value, json};
use tauri::test::{mock_builder, mock_context, noop_assets};

const COMMANDS: [&str; 7] = [
    "update_status",
    "update_check",
    "update_download",
    "update_cancel",
    "update_install",
    "update_settings_get",
    "update_settings_set",
];

fn app(updates: Updates) -> tauri::App<MockRuntime> {
    mock_builder()
        .manage(updates)
        .invoke_handler(tauri::generate_handler![
            update_status,
            update_check,
            update_download,
            update_cancel,
            update_install,
            update_settings_get,
            update_settings_set,
        ])
        .build(mock_context(noop_assets()))
        .unwrap()
}

fn args(cmd: &str) -> Value {
    if cmd == "update_settings_set" {
        json!({ "settings": { "channel": "beta", "check": "manual", "install": "on-quit" } })
    } else {
        json!({})
    }
}

#[test]
fn another_window_is_refused_every_command() {
    let dir = Dir::new("cmd-window");
    let app = app(configured(&dir));
    let other = window(&app, "settings-popup");
    for cmd in COMMANDS {
        assert_eq!(
            invoke(&other, cmd, args(cmd)),
            Err(json!(
                "Only Papote's main window may manage Papote's updates."
            )),
            "{cmd}"
        );
    }
}

#[test]
fn every_command_is_refused_while_the_flag_is_off() {
    let dir = Dir::new("cmd-off");
    updates_flag_off(&dir.0);
    let (u, _) = Updates::new(
        "0.1.0".into(),
        &dir.0,
        Ok(vec![BASE.into()].into()),
        sidecar(),
        "main",
    );
    let app = app(u);
    let main = window(&app, crate::MAIN);
    for cmd in COMMANDS {
        let refused = invoke(&main, cmd, args(cmd)).expect_err(cmd);
        assert!(
            refused
                .as_str()
                .is_some_and(|m| m.contains("Settings › Experimental")),
            "{cmd}: {refused}"
        );
    }
}

#[test]
fn with_the_flag_on_each_answers_or_refuses_by_the_state() {
    let dir = Dir::new("cmd-on");
    let app = app(configured(&dir));
    let main = window(&app, crate::MAIN);
    let status = invoke(&main, "update_status", json!({})).unwrap();
    assert_eq!(status["state"]["kind"], "idle", "{status}");
    assert_eq!(status["version"], "0.1.0");

    assert_eq!(
        invoke(&main, "update_download", json!({})),
        Err(json!(crate::update_state::NOTHING_TO_DOWNLOAD))
    );
    assert_eq!(
        invoke(&main, "update_install", json!({})),
        Err(json!(NOTHING_TO_INSTALL))
    );
    let cancelled = invoke(&main, "update_cancel", json!({})).unwrap();
    assert_eq!(cancelled["state"]["kind"], "idle");

    let saved = invoke(&main, "update_settings_set", args("update_settings_set")).unwrap();
    assert_eq!(saved["channel"], "beta");
    assert_eq!(invoke(&main, "update_settings_get", json!({})), Ok(saved));

    // Malformed settings never reach the updater.
    for bad in [
        json!({}),
        json!({ "settings": "beta" }),
        json!({ "settings": { "channel": "nightly" } }),
        json!({ "settings": { "install": 1 } }),
    ] {
        assert!(
            invoke(&main, "update_settings_set", bad.clone()).is_err(),
            "{bad}"
        );
    }
    assert_eq!(
        invoke(&main, "update_settings_get", json!({})).unwrap()["channel"],
        "beta"
    );
}
