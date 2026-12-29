//! Finding a program on a `PATH`, as a shell does, because [`crate::Spec`] does no search of
//! its own: `Spec::new("npm")` fails on Windows, where the program is `npm.cmd`.
//!
//! One finder for every caller that starts a program by name (the plugin host's granted
//! programs, the Runner plugin's runs), so the rules below hold everywhere:
//! - only absolute folders of `PATH` are searched, in order, the first that has the program
//!   winning; a relative folder would resolve against the server's own folder;
//! - on Windows a name without an extension is tried with each extension given (from
//!   `PATHEXT`, [`path_exts`]) in each folder before the next, and **never bare**: npm puts an
//!   extensionless `sh` script beside each `.cmd`, which `CreateProcessW` cannot run. A name
//!   has an extension only when it ends with one of those: `python3.12` is tried as
//!   `python3.12.exe`, never as it is;
//! - outside Windows there are no extensions and the file must be executable.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

/// The extensions a Windows program is started from without a shell's help: `CreateProcessW`
/// runs `.exe` and `.com` files, and `.bat` and `.cmd` through `cmd.exe`. `PATHEXT` also lists
/// `.js`, `.vbs` and others, which only a shell's file associations open.
pub const LAUNCHABLE_EXTS: [&str; 4] = [".com", ".exe", ".bat", ".cmd"];

/// The `PATHEXT` used when it is not set.
const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";

/// Script extensions `PATHEXT` lists that Windows runs through a host (Windows Script Host),
/// not as programs: never resolved as one.
const SCRIPT_EXTS: [&str; 6] = [".js", ".jse", ".vbs", ".vbe", ".wsf", ".wsh"];

/// The extensions of `pathext` (a `PATHEXT` value, or `None` for Windows' default), lowercase
/// and in order, without the [`SCRIPT_EXTS`]; empty outside Windows, where programs have none.
pub fn path_exts(pathext: Option<&OsStr>) -> Vec<String> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let raw = pathext.and_then(OsStr::to_str).unwrap_or(DEFAULT_PATHEXT);
    raw.split(';')
        .map(str::trim)
        .filter(|e| e.starts_with('.') && e.len() > 1)
        .map(str::to_ascii_lowercase)
        .filter(|e| !SCRIPT_EXTS.contains(&e.as_str()))
        .collect()
}

/// [`path_exts`] keeping only the [`LAUNCHABLE_EXTS`], in `PATHEXT`'s order: for a command
/// the person or a project wrote, which must start as `CreateProcessW` would start it.
pub fn launchable_exts(pathext: Option<&OsStr>) -> Vec<String> {
    path_exts(pathext)
        .into_iter()
        .filter(|e| LAUNCHABLE_EXTS.contains(&e.as_str()))
        .collect()
}

/// Where `name` (a bare program name) is found in the absolute folders of `path` (a `PATH`
/// value), with `exts` tried after a name without extension. `None` when no folder has it,
/// `path` is `None`, or `name` is not bare: a folder, `..`, a root or a drive (`C:tool.exe`)
/// in it would leave the `PATH` folder it is joined to. Blocking: it reads the file system.
pub fn find_in_path(name: &str, path: Option<&OsStr>, exts: &[String]) -> Option<PathBuf> {
    let path = path?;
    let mut parts = Path::new(name).components();
    if !matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    ) {
        return None;
    }
    std::env::split_paths(path)
        .filter(|d| d.is_absolute())
        .find_map(|d| runnable_as(&d.join(name), exts))
}

/// `path` itself when no `exts` are given or it ends with one of them, else `path` with each
/// of `exts` in order: the first that is a file that can be run. Blocking.
pub fn runnable_as(path: &Path, exts: &[String]) -> Option<PathBuf> {
    let has_ext = path.extension().is_some_and(|e| {
        let e = format!(".{}", e.to_string_lossy());
        exts.iter().any(|x| x.eq_ignore_ascii_case(&e))
    });
    let mut tries = Vec::new();
    if exts.is_empty() || has_ext {
        tries.push(path.to_owned());
    }
    if !has_ext {
        tries.extend(exts.iter().map(|e| {
            let mut p = path.as_os_str().to_owned();
            p.push(e);
            PathBuf::from(p)
        }));
    }
    tries.into_iter().find(|p| runnable(p))
}

#[cfg(unix)]
fn runnable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn runnable(path: &Path) -> bool {
    path.is_file()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // a failing unwrap is a failing test
    use super::*;

    fn touch(path: &Path) {
        std::fs::write(path, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    #[test]
    fn launchable_keeps_pathexts_order_and_drops_scripts() {
        let exts = launchable_exts(Some(OsStr::new(".CMD;.JS;.EXE;.VBS;;x;.Com")));
        if cfg!(windows) {
            assert_eq!(exts, [".cmd", ".exe", ".com"]);
            assert_eq!(
                launchable_exts(None),
                [".com", ".exe", ".bat", ".cmd"],
                "Windows' default"
            );
        } else {
            assert!(exts.is_empty());
        }
    }

    #[test]
    fn path_exts_drops_host_run_scripts() {
        let raw = OsStr::new(".COM;.EXE;.JS;.JSE;.VBS;.VBE;.WSF;.WSH;.MSC;.CMD");
        let exts = path_exts(Some(raw));
        if cfg!(windows) {
            assert_eq!(exts, [".com", ".exe", ".msc", ".cmd"]);
        } else {
            assert!(exts.is_empty());
        }
    }

    #[test]
    fn a_name_without_extension_is_never_taken_bare_when_extensions_are_given() {
        let tmp = tempfile::tempdir().unwrap();
        touch(&tmp.path().join("npm"));
        let exts = vec![".cmd".to_owned()];
        let path = tmp.path().as_os_str();
        assert_eq!(find_in_path("npm", Some(path), &exts), None);
        touch(&tmp.path().join("npm.cmd"));
        assert_eq!(
            find_in_path("npm", Some(path), &exts),
            Some(tmp.path().join("npm.cmd"))
        );
        assert_eq!(
            find_in_path("npm.cmd", Some(path), &exts),
            Some(tmp.path().join("npm.cmd")),
            "a name with its extension is taken as it is"
        );
    }

    #[test]
    fn a_name_with_a_dot_is_tried_with_the_extensions() {
        let tmp = tempfile::tempdir().unwrap();
        touch(&tmp.path().join("python3.12"));
        let exts = vec![".exe".to_owned()];
        let path = tmp.path().as_os_str();
        assert_eq!(
            find_in_path("python3.12", Some(path), &exts),
            None,
            "never the bare file"
        );
        touch(&tmp.path().join("python3.12.exe"));
        assert_eq!(
            find_in_path("python3.12", Some(path), &exts),
            Some(tmp.path().join("python3.12.exe"))
        );
        assert_eq!(
            find_in_path("python3.12", Some(path), &[]),
            Some(tmp.path().join("python3.12")),
            "with no extensions (outside Windows) the name is taken as it is"
        );
    }

    #[test]
    fn only_a_bare_name_is_looked_for() {
        let tmp = tempfile::tempdir().unwrap();
        let inner = tmp.path().join("inner");
        std::fs::create_dir_all(&inner).unwrap();
        touch(&tmp.path().join("tool.exe"));
        touch(&inner.join("tool.exe"));
        let exts = vec![".exe".to_owned()];
        let path = inner.as_os_str();
        assert_eq!(
            find_in_path("tool", Some(path), &exts),
            Some(inner.join("tool.exe"))
        );
        for name in ["../tool", "../tool.exe", "sub/tool", "..", ""] {
            assert_eq!(find_in_path(name, Some(path), &exts), None, "{name}");
        }
        let absolute = tmp.path().join("tool.exe");
        let absolute = absolute.to_str().unwrap();
        assert_eq!(find_in_path(absolute, Some(path), &exts), None);
        if cfg!(windows) {
            assert_eq!(find_in_path("C:tool.exe", Some(path), &exts), None);
        }
    }

    #[test]
    fn folders_are_searched_in_order_and_relative_ones_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        touch(&a.join("tool.exe"));
        touch(&b.join("tool.cmd"));
        let exts = vec![".cmd".to_owned(), ".exe".to_owned()];
        let path = std::env::join_paths([PathBuf::from("relative"), b.clone(), a.clone()]).unwrap();
        assert_eq!(
            find_in_path("tool", Some(&path), &exts),
            Some(b.join("tool.cmd")),
            "the first folder wins, whatever the extension's rank"
        );
        assert_eq!(find_in_path("tool", None, &exts), None);
    }
}
