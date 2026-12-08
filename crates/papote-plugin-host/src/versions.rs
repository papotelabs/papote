//! `<program> --version` for the version check of a plugin's programs (wiki: Plugin sandbox ›
//! Grants and recorded paths; Detect again and the `--version` check): run when a plugin is
//! added, by **Detect again**, at **Always allow** of a program, and at each server start in
//! the background (the recheck of every added plugin's programs); never when a plugin starts,
//! which takes each path from its grant. The core reads the version from the output
//! ([`papote_core::plugin::program_check::first_semver`]).
//!
//! Each program runs through `papote-process`, all at once, with the environment built as the
//! runner builds a program's, never inherited: `PATH` of the program's own folder, and on
//! Windows `SystemRoot` (programs need it); no home, no proxy, none of the server's variables.
//! Its working folder is the system's temporary folder, so it reads no project's settings.

use papote_process::{Limits, Spec};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::task::JoinSet;

/// How long one `--version` may take before its tree is killed and it counts as unread.
pub(crate) const VERSION_TIMEOUT: Duration = Duration::from_secs(5);

/// Bytes kept of each output: a version is on the first lines.
const VERSION_OUTPUT: usize = 16 * 1024;

/// What `<path> --version` printed, standard output then standard error, for each program that
/// could be run and ended within `timeout`.
pub(crate) async fn version_outputs(
    programs: &BTreeMap<String, PathBuf>,
    timeout: Duration,
) -> BTreeMap<String, String> {
    let mut runs = JoinSet::new();
    for (name, path) in programs {
        let (name, path) = (name.clone(), path.clone());
        runs.spawn(async move { (name, version_output(&path, timeout).await) });
    }
    let mut out = BTreeMap::new();
    while let Some(done) = runs.join_next().await {
        if let Ok((name, Some(text))) = done {
            out.insert(name, text);
        }
    }
    out
}

/// One program's `--version` output; `None` when it could not be run or did not end in time.
async fn version_output(path: &Path, timeout: Duration) -> Option<String> {
    let mut spec = Spec::new(path)
        .arg("--version")
        .env_clear()
        .env("PATH", path.parent()?)
        .cwd(std::env::temp_dir());
    if cfg!(windows)
        && let Some(root) = std::env::var_os("SystemRoot")
    {
        spec = spec.env("SystemRoot", root);
    }
    let limits = Limits {
        timeout,
        max_output: VERSION_OUTPUT,
    };
    let done = papote_process::run(&spec, limits).await.ok()?;
    // A timeout leaves no status; a program that answers with an error status still printed
    // what it printed.
    done.status?;
    let mut text = String::from_utf8_lossy(&done.stdout).into_owned();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&done.stderr));
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::plugin::program_check::first_semver;

    #[tokio::test]
    async fn the_version_of_a_real_program_is_read_and_a_missing_one_left_out() {
        // The cargo running the tests is a program that is surely there.
        let Some(cargo) = std::env::var_os("CARGO") else {
            return;
        };
        let programs: BTreeMap<String, PathBuf> = [
            ("cargo".to_owned(), PathBuf::from(cargo)),
            (
                "ghost".to_owned(),
                std::env::temp_dir().join("no-such-program-papote"),
            ),
        ]
        .into();
        let out = version_outputs(&programs, VERSION_TIMEOUT).await;
        let text = out.get("cargo").expect("cargo answered");
        assert!(text.contains("cargo"), "{text}");
        assert!(first_semver(text).is_some(), "{text}");
        assert!(!out.contains_key("ghost"));
    }
}
