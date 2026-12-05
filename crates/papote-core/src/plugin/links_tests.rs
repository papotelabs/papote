//! The checks of a link and of an owner's answer, alone.

use super::*;

fn dev() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

#[test]
fn a_scheme_is_lowercase_and_not_the_cores() {
    assert_eq!(scheme_of("file:src/a.rs#1-2"), Ok("file"));
    assert_eq!(scheme_of("x-y.z+1:"), Ok("x-y.z+1"));
    for bad in [
        "",
        "file",
        ":a",
        "File:a",
        "1x:a",
        "show:x",
        "papote:settings",
        "conversation:c_1",
        "a b:c",
    ] {
        assert!(scheme_of(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_route_stays_under_the_owners_tabs() {
    let tabs = ["files".to_owned()];
    for ok in [
        "/w/dev/files",
        "/w/dev/files/",
        "/w/dev/files/a/b.rs?line=3",
        "/w/dev/files#x",
    ] {
        assert!(check_route(ok, &dev(), &tabs).is_ok(), "{ok}");
    }
    for bad in [
        "/w/dev/wiki/a",
        "/w/dev/filesx",
        "/w/dev2/files",
        "//evil/w/dev/files",
        "/w/dev/files/a/../../wiki",
        "/w/dev/files/./a",
        r"/w/dev/files/a\b",
        "/w/dev/files/\ta",
        "w/dev/files",
    ] {
        assert!(check_route(bad, &dev(), &tabs).is_err(), "{bad}");
    }
    assert!(check_route("/w/dev/files", &dev(), &[]).is_err());
}

#[test]
fn an_encoded_dot_segment_or_separator_is_refused() {
    let tabs = ["files".to_owned()];
    for bad in [
        "/w/dev/files/%2e%2e/wiki",
        "/w/dev/files/%2E%2E/wiki",
        "/w/dev/files/.%2e/wiki",
        "/w/dev/files/%2e",
        "/w/dev/files/a%2f..%2fb",
        "/w/dev/files/a%5Cb",
        "/w/dev/files/a%09b",
        "/w/dev/files/%2e%2e?x=1",
    ] {
        assert!(check_route(bad, &dev(), &tabs).is_err(), "{bad}");
    }
    // A malformed escape, a decoded dot inside a name and a query's escapes are not segments.
    for ok in [
        "/w/dev/files/100%",
        "/w/dev/files/a%2e.rs",
        "/w/dev/files/a%20b",
        "/w/dev/files/a?p=%2e%2e",
    ] {
        assert!(check_route(ok, &dev(), &tabs).is_ok(), "{ok}");
    }
}

#[test]
fn a_target_has_one_well_formed_form() {
    let lines = |l: &str| LinkTarget::Lines { lines: l.into() };
    for ok in ["1", "16-17", "3-3"] {
        assert!(check_target(&lines(ok)).is_ok(), "{ok}");
    }
    for bad in ["0", "-1", "2-1", "a", "1-", "1-2-3", ""] {
        assert!(check_target(&lines(bad)).is_err(), "{bad}");
    }
    let empty = LinkTarget::Selector {
        selector: " ".into(),
    };
    assert!(check_target(&empty).is_err());
    let target: LinkTarget = serde_json::from_value(serde_json::json!({ "heading": "x" })).unwrap();
    assert_eq!(
        target,
        LinkTarget::Heading {
            heading: "x".into()
        }
    );
}

#[test]
fn a_long_title_or_message_is_cut_by_characters() {
    assert_eq!(cut("éé", 1), "é");
    assert_eq!(cut("abc", 10), "abc");
}
