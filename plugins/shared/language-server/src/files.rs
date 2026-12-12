//! The workspace's files, read for the server. A file is read whole, then copied, escaped, into
//! `didOpen`, inside a component of 256 MiB: a minified bundle or a generated source of tens of
//! MiB could exhaust it and lose the session, so a file past [`MAX_BYTES`] is refused.

use std::path::Path;

/// The largest file given to a server.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// `path`, relative to the folder `base`, as text; refused when larger than [`MAX_BYTES`].
pub fn read_text(base: &Path, path: &str) -> Result<String, String> {
    let full = base.join(path);
    let size = std::fs::metadata(&full).map_err(|error| format!("cannot read {path}: {error}"))?.len();
    if size > MAX_BYTES {
        return Err(format!("{path} is {} MiB: the language server is given files of {} MiB at most", size.div_ceil(1024 * 1024), MAX_BYTES / (1024 * 1024)));
    }
    std::fs::read_to_string(&full).map_err(|error| format!("cannot read {path}: {error}"))
}

/// Whether `path`, relative to `base`, is a file.
pub fn is_file(base: &Path, path: &str) -> bool {
    base.join(path).is_file()
}
