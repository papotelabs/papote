//! What the plugin needs from its host: running `git` (the runner's `papote:plugin/process`,
//! wiki: Plugin sandbox › `papote:process`), reading files in a pre-open, and one request to
//! GitHub's API over `wasi:http` (`github.rs`). The component implements it over the SDK's
//! `programs::run`, `std::fs` and `http` (`lib.rs`); the tests implement it natively over a
//! temporary folder that stands for `/workspace`, and answer the requests themselves.

pub use papote_plugin_sdk::programs::{RunError, RunOutput};

/// One request over `wasi:http`: a POST when it has a body, else a GET. Never followed through a
/// redirect: a 3xx is the answer.
#[derive(Debug, Clone, PartialEq)]
pub struct HttpRequest {
    pub url: String,
    /// Each header's name and value. A value may hold the runner's reference to the Git token
    /// (`Bearer secret:git/token`), which the runner resolves: never the token itself.
    pub headers: Vec<(String, String)>,
    /// A POST's body, sent as JSON; None for a GET.
    pub json: Option<serde_json::Value>,
    /// The most the whole exchange may take.
    pub timeout_ms: u32,
}

/// The answer to an [`HttpRequest`]: any status is one, an error status included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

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

/// What [`Host::conversation`] answers when the host has no conversations (tests, a view's call).
pub const NO_CONVERSATIONS: &str = "this host keeps no conversations";

pub trait Host {
    /// Runs the granted program `git`. `${workspace}` in an argument is replaced by the runner
    /// with the workspace folder's host path.
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError>;
    /// The size of a file, by its name in the component (`/workspace/src/main.rs`); None when
    /// it is not a file.
    fn file_size(&self, path: &str) -> Option<u64>;
    /// Whether a file or a folder is there, by its name in the component.
    fn exists(&self, path: &str) -> bool;
    /// Whether a symbolic link is there, by its name in the component. A host that cannot tell
    /// keeps this.
    fn is_link(&self, _path: &str) -> bool {
        false
    }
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
    /// Deletes a folder and everything in it without following a link ([`crate::sweep`]), by
    /// its name in the component. A host that cannot write keeps this.
    fn remove_tree(&self, path: &str) -> Result<(), crate::sweep::Stuck> {
        Err(crate::sweep::Stuck::Failed(String::new(), format!("this host cannot remove {path}")))
    }
    /// The links inside a folder, never followed ([`crate::sweep::links`]), by its name in the
    /// component. A host that cannot read folders keeps this.
    fn links(&self, path: &str) -> Result<Vec<String>, crate::sweep::Stuck> {
        Err(crate::sweep::Stuck::Failed(String::new(), format!("this host cannot list {path}")))
    }
    /// Removes the links `names` inside a folder as links ([`crate::sweep::remove_links`]).
    fn remove_links(&self, path: &str, _names: &[String]) -> Result<(), crate::sweep::Stuck> {
        Err(crate::sweep::Stuck::Failed(String::new(), format!("this host cannot remove links in {path}")))
    }
    /// Sends `request` and reads the whole answer; Err says why in words when there is none (the
    /// runner's refusal as it wrote it, a timeout, a name that did not resolve). A host with no
    /// network keeps this.
    fn http(&mut self, _request: &HttpRequest) -> Result<HttpResponse, String> {
        Err("this host cannot reach the network".to_owned())
    }
    /// Sends the core a `conversation.*` request (`papote:plugin/conversation`) and reads the whole
    /// answer; Err says why in words ([`NO_CONVERSATIONS`] when this host has no conversations).
    fn conversation(&mut self, _method: &str, _params: &serde_json::Value) -> Result<serde_json::Value, String> {
        Err(NO_CONVERSATIONS.to_owned())
    }
    /// Reports an event to Papote's Activity feed (`events.rs`). A report that fails is logged and
    /// the git action goes on: nothing here can fail it. A host with no core keeps this.
    fn event(&mut self, _event: &papote_plugin_sdk::events::Event) {}
    /// The time a call's deadline is measured against (`git.rs`). The clock's own, but for a test
    /// that makes time pass without waiting.
    fn now(&self) -> std::time::Instant {
        std::time::Instant::now()
    }
}
