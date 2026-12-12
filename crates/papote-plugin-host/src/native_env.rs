//! The environment a plugin's process starts with: empty, plus a short allow-list of what the OS
//! needs to run a program, and `PAPOTE_*` variables.
//!
//! Filtering by secret-looking names (KEY, TOKEN...) was neither a wall nor predictable: a
//! secret under any other name got through. An allow-list is both: what is not listed is not
//! there, whatever the person's shell holds. This applies to a native plugin and to the runner
//! alike (the runner gives its component and programs an environment of their own).
//!
//! `PATH` is kept: it is not a secret, and a native backend named bare (`node`, `python`) and
//! the tools and DLLs a program loads are found through it. `USERPROFILE`, `LOCALAPPDATA` and
//! `APPDATA` are not: a program starts without them, and they point into the person's profile,
//! where the tokens of other tools live.

use papote_process::Spec;
use std::ffi::OsString;

/// Windows variables kept, compared in upper case (Windows names are case-insensitive).
const WINDOWS: [&str; 8] = [
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "TEMP",
    "TMP",
    "PATH",
    "PATHEXT",
    "COMSPEC",
];

/// Unix variables kept (names are case-sensitive); `LC_*` is kept by prefix.
const UNIX: [&str; 4] = ["PATH", "HOME", "TMPDIR", "LANG"];

/// Whether the variable `name` may reach a plugin's process on a Windows (`windows`) or Unix
/// host.
fn allowed(name: &str, windows: bool) -> bool {
    if windows {
        let upper = name.to_ascii_uppercase();
        upper.starts_with("PAPOTE_") || WINDOWS.contains(&upper.as_str())
    } else {
        name.starts_with("PAPOTE_") || name.starts_with("LC_") || UNIX.contains(&name)
    }
}

/// The variables of `vars` that a plugin's process inherits on this OS.
pub(crate) fn inherited(
    vars: impl Iterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    inherited_on(vars, cfg!(windows))
}

/// `spec` started from an empty environment plus the allow-list of this process's variables:
/// what every process the host starts for a plugin is given, the runner's compile-only mode
/// included (wiki: Plugin sandbox › Its environment, "the wasm runner process gets the same
/// list"). Add the `PAPOTE_*` variables after.
pub(crate) fn allow_listed(spec: Spec) -> Spec {
    inherited(std::env::vars_os())
        .into_iter()
        .fold(spec.env_clear(), |spec, (name, value)| {
            spec.env(name, value)
        })
}

fn inherited_on(
    vars: impl Iterator<Item = (OsString, OsString)>,
    windows: bool,
) -> Vec<(OsString, OsString)> {
    vars.filter(|(name, _)| name.to_str().is_some_and(|n| allowed(n, windows)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(vars: &[(&str, &str)], windows: bool) -> Vec<String> {
        let all = vars.iter().map(|(k, v)| ((*k).into(), (*v).into()));
        inherited_on(all, windows)
            .into_iter()
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn windows_keeps_the_essentials_and_nothing_else() {
        let kept = names(
            &[
                ("SystemRoot", "C:\\Windows"),
                ("SystemDrive", "C:"),
                ("windir", "C:\\Windows"),
                ("TEMP", "t"),
                ("TMP", "t"),
                ("Path", "p"),
                ("PATHEXT", ".EXE"),
                ("ComSpec", "cmd"),
                ("PAPOTE_WORKSPACE", "w"),
                ("GITHUB_TOKEN", "secret"),
                ("FOO", "1"),
                ("USERPROFILE", "u"),
                ("APPDATA", "a"),
                ("LOCALAPPDATA", "l"),
                ("HOME", "h"),
            ],
            true,
        );
        assert_eq!(
            kept,
            [
                "SystemRoot",
                "SystemDrive",
                "windir",
                "TEMP",
                "TMP",
                "Path",
                "PATHEXT",
                "ComSpec",
                "PAPOTE_WORKSPACE"
            ]
        );
    }

    #[test]
    fn unix_keeps_the_essentials_and_nothing_else() {
        let kept = names(
            &[
                ("PATH", "p"),
                ("HOME", "h"),
                ("TMPDIR", "t"),
                ("LANG", "C"),
                ("LC_ALL", "C"),
                ("PAPOTE_PLUGIN", "x"),
                ("GITHUB_TOKEN", "secret"),
                ("FOO", "1"),
                ("path", "lowercase is another name on Unix"),
                ("SSH_AUTH_SOCK", "s"),
            ],
            false,
        );
        assert_eq!(
            kept,
            ["PATH", "HOME", "TMPDIR", "LANG", "LC_ALL", "PAPOTE_PLUGIN"]
        );
    }
}
