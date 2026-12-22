use super::*;
use crate::MAIN;
use crate::boot_commands::LaunchAnswer;
use crate::mock_ipc::{invoke, window};
use crate::remote::{Env, MemoryKeys};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::test::{mock_builder, mock_context, noop_assets};

const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("papote-remote-cmd-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Sets the `remoteBackend` experimental flag in `dir`, as the server saves it.
fn set_flag(dir: &std::path::Path, on: bool) {
    let flags = papote_core::experimental::ExperimentalFlags {
        remote_backend: on,
        ..Default::default()
    };
    let path = dir.join(papote_core::experimental::FILE_NAME);
    std::fs::write(path, papote_core::experimental::to_text(flags)).unwrap();
}

/// A state with the flag on: the setting is used as set.
fn state(dir: &std::path::Path) -> Arc<RemoteState> {
    set_flag(dir, true);
    state_as_is(dir, Env::default())
}

/// A state over whatever flag file `dir` holds, with `env`.
fn state_as_is(dir: &std::path::Path, env: Env) -> Arc<RemoteState> {
    let remote = Remote::new(dir, Arc::new(MemoryKeys::default()), env);
    let running = remote.resolve_enabled();
    Arc::new(RemoteState { remote, running })
}

fn app(state: Arc<RemoteState>) -> tauri::App<tauri::test::MockRuntime> {
    mock_builder()
        .invoke_handler(tauri::generate_handler![
            remote_backend_get,
            remote_backend_set,
            remote_backend_clear
        ])
        .manage(state)
        .build(mock_context(noop_assets()))
        .unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn set_get_and_clear_never_answer_the_key() {
    let d = dir("flow");
    let app = app(state(&d));
    let main = window(&app, MAIN);
    let got = invoke(&main, "remote_backend_get", json!({})).unwrap();
    assert_eq!(got["active"], "local");
    assert_eq!(got["keySet"], false);
    assert_eq!(got["restartRequired"], false);

    let set = invoke(
        &main,
        "remote_backend_set",
        json!({ "address": "https://example.com:8443", "key": KEY }),
    )
    .unwrap();
    assert_eq!(set["address"], "https://example.com:8443");
    assert_eq!(set["keySet"], true);
    // Saved, not applied: the window still runs on the sidecar until the app restarts.
    assert_eq!(set["active"], "local");
    assert_eq!(set["restartRequired"], true);
    assert!(!set.to_string().contains(KEY));

    // A new address without its key is refused: the saved key never goes to another host.
    let refused = invoke(
        &main,
        "remote_backend_set",
        json!({ "address": "https://other.example" }),
    )
    .unwrap_err();
    assert!(
        refused.to_string().contains("access key again"),
        "{refused}"
    );
    // The address alone, in the same origin, keeps the key.
    let again = invoke(
        &main,
        "remote_backend_set",
        json!({ "address": "HTTPS://Example.com:8443/" }),
    )
    .unwrap();
    assert_eq!(
        (again["address"].clone(), again["keySet"].clone()),
        (json!("https://example.com:8443"), json!(true))
    );

    let cleared = invoke(&main, "remote_backend_clear", json!({})).unwrap();
    assert_eq!(cleared["address"], Value::Null);
    assert_eq!(cleared["keySet"], false);
    assert_eq!(cleared["restartRequired"], false);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn with_the_flag_off_a_saved_or_environment_remote_is_ignored_and_the_status_says_so() {
    let d = dir("flag-off");
    let key_file = d.join("key.txt");
    std::fs::write(&key_file, KEY).unwrap();
    let env = Env {
        url: Some("https://env.example".into()),
        key_file: Some(key_file),
    };
    // No file: the flag is off. The environment's remote is set aside, the sidecar runs.
    let state = state_as_is(&d, env);
    assert!(state.remote.set_aside());
    assert_eq!(state.running, Resolved::Local);
    let shown = status(&state);
    assert_eq!((shown.enabled, shown.active), (false, Active::Local));
    assert!(!shown.restart_required);

    // Preparing it still works; with the flag off the next start is the same, no restart.
    let app = app(state.clone());
    let main = window(&app, MAIN);
    let set = invoke(
        &main,
        "remote_backend_set",
        json!({ "address": "https://example.com:8443", "key": KEY }),
    )
    .unwrap();
    assert_eq!(set["address"], "https://example.com:8443");
    assert_eq!(
        (set["enabled"].clone(), set["restartRequired"].clone()),
        (json!(false), json!(false))
    );
    let got = invoke(&main, "remote_backend_get", json!({})).unwrap();
    assert_eq!(
        (got["active"].clone(), got["enabled"].clone()),
        (json!("local"), json!(false))
    );

    // Turned on, the next start would connect: a restart is required, the window is unchanged.
    set_flag(&d, true);
    let got = invoke(&main, "remote_backend_get", json!({})).unwrap();
    assert_eq!(
        (got["enabled"].clone(), got["restartRequired"].clone()),
        (json!(true), json!(true))
    );
    assert_eq!(got["active"], "local");
    // Explicitly off again, and the clear leaves nothing to restart for.
    set_flag(&d, false);
    let cleared = invoke(&main, "remote_backend_clear", json!({})).unwrap();
    assert_eq!(cleared["restartRequired"], false);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_remote_started_with_the_flag_on_runs_on_after_the_flag_is_turned_off_until_restart() {
    let d = dir("flag-on-then-off");
    set_flag(&d, true);
    let remote = Remote::new(&d, Arc::new(MemoryKeys::default()), Env::default());
    remote
        .save(
            &crate::remote_address::parse_address("https://example.com").unwrap(),
            Some(&crate::remote_address::AccessKey::parse(KEY).unwrap()),
        )
        .unwrap();
    let running = remote.resolve_enabled();
    assert!(matches!(running, Resolved::Remote { .. }));
    let state = RemoteState { remote, running };
    let on = status(&state);
    assert_eq!(
        (on.enabled, on.active, on.restart_required),
        (true, Active::Saved, false)
    );
    set_flag(&d, false);
    let off = status(&state);
    assert_eq!(
        (off.enabled, off.active, off.restart_required),
        (false, Active::Saved, true)
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn bad_input_is_refused_before_anything_is_saved_and_the_refusal_holds_no_key() {
    let d = dir("bad");
    let app = app(state(&d));
    let main = window(&app, MAIN);
    for args in [
        json!({ "address": "http://example.com", "key": KEY }),
        json!({ "address": format!("https://{KEY}@example.com"), "key": KEY }),
        json!({ "address": "https://example.com", "key": KEY.to_uppercase() }),
        json!({ "address": "https://example.com", "key": "abc" }),
        json!({ "address": "https://example.com" }),
        json!({ "address": "https://example.com:0", "key": KEY }),
    ] {
        let err = invoke(&main, "remote_backend_set", args.clone()).unwrap_err();
        assert!(
            !err.to_string().to_lowercase().contains(KEY),
            "{args}: {err}"
        );
    }
    let got = invoke(&main, "remote_backend_get", json!({})).unwrap();
    assert_eq!(
        (got["address"].clone(), got["keySet"].clone()),
        (Value::Null, json!(false))
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn only_the_main_window_may_change_the_setting() {
    let d = dir("window");
    let app = app(state(&d));
    let other = window(&app, "plugin");
    for (cmd, args) in [
        ("remote_backend_get", json!({})),
        (
            "remote_backend_set",
            json!({ "address": "https://example.com", "key": KEY }),
        ),
        ("remote_backend_clear", json!({})),
    ] {
        let err = invoke(&other, cmd, args).unwrap_err();
        assert!(err.to_string().contains("main window"), "{cmd}: {err}");
    }
    let got = invoke(&window(&app, MAIN), "remote_backend_get", json!({})).unwrap();
    assert_eq!(got["address"], Value::Null);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_launch_of_a_remote_backend_is_its_wss_address_and_key_and_hides_the_key_from_debug() {
    let remote = Resolved::Remote {
        address: crate::remote_address::parse_address("https://Example.com:8443/").unwrap(),
        key: crate::remote_address::AccessKey::parse(KEY).unwrap(),
        source: Source::Saved,
    };
    let answer = LaunchAnswer::remote(&remote).unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(&answer).unwrap(),
        json!({ "url": "wss://example.com:8443", "token": KEY })
    );
    assert!(!format!("{answer:?}").contains(KEY));
    assert!(LaunchAnswer::remote(&Resolved::Local).is_none());
    let broken = LaunchAnswer::remote(&Resolved::Broken("no key".into())).unwrap();
    assert_eq!(broken.unwrap_err(), "no key");
}
