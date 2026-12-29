//! The scanner containers a restart of this plugin left behind. Every scanner container carries
//! [`LABEL`] and runs with `--rm`; its job lives in memory only, so after a restart nothing would
//! ever read or stop one still running. The first call of the slot removes what carries the label.

use crate::engine;
use crate::host::Host;

/// The label of every scanner container, as `docker run --label` takes it.
pub const LABEL: &str = "papote.scanner=1";
/// Time given to listing, and to removing, the leftovers.
const SWEEP_MS: u32 = 3_500;

/// The arguments listing the ids of every container, running or not, that carries [`LABEL`].
pub fn list_args() -> Vec<String> {
    ["ps", "-aq", "--no-trunc", "--filter"].map(str::to_owned).into_iter().chain([format!("label={LABEL}")]).collect()
}

/// The arguments removing the containers `ids`, running ones included.
pub fn remove_args(ids: &[&str]) -> Vec<String> {
    ["rm", "-f"].map(str::to_owned).into_iter().chain(ids.iter().map(|id| (*id).to_owned())).collect()
}

/// Removes the labelled containers left by an earlier run of the plugin; true once the engine
/// answered the listing (so the sweep need not be tried again), false when it could not be asked.
/// A failed removal is only reported on standard error: the next restart tries again.
pub fn sweep(host: &mut dyn Host, program: &str) -> bool {
    let list = list_args();
    let list: Vec<&str> = list.iter().map(String::as_str).collect();
    let Ok(out) = engine::run(host, program, &list, None, SWEEP_MS) else { return false };
    // Only what looks like a container id is passed on: the output is the engine's, not trusted as arguments.
    let ids: Vec<&str> = out.split_whitespace().filter(|id| id.len() >= 12 && id.bytes().all(|b| b.is_ascii_hexdigit())).collect();
    if ids.is_empty() {
        return true;
    }
    let remove = remove_args(&ids);
    let remove: Vec<&str> = remove.iter().map(String::as_str).collect();
    if let Err(error) = engine::run(host, program, &remove, None, SWEEP_MS) {
        eprintln!("docker: the leftover scanner containers could not be removed: {}", error.message());
    }
    true
}
