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
        // A drive or a stream after the first segment: `PathBuf::join` would put the drive in
        // place of the workspace folder on Windows.
        "a/C:x",
        "a/D:",
        "x/C:Users",
        "a/file:stream",
        // Windows device names, in any case and with any extension.
        "a/CON",
        "a/nul.txt",
        "a/com1",
        "LPT9",
        // Characters no Windows file name may hold, and names Windows trims to another.
        "a/b?",
        "a/b*",
        "a/<b>",
        "a/b|c",
        "a/\"b\"",
        "a/b.",
        "a/b ",
        "a/...",
    ] {
        assert!(check_path(bad).is_err(), "{bad:?}");
    }
}

/// Whatever `check_path` accepts joins to a folder below the base: no segment can carry a
/// drive or another prefix that `PathBuf::join` would put in place of the base.
#[test]
fn an_accepted_path_never_joins_outside_the_workspace_folder() {
    let base = PathBuf::from(if cfg!(windows) { r"C:\ws" } else { "/ws" });
    for path in ["a/b", "a/C:x", "a/D:", "x/C:Users", "a/CON"] {
        if check_path(path).is_ok() {
            assert!(join(&base, path).starts_with(&base), "{path:?}");
        }
    }
}

#[test]
fn a_path_joins_below_the_workspace_folder() {
    let base = PathBuf::from("ws");
    assert_eq!(join(&base, "a/b"), PathBuf::from("ws").join("a").join("b"));
}
