//! Writing the plugin's own files atomically (wiki: Security plugin › Storage): the text goes to a
//! file beside the target, renamed over it, so a reader never sees half a file. One helper for the
//! jobs' results, the history's state and the allowlist.

use std::path::Path;

/// Writes `text` to `path` through `<path>.writing` renamed over it, making its folder first.
pub fn write_atomic(path: &Path, text: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut staging = path.as_os_str().to_owned();
    staging.push(".writing");
    std::fs::write(&staging, text)?;
    std::fs::rename(&staging, path)
}

/// Now, in milliseconds since the Unix epoch: when a result was kept.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH).map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX))
}

/// Writes `value` as JSON to `path`, atomically.
pub fn write_json(path: &Path, value: &impl serde::Serialize) -> std::io::Result<()> {
    write_atomic(path, &serde_json::to_vec(value).map_err(std::io::Error::other)?)
}
