//! Tests of [`super`]: vetting an address, the list, its override and the debug build.

use super::*;

/// A list file with no repository in it.
const EMPTY: &str = r#"{ "repositories": [] }"#;

#[test]
fn no_base_is_no_repository() {
    assert_eq!(base_url(None), Err(RepositoryError::NoRepository));
    assert_eq!(base_url(Some(" ")), Err(RepositoryError::NoRepository));
    assert_eq!(RepositoryError::NoRepository.to_string(), NO_REPOSITORY);
}

#[test]
fn the_base_must_be_https_without_query() {
    assert!(base_url(Some("http://releases.example.test")).is_err());
    assert!(base_url(Some("not a url")).is_err());
    assert!(base_url(Some("https://releases.example.test/?x=1")).is_err());
    assert_eq!(
        base_url(Some("https://releases.example.test/papote/")).unwrap(),
        "https://releases.example.test/papote"
    );
}

#[test]
fn every_non_https_or_query_form_of_the_base_is_refused() {
    for bad in [
        "HTTP://releases.example.test",
        "ws://releases.example.test",
        "file:///C:/repo",
        "javascript:alert(1)",
        "https://releases.example.test/?",
        "https://releases.example.test/#",
        "https://releases.example.test/repo#x",
        "//releases.example.test",
        "https://",
        "/",
    ] {
        assert!(base_url(Some(bad)).is_err(), "{bad:?} was accepted");
    }
    assert_eq!(
        base_url(Some("  https://r.example.test///  ")).unwrap(),
        "https://r.example.test"
    );
}

#[test]
fn the_list_is_tried_in_its_order_without_duplicates() {
    let file = r#"{ "repositories": [
        "https://papotelabs.test/releases/",
        "https://192.0.2.7/releases",
        "https://papotelabs.test/releases"
    ] }"#;
    assert_eq!(
        repositories(None, Some(file)).unwrap(),
        vec![
            "https://papotelabs.test/releases".to_string(),
            "https://192.0.2.7/releases".to_string()
        ]
    );
}

#[test]
fn the_override_replaces_the_whole_list() {
    let file = r#"{ "repositories": ["https://papotelabs.test/releases"] }"#;
    assert_eq!(
        repositories(Some("https://localhost:8443"), Some(file)).unwrap(),
        vec!["https://localhost:8443".to_string()]
    );
    assert_eq!(
        repositories(Some("  "), Some(file)).unwrap(),
        vec!["https://papotelabs.test/releases".to_string()],
        "a blank override is no override"
    );
    assert!(repositories(Some("http://localhost:8443"), Some(file)).is_err());
}

#[test]
fn a_debug_build_reads_no_list_but_takes_the_override() {
    assert_eq!(list_for_build(true), None);
    assert_eq!(list_for_build(false), Some(REPOSITORIES_FILE));
    assert_eq!(
        repositories(None, list_for_build(true)),
        Err(RepositoryError::NoRepository)
    );
    assert_eq!(
        repositories(Some("https://localhost:8443"), list_for_build(true)).unwrap(),
        vec!["https://localhost:8443".to_string()]
    );
}

#[test]
fn an_empty_list_is_no_repository() {
    assert_eq!(
        repositories(None, Some(EMPTY)),
        Err(RepositoryError::NoRepository)
    );
    assert_eq!(
        repositories(None, Some(r#"{ "repositories": ["  "] }"#)),
        Err(RepositoryError::NoRepository)
    );
}

#[test]
fn one_bad_entry_fails_the_whole_list() {
    for bad in [
        r#"{ "repositories": ["https://ok.test", "http://plain.test"] }"#,
        r#"{ "repositories": ["https://user:pw@creds.test/releases"] }"#,
        r#"{ "repositories": ["https://user@creds.test/releases"] }"#,
        r#"{ "repositories": ["https://ok.test/?mirror=1"] }"#,
        r#"{ "repositories": "https://ok.test" }"#,
        r#"{ "repositories": ["https://ok.test"], "mirrors": [] }"#,
        r#"{ "repository": ["https://ok.test"] }"#,
        "not json",
    ] {
        let err = repositories(None, Some(bad)).unwrap_err();
        assert_ne!(err, RepositoryError::NoRepository, "{bad}");
    }
}

#[test]
fn the_compiled_list_is_valid() {
    let list = repositories(None, Some(REPOSITORIES_FILE)).unwrap();
    assert!(!list.is_empty());
    for base in &list {
        assert!(base.starts_with("https://"), "{base}");
    }
}
