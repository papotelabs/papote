//! The agent's tools: the read-only `status`, `diff`, `log`, `show` and `blame` of slice G1, and
//! the writes of G2, `stage`, `unstage`, `commit` and `push` (`edit.rs`). The manifest sizes the
//! writes (`medium`, `push` `large`), and the conversation's approval level decides whether a call
//! asks the person on a card first (wiki: Plugin manifest › tools). `create_pull_request`
//! (`large` too), which pushes when it must and then asks GitHub, is in `pull_request.rs`; `show_changes`, which reads
//! and leaves a card, in `show_tool.rs` (the plugin calls it itself: its result carries the card). `git.status` for people,
//! `git__status` on the wire; wiki: Git plugin › The agent's tools. Schemas are objects with
//! `additionalProperties: false`, the arguments read with the SDK's [`Args`] (the writes' with the
//! parsers `edit.rs` shares with the handlers); a refusal is the tool's result with `isError`, its
//! text the message, so the model can correct the call.

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

use crate::blame::{self, BlameArgs};
use crate::diff::{self, Against, DiffArgs};
use crate::edit;
use crate::git::{Git, Repo};
use crate::history::{self, LogArgs};
use crate::limits::{Limits, Whitespace};
use crate::paths::{repo_path, revision};
use crate::pull_request;
use crate::show_tool;
use crate::status;

pub const NAMES: [&str; 11] = ["status", "diff", "log", "show", "blame", "stage", "unstage", "commit", "push", pull_request::NAME, show_tool::NAME];
/// The tools that change the repository. `create_pull_request` changes it only when it pushes,
/// which it says itself (`Git::pushed`).
pub const WRITES: [&str; 4] = ["stage", "unstage", "commit", "push"];

fn object(properties: Value, required: &[&str]) -> Value {
    let mut schema = json!({ "type": "object", "properties": properties, "additionalProperties": false });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    schema
}

/// The tools' names, descriptions and argument schemas.
pub fn tools() -> Value {
    let path = |what: &str| json!({ "type": "string", "description": format!("{what}, relative to the repository's top, `/`-separated.") });
    let whitespace = json!({
        "type": "string", "enum": ["all", "ignore-change", "ignore-all", "ignore-cr-at-eol"],
        "description": "How whitespace counts; default: the Diff whitespace setting.",
    });
    let rev = json!({ "type": "string", "description": "A branch, tag or commit (HEAD~2, main, 4e1c2a9); default HEAD." });
    json!([
        {
            "name": "status",
            "description": "The repository's state: branch (null when HEAD is detached), upstream, ahead and behind, every change with its \
                            staged and unstaged letters (M modified, A added, D deleted, R renamed, C copied, T type changed, . none; \
                            ? for both means untracked), conflicts, an operation in progress (merge, rebase, cherry-pick, revert, bisect), \
                            the local branches, the remotes and the last commits. Read-only.",
            "inputSchema": object(json!({}), &[]),
        },
        {
            "name": "diff",
            "description": "The patch of one changed file, or of the whole change with its file list first. Against head (the default: \
                            HEAD to the working folder, staged changes included) or staged (the index to HEAD). Untracked files are \
                            listed with the whole change and diffed alone with their path. Says binary, truncated (cut at the agent's \
                            size limit, or files only above the diff limit) and whitespaceOnly. Read-only.",
            "inputSchema": object(json!({
                "path": path("A changed file; none: the whole change"),
                "against": { "type": "string", "enum": ["head", "staged", "base"], "description": "What to compare to; default head. base (the branch a conversation's worktree started from) is not available yet." },
                "whitespace": whitespace,
            }), &[]),
        },
        {
            "name": "log",
            "description": "Commits of the branch, or of one file followed through renames: hash, subject, author, date and the \
                            conversation that made it (its Papote-Conversation trailer), newest first. Read-only.",
            "inputSchema": object(json!({
                "path": path("Only the commits that changed this file"),
                "rev": rev,
                "limit": { "type": "integer", "minimum": 1, "description": "How many commits; default and most: the Commits listed setting." },
                "search": { "type": "string", "description": "Only commits that add or remove this text (git log -S)." },
            }), &[]),
        },
        {
            "name": "show",
            "description": "One commit: its message, author, committer, parents, the conversation that made it, the files it changed with \
                            their counts, and its patch, cut at the agent's size limit (a merge: against its first parent). Read-only.",
            "inputSchema": object(json!({ "rev": rev, "whitespace": whitespace }), &[]),
        },
        {
            "name": "blame",
            "description": "Who last changed each line of a file, as rows of consecutive lines from one commit: start, end, commit, \
                            author, date, summary and the conversation its Papote-Conversation trailer names; uncommitted lines are \
                            marked. A range keeps the answer small. Read-only.",
            "inputSchema": object(json!({
                "path": path("The file"),
                "start": { "type": "integer", "minimum": 1, "description": "First line, from 1; default 1." },
                "end": { "type": "integer", "minimum": 1, "description": "Last line, included; default the last." },
                "rev": { "type": "string", "description": "Blame the file as it is at this revision; default the working folder." },
                "whitespace": whitespace,
            }), &["path"]),
        },
        {
            "name": "stage",
            "description": "Stages files for the next commit (git add): give paths, or all: true for every change, new files and deletions \
                            included. The approval level may ask the person first. Answers ok, or a refusal with its reason and message.",
            "inputSchema": object(json!({
                "paths": { "type": "array", "items": { "type": "string" }, "description": "Files or folders, relative to the repository's top, `/`-separated; taken literally, never as patterns." },
                "all": { "type": "boolean", "description": "Stage every change instead of paths." },
            }), &[]),
        },
        {
            "name": "unstage",
            "description": "Takes files out of the next commit (git restore --staged; before the first commit, git rm --cached): give paths, \
                            or all: true. The files themselves are not changed. The approval level may ask the person first.",
            "inputSchema": object(json!({
                "paths": { "type": "array", "items": { "type": "string" }, "description": "Files or folders, relative to the repository's top, `/`-separated; taken literally, never as patterns." },
                "all": { "type": "boolean", "description": "Unstage everything instead of paths." },
            }), &[]),
        },
        {
            "name": "commit",
            "description": "Commits what is staged with the message (git commit; hooks and signing are off). Refused for an empty message, \
                            nothing staged, a merge conflict, a merge, rebase, cherry-pick or revert in progress, or when no author is set \
                            (the plugin's settings Commit author name and email, else the repository's user.name and user.email). \
                            amend: true replaces the last commit instead, with what is staged added to it: with a message, that message replaces its one; \
                            with an empty message, its message is kept as it was (refused when nothing is staged too, as the amend would change nothing). \
                            The commit names this conversation in a Papote-Conversation trailer, added to a kept message too unless it already has it. \
                            The approval level may ask the person first. Answers the new commit's short hash.",
            "inputSchema": object(json!({
                "message": { "type": "string", "description": "The commit message: a subject line, then optionally a blank line and a body. Empty only with amend: the last commit's message is kept." },
                "amend": { "type": "boolean", "description": "Replace the last commit with it plus what is staged: with this message, or keeping its own when message is empty (then something must be staged); default false." },
            }), &["message"]),
        },
        {
            "name": "push",
            "description": "Pushes a branch (default the current one) to its upstream; with setUpstream: true, to origin as a new upstream. \
                            Never forced: a push the remote rejects is refused, and fetching and integrating is for the person. Pushes \
                            only to https remotes (github.com), never to a local folder; a github.com remote uses the Git token of the \
                            plugin's settings. The approval level may ask the person first.",
            "inputSchema": object(json!({
                "remote": { "type": "string", "description": "The remote to push to; default the branch's upstream remote, else origin." },
                "branch": { "type": "string", "description": "The local branch to push; default the current branch." },
                "setUpstream": { "type": "boolean", "description": "Make the remote branch the branch's upstream (git push -u); needed for a branch that has none; default false." },
            }), &[]),
        },
        pull_request::schema(),
        show_tool::schema(),
    ])
}

/// The arguments a tool takes: its schema's keys.
fn allowed(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "status" => &[],
        "diff" => &["path", "against", "whitespace"],
        "log" => &["path", "rev", "limit", "search"],
        "show" => &["rev", "whitespace"],
        "blame" => &["path", "start", "end", "rev", "whitespace"],
        "stage" | "unstage" => &edit::TARGET_KEYS,
        "commit" => &edit::COMMIT_KEYS,
        "push" => &edit::PUSH_KEYS,
        pull_request::NAME => &pull_request::KEYS,
        show_tool::NAME => &show_tool::KEYS,
        _ => return None,
    })
}

fn whitespace(args: &Args, default: Whitespace) -> Result<Whitespace, String> {
    match args.opt_string("whitespace")? {
        None => Ok(default),
        Some(text) => Whitespace::parse(text).ok_or_else(|| format!("whitespace must be all, ignore-change, ignore-all or ignore-cr-at-eol, not {text}")),
    }
}

fn path(args: &Args) -> Result<Option<String>, String> {
    args.opt_string("path")?.map(repo_path).transpose()
}

fn rev(args: &Args) -> Result<Option<String>, String> {
    args.opt_string("rev")?.map(revision).transpose()
}

/// A whole number from 1.
fn count(args: &Args, key: &str) -> Result<Option<u64>, String> {
    args.opt_int_at_least(key, 1)
}

/// A write's answer as a tool's result: a refusal is the tool's error, its message the text.
fn written(answer: Result<Value, Value>) -> Result<Value, String> {
    match answer {
        Ok(answer) if answer["ok"] == json!(true) => Ok(answer),
        Ok(refusal) | Err(refusal) => {
            let reason = refusal["reason"].as_str().unwrap_or("failed");
            Err(format!("{reason}: {}", refusal["message"].as_str().unwrap_or("git did not do it")))
        }
    }
}

/// Checks a call's arguments before git runs: an unknown tool, or an argument not in the tool's
/// schema, is refused here; [`call`] reads each argument's type.
pub fn check(name: &str, arguments: &Value) -> Result<(), String> {
    let allowed = allowed(name).ok_or_else(|| format!("no tool {name}: Git has {}", NAMES.join(", ")))?;
    Args::new(arguments).only_for(allowed, &format!("git.{name}"))
}

/// Runs a tool whose arguments [`check`] accepted. `conversation` is the id of the conversation
/// whose agent calls it, for `commit`'s trailer and a pull request's body.
pub fn call(git: &mut Git, repo: &Repo, limits: &Limits, name: &str, arguments: &Value, conversation: Option<&str>) -> Result<Value, String> {
    let args = Args::new(arguments);
    match name {
        "stage" => written(edit::stage(git, &edit::targets_of(&args)?)),
        "unstage" => written(edit::unstage(git, repo, &edit::targets_of(&args)?)),
        "commit" => {
            let commit = edit::CommitArgs { conversation, ..edit::commit_of(&args)? };
            written(edit::commit(git, repo, limits, &commit))
        }
        "push" => {
            let push = edit::push_of(&args)?;
            git.set_timeout(edit::PUSH_TOOL_MS);
            written(edit::push(git, repo, &push))
        }
        pull_request::NAME => {
            let pull = pull_request::PullArgs { conversation, ..pull_request::args_of(&args)? };
            written(pull_request::create(git, repo, &pull))
        }
        "status" => status::tool(git, repo, limits),
        "diff" => {
            let against = match args.opt_string("against")? {
                None => Against::Head,
                Some(text) => Against::parse(text).ok_or_else(|| format!("against must be head, staged or base, not {text}"))?,
            };
            diff::tool(git, repo, &DiffArgs { path: path(&args)?, against, whitespace: whitespace(&args, limits.whitespace)? }, limits)
        }
        "log" => {
            let limit = count(&args, "limit")?.map_or(limits.commits_listed, |n| usize::try_from(n).unwrap_or(usize::MAX).min(limits.commits_listed));
            let search = args.opt_string("search")?.filter(|s| !s.is_empty()).map(str::to_owned);
            history::log(git, repo, &LogArgs { path: path(&args)?, rev: rev(&args)?, limit, search })
        }
        "show" => {
            if repo.unborn && args.get("rev").is_none() {
                return Err("no commits yet: nothing to show on this branch".to_owned());
            }
            let rev = rev(&args)?.unwrap_or_else(|| "HEAD".to_owned());
            history::show(git, &rev, whitespace(&args, limits.whitespace)?, limits)
        }
        "blame" => {
            let path = path(&args)?.ok_or("path is required: the file to blame")?;
            let line = |key: &str| count(&args, key).map(|n| n.map(|n| u32::try_from(n).unwrap_or(u32::MAX)));
            let (start, end) = (line("start")?, line("end")?);
            if let (Some(start), Some(end)) = (start, end)
                && end < start
            {
                return Err(format!("end ({end}) is before start ({start})"));
            }
            let answer = blame::tool(
                git,
                repo,
                &BlameArgs { path: path.clone(), start, end, rev: rev(&args)?, whitespace: whitespace(&args, limits.whitespace)? },
                limits,
            )?;
            match blame::too_many_rows(&path, answer.to_string().len()) {
                Some(message) => Err(format!("{message} (start, end)")),
                None => Ok(answer),
            }
        }
        _ => Err(format!("no tool {name}")),
    }
}
