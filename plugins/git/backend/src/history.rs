//! `git.log` and `git.show` (wiki: Git plugin › The agent's tools, Blame and history): commits as
//! rows, each with the conversation its `Papote-Conversation:` trailer names (decision 8).

use serde_json::{Value, json};

use crate::diff::{self, cut_patch};
use crate::git::{Git, Repo};
use crate::limits::{Limits, Whitespace};

/// The trailer a commit made by an agent carries (decision 8).
pub const TRAILER: &str = "Papote-Conversation";
const FIELD: char = '\u{1f}';
const RECORD: char = '\u{1e}';

/// One commit of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    /// The author date, ISO 8601 with its offset.
    pub date: String,
    pub subject: String,
    /// The last `Papote-Conversation:` trailer's value, when there is one.
    pub conversation: Option<String>,
}

impl Commit {
    pub fn to_json(&self) -> Value {
        json!({
            "hash": self.hash, "short": crate::git::short(&self.hash), "parents": self.parents,
            "author": self.author, "email": self.email, "date": self.date, "subject": self.subject,
            "conversation": self.conversation,
        })
    }
}

/// The `--format` every list is read with: fields split by US, records ended by RS.
pub fn format() -> String {
    format!("--format=%H%x1f%P%x1f%an%x1f%ae%x1f%aI%x1f%s%x1f%(trailers:key={TRAILER},valueonly,separator=%x1f)%x1e")
}

/// Parses what [`format`] printed.
pub fn parse(output: &[u8]) -> Vec<Commit> {
    let text = String::from_utf8_lossy(output);
    text.split(RECORD)
        .filter_map(|record| {
            let record = record.trim_start_matches(['\n', '\r']);
            let fields: Vec<&str> = record.split(FIELD).collect();
            if fields.len() < 7 || fields[0].len() < 7 {
                return None;
            }
            Some(Commit {
                hash: fields[0].to_owned(),
                parents: fields[1].split_whitespace().map(str::to_owned).collect(),
                author: fields[2].to_owned(),
                email: fields[3].to_owned(),
                date: fields[4].to_owned(),
                subject: fields[5].to_owned(),
                conversation: fields[6..].iter().map(|v| v.trim()).rfind(|v| !v.is_empty()).map(str::to_owned),
            })
        })
        .collect()
}

/// `git log <options> [-- path]`, parsed.
pub fn read(git: &mut Git, options: &[&str], path: Option<&str>) -> Result<Vec<Commit>, String> {
    let format = format();
    let mut args = vec!["log", format.as_str()];
    args.extend_from_slice(options);
    if let Some(path) = path {
        args.push("--");
        args.push(path);
    }
    Ok(parse(&git.ok(&args)?))
}

/// The conversation of each commit named, by its trailer: `git log --no-walk --stdin`.
pub fn conversations(git: &mut Git, hashes: &[String]) -> Result<Vec<(String, Option<String>)>, String> {
    if hashes.is_empty() {
        return Ok(Vec::new());
    }
    let format = format();
    let stdin = hashes.join("\n") + "\n";
    let raw = git.ok_with(&["log", "--no-walk=unsorted", "--stdin", format.as_str()], Some(stdin.as_bytes()))?;
    Ok(parse(&raw).into_iter().map(|c| (c.hash, c.conversation)).collect())
}

/// The most characters of a commit's message after its subject that [`one_commit`] answers.
const MAX_BODY: usize = 4000;

/// What a shallow clone lacks, and the way out, after a sentence about one commit. The remote may
/// be shallow too, so `--unshallow` only promises the history the remote holds.
pub const UNSHALLOW: &str = "this clone holds only the latest commits; git fetch --unshallow in a terminal fetches the history the remote holds, and if the clone is still shallow after it, the remote is shallow too and a complete one is needed";

/// The parents the commit object `hash` names (`git cat-file commit`). A shallow clone's oldest
/// commits still name theirs, which git hides (`%P` is empty, `<hash>^1` does not resolve) because
/// they were not fetched; only a repository's true first commit names none.
pub fn recorded_parents(git: &mut Git, hash: &str) -> Result<Vec<String>, String> {
    let raw = git.ok(&["cat-file", "commit", hash])?;
    let text = String::from_utf8_lossy(&raw);
    Ok(text.lines().take_while(|line| !line.is_empty()).filter_map(|line| line.strip_prefix("parent ")).map(|p| p.trim().to_owned()).collect())
}

/// The parents of a commit git lists with none (`seen` empty), when it is a shallow clone's
/// boundary rather than a first commit; None for any other.
pub fn cut_parents(git: &mut Git, hash: &str, seen: &[String]) -> Result<Option<Vec<String>>, String> {
    if !seen.is_empty() {
        return Ok(None);
    }
    let recorded = recorded_parents(git, hash)?;
    Ok((!recorded.is_empty()).then_some(recorded))
}

/// `head`'s facts: `{ hash, short, parents, author, date, subject, body }` with the parents git
/// sees, the body cut at [`MAX_BODY`] characters; None when git describes no commit.
fn facts(git: &mut Git, head: &str) -> Result<Option<(Value, Vec<String>)>, String> {
    let out = git.ok(&["show", "-s", "--format=%H%x1f%P%x1f%an%x1f%aI%x1f%B", "--end-of-options", head, "--"])?;
    let text = String::from_utf8_lossy(&out);
    let fields: Vec<&str> = text.splitn(5, FIELD).collect();
    let [hash, parents, author, date, message] = fields.as_slice() else { return Ok(None) };
    let parents: Vec<String> = parents.split_whitespace().map(str::to_owned).collect();
    let message = message.trim();
    let (subject, body) = message.split_once('\n').map_or((message, ""), |(subject, body)| (subject.trim(), body.trim()));
    let hash = hash.trim();
    let value = json!({
        "hash": hash, "short": crate::git::short(hash), "parents": parents, "author": author, "date": date,
        "subject": subject, "body": body.chars().take(MAX_BODY).collect::<String>(),
    });
    Ok(Some((value, parents)))
}

/// The commit a review of `base` against `head` shows, when it shows one: `head` a full hash, and
/// `base` its first parent, or the empty tree when it is the repository's first commit. Its
/// [`facts`]; None for any other pair.
pub fn one_commit(git: &mut Git, base: &str, head: &str) -> Result<Option<Value>, String> {
    if crate::compare::commit_id(head).is_err() {
        return Ok(None);
    }
    let Some((value, parents)) = facts(git, head)? else { return Ok(None) };
    let shown = match parents.first() {
        Some(first) => first == base,
        None => crate::compare::is_empty_tree(base) && recorded_parents(git, head)?.is_empty(),
    };
    Ok(shown.then_some(value))
}

/// A review of one commit whose parent a shallow clone did not fetch: `head` a full hash git
/// shows with no parent though its object names some, and `base` its first parent or the empty
/// tree (an address written before this was told apart). `{ state: "shallow", message, commit }`,
/// the commit's facts with the parents it names; None for any other pair, a true first commit too.
pub fn shallow_review(git: &mut Git, base: &str, head: &str) -> Result<Option<Value>, String> {
    let based = crate::compare::is_empty_tree(base) || crate::compare::commit_id(base).is_ok();
    if crate::compare::commit_id(head).is_err() || !based || crate::compare::verify(git, &format!("{head}^1"))?.is_some() {
        return Ok(None);
    }
    if crate::compare::verify(git, head)?.is_none() {
        return Ok(None);
    }
    let recorded = recorded_parents(git, head)?;
    let first = recorded.first().map(String::as_str);
    if first.is_none() || !(crate::compare::is_empty_tree(base) || first == Some(base)) {
        return Ok(None);
    }
    let Some((mut commit, _)) = facts(git, head)? else { return Ok(None) };
    commit["parents"] = json!(recorded);
    let message = format!(
        "This clone holds only the latest commits, and the parent of {} is not among them. To get the rest, run git fetch --unshallow in a terminal; if the history still stops here, the remote is cut too: fetch from a complete one.",
        crate::git::short(head)
    );
    Ok(Some(json!({ "state": "shallow", "message": message, "commit": commit })))
}

pub struct LogArgs {
    pub path: Option<String>,
    pub rev: Option<String>,
    pub limit: usize,
    pub search: Option<String>,
}

/// `git.log`.
pub fn log(git: &mut Git, repo: &Repo, args: &LogArgs) -> Result<Value, String> {
    if repo.unborn && args.rev.is_none() {
        return Ok(json!({ "commits": [], "more": false, "note": "no commits yet: the branch checked out has none" }));
    }
    let count = format!("-n{}", args.limit + 1);
    let search = args.search.as_ref().map(|s| format!("-S{s}"));
    let mut options = vec![count.as_str()];
    if args.path.is_some() {
        options.push("--follow");
    }
    if let Some(search) = &search {
        options.push(search);
    }
    options.push("--end-of-options");
    options.push(args.rev.as_deref().unwrap_or("HEAD"));
    let mut commits = read(git, &options, args.path.as_deref())?;
    let more = commits.len() > args.limit;
    commits.truncate(args.limit);
    let mut answer = json!({ "commits": commits.iter().map(Commit::to_json).collect::<Vec<_>>(), "more": more });
    if more {
        answer["hint"] = json!(format!("more than {} commits: give a lower limit, a path, a search or an older rev to see further", args.limit));
    }
    Ok(answer)
}

/// `git.show`: one commit's message, files and patch, the patch cut at `maxAgentDiffKB`.
pub fn show(git: &mut Git, rev: &str, whitespace: Whitespace, limits: &Limits) -> Result<Value, String> {
    let head = git.ok(&["show", "-s", "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%aI%x1f%cn%x1f%cI%x1f%B", "--end-of-options", rev, "--"])?;
    let text = String::from_utf8_lossy(&head);
    let fields: Vec<&str> = text.splitn(8, FIELD).collect();
    if fields.len() < 8 {
        return Err(format!("git show did not describe {rev} as a commit"));
    }
    let hash = fields[0].trim().to_owned();
    let message = fields[7].trim_end().to_owned();
    let conversation = conversations(git, std::slice::from_ref(&hash))?.into_iter().next().and_then(|(_, c)| c);
    let seen: Vec<String> = fields[1].split_whitespace().map(str::to_owned).collect();
    if let Some(parents) = cut_parents(git, &hash, &seen)? {
        // git would show every file of the commit as added: its parent is not here to compare with.
        return Ok(json!({
            "hash": hash, "parents": parents,
            "author": fields[2], "email": fields[3], "date": fields[4], "committer": fields[5], "committed": fields[6],
            "message": message, "conversation": conversation, "files": [], "patch": "", "truncated": false,
            "note": format!("its changes cannot be shown: its parent was not fetched ({UNSHALLOW}). files and patch are left empty, not the whole tree"),
        }));
    }
    let context = format!("-U{}", limits.diff_context);
    let mut common = vec!["show", "--format=", "--diff-merges=first-parent", "--no-ext-diff", "--no-textconv"];
    if let Some(flag) = whitespace.diff_flag() {
        common.push(flag);
    }
    let mut numstat = common.clone();
    numstat.extend(["--numstat", "-z", "--end-of-options", hash.as_str(), "--"]);
    let files = diff::parse_numstat(&git.ok(&numstat)?);
    let mut patch_args = common;
    patch_args.extend([context.as_str(), "--patch", "--end-of-options", hash.as_str(), "--"]);
    let output = git.run(&patch_args, None)?;
    if output.exit_code != Some(0) {
        return Err(crate::git::failure("show", &output));
    }
    let (patch, truncated) = cut_patch(&output.stdout, output.dropped, limits.max_agent_diff_bytes);
    let mut answer = json!({
        "hash": hash,
        "parents": fields[1].split_whitespace().collect::<Vec<_>>(),
        "author": fields[2], "email": fields[3], "date": fields[4],
        "committer": fields[5], "committed": fields[6],
        "message": message,
        "conversation": conversation,
        "files": files.iter().map(diff::FileStat::to_json).collect::<Vec<_>>(),
        "patch": patch,
        "truncated": truncated,
    });
    if fields[1].split_whitespace().count() > 1 {
        answer["note"] = json!("a merge commit: files and patch are against its first parent");
    }
    if truncated {
        answer["hint"] = json!(diff::cut_hint(limits));
    }
    Ok(answer)
}
