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
        concat!("w", "s://releases.example.test"),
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

#[test]
fn the_compiled_list_names_github_releases_for_the_installers() {
    let built = sources(None, None, Some(REPOSITORIES_FILE)).unwrap();
    assert_eq!(
        built.repositories,
        vec!["https://papotelabs.github.io/releases".to_string()]
    );
    assert_eq!(
        built.installers.as_deref(),
        Some("https://github.com/papotelabs/papote/releases/download/")
    );
}

/// A list with one repository and `installers` as given (raw JSON, or nothing).
fn with_installers(installers: Option<&str>) -> String {
    let field = installers.map_or(String::new(), |i| format!(r#", "installers": {i}"#));
    format!(r#"{{ "repositories": ["https://r.example.test"]{field} }}"#)
}

#[test]
fn the_installers_prefix_is_optional() {
    let without = sources(None, None, Some(&with_installers(None))).unwrap();
    assert_eq!(without.installers, None);
    assert_eq!(
        without,
        ReleaseSources::from(vec!["https://r.example.test".to_string()])
    );
    let blank = sources(None, None, Some(&with_installers(Some(r#""  ""#)))).unwrap();
    assert_eq!(blank.installers, None);
    let given = sources(
        None,
        None,
        Some(&with_installers(Some(r#""https://Dl.example.test/x/""#))),
    )
    .unwrap();
    assert_eq!(
        given.installers.as_deref(),
        Some("https://dl.example.test/x/")
    );
}

#[test]
fn a_bad_installers_prefix_fails_the_sources_but_not_the_repositories() {
    for bad in [
        r#""http://dl.example.test/x/""#,
        r#""https://dl.example.test/x""#,
        r#""https://dl.example.test/x/?a=1""#,
        r#""https://dl.example.test/x/#v""#,
        r#""https://user:pw@dl.example.test/x/""#,
        r#""https://user@dl.example.test/x/""#,
        r#""not a url/""#,
        r#""file:///C:/installers/""#,
        r#"["https://dl.example.test/x/"]"#,
    ] {
        let list = with_installers(Some(bad));
        let err = sources(None, None, Some(&list)).unwrap_err();
        assert_ne!(err, RepositoryError::NoRepository, "{bad}");
        if bad.starts_with('"') {
            assert!(
                matches!(err, RepositoryError::BadInstallers { .. }),
                "{bad}: {err}"
            );
            // The server reads only the repositories.
            assert_eq!(
                repositories(None, Some(&list)).unwrap(),
                vec!["https://r.example.test".to_string()]
            );
        }
    }
}

#[test]
fn the_installers_prefix_must_end_with_a_slash() {
    assert!(installers_prefix("https://github.com/o/r/releases/download").is_err());
    assert_eq!(
        installers_prefix(" https://github.com/o/r/releases/download/ ").unwrap(),
        "https://github.com/o/r/releases/download/"
    );
}

#[test]
fn the_override_replaces_the_installers_prefix_too() {
    let list = with_installers(Some(r#""https://dl.example.test/x/""#));
    let test_build = sources(Some("https://localhost:8443"), None, Some(&list)).unwrap();
    assert_eq!(
        test_build,
        ReleaseSources::from(vec!["https://localhost:8443".to_string()]),
        "the list's prefix does not leak into a test build"
    );
    let with_prefix = sources(
        Some("https://localhost:8443"),
        Some("https://localhost:8444/download/"),
        Some(&list),
    )
    .unwrap();
    assert_eq!(
        with_prefix.installers.as_deref(),
        Some("https://localhost:8444/download/")
    );
    assert!(
        sources(
            Some("https://localhost:8443"),
            Some("http://localhost:8444/"),
            None
        )
        .is_err()
    );
    assert_eq!(
        sources(Some("https://localhost:8443"), Some(" "), None)
            .unwrap()
            .installers,
        None
    );
}

#[test]
fn an_installers_override_without_the_repository_override_is_refused() {
    let list = with_installers(None);
    assert_eq!(
        sources(None, Some("https://dl.example.test/x/"), Some(&list)),
        Err(RepositoryError::InstallersWithoutRepository)
    );
    assert_eq!(
        sources(None, Some("https://dl.example.test/x/"), None),
        Err(RepositoryError::InstallersWithoutRepository)
    );
}

#[test]
fn a_debug_build_has_no_installers_prefix_without_the_override() {
    assert_eq!(
        sources(None, None, list_for_build(true)),
        Err(RepositoryError::NoRepository)
    );
}

#[test]
fn an_installers_prefix_overlapping_a_repository_is_refused() {
    for (repository, installers) in [
        (
            "https://r.example.test/releases",
            "https://r.example.test/releases/gh/",
        ),
        ("https://r.example.test/releases", "https://r.example.test/"),
        (
            "https://r.example.test/releases/",
            "https://r.example.test/releases/",
        ),
        ("https://r.example.test", "https://r.example.test/download/"),
    ] {
        let list =
            format!(r#"{{ "repositories": ["{repository}"], "installers": "{installers}" }}"#);
        let err = sources(None, None, Some(&list)).unwrap_err();
        assert!(
            matches!(err, RepositoryError::InstallersOverlap { .. }),
            "{repository} {installers}: {err}"
        );
    }
    assert!(matches!(
        sources(
            Some("https://localhost:8443/repo"),
            Some("https://localhost:8443/repo/targets/"),
            None
        ),
        Err(RepositoryError::InstallersOverlap { .. })
    ));
    // Same host, side by side; or another port: no overlap.
    for (repository, installers) in [
        (
            "https://r.example.test/releases",
            "https://r.example.test/releases-gh/",
        ),
        (
            "https://r.example.test/releases",
            "https://r.example.test:8443/releases/",
        ),
        (
            "https://papotelabs.github.io/releases",
            "https://github.com/papotelabs/papote/releases/download/",
        ),
    ] {
        let list =
            format!(r#"{{ "repositories": ["{repository}"], "installers": "{installers}" }}"#);
        assert!(
            sources(None, None, Some(&list)).is_ok(),
            "{repository} {installers}"
        );
    }
}

const GITHUB: &str = "https://github.com/papotelabs/papote/releases/download/";

fn asset(text: &str) -> Result<(), AssetError> {
    check_release_asset(&Url::parse(text).unwrap(), GITHUB, "0.1.13")
}

#[test]
fn the_release_asset_rule_takes_exactly_the_versions_installer() {
    assert_eq!(
        asset(
            "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe"
        ),
        Ok(())
    );
    for (bad, why) in [
        (
            "https://github.com/evil/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe",
            AssetError::Outside,
        ),
        (
            "http://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe",
            AssetError::Outside,
        ),
        (
            "https://u@github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe",
            AssetError::Credentials,
        ),
        (
            "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe?a",
            AssetError::QueryOrFragment,
        ),
        (
            "https://github.com/papotelabs/papote/releases/download/v0.1.13/x/Papote_0.1.13_x64-setup.exe",
            AssetError::Layout,
        ),
        (
            "https://github.com/papotelabs/papote/releases/download/v0.1.13%2FPapote_0.1.13_x64-setup.exe",
            AssetError::Layout,
        ),
        (
            "https://github.com/papotelabs/papote/releases/download/v0.1.12/Papote_0.1.13_x64-setup.exe",
            AssetError::OtherVersion,
        ),
        (
            "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.130_x64-setup.exe",
            AssetError::OtherFile,
        ),
        (
            "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_",
            AssetError::OtherFile,
        ),
        (
            "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_a%5cb.exe",
            AssetError::OtherFile,
        ),
    ] {
        assert_eq!(asset(bad), Err(why), "{bad}");
    }
}

#[test]
fn the_release_asset_builder_writes_only_what_the_rule_takes() {
    assert_eq!(
        release_asset_url(GITHUB, "0.2.0-beta.1", "Papote_0.2.0-beta.1_x64-setup.exe")
            .unwrap()
            .as_str(),
        "https://github.com/papotelabs/papote/releases/download/v0.2.0-beta.1/Papote_0.2.0-beta.1_x64-setup.exe"
    );
    for file in [
        "Papote 0.1.13_x64-setup.exe",
        "Papote_0.1.12_x64-setup.exe",
        "papote_0.1.13_x64-setup.exe",
        "Papote_0.1.13_a/b.exe",
        "Papote_0.1.13_a%2Fb.exe",
    ] {
        assert_eq!(
            release_asset_url(GITHUB, "0.1.13", file),
            Err(AssetError::OtherFile),
            "{file}"
        );
    }
    assert_eq!(
        release_asset_url(GITHUB, "0.1/13", "Papote_0.1/13_x.exe"),
        Err(AssetError::OtherFile)
    );
}

#[test]
fn the_prefix_path_must_end_with_a_slash_whatever_the_text() {
    assert!(installers_prefix("https://dl.example.test/x").is_err());
    assert_eq!(
        installers_prefix("https://dl.example.test").unwrap(),
        "https://dl.example.test/"
    );
}
