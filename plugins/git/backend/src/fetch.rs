//! The branch switcher's **Fetch** (wiki: Git plugin › The tab and the panes, decision 11;
//! Push, pull and credentials): the `fetch` handler. It fetches one remote and says what changed:
//! the remote branches that are new, moved or gone, and the local branches whose behind count
//! changed.
//!
//! Git runs with a clean home, so no `~/.gitconfig` and no credential helper of the person's;
//! the system's gitconfig still applies, and Git for Windows names its Credential Manager there,
//! which could open a window. So every run clears the helpers (`credential.helper=`) and the
//! askpass program (`hardening.rs`), and a fetch also sets `GCM_INTERACTIVE=never` and runs ssh in
//! batch mode; with
//! `GIT_TERMINAL_PROMPT=0` (every run's) git never waits for an answer (`network.rs`, which
//! also gives an https remote the Git token when one is set). A remote that needs a
//! credential answers `credentials` at once. HTTPS goes through the core's proxy, which lets only
//! the hosts of the plugin's `network` grant through: another host answers `host-not-granted`.
//! Every run allows only the https and local-folder transports (`hardening.rs`), so an ssh remote
//! answers `ssh`, and `ext::` or `git://` `failed`.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::branches;
use crate::git::Git;
use crate::network;
use crate::switch::{not_run, refusal};

/// The options of a fetch or a push that can never stop to ask, beside every run's
/// `credential.helper=` and `core.askPass=` (`hardening::OPTIONS`).
pub const NO_PROMPT: [&str; 4] = ["-c", "credential.interactive=false", "-c", "core.sshCommand=ssh -o BatchMode=yes"];

/// Why a fetch failed, from git's standard error: a reason and a sentence.
pub fn classify(stderr: &str) -> (&'static str, &'static str) {
    let has = |needle: &str| stderr.contains(needle);
    if has("from proxy after CONNECT") && (has(" 403") || has("code 403")) {
        ("host-not-granted", "this remote's host is not in Git's network grant: add it to Git's permissions, then Fetch again")
    } else if has("terminal prompts disabled")
        || has("could not read Username")
        || has("could not read Password")
        || has("Authentication failed")
        || has("Invalid username or password")
        || has("returned error: 401")
        || has("returned error: 403")
    {
        (
            "credentials",
            "this remote asks you to sign in (or the repository does not exist, or the token cannot reach it): set the Git token in the plugin's settings (a personal access token), or use a terminal",
        )
    } else if has("Host key verification failed")
        || has("Permission denied (publickey")
        || has("ssh: ")
        || has("cannot run ssh")
        || has("ssh_askpass")
        || has("transport 'ssh' not allowed")
    {
        ("ssh", "this remote is reached over SSH, which Git does not support yet: use a terminal")
    } else if has("transport '") && has("' not allowed") {
        ("failed", "Git reaches remotes only over https and from local folders: use a terminal for this remote")
    } else if has("Could not resolve host") || has("Could not resolve proxy") || has("Failed to connect") || has("Connection refused") || has("timed out") {
        ("unreachable", "the remote could not be reached: check the network and the remote's address")
    } else if has("index.lock") || has(".lock': File exists") {
        ("locked", "another git is writing in this repository: try again once it ends")
    } else {
        ("failed", "git failed")
    }
}

/// What the remote's branches and the local branches' behind counts are, before or after.
struct Snapshot {
    remote: BTreeMap<String, String>,
    behind: BTreeMap<String, u64>,
}

fn snapshot(git: &mut Git, remote: &str) -> Result<Snapshot, String> {
    let names = vec![remote.to_owned()];
    let remote = branches::remote_branches(git, &names)?.into_iter().map(|r| (r.name, r.oid)).collect();
    let behind = branches::locals(git)?.into_iter().filter_map(|l| Some((l.name, l.behind?))).collect();
    Ok(Snapshot { remote, behind })
}

/// The remote to fetch: the one asked for, else `origin`, else the only remote.
fn pick(names: &[String], asked: Option<&str>) -> Result<String, Value> {
    pick_for(names, asked, "fetch")
}

/// The remote to `what` (fetch, push to): the one asked for, else `origin`, else the only remote.
pub fn pick_for(names: &[String], asked: Option<&str>, what: &str) -> Result<String, Value> {
    if let Some(asked) = asked {
        return names.iter().find(|n| *n == asked).cloned().ok_or_else(|| refusal("no-remote", format!("there is no remote named {asked}")));
    }
    if names.iter().any(|n| n == "origin") {
        return Ok("origin".to_owned());
    }
    match names {
        [only] => Ok(only.clone()),
        [] => Err(refusal("no-remote", format!("this repository has no remote to {what}"))),
        _ => Err(refusal("no-remote", format!("this repository has no remote named origin: name one of {}", names.join(", ")))),
    }
}

/// `fetch { remote? }`.
pub fn fetch(git: &mut Git, asked: Option<&str>) -> Result<Value, Value> {
    let names = branches::remote_names(git).map_err(|m| not_run(git, m))?;
    let remote = pick(&names, asked)?;
    let before = snapshot(git, &remote).map_err(|m| not_run(git, m))?;
    let urls = network::urls(git, &remote, false).map_err(|m| not_run(git, m))?;
    let work = crate::activity::begin(&format!("fetch:{remote}"), format!("Fetching {remote}"));
    let output = match network::run(git, &urls, false, &["fetch", "--recurse-submodules=no", "--end-of-options", &remote]) {
        Ok(output) => output,
        Err(message) => return Ok(not_run(git, message)),
    };
    if output.exit_code != Some(0) {
        return Ok(network::failed("fetch", &output, &remote));
    }
    work.done();
    let after = snapshot(git, &remote).map_err(|m| not_run(git, m))?;
    let new: Vec<&String> = after.remote.keys().filter(|k| !before.remote.contains_key(*k)).collect();
    let moved: Vec<&String> = after.remote.iter().filter(|(k, oid)| before.remote.get(*k).is_some_and(|was| was != *oid)).map(|(k, _)| k).collect();
    let gone: Vec<&String> = before.remote.keys().filter(|k| !after.remote.contains_key(*k)).collect();
    let behind: Vec<Value> = after
        .behind
        .iter()
        .filter(|(name, n)| before.behind.get(*name) != Some(*n))
        .map(|(name, n)| json!({ "branch": name, "behind": n, "was": before.behind.get(name) }))
        .collect();
    let answer = json!({ "ok": true, "remote": remote, "new": new, "updated": moved, "gone": gone, "behind": behind });
    // A fetch that moved nothing is no news.
    if new.len() + moved.len() + gone.len() > 0 {
        crate::events::fetch(git, &remote, new.len(), moved.len(), gone.len());
    }
    Ok(answer)
}
