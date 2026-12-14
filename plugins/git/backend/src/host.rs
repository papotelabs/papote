//! What the plugin needs from its host: running `git` (the runner's `papote:plugin/process`,
//! wiki: Plugin sandbox › `papote:process`) and reading files in a pre-open. The component
//! implements it over the SDK's `programs::run` and `std::fs` (`lib.rs`); the tests implement it
//! natively over a temporary folder that stands for `/workspace`.

pub use papote_plugin_sdk::programs::{RunError, RunOutput};

/// One run of git: everything after `git`, the folder by its name in the component.
pub struct Run<'a> {
    pub args: &'a [String],
    pub cwd: &'a str,
    pub env: &'a [(String, String)],
    pub stdin: Option<&'a [u8]>,
    pub timeout_ms: u32,
}

/// Replaces the content of an existing regular file: never through a symbolic link, and never
/// creating one (a conflicted file is there already).
pub fn write_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("it is not a regular file".to_owned());
    }
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

/// Writes a whole file, creating it and its folder when missing (the worktree record in `/data`,
/// `.git/info/exclude`): never through a symbolic link, and never over a folder. Atomic: the
/// bytes go to a new file beside it, which then replaces it, so a write that fails halfway leaves
/// the old file whole.
pub fn put_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    match std::fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() => return Err("it is not a regular file".to_owned()),
        Ok(_) => {}
        Err(_) => {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
    }
    let name = path.file_name().ok_or("it has no file name")?.to_string_lossy();
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let temp = path.with_file_name(format!(".{name}.{nanos}.tmp"));
    // `create_new`: never through a link or over a file already there.
    let written = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    let replaced = written.and_then(|()| std::fs::rename(&temp, path));
    replaced.map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        e.to_string()
    })
}

pub trait Host {
    /// Runs the granted program `git`. `${workspace}` in an argument is replaced by the runner
    /// with the workspace folder's host path.
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError>;
    /// The size of a file, by its name in the component (`/workspace/src/main.rs`); None when
    /// it is not a file.
    fn file_size(&self, path: &str) -> Option<u64>;
    /// Whether a file or a folder is there, by its name in the component.
    fn exists(&self, path: &str) -> bool;
    /// A file's bytes, by its name in the component; None when it is not a readable file.
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    /// When a file was last written, in milliseconds since 1970 (UTC), by its name in the
    /// component; None when it is not there.
    fn modified(&self, path: &str) -> Option<u64>;
    /// Replaces a file's content, by its name in the component; Err with why when it cannot (a
    /// symbolic link or a folder is never written through). A host that cannot write keeps this.
    fn write(&self, _path: &str, _bytes: &[u8]) -> Result<(), String> {
        Err("this host cannot write files".to_owned())
    }
    /// Writes a whole file, by its name in the component, creating it when missing
    /// ([`put_file`]); Err with why when it cannot. A host that cannot write keeps this.
    fn put(&self, _path: &str, _bytes: &[u8]) -> Result<(), String> {
        Err("this host cannot write files".to_owned())
    }
    /// Sends the core's `confirm.ask` with `params` (a JSON object as text) and waits for the
    /// person: the core's answer as JSON text, or why it could not ask. Only during a
    /// conversation's tool call (`git.finish`). A host that cannot ask keeps this.
    fn confirm(&mut self, _params: &str) -> Result<String, String> {
        Err("this host cannot ask the person".to_owned())
    }
}
