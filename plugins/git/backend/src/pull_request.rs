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
//! - **The push.** A branch with no upstream, or with commits its upstream lacks, is pushed
//!   first, by `edit::push` as `git.push` does it: never forced, https only, to `origin` with the
//!   upstream set when it had none. A push that is refused is the tool's refusal.
//! - **The order.** What can be refused without touching the remote is checked first, and the
//!   default branch is read before the push, so a token GitHub does not accept is found out
//!   before anything is pushed. When the push went and GitHub then refuses the pull request, the
//!   refusal says the branch was pushed.
//! - **The body** ends with the reference an agent's commits carry, `Papote-Conversation: <id>`,
//!   when the call knows its conversation.

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

use crate::branches;
use crate::edit::{self, PushArgs};
use crate::fetch::pick_for;
use crate::git::{Git, Repo};
use crate::github::{self, Pull};
use crate::host::{HttpRequest, HttpResponse};
use crate::network;
use crate::paths::clip;
use crate::switch::{check_name, exists, not_run, refusal};

/// The tool's bare name.
pub const NAME: &str = "create_pull_request";
/// Its arguments.
pub const KEYS: [&str; 5] = ["title", "body", "base", "head", "draft"];
/// How long its push may take: the call has 120 s in all, and GitHub is asked after the push.
pub const PUSH_MS: u32 = 60_000;
/// The longest title GitHub takes, in characters.
const MAX_TITLE: usize = 256;
/// The longest body taken, in bytes (GitHub takes 65,536 characters, the reference included).
const MAX_BODY: usize = 60_000;

/// What `create_pull_request` is asked.
pub struct PullArgs<'a> {
    pub title: &'a str,
    pub body: Option<&'a str>,
    pub base: Option<&'a str>,
    pub head: Option<&'a str>,
    pub draft: bool,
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
        conversation: None,
    })
}

/// The schema of `git.create_pull_request`.
pub fn schema() -> Value {
    json!({
        "name": NAME,
        "description": "Opens a pull request on GitHub for a branch of this repository (head, default the current branch) into base \
                        (default the repository's default branch). The branch is pushed first when it has no upstream or has commits \
                        its upstream lacks, as git.push does: never forced, https only, to origin with the upstream set when it had \
                        none. Only for a remote on github.com reached over https, signed in with the Git token of the plugin's \
                        settings (it needs the pull requests: write permission). The body ends with this conversation's \
                        Papote-Conversation reference. The approval level asks the person first. Answers the pull request's number \
                        and url, its base, head and draft state, and pushed (whether commits were pushed for it); a refusal says \
                        why, and when one is open already for the branch, its url.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "title": { "type": "string", "description": "The pull request's title: one line that says what the change does." },
                "body": { "type": "string", "description": "Its description, in Markdown: what changed and why, and how it was checked." },
                "base": { "type": "string", "description": "The branch to merge into; default the repository's default branch on GitHub." },
                "head": { "type": "string", "description": "The local branch to merge; default the current branch (refused when HEAD is detached)." },
                "draft": { "type": "boolean", "description": "Open it as a draft; default false." },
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

/// Whether `branch` has commits the remote branch it tracks, as last fetched, does not.
fn ahead(git: &mut Git, tracking: &str, branch: &str) -> Result<bool, Value> {
    let out = git.ok(&["rev-list", "--count", &format!("{tracking}..refs/heads/{branch}")]).map_err(|m| not_run(git, m))?;
    Ok(String::from_utf8_lossy(&out).trim() != "0")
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

/// `create_pull_request { title, body?, base?, head?, draft? }`.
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
    let mut urls = network::urls(git, &remote, false).map_err(|m| not_run(git, m))?;
    urls.extend(network::urls(git, &remote, true).map_err(|m| not_run(git, m))?);
    let repository = github::repository_of(&urls, &remote)?;
    // The branch's name on GitHub: the one it tracks, else its own, which the push gives it.
    let head = upstream.as_ref().map_or(branch.as_str(), |(_, merge)| merge.strip_prefix("refs/heads/").unwrap_or(merge)).to_owned();
    let to_push = match &upstream {
        None => true,
        Some(_) => {
            let tracking = format!("refs/remotes/{remote}/{head}");
            !exists(git, &tracking)? || ahead(git, &tracking, &branch)?
        }
    };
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
    let mut pushed = false;
    if to_push {
        git.set_timeout(PUSH_MS);
        let answer = edit::push(git, repo, &PushArgs { remote: None, branch: Some(&branch), set_upstream: upstream.is_none() })?;
        if answer["ok"] != json!(true) {
            return Ok(answer);
        }
        // The upstream may be new even when no commit went: the views read again either way.
        git.pushed = true;
        pushed = answer["upToDate"] != json!(true);
    }
    let pull = Pull { title, body: args.body, base: &base, head: &head, draft: args.draft, conversation: args.conversation };
    let outcome = ask(git, &github::create_request(&repository, &pull), true).and_then(|response| github::created(&response, &repository, &pull));
    match outcome {
        Ok(mut answer) => {
            answer["pushed"] = json!(pushed);
            answer["remote"] = json!(remote);
            Ok(answer)
        }
        Err(mut answer) => {
            // GitHub says one is open and not where: ask for it, and go without when that fails.
            if answer["reason"] == json!("exists")
                && let Ok(response) = git.http(&github::open_request(&repository, &head))
                && let Some((number, url)) = github::open_pull(&response, &repository)
            {
                answer["message"] = json!(format!("{}: {url}", answer["message"].as_str().unwrap_or_default()));
                answer["number"] = json!(number);
                answer["url"] = json!(url);
            }
            Ok(after_push(answer, pushed, &branch, &remote))
        }
    }
}
