//! Running git against a remote, for `fetch` and `push` (wiki: Git plugin › Push, pull and
//! credentials): the options that keep git from ever asking, and the Git token.
//!
//! The token is the plugin's declared secret `token` (setting "Git token"). The plugin never
//! holds its value: the run's environment names it, `GIT_PLUGIN_TOKEN=secret:git/token`, and the
//! runner puts the value in when it starts git. Git reads it through an inline credential helper,
//! given on the command line (never from the repository's config) and scoped to
//! `https://github.com`, the one host of the plugin's network grant, so no other host is ever
//! offered it. The helper only answers `get`. It is given only to a remote whose URL is https;
//! when the runner refuses the reference (no token set, or the secret store locked) the run is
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

/// Whether `remote`'s URL for fetching, or for pushing when `push`, is an https one.
fn is_https(git: &mut Git, remote: &str, push: bool) -> bool {
    if remote.starts_with('-') {
        return false;
    }
    let mut args = vec!["remote", "get-url"];
    if push {
        args.push("--push");
    }
    args.push(remote);
    git.ok(&args).is_ok_and(|out| String::from_utf8_lossy(&out).trim().to_ascii_lowercase().starts_with("https://"))
}

/// Runs `git <command>` against `remote` so that it never stops to ask, giving an https remote
/// the Git token when one is set. Err when git did not start or ran out of time; any exit code is
/// an answer.
pub fn run(git: &mut Git, remote: &str, push: bool, command: &[&str]) -> Result<RunOutput, String> {
    git.env("GCM_INTERACTIVE", "never");
    let mut args: Vec<&str> = NO_PROMPT.to_vec();
    args.extend(command);
    if is_https(git, remote, push) {
        let mut with: Vec<&str> = NO_PROMPT.to_vec();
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
/// message and a sentence that says what to do.
pub fn failed(command: &str, output: &RunOutput, remote: &str) -> Value {
    let message = failure(command, output);
    let (mut reason, mut sentence) = classify(&message);
    if reason == "failed" {
        if message.contains("(non-fast-forward)") || message.contains("(fetch first)") || message.contains("Updates were rejected") {
            reason = "rejected";
            sentence = "the remote has commits this branch does not: fetch and bring them in (merge or rebase) first; Git never forces a push";
        } else if sentence == "git failed" {
            sentence = if command == "push" { "git push failed" } else { "git fetch failed" };
        }
    }
    let mut answer = refusal(reason, format!("{sentence}. {message}"));
    answer["remote"] = json!(remote);
    answer
}
