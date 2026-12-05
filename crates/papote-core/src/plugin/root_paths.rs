//! Path rules shared by every place that judges a `files.*` root: the manifest check, the
//! start configuration, the warning before the start (`unusableHere`) and, through
//! [`super::sandbox::overlap`], the runner. One rule each, so that the add card and the start
//! never disagree. Lexical: nothing here reads the disk.

use super::permissions::HostOs;
use std::path::{Component, Path};

/// The path variables a root may start with.
pub(super) const PATH_VARIABLES: [&str; 4] = ["${workspace}", "${home}", "${cache}", "${data}"];

/// The variable `root` starts with, as a whole folder (`${workspace}-other` names none), and
/// what follows it.
pub(super) fn variable_of(root: &str) -> Option<(&'static str, &str)> {
    PATH_VARIABLES.iter().find_map(|v| {
        root.strip_prefix(v)
            .filter(|rest| rest.is_empty() || rest.starts_with(['/', '\\']))
            .map(|rest| (*v, rest))
    })
}

/// The folders of a path as written, without empty and `.` parts (`..` is refused before).
pub(super) fn segments(rest: &str) -> impl Iterator<Item = &str> {
    rest.split(['/', '\\'])
        .filter(|s| !s.is_empty() && *s != ".")
}

/// Whether `inner` is `outer` or lies inside it, folder by folder, `/` and `\` alike; on
/// Windows regardless of letter case, as its file systems compare names.
pub(crate) fn within(inner: &Path, outer: &Path, os: HostOs) -> bool {
    let fold = |c: Component<'_>| {
        let text = c.as_os_str().to_string_lossy().replace('\\', "/");
        match os {
            HostOs::Windows => text.to_lowercase(),
            HostOs::Unix => text,
        }
    };
    let mut inner = inner.components().map(fold);
    outer
        .components()
        .map(fold)
        .all(|o| inner.next().is_some_and(|i| i == o))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variable_is_a_whole_folder() {
        assert_eq!(variable_of("${home}"), Some(("${home}", "")));
        assert_eq!(variable_of("${home}/.cargo"), Some(("${home}", "/.cargo")));
        assert_eq!(
            variable_of("${workspace}\\x"),
            Some(("${workspace}", "\\x"))
        );
        assert_eq!(variable_of("${workspace}-other"), None);
        assert_eq!(variable_of("/opt/tool"), None);
    }

    #[test]
    fn segments_skip_empty_and_dot_parts() {
        let parts: Vec<&str> = segments("/a//./b\\c/").collect();
        assert_eq!(parts, ["a", "b", "c"]);
    }

    #[test]
    fn within_is_folder_by_folder() {
        let unix = HostOs::Unix;
        assert!(within(Path::new("/a/b"), Path::new("/a"), unix));
        assert!(within(Path::new("/a"), Path::new("/a"), unix));
        assert!(!within(Path::new("/ab"), Path::new("/a"), unix));
        assert!(!within(Path::new("/a"), Path::new("/a/b"), unix));
        assert!(!within(Path::new("/A/b"), Path::new("/a"), unix));
    }

    #[cfg(windows)]
    #[test]
    fn within_ignores_case_and_slashes_on_windows() {
        let w = HostOs::Windows;
        assert!(within(
            Path::new(r"C:\Users\Me\X"),
            Path::new("c:/users/me"),
            w
        ));
        assert!(!within(
            Path::new(r"C:\Users\Mex"),
            Path::new(r"C:\Users\Me"),
            w
        ));
    }
}
