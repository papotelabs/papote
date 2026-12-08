//! Path rules shared by every place that judges a `files.*` root: the manifest check, the
//! start configuration, the warning before the start (`unusableHere`) and, through
//! [`super::sandbox::overlap`], the runner. One rule each, so that the add card and the start
//! never disagree. Lexical: nothing here reads the disk.

use super::permissions::HostOs;
use std::path::{Component, Path, Prefix};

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
        let text = match c {
            Component::Prefix(p) => prefix_text(p.kind()),
            _ => c.as_os_str().to_string_lossy().replace('\\', "/"),
        };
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

/// Whether a folder at `host` would reach Papote's app data: it lies inside `app_data` but not
/// inside one of the plugin's `own` folders (its `${data}` and `${cache}`, exempt only when they
/// themselves lie in `app_data`), or it is or contains `app_data`. The one rule of the start
/// ([`super::sandbox::overlap`]) and the warning before it ([`super::unusable::HostPlace`]),
/// which knows no plugin's own folders and passes none.
pub(crate) fn reaches_app_data(host: &Path, app_data: &Path, own: &[&Path], os: HostOs) -> bool {
    let in_own = own
        .iter()
        .any(|o| within(o, app_data, os) && within(host, o, os));
    (within(host, app_data, os) && !in_own) || within(app_data, host, os)
}

/// A Windows path prefix as text, a verbatim one (`\\?\C:`, `\\?\UNC\server\share`) written as
/// its plain twin (`C:`, `//server/share`): both name the same folders, and the OS hands back
/// either form.
fn prefix_text(prefix: Prefix<'_>) -> String {
    match prefix {
        Prefix::Disk(d) | Prefix::VerbatimDisk(d) => format!("{}:", char::from(d)),
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            format!("//{}/{}", server.to_string_lossy(), share.to_string_lossy())
        }
        Prefix::Verbatim(text) => format!("//?/{}", text.to_string_lossy()),
        Prefix::DeviceNS(text) => format!("//./{}", text.to_string_lossy()),
    }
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

    /// A verbatim path (`\\?\C:\…`, as the OS may give the data folder) and a plain one name
    /// the same folders: the overlap check must not fail open between them.
    #[cfg(windows)]
    #[test]
    fn within_reads_a_verbatim_path_as_the_plain_one() {
        let w = HostOs::Windows;
        let verbatim = Path::new(r"\\?\C:\Users\Me\AppData\Papote");
        assert!(within(verbatim, Path::new(r"C:\Users\Me"), w));
        assert!(within(
            Path::new(r"C:\Users\Me"),
            Path::new(r"\\?\c:\users"),
            w
        ));
        assert!(!within(verbatim, Path::new(r"D:\Users"), w));
        let share = Path::new(r"\\?\UNC\server\share\a");
        assert!(within(share, Path::new(r"\\server\share"), w));
    }
}
