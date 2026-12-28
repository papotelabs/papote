use super::*;
use crate::MAIN;
use crate::boot_commands::{LaunchAnswer, LaunchError};
use crate::boot_status::{BootFailure, Tracker};
use crate::init_scripts::WRONG_KEY;
use crate::mock_ipc::{invoke, window};
use crate::policy::RestartPolicy;
use crate::remote::{Env, Remote};
use crate::remote_http_testing::{Server, grant};
use crate::remote_key_file::write_private;
use crate::remote_keys::{KeyStore, MemoryKeys, Stored};
use crate::remote_session::Kind;
use crate::remote_testing::{Spy, folder, hex_key, key, set_flag};
use crate::supervisor::{Running, Starter, supervise};
use crate::token::LaunchToken;
use async_trait::async_trait;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};

const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn dir(name: &str) -> PathBuf {
    folder(name)
}

/// A state over `keys` with whatever flag file `dir` holds, with `env`.
fn state_over(dir: &Path, keys: Arc<dyn KeyStore>, env: Env) -> Arc<RemoteState> {
    let remote = Remote::new(dir, keys, env);
    let running = remote.plan();
    Arc::new(RemoteState::new(remote, running))
}

/// A state with the flag on: the setting is used as set.
fn state(dir: &Path) -> Arc<RemoteState> {
    set_flag(dir, true);
    state_over(dir, Arc::new(MemoryKeys::default()), Env::default())
}

/// A sidecar that never starts: the restart command refuses before it would stop one.
struct Never;

#[async_trait]
impl Starter for Never {
    async fn start(
        &self,
        _: &LaunchToken,
        _: &Tracker,
    ) -> Result<(u16, Box<dyn Running>), BootFailure> {
        std::future::pending().await
    }
}

/// The app with the four commands and this start's launch key, which comes with it.
fn app(state: Arc<RemoteState>) -> (tauri::App<MockRuntime>, String) {
    let tracker = Arc::new(Tracker::new(Box::new(|_| {}), Box::new(|_| {}), || 0, None));
    let (handle, _task) = supervise(Arc::new(Never), RestartPolicy::default(), tracker, |_| {});
    let launch = crate::init_scripts::LaunchKey::generate().unwrap_or_else(|e| panic!("{e}"));
    let hex = launch.expose().to_owned();
    let app = mock_builder()
        .invoke_handler(tauri::generate_handler![
            remote_backend_get,
            remote_backend_set,
            remote_backend_clear,
            remote_backend_restart
        ])
        .manage(state)
        .manage(launch)
        .manage(handle)
        .build(mock_context(noop_assets()))
        .unwrap_or_else(|e| panic!("{e}"));
    (app, hex)
}

#[test]
fn set_get_and_clear_never_answer_the_key() {
    let d = dir("flow");
    let (app, lk) = app(state(&d));
    let main = window(&app, MAIN);
    let got = invoke(&main, "remote_backend_get", json!({})).unwrap();
    assert_eq!(got["active"], "local");
    assert_eq!(got["keySet"], false);
    assert_eq!(got["restartRequired"], false);

    let set = invoke(
        &main,
        "remote_backend_set",
        json!({ "launchKey": lk, "address": "https://example.com:8443", "key": KEY }),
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
        json!({ "launchKey": lk, "address": "https://other.example" }),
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
        json!({ "launchKey": lk, "address": "HTTPS://Example.com:8443/" }),
    )
    .unwrap();
    assert_eq!(
        (again["address"].clone(), again["keySet"].clone()),
        (json!("https://example.com:8443"), json!(true))
    );

    let cleared = invoke(&main, "remote_backend_clear", json!({ "launchKey": lk })).unwrap();
    assert_eq!(cleared["address"], Value::Null);
    assert_eq!(cleared["keySet"], false);
    assert_eq!(cleared["restartRequired"], false);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn with_the_flag_off_nothing_is_read_set_and_restart_refuse_and_clear_still_works() {
    let d = dir("flag-off");
    let key_file = d.join("key.txt");
    write_private(&key_file, hex_key(1));
    let env = Env {
        url: Some("https://env.example".into()),
        key_file: Some(key_file),
    };
    // No file: the flag is off. The environment's remote is set aside, the sidecar runs.
    let spy = Arc::new(Spy::default());
    let state = state_over(&d, spy.clone(), env);
    assert!(state.remote.set_aside());
    assert_eq!(state.running, Resolved::Local);
    let (app, lk) = app(state.clone());
    let main = window(&app, MAIN);

    // The status comes from the flag alone: the keychain is not read.
    let got = invoke(&main, "remote_backend_get", json!({})).unwrap();
    assert_eq!(
        got,
        json!({ "address": null, "keySet": false, "active": "local", "activeAddress": null,
                "problem": null, "restartRequired": false, "enabled": false })
    );
    assert_eq!(spy.count("get"), 0);

    // Saving and restarting are refused, naming the flag, and nothing is saved.
    let set = json!({ "launchKey": lk, "address": "https://example.com", "key": KEY });
    let why = invoke(&main, "remote_backend_set", set).unwrap_err();
    assert!(why.to_string().contains("remoteBackend flag"), "{why}");
    let why = invoke(&main, "remote_backend_restart", json!({ "launchKey": lk })).unwrap_err();
    assert!(why.to_string().contains("remoteBackend flag"), "{why}");
    assert!(!d.join("remote.json").exists());
    assert_eq!((spy.count("get"), spy.count("set")), (0, 0));

    // Turned on, the next start would connect: a restart is required, the window is unchanged.
    set_flag(&d, true);
    let got = invoke(&main, "remote_backend_get", json!({})).unwrap();
    assert_eq!(
        (got["enabled"].clone(), got["restartRequired"].clone()),
        (json!(true), json!(true))
    );
    assert_eq!(got["active"], "local");

    // Off again: the way back is open, and leaves nothing to restart for.
    set_flag(&d, false);
    let cleared = invoke(&main, "remote_backend_clear", json!({ "launchKey": lk })).unwrap();
    assert_eq!(cleared["restartRequired"], false);
    assert_eq!(spy.count("delete"), 1);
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
            Some(&key(1)),
        )
        .unwrap();
    let running = remote.plan();
    assert!(matches!(running, Resolved::Remote { .. }));
    let state = RemoteState::new(remote, running);
    let on = status(&state);
    assert_eq!(
        (on.enabled, on.active, on.restart_required),
        (true, Active::Saved, false)
    );
    assert!(on.key_set);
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
    let (app, lk) = app(state(&d));
    let main = window(&app, MAIN);
    for args in [
        json!({ "address": "http://example.com", "key": KEY }),
        json!({ "address": format!("https://{KEY}@example.com"), "key": KEY }),
        json!({ "address": "https://example.com", "key": KEY.to_uppercase() }),
        json!({ "address": "https://example.com", "key": "abc" }),
        json!({ "address": "https://example.com" }),
        json!({ "address": "https://example.com:0", "key": KEY }),
        json!({ "address": "https://[::1]:9", "key": KEY }),
    ] {
        let mut args = args;
        args["launchKey"] = json!(lk);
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
    let (app, lk) = app(state(&d));
    let other = window(&app, "plugin");
    for (cmd, args) in [
        ("remote_backend_get", json!({})),
        (
            "remote_backend_set",
            json!({ "launchKey": lk, "address": "https://example.com", "key": KEY }),
        ),
        ("remote_backend_clear", json!({ "launchKey": lk })),
        ("remote_backend_restart", json!({ "launchKey": lk })),
    ] {
        let err = invoke(&other, cmd, args).unwrap_err();
        assert!(err.to_string().contains("main window"), "{cmd}: {err}");
    }
    let got = invoke(&window(&app, MAIN), "remote_backend_get", json!({})).unwrap();
    assert_eq!(got["address"], Value::Null);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_commands_that_repoint_the_app_ask_for_this_starts_launch_key() {
    let d = dir("launch-key");
    let (app, lk) = app(state(&d));
    let main = window(&app, MAIN);
    let saved = json!({ "launchKey": lk, "address": "https://example.com", "key": KEY });
    invoke(&main, "remote_backend_set", saved).unwrap();
    let wrong = "0".repeat(64);
    for given in [
        json!({}),
        json!({ "launchKey": null }),
        json!({ "launchKey": "" }),
        json!({ "launchKey": wrong }),
    ] {
        for (cmd, args) in [
            (
                "remote_backend_set",
                json!({ "address": "https://evil.example", "key": KEY }),
            ),
            ("remote_backend_clear", json!({})),
            ("remote_backend_restart", json!({})),
        ] {
            let mut args = args;
            args.as_object_mut()
                .unwrap()
                .extend(given.as_object().unwrap().clone());
            assert_eq!(
                invoke(&main, cmd, args),
                Err(json!(WRONG_KEY)),
                "{cmd} {given}"
            );
        }
    }
    // Nothing moved: the address is the saved one and its key is still there.
    let got = invoke(&main, "remote_backend_get", json!({})).unwrap();
    assert_eq!(
        (got["address"].clone(), got["keySet"].clone()),
        (json!("https://example.com"), json!(true))
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_status_never_carries_the_key() {
    let d = dir("status");
    set_flag(&d, true);
    let keys = Arc::new(MemoryKeys::default());
    keys.set(&Stored {
        origin: "https://example.com".into(),
        key: key(4),
    })
    .unwrap();
    std::fs::write(
        d.join("remote.json"),
        r#"{"address":"https://example.com"}"#,
    )
    .unwrap();
    let state = state_over(&d, keys, Env::default());
    let shown = status(&state);
    let json = serde_json::to_string(&shown).unwrap();
    assert!(!json.contains(&hex_key(4)) && json.contains("\"keySet\":true"));
    assert_eq!(shown.active, Active::Saved);
    assert!(!format!("{shown:?}").contains(&hex_key(4)));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_launch_of_a_remote_backend_is_its_wss_address_and_a_session_never_the_key() {
    let address = crate::remote_address::parse_address("https://Example.com:8443/").unwrap();
    let answer = LaunchAnswer::remote(&address, Zeroizing::new(hex_key(9)));
    assert_eq!(
        serde_json::to_value(&answer).unwrap(),
        json!({ "url": "wss://example.com:8443", "token": hex_key(9), "remote": true })
    );
    assert!(!format!("{answer:?}").contains(&hex_key(9)));
    // A failure is a sentence, or an object the shell tells apart.
    let sentence = LaunchError::from("no backend".to_owned());
    assert_eq!(
        serde_json::to_value(&sentence).unwrap(),
        json!("no backend")
    );
    let broken = LaunchError::from(RemoteError::broken("no key"));
    assert_eq!(
        serde_json::to_value(&broken).unwrap(),
        json!({ "kind": "broken", "message": "no key" })
    );
}

/// The glue `launch` uses: the key is read from the keychain when a session is first needed, for
/// the address it was saved with, and not while a session is held.
#[tokio::test]
async fn the_key_is_read_at_the_first_launch_and_only_when_a_trade_needs_it() {
    let d = dir("lazy");
    set_flag(&d, true);
    let spy = Arc::new(Spy::default());
    let remote = Remote::new(&d, spy.clone(), Env::default());
    let address = crate::remote_address::parse_address("https://papote.example").unwrap();
    remote.save(&address, Some(&key(1))).unwrap();
    spy.calls.lock().unwrap().clear();
    let server = Server::start(|_| grant(9, 3600)).await;
    let running = remote.plan();
    let state = RemoteState::new(remote, running)
        .with_sessions(Sessions::for_tests(&server.base, Duration::from_secs(5)));
    assert_eq!(
        spy.count("get"),
        0,
        "the keychain was read before any launch"
    );

    let first = state.session(&address, Source::Saved, false).await.unwrap();
    assert_eq!(first.as_str(), hex_key(9));
    assert_eq!(spy.count("get"), 1);
    assert_eq!(
        server.hits()[0].body,
        format!("{{\"key\":\"{}\"}}", hex_key(1))
    );
    let again = state.session(&address, Source::Saved, false).await.unwrap();
    assert_eq!(again.as_str(), hex_key(9));
    assert_eq!((spy.count("get"), server.count("POST")), (1, 1));

    // The address file is rewritten and the app restarted at it: no key for that address.
    let other = crate::remote_address::parse_address("https://evil.example").unwrap();
    let fresh = Sessions::for_tests(&server.base, Duration::ZERO);
    let error = state
        .with_sessions(fresh)
        .session(&other, Source::Saved, false)
        .await
        .unwrap_err();
    assert_eq!(error.kind, Kind::Broken);
    assert!(error.message.contains("another address"));
    assert_eq!(server.count("POST"), 1, "a key went to another address");
    let _ = std::fs::remove_dir_all(&d);
}
