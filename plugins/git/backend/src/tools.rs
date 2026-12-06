//! The agent's tools: the read-only `status`, `diff`, `log`, `show` and `blame` of slice G1, and
//! the writes of G2, `stage`, `unstage`, `commit` and `push` (`edit.rs`), each of which the person
//! confirms on a card first (`plugin.json` › `confirm`). `git.status` for people, `git__status` on
//! the wire; wiki: Git plugin › The agent's tools. Schemas are objects with
//! `additionalProperties: false`; a refusal is the tool's result with `isError`, its text the
//! message, so the model can correct the call.

use serde_json::{Value, json};

use crate::blame::{self, BlameArgs};
use crate::diff::{self, Against, DiffArgs};
use crate::edit;
use crate::git::{Git, Repo};
use crate::history::{self, LogArgs};
use crate::limits::{Limits, Whitespace};
use crate::paths::{repo_path, revision};
use crate::status;

pub const NAMES: [&str; 9] = ["status", "diff", "log", "show", "blame", "stage", "unstage", "commit", "push"];
/// The tools that change the repository.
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
                            included. The person confirms first. Answers ok, or a refusal with its reason and message.",
            "inputSchema": object(json!({
                "paths": { "type": "array", "items": { "type": "string" }, "description": "Files or folders, relative to the repository's top, `/`-separated; taken literally, never as patterns." },
                "all": { "type": "boolean", "description": "Stage every change instead of paths." },
            }), &[]),
        },
        {
            "name": "unstage",
            "description": "Takes files out of the next commit (git restore --staged; before the first commit, git rm --cached): give paths, \
                            or all: true. The files themselves are not changed. The person confirms first.",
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
                            amend: true replaces the last commit instead. The person confirms first. Answers the new commit's short hash.",
            "inputSchema": object(json!({
                "message": { "type": "string", "description": "The commit message: a subject line, then optionally a blank line and a body." },
                "amend": { "type": "boolean", "description": "Replace the last commit with what is staged and this message; default false." },
            }), &["message"]),
        },
        {
            "name": "push",
            "description": "Pushes a branch (default the current one) to its upstream; with setUpstream: true, to origin as a new upstream. \
                            Never forced: a push the remote rejects is refused, and fetching and integrating is for the person. Reaches \
                            https remotes (github.com) and local folders; an https remote uses the Git token of the plugin's settings. \
                            The person confirms first.",
            "inputSchema": object(json!({
                "remote": { "type": "string", "description": "The remote to push to; default the branch's upstream remote, else origin." },
                "branch": { "type": "string", "description": "The local branch to push; default the current branch." },
                "setUpstream": { "type": "boolean", "description": "Make the remote branch the branch's upstream (git push -u); needed for a branch that has none; default false." },
            }), &[]),
        },
    ])
}

/// The arguments, checked: only the keys of the tool's schema (`null` counts as absent).
struct Args<'a>(&'a serde_json::Map<String, Value>);

impl<'a> Args<'a> {
    fn new(name: &str, value: &'a Value, allowed: &[&str]) -> Result<Self, String> {
        static EMPTY: std::sync::OnceLock<serde_json::Map<String, Value>> = std::sync::OnceLock::new();
        let map = match value {
            Value::Object(map) => map,
            Value::Null => EMPTY.get_or_init(serde_json::Map::new),
            _ => return Err(format!("{name}: the arguments must be an object")),
        };
        if let Some(key) = map.iter().find(|(k, v)| !v.is_null() && !allowed.contains(&k.as_str())).map(|(k, _)| k) {
            return Err(format!("{name}: unknown argument {key}; it takes {}", if allowed.is_empty() { "none".to_owned() } else { allowed.join(", ") }));
        }
        Ok(Self(map))
    }

    fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key).filter(|v| !v.is_null())
    }

    fn string(&self, key: &str) -> Result<Option<&str>, String> {
        match self.get(key) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s)),
            Some(_) => Err(format!("{key} must be a string")),
        }
    }

    fn flag(&self, key: &str) -> Result<Option<bool>, String> {
        match self.get(key) {
            None => Ok(None),
            Some(Value::Bool(b)) => Ok(Some(*b)),
            Some(_) => Err(format!("{key} must be true or false")),
        }
    }

    fn count(&self, key: &str) -> Result<Option<u64>, String> {
        match self.get(key) {
            None => Ok(None),
            Some(v) => v.as_u64().filter(|n| *n >= 1).map(Some).ok_or_else(|| format!("{key} must be a whole number from 1")),
        }
    }

    fn whitespace(&self, default: Whitespace) -> Result<Whitespace, String> {
        match self.string("whitespace")? {
            None => Ok(default),
            Some(text) => Whitespace::parse(text).ok_or_else(|| format!("whitespace must be all, ignore-change, ignore-all or ignore-cr-at-eol, not {text}")),
        }
    }

    fn path(&self) -> Result<Option<String>, String> {
        self.string("path")?.map(repo_path).transpose()
    }

    fn rev(&self) -> Result<Option<String>, String> {
        self.string("rev")?.map(revision).transpose()
    }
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

/// Checks a call's arguments before git runs: an unknown tool or a bad argument is refused here.
pub fn check(name: &str, arguments: &Value) -> Result<(), String> {
    let allowed: &[&str] = match name {
        "status" => &[],
        "diff" => &["path", "against", "whitespace"],
        "log" => &["path", "rev", "limit", "search"],
        "show" => &["rev", "whitespace"],
        "blame" => &["path", "start", "end", "rev", "whitespace"],
        "stage" | "unstage" => &["paths", "all"],
        "commit" => &["message", "amend"],
        "push" => &["remote", "branch", "setUpstream"],
        _ => return Err(format!("no tool {name}: Git has {}", NAMES.join(", "))),
    };
    Args::new(name, arguments, allowed).map(|_| ())
}

/// Runs a tool whose arguments [`check`] accepted.
pub fn call(git: &mut Git, repo: &Repo, limits: &Limits, name: &str, arguments: &Value) -> Result<Value, String> {
    let empty = json!({});
    let arguments = if arguments.is_null() { &empty } else { arguments };
    let args = Args::new(
        name,
        arguments,
        &["path", "against", "whitespace", "rev", "limit", "search", "start", "end", "paths", "all", "message", "amend", "remote", "branch", "setUpstream"],
    )?;
    match name {
        "stage" | "unstage" => {
            let targets = edit::targets(args.get("paths"), args.flag("all")?)?;
            let answer = if name == "stage" { edit::stage(git, &targets) } else { edit::unstage(git, repo, &targets) };
            written(answer)
        }
        "commit" => {
            let message = args.string("message")?.ok_or("message is required: the commit message")?;
            written(edit::commit(git, repo, limits, message, args.flag("amend")?.unwrap_or(false)))
        }
        "push" => {
            let push =
                edit::PushArgs { remote: args.string("remote")?, branch: args.string("branch")?, set_upstream: args.flag("setUpstream")?.unwrap_or(false) };
            git.set_timeout(edit::PUSH_TOOL_MS);
            written(edit::push(git, repo, &push))
        }
        "status" => status::tool(git, repo, limits),
        "diff" => {
            let against = match args.string("against")? {
                None => Against::Head,
                Some(text) => Against::parse(text).ok_or_else(|| format!("against must be head, staged or base, not {text}"))?,
            };
            diff::tool(git, repo, &DiffArgs { path: args.path()?, against, whitespace: args.whitespace(limits.whitespace)? }, limits)
        }
        "log" => {
            let limit = args.count("limit")?.map_or(limits.commits_listed, |n| usize::try_from(n).unwrap_or(usize::MAX).min(limits.commits_listed));
            let search = args.string("search")?.filter(|s| !s.is_empty()).map(str::to_owned);
            history::log(git, repo, &LogArgs { path: args.path()?, rev: args.rev()?, limit, search })
        }
        "show" => {
            if repo.unborn && args.get("rev").is_none() {
                return Err("no commits yet: nothing to show on this branch".to_owned());
            }
            let rev = args.rev()?.unwrap_or_else(|| "HEAD".to_owned());
            history::show(git, &rev, args.whitespace(limits.whitespace)?, limits)
        }
        "blame" => {
            let path = args.path()?.ok_or("path is required: the file to blame")?;
            let line = |key: &str| args.count(key).map(|n| n.map(|n| u32::try_from(n).unwrap_or(u32::MAX)));
            let (start, end) = (line("start")?, line("end")?);
            if let (Some(start), Some(end)) = (start, end)
                && end < start
            {
                return Err(format!("end ({end}) is before start ({start})"));
            }
            blame::tool(git, repo, &BlameArgs { path, start, end, rev: args.rev()?, whitespace: args.whitespace(limits.whitespace)? }, limits)
        }
        _ => Err(format!("no tool {name}")),
    }
}
