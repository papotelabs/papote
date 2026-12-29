//! The main window's initialization scripts: the safe-mode flag only in safe mode, and the launch
//! seam carrying the key in its closure, deletable by the shell.

use super::*;

fn key() -> LaunchKey {
    LaunchKey::generate().unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn the_safe_mode_script_runs_only_in_safe_mode() {
    let key = key();
    let normal = scripts(false, &key);
    assert_eq!(normal.len(), 2);
    assert_eq!(normal[0], FREEZE_SCRIPT, "the freeze first");
    assert!(normal.iter().all(|s| !s.contains("__PAPOTE_SAFE_MODE__")));

    let safe = scripts(true, &key);
    assert_eq!(safe, [FREEZE_SCRIPT, SAFE_MODE_SCRIPT, &key.init_script()]);
    assert!(SAFE_MODE_SCRIPT.contains("value: true"));
    assert!(SAFE_MODE_SCRIPT.contains("configurable: false"));
    // Every script checks it is the top window: a plugin's frame gets none of them.
    for script in &safe {
        assert!(script.starts_with("if (window.top === window)"), "{script}");
    }
}

#[test]
fn the_freeze_pins_what_json_stringify_calls_on_the_wire() {
    for pinned in [
        "Object.freeze(Object.prototype);",
        "Object.freeze(JSON);",
        "Object.defineProperty(window, \"JSON\", { value: JSON, writable: false, configurable: false });",
        // Date keeps its own toJSON, Array gets none: neither can be replaced afterwards.
        "Object.defineProperty(Date.prototype, \"toJSON\", { value: Date.prototype.toJSON, writable: false, configurable: false });",
        "Object.defineProperty(Array.prototype, \"toJSON\", { value: undefined, writable: false, configurable: false });",
    ] {
        assert!(FREEZE_SCRIPT.contains(pinned), "{pinned}");
    }
    assert!(FREEZE_SCRIPT.starts_with("if (window.top === window) {"));
}

#[test]
fn the_seam_calls_launch_with_the_key_and_can_be_deleted() {
    let key = key();
    let script = key.init_script();
    let hex = key.0.expose();
    assert!(
        script.contains(&format!("const key = \"{hex}\";")),
        "{script}"
    );
    assert!(script.contains("\"launch\", { key, retry"), "{script}");
    // The commands that repoint the app are on the same object, each with the key.
    for member in [
        "seam.remoteBackendSet = (address, accessKey)",
        "seam.remoteBackendClear = ()",
        "seam.remoteBackendRestart = ()",
    ] {
        assert!(script.contains(member), "{member}");
    }
    for command in [
        "\"remote_backend_set\", { launchKey: key",
        "\"remote_backend_clear\", { launchKey: key",
        "\"remote_backend_restart\", { launchKey: key",
    ] {
        assert!(script.contains(command), "{command}");
    }
    assert!(script.contains("value: seam"));
    assert!(script.contains("Object.freeze(seam)"));
    assert!(
        script.contains("configurable: true"),
        "the shell deletes it"
    );
    assert!(script.contains("writable: false"));
    // The key is in the closure, never on `window`.
    assert!(!script.contains("window.key") && !script.contains("window.__PAPOTE_KEY"));
}

#[test]
fn launch_refuses_a_missing_or_wrong_key() {
    let key = key();
    let hex = key.0.expose().to_owned();
    assert_eq!(key.check(Some(&hex)), Ok(()));
    let mut near = hex.clone();
    near.replace_range(63.., if hex.ends_with('0') { "1" } else { "0" });
    for wrong in [
        None,
        Some(""),
        Some(&hex[..63]),
        Some(near.as_str()),
        Some("x"),
    ] {
        assert_eq!(key.check(wrong), Err(WRONG_KEY.to_owned()), "{wrong:?}");
    }
    let other = self::key();
    assert!(
        other.check(Some(&hex)).is_err(),
        "each start has its own key"
    );
}
