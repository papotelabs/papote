//! Finding a program on the server's `PATH`, through [`System`] so a fake `PATH` tests it.

use super::System;
use std::path::PathBuf;

/// The first of `files` (full file names, `git.exe`) that is an executable file in a folder of
/// `PATH`: each folder in order, every name tried in it before the next folder, as Windows
/// tries `PATHEXT`. Windows' `PATH` separator is used for
/// [`Platform::Windows`](super::Platform), `:` otherwise; empty entries and relative ones are
/// skipped, as a relative `PATH` entry would resolve against the server's own folder.
pub(crate) async fn find_on_path(
    sys: &dyn System,
    files: &[impl AsRef<str>],
    windows: bool,
) -> Option<PathBuf> {
    let path = sys.env_var("PATH")?;
    let separator = if windows { ';' } else { ':' };
    for dir in path.split(separator) {
        let dir = dir.trim().trim_matches('"');
        if dir.is_empty() || !is_absolute(dir, windows) {
            continue;
        }
        for file in files {
            let candidate = join(dir, file.as_ref(), windows);
            if sys.is_executable_file(&candidate).await {
                return Some(candidate);
            }
        }
    }
    None
}

/// Joins with the platform's separator, whatever OS runs the code, so the Windows table's
/// paths read the same in a test on Linux.
pub(crate) fn join(dir: &str, file: &str, windows: bool) -> PathBuf {
    let sep = if windows { '\\' } else { '/' };
    let dir = dir.trim_end_matches(['\\', '/']);
    PathBuf::from(format!("{dir}{sep}{file}"))
}

/// Whether `dir` is absolute on the platform, whatever OS runs the code.
pub(crate) fn is_absolute(dir: &str, windows: bool) -> bool {
    if windows {
        let b = dir.as_bytes();
        (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && (b[2] == b'\\' || b[2] == b'/'))
            || dir.starts_with("\\\\")
    } else {
        dir.starts_with('/')
    }
}
