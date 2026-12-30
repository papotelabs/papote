//! The agent's `git.create_pull_request`: opens a pull request on GitHub for a branch of the
//! repository, through GitHub's REST API (`github.rs`), signed in with the Git token, which the
//! plugin names by reference and never holds.
//!
//! - **Which repository.** The one the branch's upstream remote names, else `origin`'s (else the
//!   only remote's): every URL of that remote must be an https one on github.com, and all of
//!   them the same repository. Anything else is refused before a request is made.
//! - **Which branches.** `head` is a local branch, by default the current one (a detached HEAD
//!   is refused); GitHub is given the name of the branch it tracks. `base` is by default the
//!   repository's default branch, asked of GitHub.
//! - **The push.** A branch with no upstream is pushed first; one with an upstream is pushed when
//!   the remote, asked now (`git ls-remote`, never the tracking branch, which may be stale), has
//!   no branch of the head's name or has it at another commit than the local branch. The push is
//!   `edit::push`'s, as `git.push` does it (never forced, https only, the upstream set when it had
//!   none), bound to the remote, the remote branch and the push URLs checked here: a config
//!   changed in between refuses it rather than send it elsewhere. A push that is refused (a
//!   remote ahead included) is the tool's refusal.
//! - **The order.** What can be refused without touching the remote is checked first, and the
//!   default branch is read before the remote is, so a token GitHub does not accept is found out
//!   before anything is pushed. When the push went and GitHub then refuses the pull request, the
//!   refusal says the branch was pushed.
//! - **The answer** names the local commit (`commit`); when GitHub's head is at another commit,
//!   or it does not say, the pull request is still a success, with a `warning` that names both.
//!   When the request that opens it broke off after it may have been sent, the answer says the
//!   pull request may exist (`outcome-unknown`, as a timeout does).
//! - **The body** ends with the reference an agent's commits carry, `Papote-Conversation: <id>`,
//!   when the call knows its conversation.

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

use crate::auto_merge;
use crate::branches;
use crate::edit::{self, Bound, PushArgs};
use crate::fetch::pick_for;
use crate::git::{Git, Repo};
use crate::github::{self, Pull};
use crate::host::{HttpRequest, HttpResponse};
use crate::network;
use crate::paths::clip;
use crate::pr_meta;
use crate::switch::{check_name, exists, not_run, refusal};

/// The tool's bare name.
pub const NAME: &str = "create_pull_request";
/// Its arguments.
pub const KEYS: [&str; 6] = ["title", "body", "base", "head", "draft", "autoMerge"];
/// How long its push may take: the call has 120 s in all, and GitHub is asked after the push.
pub const PUSH_MS: u32 = 60_000;
/// How long reading the head's branch on the remote (`git ls-remote`) may take.
pub const LIST_MS: u32 = 20_000;
/// The longest title GitHub takes, in characters.
pub(crate) const MAX_TITLE: usize = 256;
/// The longest body taken, in bytes (GitHub takes 65,536 characters, the reference included).
pub(crate) const MAX_BODY: usize = 60_000;

/// What `create_pull_request` is asked.
pub struct PullArgs<'a> {
    pub title: &'a str,
    pub body: Option<&'a str>,
    pub base: Option<&'a str>,
    pub head: Option<&'a str>,
    pub draft: bool,
    /// Whether to enable auto-merge (squash); None: yes unless it is a draft.
    pub auto_merge: Option<bool>,
    /// The id of the conversation whose agent calls (`_meta["papote/conversation"].id`), which
    /// the body then ends with; not an argument.
    pub conversation: Option<&'a str>,
}

/// Reads a call's arguments ([`KEYS`] only); the conversation is not one of them.
pub fn args_of<'a>(args: &Args<'a>) -> Result<PullArgs<'a>, String> {
    args.only(&KEYS)?;
    Ok(PullArgs {
        title: args.string("title")?,
        body: args.opt_string("body")?,
        base: args.opt_string("base")?,
        head: args.opt_string("head")?,
        draft: args.flag("draft")?,
        auto_merge: args.opt_bool("autoMerge")?,
        conversation: None,
    })
}

/// The schema of `git.create_pull_request`.
pub fn schema() -> Value {
    json!({
        "name": NAME,
        "description": "Opens a pull request on GitHub for a branch of this repository (head, default the current branch) into base \
                        (default the repository's default branch). The branch is pushed first when it has no upstream, or when the \
                        remote, asked now, lacks it or has it at another commit, as git.push does: never forced (a remote ahead is \
                        refused), https only, to origin with the upstream set when it had none. Only for a remote on github.com \
                        reached over https, signed in with the Git token of the plugin's settings (it needs the pull requests: write \
                        permission). The body ends with this conversation's Papote-Conversation reference. The approval level asks \
                        the person first. Answers the pull request's number and url, its base, head and draft state, commit (the \
                        local commit it should hold) and pushed (whether commits were pushed for it), with a warning when GitHub's \
                        head is at another commit; a refusal says why, and when one is open already from this head into this base, \
                        its url. outcome-unknown or timeout: it may have been opened; look before trying again. Unless autoMerge is \
                        false or it is a draft, it then enables GitHub auto-merge (squash); the answer's autoMerge is { enabled: true } \
                        or { enabled: false, reason }: a refusal of GitHub never fails the tool.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "title": { "type": "string", "description": "The pull request's title: one line that says what the change does." },
                "body": { "type": "string", "description": "Its description, in Markdown: what changed and why, and how it was checked." },
                "base": { "type": "string", "description": "The branch to merge into; default the repository's default branch on GitHub." },
                "head": { "type": "string", "description": "The local branch to merge; default the current branch (refused when HEAD is detached)." },
                "draft": { "type": "boolean", "description": "Open it as a draft; default false." },
                "autoMerge": { "type": "boolean", "description": "Enable GitHub auto-merge (squash) once the pull request is open, so it merges when its checks pass; default true, false for a draft (a draft cannot auto-merge)." },
            },
            "required": ["title"],
            "additionalProperties": false,
        },
    })
}

/// Sends `request`; a request that got no answer is a refusal. `create` says whether it is the
/// one that opens the pull request.
fn ask(git: &mut Git, request: &HttpRequest, create: bool) -> Result<HttpResponse, Value> {
    git.http(request).map_err(|error| github::unanswered(&error, create))
}

/// The commit `branch` is at, in full.
fn commit_of(git: &mut Git, branch: &str) -> Result<String, Value> {
    // `refs/heads/…` cannot read as an option.
    let out = git.ok(&["rev-parse", "--verify", &format!("refs/heads/{branch}^{{commit}}")]).map_err(|m| not_run(git, m))?;
    Ok(String::from_utf8_lossy(&out).trim().to_ascii_lowercase())
}

/// What `git ls-remote` asks: the remote, by its name, and the URLs that decide whether the run
/// gets the Git token ([`network::run`]).
#[cfg(not(feature = "smoke-api"))]
fn listed(remote: &str, urls: &[String]) -> (String, Vec<String>) {
    (remote.to_owned(), urls.to_vec())
}

/// For `scripts/pr-smoke.mjs` alone: a local folder fixed when the component is compiled
/// (`PAPOTE_GIT_SMOKE_REMOTE`) stands in for github.com, which the smoke never reaches.
#[cfg(feature = "smoke-api")]
fn listed(remote: &str, urls: &[String]) -> (String, Vec<String>) {
    match option_env!("PAPOTE_GIT_SMOKE_REMOTE") {
        Some(folder) => (folder.to_owned(), vec![folder.to_owned()]),
        None => (remote.to_owned(), urls.to_vec()),
    }
}

/// The commit the branch `refs/heads/<head>` is at on `remote` now, asked of the remote itself
/// (`git ls-remote`), never of its tracking branch, which may be stale; None when the remote has
/// no such branch. Err is the tool's answer: the remote could not be read.
fn remote_commit(git: &mut Git, remote: &str, urls: &[String], head: &str) -> Result<Option<String>, Value> {
    let name = format!("refs/heads/{head}");
    let (target, urls) = listed(remote, urls);
    git.set_timeout(LIST_MS);
    let output = network::run(git, &urls, false, &["ls-remote", "--end-of-options", &target, &name]).map_err(|m| not_run(git, m))?;
    if output.exit_code != Some(0) {
        return Err(network::failed("ls-remote", &output, remote));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let found = stdout.lines().filter_map(|line| line.split_once('\t')).find(|(_, reference)| reference.trim_end() == name);
    Ok(found.map(|(sha, _)| sha.trim().to_ascii_lowercase()))
}

/// A refusal that came after the push: it says so, for the branch stays on the remote.
fn after_push(mut answer: Value, pushed: bool, branch: &str, remote: &str) -> Value {
    if pushed {
        let message = answer["message"].as_str().unwrap_or_default();
        answer["message"] = json!(format!("{message}. The branch {branch} was pushed to {remote} before that, and stays there"));
        answer["pushed"] = json!(true);
    }
    answer
}

/// `create_pull_request { title, body?, base?, head?, draft?, autoMerge? }`.
pub fn create(git: &mut Git, repo: &Repo, args: &PullArgs) -> Result<Value, Value> {
    if repo.unborn {
        return Ok(refusal("no-commits", "there is no commit yet: commit first"));
    }
    let title = args.title.trim();
    if title.is_empty() {
        return Ok(refusal("empty-title", "the title is empty: say what the pull request does"));
    }
    if title.chars().count() > MAX_TITLE || title.chars().any(char::is_control) {
        return Ok(refusal("invalid-title", format!("the title is one line of at most {MAX_TITLE} characters: put the rest in the body")));
    }
    if args.body.is_some_and(|body| body.len() > MAX_BODY || body.contains('\0')) {
        return Ok(refusal("invalid-body", "the body has a NUL character or is over 60,000 bytes"));
    }
    if let Some(base) = args.base
        && !github::is_branch(base)
    {
        return Ok(refusal("invalid-base", format!("{:?} is not a branch's name", clip(base))));
    }
    let branch = match args.head {
        Some(head) => {
            check_name(git, head)?;
            if !exists(git, &format!("refs/heads/{head}"))? {
                return Ok(refusal("not-found", format!("there is no local branch {head}: head is a branch of this repository")));
            }
            head.to_owned()
        }
        None => match edit::current_branch(git)? {
            Some(branch) => branch,
            None => return Ok(refusal("detached", "HEAD is detached: switch to a branch, or name the branch the pull request is for (head)")),
        },
    };
    let names = branches::remote_names(git).map_err(|m| not_run(git, m))?;
    let upstream = edit::upstream_of(git, &branch)?.filter(|(remote, _)| names.contains(remote));
    let remote = match &upstream {
        Some((remote, _)) => remote.clone(),
        None => pick_for(&names, None, "open a pull request on")?,
    };
    let push_urls = network::urls(git, &remote, true).map_err(|m| not_run(git, m))?;
    let mut urls = network::urls(git, &remote, false).map_err(|m| not_run(git, m))?;
    urls.extend(push_urls.iter().cloned());
    let repository = github::repository_of(&urls, &remote)?;
    // From the first request to GitHub to its last answer: the push in between is a step of it.
    let work = crate::activity::begin("pull-request", format!("Opening a pull request for {branch}"));
    // The branch's name on GitHub: the one it tracks, else its own, which the push gives it.
    let head = upstream.as_ref().map_or(branch.as_str(), |(_, merge)| merge.strip_prefix("refs/heads/").unwrap_or(merge)).to_owned();
    let base = match args.base {
        Some(base) => base.to_owned(),
        None => {
            let response = ask(git, &github::repository_request(&repository), false)?;
            github::default_branch(&response, &repository)?
        }
    };
    if base == head {
        return Ok(refusal(
            "same-branch",
            format!(
                "the head and the base are both {head}: a pull request merges one branch into another. Name the branch to merge into (base) or the one to merge (head)"
            ),
        ));
    }
    // The commit the pull request must hold, and whether the remote has it at the head's name
    // now: asked of the remote, after GitHub has taken the token.
    let commit = commit_of(git, &branch)?;
    let to_push = match &upstream {
        None => true,
        Some(_) => remote_commit(git, &remote, &urls, &head)?.as_deref() != Some(commit.as_str()),
    };
    let mut pushed = false;
    if to_push {
        git.set_timeout(PUSH_MS);
        // To the remote, the branch and the push URLs checked above, and nowhere else.
        let to = format!("refs/heads/{head}");
        let bound = Some(Bound { to: &to, urls: &push_urls });
        work.step(Some(&format!("Pushing {branch} to {remote}")));
        let answer = edit::push(git, repo, &PushArgs { remote: Some(&remote), branch: Some(&branch), set_upstream: upstream.is_none(), bound })?;
        if answer["ok"] != json!(true) {
            // Some push URLs took it before another failed: the views read again all the same.
            git.pushed = answer["partlyPushed"] == json!(true);
            return Ok(answer);
        }
        // The upstream may be new even when no commit went: the views read again either way.
        git.pushed = true;
        pushed = answer["upToDate"] != json!(true);
        work.step(None);
    }
    let pull = Pull { title, body: args.body, base: &base, head: &head, draft: args.draft, conversation: args.conversation };
    let mut node = None;
    let outcome = ask(git, &github::create_request(&repository, &pull), true).and_then(|response| {
        node = auto_merge::node_id(&response);
        github::created(&response, &repository, &pull, &commit)
    });
    match outcome {
        Ok(mut answer) => {
            answer["pushed"] = json!(pushed);
            answer["remote"] = json!(remote);
            let wanted = auto_merge::wanted(args.auto_merge, args.draft);
            answer["autoMerge"] = auto_merge::enable(git, wanted, answer["draft"] == json!(true), node.as_deref());
            pr_meta::attach_answer(git, &repository.slug(), title, &branch, &mut answer);
            work.done();
            if let (Some(number), Some(url)) = (answer["number"].as_u64(), answer["url"].as_str()) {
                let slug = repository.slug();
                let facts = crate::events::PullFacts {
                    repo: &slug,
                    number,
                    url,
                    title,
                    base: answer["base"].as_str().unwrap_or(&base),
                    head: answer["head"].as_str().unwrap_or(&head),
                    draft: answer["draft"] == json!(true),
                };
                crate::events::pull_request(git, "pull-request.opened", &facts, args.conversation);
                // The Pull requests panel must not report it again when it sees it open.
                crate::observe::note_opened(git, &slug, number);
                if answer["autoMerge"]["enabled"] == json!(true) {
                    crate::events::pull_request(git, "pull-request.auto-merge", &facts, args.conversation);
                }
            }
            Ok(answer)
        }
        Err(mut answer) => {
            // GitHub says one is open and not where: ask for it, and go without when that fails
            // or names another pull request than this head's into this base.
            if answer["reason"] == json!("exists")
                && let Ok(response) = git.http(&github::open_request(&repository, &head, &base))
                && let Some(open) = github::open_pull_full(&response, &repository, &head, &base)
            {
                answer["message"] = json!(format!("{}: {}", answer["message"].as_str().unwrap_or_default(), open.url));
                answer["number"] = json!(open.number);
                answer["url"] = json!(open.url);
                // The conversation links to the pull request it found open, as to one it opened.
                let pr = pr_meta::Pr {
                    repository: &repository.slug(),
                    number: open.number,
                    url: &open.url,
                    title: &open.title,
                    draft: open.draft,
                    head: &head,
                    base: &base,
                    remote: &remote,
                    branch: &branch,
                };
                if let Some(why) = pr_meta::attach(git, &pr) {
                    answer["conversationItem"] = json!({ "attached": false, "reason": why });
                }
            }
            Ok(after_push(answer, pushed, &branch, &remote))
        }
    }
}
