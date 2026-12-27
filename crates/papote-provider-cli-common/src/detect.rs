//! Looking for a CLI's program, as the providers share it: the override variable, then
//! the folders of `PATH`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Where the program is, from `var` (the environment): the file `override_var` names when it
/// is set and `runnable`, and nothing else then; else what `search` finds in the folders of
/// `PATH`.
pub fn locate(
    var: &impl Fn(&str) -> Option<OsString>,
    override_var: &str,
    runnable: impl Fn(&Path) -> bool,
    search: impl FnOnce(&[PathBuf]) -> Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(given) = var(override_var).filter(|v| !v.is_empty()) {
        let given = PathBuf::from(given);
        return (given.is_file() && runnable(&given)).then_some(given);
    }
    let dirs: Vec<PathBuf> = var("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    search(&dirs)
}

#[cfg(test)]
#[path = "detect_tests.rs"]
mod tests;
