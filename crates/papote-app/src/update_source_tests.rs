//! Tests of [`super`]: the key, the feed and what the app resolves. Vetting the addresses and
//! the list is [`papote_core::release_repositories`]'s, tested there.

use super::*;
use papote_core::release_repositories::{REPOSITORIES_FILE, base_url};

/// A list file with no repository in it.
const EMPTY: &str = r#"{ "repositories": [] }"#;

#[test]
fn the_placeholder_and_blanks_are_no_key() {
    assert!(!key_is_set(None));
    assert!(!key_is_set(Some("  ")));
    assert!(!key_is_set(Some(PUBKEY_PLACEHOLDER)));
    assert!(key_is_set(Some(
        "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk="
    )));
}

#[test]
fn the_feed_is_per_channel() {
    let base = base_url(Some("https://releases.example.test/repo/")).unwrap();
    assert_eq!(
        feed_url(&base, UpdateChannel::Stable).unwrap().as_str(),
        "https://releases.example.test/repo/updater/stable/latest.json"
    );
    assert_eq!(
        feed_url(&base, UpdateChannel::Beta).unwrap().as_str(),
        "https://releases.example.test/repo/updater/beta/latest.json"
    );
}

#[test]
fn the_key_is_vetted_before_the_base() {
    assert_eq!(
        resolve(Some("https://r.example.test"), Some(EMPTY), None).unwrap_err(),
        NO_KEY
    );
    assert_eq!(
        resolve(None, Some(EMPTY), Some("key")).unwrap_err(),
        NO_REPOSITORY
    );
    assert_eq!(
        resolve(Some("https://r.example.test"), Some(EMPTY), Some("key")).unwrap(),
        vec!["https://r.example.test".to_string()]
    );
}

#[test]
fn the_list_is_resolved_and_the_override_replaces_it() {
    let file = r#"{ "repositories": ["https://a.test/r", "https://b.test/r"] }"#;
    assert_eq!(
        resolve(None, Some(file), Some("key")).unwrap(),
        vec![
            "https://a.test/r".to_string(),
            "https://b.test/r".to_string()
        ]
    );
    assert_eq!(
        resolve(Some("https://localhost:8443"), Some(file), Some("key")).unwrap(),
        vec!["https://localhost:8443".to_string()]
    );
    assert!(resolve(None, Some("not json"), Some("key")).is_err());
}

#[test]
fn the_build_reads_the_list_only_when_it_is_a_release_build() {
    let list = compiled_list();
    match cfg!(debug_assertions) {
        true => {
            assert_eq!(list, None, "a debug build ignores the list");
            assert_eq!(resolve(None, list, Some("key")).unwrap_err(), NO_REPOSITORY);
        }
        false => assert_eq!(list, Some(REPOSITORIES_FILE)),
    }
}

#[test]
fn the_feed_stays_under_https_whatever_the_base_spelling() {
    for base in [
        "HTTPS://R.example.test/a",
        "https://r.example.test:8443/a b",
    ] {
        let base = base_url(Some(base)).unwrap();
        let feed = feed_url(&base, UpdateChannel::Beta).unwrap();
        assert_eq!(feed.scheme(), "https");
        assert!(feed.path().ends_with("/updater/beta/latest.json"), "{feed}");
        assert_eq!(feed.query(), None);
    }
}

#[test]
fn a_padded_or_shortened_placeholder_is_still_no_key() {
    assert!(!key_is_set(Some(&format!("  {PUBKEY_PLACEHOLDER}\n"))));
    assert!(!key_is_set(Some("SET-ME")));
    assert!(!key_is_set(Some("\t\n")));
    assert_eq!(
        resolve(None, Some(EMPTY), Some("SET-ME: later")).unwrap_err(),
        NO_KEY
    );
}

#[test]
fn the_updater_requires_the_signed_version() {
    // Without it the updater accepts a signature whose trusted comment names no version,
    // so an old signed installer could be served under a newer number.
    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    assert_eq!(
        conf["plugins"]["updater"]["requireSignedVersion"],
        serde_json::Value::Bool(true)
    );
    let unsigned: serde_json::Value =
        serde_json::from_str(include_str!("../tauri.unsigned.conf.json")).unwrap();
    assert!(
        unsigned["plugins"]["updater"].is_null(),
        "the unsigned build overrides it"
    );
}
