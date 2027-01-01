//! The branch switcher's list (wiki: Git plugin › The tab and the panes, decision 11; slice
//! G1b): the `branches` handler. HEAD, its upstream and ahead and behind come from `git status`
//! parsed by `status.rs`, the operation in progress from its state files, and the branches from
//! `git for-each-ref`: each local branch with its upstream, ahead and behind and the worktree
//! that has it checked out, the remote branches no local branch stands for, and each remote with
//! the time it was last fetched.

use serde_json::{Value, json};

use crate::git::{Git, Repo};
use crate::limits::Limits;
use crate::paths::{normalize, redact, relative_to};
use crate::status;

/// Where Papote's worktrees live, under the workspace folder: `.papote/work/<slug>`, on the branch
/// `papote/<slug>` (wiki: Git plugin › Worktrees › Names). `worktree.rs` makes them there.
pub const PAPOTE_WORKTREES: &str = ".papote/work/";

/// A local branch, as `for-each-ref refs/heads` gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Local {
    pub name: String,
    pub current: bool,
    pub head: String,
    pub date: String,
    /// The upstream's short name (`origin/main`) and full name (`refs/remotes/origin/main`).
    pub upstream: Option<(String, String)>,
    /// The upstream is configured but its ref is gone.
    pub gone: bool,
    pub ahead: Option<u64>,
    pub behind: Option<u64>,
    /// The host path of the worktree that has it checked out, when one does.
    pub worktree: Option<String>,
}

impl Local {
    /// The host path of the worktree other than `top` that has it checked out, if any.
    pub fn elsewhere(&self, top: &str) -> Option<&str> {
        self.worktree.as_deref().filter(|path| relative_to(path, top).as_deref() != Some(""))
    }
}

/// A remote-tracking branch, as `for-each-ref refs/remotes` gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteBranch {
    /// `refs/remotes/origin/x`.
    pub full: String,
    pub remote: String,
    /// `x`: the branch's name on the remote.
    pub name: String,
    pub oid: String,
    pub date: String,
}

/// `ahead 1, behind 2`, `ahead 1`, `behind 2`, `gone` or empty (in step), from
/// `%(upstream:track,nobracket)`: (ahead, behind, gone).
pub fn parse_track(track: &str, has_upstream: bool) -> (Option<u64>, Option<u64>, bool) {
    if !has_upstream {
        return (None, None, false);
    }
    if track.trim() == "gone" {
        return (None, None, true);
    }
    let (mut ahead, mut behind) = (0, 0);
    for part in track.split(',') {
        let mut words = part.split_whitespace();
        match (words.next(), words.next().and_then(|n| n.parse::<u64>().ok())) {
            (Some("ahead"), Some(n)) => ahead = n,
            (Some("behind"), Some(n)) => behind = n,
            _ => {}
        }
    }
    (Some(ahead), Some(behind), false)
}

/// The local branches, most recently committed first.
pub fn locals(git: &mut Git) -> Result<Vec<Local>, String> {
    let format = "--format=%(HEAD)%00%(refname:lstrip=2)%00%(objectname:short)%00%(committerdate:iso-strict)%00%(upstream:short)%00%(upstream)%00%(upstream:track,nobracket)%00%(worktreepath)";
    let raw = git.ok(&["for-each-ref", "--sort=-committerdate", format, "refs/heads"])?;
    let text = String::from_utf8_lossy(&raw);
    Ok(text
        .lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\0').collect();
            if f.len() < 8 {
                return None;
            }
            let upstream = (!f[5].is_empty()).then(|| (f[4].to_owned(), f[5].to_owned()));
            let (ahead, behind, gone) = parse_track(f[6], upstream.is_some());
            Some(Local {
                name: f[1].to_owned(),
                current: f[0] == "*",
                head: f[2].to_owned(),
                date: f[3].to_owned(),
                upstream,
                gone,
                ahead,
                behind,
                worktree: (!f[7].is_empty()).then(|| normalize(f[7])),
            })
        })
        .collect())
}

/// The remotes' names, longest first (so `a/b` is matched before `a`).
pub fn remote_names(git: &mut Git) -> Result<Vec<String>, String> {
    let raw = git.ok(&["remote"])?;
    let mut names: Vec<String> = String::from_utf8_lossy(&raw).lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect();
    names.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    Ok(names)
}

/// The remote-tracking branches of the remotes `names`, most recently committed first, without
/// the symbolic `origin/HEAD`.
pub fn remote_branches(git: &mut Git, names: &[String]) -> Result<Vec<RemoteBranch>, String> {
    let raw =
        git.ok(&["for-each-ref", "--sort=-committerdate", "--format=%(refname)%00%(symref)%00%(objectname)%00%(committerdate:iso-strict)", "refs/remotes"])?;
    let text = String::from_utf8_lossy(&raw);
    Ok(text
        .lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\0').collect();
            if f.len() < 4 || !f[1].is_empty() {
                return None;
            }
            let rest = f[0].strip_prefix("refs/remotes/")?;
            let remote = names.iter().find(|n| rest.len() > n.len() + 1 && rest.starts_with(n.as_str()) && rest.as_bytes()[n.len()] == b'/')?;
            Some(RemoteBranch {
                full: f[0].to_owned(),
                remote: remote.clone(),
                name: rest[remote.len() + 1..].to_owned(),
                oid: f[2].to_owned(),
                date: f[3].to_owned(),
            })
        })
        .collect())
}

/// The operation in progress, with a rebase's step and its number of steps when git says them.
pub fn operation(git: &Git, repo: &Repo) -> Value {
    let Some(kind) = status::operation(git, repo) else {
        return Value::Null;
    };
    let number = |name: &str| -> Option<u64> {
        let bytes = git.host().read(&format!("{}/{name}", repo.git_dir))?;
        String::from_utf8_lossy(&bytes).trim().parse().ok()
    };
    let (step, total) = if kind == "rebase" {
        match number("rebase-merge/msgnum") {
            Some(step) => (Some(step), number("rebase-merge/end")),
            None => (number("rebase-apply/next"), number("rebase-apply/last")),
        }
    } else {
        (None, None)
    };
    let branch = (kind == "rebase").then(|| rebased_branch(git, repo)).flatten();
    json!({ "kind": kind, "step": step, "total": total, "branch": branch })
}

/// The first line of a state file of the git directory, trimmed.
fn state_line(git: &Git, repo: &Repo, name: &str) -> Option<String> {
    let bytes = git.host().read(&format!("{}/{name}", repo.git_dir))?;
    String::from_utf8_lossy(&bytes).lines().next().map(|l| l.trim().to_owned()).filter(|l| !l.is_empty())
}

/// The branch a rebase is rebasing: HEAD is detached meanwhile, and git keeps the branch in
/// `head-name` (`refs/heads/x`; `detached HEAD` when it was rebasing none).
fn rebased_branch(git: &Git, repo: &Repo) -> Option<String> {
    ["rebase-merge", "rebase-apply"]
        .iter()
        .find_map(|dir| state_line(git, repo, &format!("{dir}/head-name")))
        .and_then(|name| name.strip_prefix("refs/heads/").map(str::to_owned))
}

/// The local branch a rebase in progress is replaying onto: the one whose tip is the commit in
/// `rebase-merge/onto`, the first when several are (the current one never, it is mid-rebase).
fn rebase_onto(git: &Git, repo: &Repo, locals: &[Local]) -> Option<String> {
    let oid = state_line(git, repo, "rebase-merge/onto").or_else(|| state_line(git, repo, "rebase-apply/onto"))?;
    locals.iter().find(|l| !l.head.is_empty() && oid.starts_with(&l.head)).map(|l| l.name.clone())
}

/// A worktree's path for the view: relative to the workspace folder when inside it, and the
/// slug when it is one of Papote's (`.papote/work/<slug>`), whose conversation the view
/// may name.
pub fn worktree_json(path: &str, workspace: &str) -> Value {
    let relative = relative_to(path, workspace);
    let slug = relative.as_deref().and_then(|r| r.strip_prefix(PAPOTE_WORKTREES)).filter(|s| !s.is_empty() && !s.contains('/'));
    json!({ "path": relative.clone().unwrap_or_else(|| normalize(path)), "inWorkspace": relative.is_some(), "papote": slug.is_some(), "slug": slug })
}

/// The worktree other than this one that has `branch` checked out, if any.
pub fn checked_out_elsewhere<'a>(locals: &'a [Local], branch: &str, top: &str) -> Option<&'a str> {
    locals.iter().find(|l| l.name == branch)?.elsewhere(top)
}

/// Milliseconds since 1970 as `2026-11-27T10:04:05Z`.
pub fn iso_utc(ms: u64) -> String {
    let secs = ms / 1000;
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    let (year, month, day) = crate::blame::civil(days);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Each remote's name and fetch URL, credentials taken out, from `git remote -v`
/// (`<name>\t<url> (fetch)`): split at the tab, so a URL with spaces (`C:/My Repos/x.git`) is
/// kept whole.
pub fn fetch_urls(git: &mut Git) -> Result<Vec<(String, String)>, String> {
    let raw = git.ok(&["remote", "-v"])?;
    Ok(parse_fetch_urls(&String::from_utf8_lossy(&raw)))
}

/// [`fetch_urls`]'s parser.
pub fn parse_fetch_urls(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once('\t')?;
            let url = rest.strip_suffix(" (fetch)")?;
            Some((name.to_owned(), redact(url)))
        })
        .collect()
}

/// Each remote with its URL (credentials taken out) and when it was last fetched: the time of
/// `FETCH_HEAD` for the remotes whose URL it names (git rewrites it on each fetch, so a remote
/// fetched earlier has no time). A repository with one remote and an empty `FETCH_HEAD` (its
/// last fetch brought no branch) gets that time too. After a fetch that failed (git empties
/// `FETCH_HEAD` as it starts) each remote keeps its time from before ([`crate::fetch::FAILED`]).
pub fn remotes(git: &mut Git, repo: &Repo) -> Result<Vec<Value>, String> {
    let list = fetch_urls(git)?;
    let fetch_head = fetch_head(repo);
    let time = git.host().modified(&fetch_head);
    if let Some(kept) = crate::fetch::kept_times(git, &fetch_head, time) {
        return Ok(list
            .into_iter()
            .map(|(name, url)| json!({ "name": name, "url": url, "lastFetch": kept.get(&url).cloned().unwrap_or(Value::Null) }))
            .collect());
    }
    let named: Vec<String> = git
        .host()
        .read(&fetch_head)
        .map(|bytes| String::from_utf8_lossy(&bytes).lines().filter_map(|l| l.rsplit_once(" of ").map(|(_, url)| redact(url.trim()))).collect())
        .unwrap_or_default();
    let single = list.len() == 1 && named.is_empty();
    Ok(list
        .into_iter()
        .map(|(name, url)| {
            let fetched = time.filter(|_| single || named.iter().any(|n| same_url(n, &url))).map(iso_utc);
            json!({ "name": name, "url": url, "lastFetch": fetched })
        })
        .collect())
}

/// The repository's `FETCH_HEAD`, by its name in the component.
pub fn fetch_head(repo: &Repo) -> String {
    format!("{}/FETCH_HEAD", repo.git_dir)
}

/// Two remote URLs as git writes them in `FETCH_HEAD` and `remote -v`: a trailing `/` or `.git`
/// and the case of a Windows path do not count.
fn same_url(a: &str, b: &str) -> bool {
    let clean = |s: &str| normalize(s).trim_end_matches('/').trim_end_matches(".git").to_owned();
    let (a, b) = (clean(a), clean(b));
    a == b || (a.eq_ignore_ascii_case(&b) && a.as_bytes().get(1) == Some(&b':'))
}

fn local_json(local: &Local, workspace: &str, top: &str) -> Value {
    let elsewhere = local.elsewhere(top);
    json!({
        "name": local.name,
        "current": local.current,
        "head": local.head,
        "date": local.date,
        "upstream": local.upstream.as_ref().map(|(short, _)| short),
        "upstreamGone": local.gone,
        "ahead": local.ahead,
        "behind": local.behind,
        "worktree": elsewhere.map(|p| worktree_json(p, workspace)),
    })
}

/// The `branches` handler's answer.
pub fn list(git: &mut Git, repo: &Repo, workspace: &str, limits: &Limits) -> Result<Value, String> {
    let raw = git.ok(&["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=no"])?;
    let head = status::parse(&raw);
    let locals = locals(git)?;
    let names = remote_names(git)?;
    let remote = remote_branches(git, &names)?;
    let standing: Vec<&RemoteBranch> =
        remote.iter().filter(|r| !locals.iter().any(|l| l.name == r.name || l.upstream.as_ref().is_some_and(|(_, full)| *full == r.full))).collect();
    let max = limits.branches_listed;
    let mut operation = operation(git, repo);
    if operation.is_object() {
        let onto = operation["branch"].is_string().then(|| rebase_onto(git, repo, &locals)).flatten();
        operation["onto"] = json!(onto);
    }
    Ok(json!({
        "state": "ok",
        "branch": head.branch,
        "detached": head.branch.is_none(),
        "unborn": repo.unborn,
        "head": head.oid.as_deref().map(crate::git::short),
        "upstream": head.upstream,
        "ahead": head.ahead,
        "behind": head.behind,
        "dirty": !head.changes.is_empty() || !head.conflicts.is_empty(),
        "operation": operation,
        "local": locals.iter().take(max).map(|l| local_json(l, workspace, &repo.top)).collect::<Vec<_>>(),
        "localTotal": locals.len(),
        "remote": standing.iter().take(max).map(|r| json!({ "ref": format!("{}/{}", r.remote, r.name), "remote": r.remote, "name": r.name, "date": r.date })).collect::<Vec<_>>(),
        "remoteTotal": standing.len(),
        "remotes": remotes(git, repo)?,
    }))
}
