//! What Git reports to Papote's Activity feed (`papote_plugin_sdk::events`), stored as `git.<kind>`.
//! Triggers will match on the kind and read the data, so both are fixed here and the data is small
//! and plain: ids, numbers, URLs, branch names and short hashes; never a token, a diff or a file's
//! content. A report that fails is logged by the host and never fails the git action.
//!
//! | kind | data | emitted by |
//! |---|---|---|
//! | `commit` | `hash`, `branch`, `subject`, `amended` | `edit::commit` |
//! | `push` | `remote`, `branch`, `ref`, `newBranch`, `from`, `to`, `commits` | `edit::push`, `finish_end::push_branch` |
//! | `pull`, `fetch` | `remote`, `branch`, `pulled`, `mode`, `made` / `updated`, `new`, `gone` | `pull::pull`, `fetch::fetch` |
//! | `branch.created`, `branch.deleted` | `branch`, `upstream` | `switch`, `finish_end::delete_branch` |
//! | `worktree.created`, `worktree.removed` | `slug`, `branch`, `how` | `worktree::create`, `finish_end::remove_folder` |
//! | `pull-request.opened`, `.auto-merge` | `repo`, `number`, `url`, `title`, `base`, `head`, `draft` | `pull_request::create` |
//! | `pull-request.merged`, `.closed`, `.opened`, `checks.completed` | as above, `conclusion`, `sha` | `observe.rs` (what the Pull requests panel reads) |

use papote_plugin_sdk::events::Event;
use serde_json::{Value, json};

use crate::git::Git;
use crate::gutter::conversation_id;
use crate::paths::clip;

/// Reports `event`; `conversation` is named only when the caller knows it and an address can carry
/// it (a tool call's own conversation is attached by the core).
pub fn send(git: &mut Git, event: Event, conversation: Option<&str>) {
    let event = match conversation.and_then(conversation_id) {
        Some(id) => event.conversation(id),
        None => event,
    };
    git.report(&event);
}

/// A commit was made: `hash` is the short hash.
pub fn commit(git: &mut Git, hash: &str, branch: Option<&str>, subject: &str, amended: bool, conversation: Option<&str>) {
    let on = branch.map_or_else(String::new, |b| format!(" on {b}"));
    let verb = if amended { "Amended" } else { "Committed" };
    let event = Event::new("commit", clip(&format!("{verb} {hash}{on}: {subject}")))
        .target(hash)
        .data(json!({ "hash": hash, "branch": branch, "subject": subject, "amended": amended }));
    send(git, event, conversation);
}

/// The `from`/`to` of `git push --porcelain`'s summary column (`abc1234..def5678`, or `+` forced
/// with three dots); None for a new branch, a deletion or an up-to-date ref.
pub fn pushed_range(stdout: &str) -> Option<(String, String)> {
    let line = stdout.lines().find(|l| l.contains('\t'))?;
    let summary = line.split('\t').nth(2)?.split_whitespace().next()?;
    let (from, to) = summary.split_once("..")?;
    let to = to.trim_start_matches('.');
    let hex = |s: &str| !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
    (hex(from) && hex(to)).then(|| (from.to_owned(), to.to_owned()))
}

/// A push moved a branch on `remote`. `commits` is how many it sent when the range is known.
pub fn push(git: &mut Git, remote: &str, branch: &str, destination: &str, new_branch: bool, stdout: &str) {
    let range = pushed_range(stdout);
    let commits = range
        .as_ref()
        .and_then(|(from, to)| git.ok(&["rev-list", "--count", &format!("{from}..{to}")]).ok())
        .and_then(|out| String::from_utf8_lossy(&out).trim().parse::<u64>().ok());
    let (from, to) = range.unzip();
    let what = match commits {
        Some(n) => format!("{n} commit{} of {branch}", if n == 1 { "" } else { "s" }),
        None if new_branch => format!("the new branch {branch}"),
        None => branch.to_owned(),
    };
    let event = Event::new("push", clip(&format!("Pushed {what} to {remote}")))
        .target(format!("{remote}/{}", destination.strip_prefix("refs/heads/").unwrap_or(destination)))
        .data(json!({ "remote": remote, "branch": branch, "ref": destination, "newBranch": new_branch, "from": from, "to": to, "commits": commits }));
    send(git, event, None);
}

/// A fetch ended well: how many remote branches it moved, added and dropped.
pub fn fetch(git: &mut Git, remote: &str, new: usize, updated: usize, gone: usize) {
    let event = Event::new("fetch", format!("Fetched {remote}: {} updated refs", new + updated + gone))
        .target(remote)
        .data(json!({ "remote": remote, "new": new, "updated": updated, "gone": gone, "refs": new + updated + gone }));
    send(git, event, None);
}

/// A pull ended well: `pulled` commits came in, by `made` (`fast-forward`, `merge`, `rebase`).
pub fn pull(git: &mut Git, remote: &str, branch: &str, pulled: u64, mode: &str, made: Option<&str>) {
    let event = Event::new("pull", format!("Pulled {pulled} commit{} into {branch} from {remote}", if pulled == 1 { "" } else { "s" }))
        .target(branch)
        .data(json!({ "remote": remote, "branch": branch, "pulled": pulled, "mode": mode, "made": made }));
    send(git, event, None);
}

/// A branch was created or deleted (`kind` is `branch.created` or `branch.deleted`).
pub fn branch(git: &mut Git, kind: &str, name: &str, upstream: Option<&str>) {
    let verb = if kind == "branch.created" { "created" } else { "deleted" };
    send(git, Event::new(kind, format!("Branch {name} {verb}")).target(name).data(json!({ "branch": name, "upstream": upstream })), None);
}

/// A worktree was created or removed (`kind` is `worktree.created` or `worktree.removed`); `how`
/// says how it ended when it was removed.
pub fn worktree(git: &mut Git, kind: &str, slug: &str, branch: &str, how: Option<&str>, conversation: Option<&str>) {
    let verb = if kind == "worktree.created" { "created" } else { "removed" };
    let event = Event::new(kind, format!("Worktree {slug} {verb}")).target(slug).data(json!({ "slug": slug, "branch": branch, "how": how }));
    send(git, event, conversation);
}

/// The facts of a pull request every `pull-request.*` event carries.
pub struct PullFacts<'a> {
    pub repo: &'a str,
    pub number: u64,
    pub url: &'a str,
    pub title: &'a str,
    pub base: &'a str,
    pub head: &'a str,
    pub draft: bool,
}

impl PullFacts<'_> {
    fn data(&self) -> Value {
        json!({ "repo": self.repo, "number": self.number, "url": self.url, "title": self.title, "base": self.base, "head": self.head, "draft": self.draft })
    }
}

/// A pull request event: `kind` is `pull-request.opened`, `.merged`, `.closed` or `.auto-merge`.
pub fn pull_request(git: &mut Git, kind: &str, facts: &PullFacts, conversation: Option<&str>) {
    let did = match kind {
        "pull-request.opened" => "opened",
        "pull-request.merged" => "merged",
        "pull-request.closed" => "closed",
        _ => "set to auto-merge",
    };
    let summary = clip(&format!("Pull request #{} {did}: {}", facts.number, facts.title));
    send(git, Event::new(kind, summary).target(facts.url).data(facts.data()), conversation);
}

/// The checks of a pull request's head commit ended: `conclusion` is `success` or `failure`.
pub fn checks_completed(git: &mut Git, facts: &PullFacts, sha: &str, conclusion: &str) {
    let mut data = facts.data();
    data["sha"] = json!(sha);
    data["conclusion"] = json!(conclusion);
    let summary = clip(&format!("Checks of pull request #{} {}: {}", facts.number, if conclusion == "success" { "passed" } else { "failed" }, facts.title));
    send(git, Event::new("checks.completed", summary).target(facts.url).data(data), None);
}
