//! Running git against a remote, for `fetch` and `push` (wiki: Git plugin › Push, pull and
//! credentials): the options that keep git from ever asking, the remotes a run may reach, and the
//! Git token.
//!
//! The token is the plugin's declared secret `token` (setting "Git token"). The plugin never
//! holds its value: the run's environment names it, `GIT_PLUGIN_TOKEN=secret:git/token`, and the
//! runner puts the value in when it starts git. Git reads it through an inline credential helper,
//! given on the command line (never from the repository's config) and scoped to
//! `https://github.com`, the one host of the plugin's network grant, so no other host is ever
//! offered it. The helper only answers `get`.
//!
//! Who could read the variable: whatever git starts. So the token is set only when **every** URL
//! the run could use is `https://github.com/…` ([`urls`]: all of a remote's push URLs, as `git
//! push` sends to each), and that run also gets `protocol.file.allow=never`, so a URL changed in
//! between cannot make it a local folder. A local folder is the danger: git starts
//! `git-receive-pack` there with the repository's `-c` options cleared, so that folder's own hooks
//! (`pre-receive`, `update`, `post-receive`) and config would run as the person, outside the
//! sandbox. So a **push** goes only to https URLs ([`push_refusal`]) and always with
//! `protocol.file.allow=never`; a fetch from a local folder still works (`git-upload-pack` runs
//! no hook) but never carries the token. Connection keys in the repository's config
//! (`http.proxy`, `http.sslVerify`…) refuse the run before it starts (`hardening.rs`).
//!
//! When the runner refuses the reference (no token set, or the secret store locked) the run is
//! made again without it, so a public or local remote still works and a private one answers
//! `credentials`.

use crate::fetch::{NO_PROMPT, classify};
use crate::git::{Git, failure};
use crate::host::RunOutput;
use crate::switch::refusal;
use serde_json::{Value, json};

/// The variable the token reaches git in.
pub const TOKEN_ENV: &str = "GIT_PLUGIN_TOKEN";
/// The runner's reference to the plugin's secret (`permissions.secrets` id `token`).
pub const TOKEN_REF: &str = "secret:git/token";
/// The `-c` value of the helper: key and value in one, scoped to github.com.
const HELPER: &str =
    "credential.https://github.com.helper=!f() { test \"$1\" = get || exit 0; echo username=x-access-token; echo \"password=$GIT_PLUGIN_TOKEN\"; }; f";
/// The options that keep a run off local folders, after every run's `protocol.file.allow=always`.
pub const NO_LOCAL: [&str; 2] = ["-c", "protocol.file.allow=never"];

/// Every URL git would use for `remote`: for a push all its push URLs (`pushurl`s, else its
/// `url`s), else its `url`s, as `git remote get-url --all` prints them after any rewrite.
pub fn urls(git: &mut Git, remote: &str, push: bool) -> Result<Vec<String>, String> {
    if remote.starts_with('-') {
        return Err(format!("{remote} is not a remote's name"));
    }
    let mut args = vec!["remote", "get-url", "--all"];
    if push {
        args.push("--push");
    }
    args.push(remote);
    let out = git.ok(&args)?;
    Ok(String::from_utf8_lossy(&out).lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect())
}

/// Whether `url` is an https one.
pub fn is_https(url: &str) -> bool {
    url.get(..8).is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
}

/// Whether `url` is an https one on github.com, the host the token's helper is scoped to.
pub fn is_github(url: &str) -> bool {
    if !is_https(url) {
        return false;
    }
    let authority = url[8..].split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    host.eq_ignore_ascii_case("github.com") || host.eq_ignore_ascii_case("github.com:443")
}

/// The refusal of a push to `remote` when one of its push URLs is not https: a local folder would
/// run its own hooks as the person; None when every one is https.
pub fn push_refusal(urls: &[String], remote: &str) -> Option<Value> {
    let other = urls.iter().find(|url| !is_https(url))?;
    let shown: String = crate::paths::redact(other).chars().filter(|c| !c.is_control()).take(300).collect();
    let mut answer = refusal(
        "not-https",
        format!(
            "Git pushes only to https remotes, and {remote} has the push URL {shown}: a push to a local folder would run that repository's hooks as you, outside Papote's sandbox. Push it in a terminal"
        ),
    );
    answer["remote"] = json!(remote);
    Some(answer)
}

/// Runs `git <command>` against `remote`, whose URLs are `urls`, so that it never stops to ask,
/// giving the Git token when every URL is on github.com. A `push` never reaches a local folder.
/// Err when git did not start or ran out of time; any exit code is an answer.
pub fn run(git: &mut Git, urls: &[String], push: bool, command: &[&str]) -> Result<RunOutput, String> {
    git.env("GCM_INTERACTIVE", "never");
    let mut args: Vec<&str> = NO_PROMPT.to_vec();
    if push {
        args.extend(NO_LOCAL);
    }
    args.extend(command);
    if !urls.is_empty() && urls.iter().all(|url| is_github(url)) {
        let mut with: Vec<&str> = NO_PROMPT.to_vec();
        with.extend(NO_LOCAL);
        with.extend(["-c", HELPER]);
        with.extend(command);
        git.env(TOKEN_ENV, TOKEN_REF);
        let result = git.run(&with, None);
        git.remove_env(TOKEN_ENV);
        match result {
            Err(_) if git.env_refused => {}
            other => return other,
        }
    }
    git.run(&args, None)
}

/// The answer of a push or a fetch of `remote` that git ended with a failure: a reason from its
/// message and a sentence that says what to do, then git's message, unless the sentence says it
/// all (a remote whose address is no repository) or there is none beyond git's message, which
/// already starts with `git <command> failed:`.
pub fn failed(command: &str, output: &RunOutput, remote: &str) -> Value {
    let message = failure(command, output);
    let (mut reason, sentence) = classify(&message);
    let text = if reason == "bad-remote" {
        let at = bad_address(&message)
            .map_or_else(|| "an address".to_owned(), |path| crate::paths::redact(path).chars().filter(|c| !c.is_control()).take(300).collect());
        format!(
            "{remote} points to {at}, which is not a Git repository: correct its address in a terminal (git remote set-url {remote} <address>), then try again"
        )
    } else if reason == "failed" && (message.contains("(non-fast-forward)") || message.contains("(fetch first)") || message.contains("Updates were rejected")) {
        reason = "rejected";
        format!("the remote has commits this branch does not: fetch and bring them in (merge or rebase) first; Git never forces a push. {message}")
    } else if sentence == "git failed" && command == "ls-remote" {
        format!("git could not read the remote's branches. {message}")
    } else if sentence == "git failed" {
        message
    } else {
        format!("{sentence}. {message}")
    };
    let mut answer = refusal(reason, text);
    answer["remote"] = json!(remote);
    answer
}

/// The address git names in `fatal: '<address>' does not appear to be a git repository`.
fn bad_address(message: &str) -> Option<&str> {
    let (before, _) = message.split_once("' does not appear to be a git repository")?;
    before.rsplit_once('\'').map(|(_, address)| address).filter(|a| !a.is_empty())
}
