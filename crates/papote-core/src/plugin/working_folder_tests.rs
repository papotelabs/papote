use super::*;
use std::path::PathBuf;

#[test]
fn a_relative_slash_separated_path_is_accepted() {
    for ok in [".papote/work/fix-runner-restart", "a", "a b/c.d"] {
        assert!(check_path(ok).is_ok(), "{ok}");
    }
}

#[test]
fn an_absolute_or_escaping_or_odd_path_is_refused() {
    for bad in [
        "",
        "/abs/path",
        "C:/work",
        "C:\\work",
        "c:work",
        "..",
        "a/../b",
        "../a",
        "a/./b",
        "a//b",
        "a/",
        "a\\b",
        "a\u{0}b",
        "a\nb",
    ] {
        assert!(check_path(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_path_joins_below_the_workspace_folder() {
    let base = PathBuf::from("ws");
    assert_eq!(join(&base, "a/b"), PathBuf::from("ws").join("a").join("b"));
}
