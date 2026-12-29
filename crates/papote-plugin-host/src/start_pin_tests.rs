//! The digest a grant pins: a wasm component's own, or one over the files a native backend runs.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use papote_core::plugin::manifest::parse;
use serde_json::json;

fn native(dir: &Path, run: serde_json::Value) -> Manifest {
    let m = json!({ "id": "pinned", "name": "Pinned", "version": "1.0.0", "api": 1,
        "power": true, "backend": { "kind": "native", "run": run },
        "permissions": { "programs": { "always": ["node"] } } });
    std::fs::write(dir.join("plugin.json"), m.to_string()).unwrap();
    parse(&m.to_string()).unwrap()
}

#[test]
fn a_native_digest_covers_the_program_and_each_file_argument() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::fs::write(d.join("main.mjs"), b"one").unwrap();
    std::fs::write(d.join("lib.mjs"), b"lib").unwrap();
    let m = native(d, json!(["node", "main.mjs", "--flag", "lib.mjs"]));
    let first = native_digest(d, &m).unwrap().unwrap();
    assert_eq!(backend_digest(d, &m).unwrap(), Some(first.clone()));

    // Either file changed changes the digest.
    std::fs::write(d.join("lib.mjs"), b"lib2").unwrap();
    let second = native_digest(d, &m).unwrap().unwrap();
    assert_ne!(first, second);
    std::fs::write(d.join("main.mjs"), b"two").unwrap();
    assert_ne!(native_digest(d, &m).unwrap().unwrap(), second);

    // A program of the plugin's own is pinned as well.
    std::fs::write(d.join("tool"), b"bin").unwrap();
    let own = native(d, json!(["./tool"]));
    assert!(native_digest(d, &own).unwrap().is_some());
}

#[test]
fn a_native_backend_that_runs_no_file_of_its_own_has_no_digest() {
    let dir = tempfile::tempdir().unwrap();
    let m = native(dir.path(), json!(["node", "-e", "1"]));
    assert_eq!(native_digest(dir.path(), &m).unwrap(), None);
}

#[test]
fn a_missing_program_file_is_an_error_not_an_empty_digest() {
    let dir = tempfile::tempdir().unwrap();
    let m = native(dir.path(), json!(["./tool"]));
    let err = native_digest(dir.path(), &m).unwrap_err();
    assert!(err.contains("cannot read its backend file"), "{err}");
}

#[test]
fn the_refusal_says_how_to_accept_the_change() {
    let err = changed_since_recorded("component", "aa", Some("bb"));
    assert!(err.contains("sha256 aa then, sha256 bb now"), "{err}");
    assert!(err.contains("Reload it in Settings › Plugins"), "{err}");
    assert!(err.contains("update it"), "{err}");
    let none = changed_since_recorded("backend files", "aa", None);
    assert!(none.contains("names no file of its own to run"), "{none}");
}
