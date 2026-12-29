//! The agent's `git.show_changes`: shows the person a change as a diff they can read, where
//! `git.diff` only hands the agent a patch. It resolves what to show (`show.rs`), counts the files
//! and lines, and leaves a card in the conversation (`conversation.card`, kind [`CARD`], drawn by
//! `views/changesCard.ts`) whose **See diff** button opens the Git tab's Review screen on it. An
//! agent never moves the person's screen: nothing opens until the person clicks. Read-only.
//!
//! - The card's `data` is fixed once shown: what was compared, where, the counts then, and the
//!   screen's address as `show::route` writes it, which the card checks again before linking.
//! - Nothing changed is an answer with no card; a file not in the change, an unknown folder, base
//!   or revision, or an argument that does not go with `show` is the tool's error, in a sentence
//!   the agent can act on.
//! - `path` is checked against the whole list of changed files, never one cut at `maxStatusFiles`,
//!   and must be a file the screen's address can carry (`show::routable`).
//! - Counts that are not whole are said to be a minimum, in the answer (`cut`, `uncounted`, its
//!   message), the card's data and its fallback: git's list of files was cut, or an untracked file
//!   was too large to read and count ([`minimum`]).

use papote_plugin_sdk::{Args, ToolResult};
use serde_json::{Value, json};

use crate::compare;
use crate::git::{Git, short};
use crate::limits::Limits;
use crate::paths::{clip, relative_to, repo_path};
use crate::review::{self, Source};
use crate::review_folder::folder_list;
use crate::show::{self, Ask, Refused, Show, Shown};
use crate::worktree;

pub const NAME: &str = "show_changes";
/// The arguments it takes.
pub const KEYS: [&str; 6] = ["folder", "show", "base", "head", "rev", "path"];
/// The kind of its card, which the manifest's `conversation.card` draws.
pub const CARD: &str = "changes";
/// The version of the card's data.
const CARD_VERSION: u64 = 1;
/// How many names a refusal lists (worktrees, changed files).
const NAMED: usize = 5;

/// Its name, description and argument schema.
pub fn schema() -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    json!({
        "name": NAME,
        "description": "Shows the person a change as a diff they can read: leaves a card in the conversation whose See diff button opens the Git \
                        tab's Review screen on it (the changed files, one diff at a time). Use it when asked to show or display a diff or the \
                        changes: git.diff only gives you the patch as text. Nothing opens by itself: the person clicks See diff on the card. \
                        folder says where the change is: by default the folder this conversation works in, so name `.` to show a change made in \
                        the main checkout while you work in a worktree. Answers the folder, what is compared, the files and lines changed and the \
                        file selected; when nothing changed it says so and shows no card. The counts are a minimum when cut is true (git's list \
                        of the files was cut) or uncounted is above 0 (that many untracked files were too large or unreadable, their lines not \
                        counted): say so when you quote them. Read-only.",
        "inputSchema": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "folder": text("Where the change is: `.` for the main checkout (the workspace folder), or a conversation's worktree as `.papote/work/<name>` or just `<name>`. Default: the folder this conversation works in."),
                "show": {
                    "type": "string",
                    "enum": ["uncommitted", "branch", "commit"],
                    "description": "uncommitted: the folder's files against its last commit. branch: what the folder has checked out, uncommitted work included, against base. commit: one commit (rev) against its parent (the first commit against nothing). Default: commit when rev is given, branch when base or head is, else branch in a worktree and uncommitted in the main checkout.",
                },
                "base": text("With branch: the branch, tag or full commit hash to compare with. Default: what the worktree started from (that branch if it still exists, else that commit), else the repository's default branch."),
                "head": text("With branch: another branch, tag or commit to show in place of what the folder has checked out; then without any uncommitted work."),
                "rev": text("With commit: the commit to show (HEAD~1, a branch, a hash); default HEAD. A merge is shown against its first parent."),
                "path": text("The file to open first, relative to the repository's top, `/`-separated. It must be one of the changed files."),
            },
        },
    })
}

/// A full hash as a sentence shows it; any other name as it is.
fn brief(name: &str) -> &str {
    if compare::commit_id(name).is_ok() { short(name) } else { name }
}

fn files_text(count: u64) -> String {
    if count == 1 { "1 file".to_owned() } else { format!("{count} files") }
}

/// What is compared, as a phrase: "papote/fix with its uncommitted changes, against dev, in …".
fn compared(shown: &Shown, folder: &str) -> String {
    let (base, head) = (brief(&shown.base), brief(&shown.head));
    match shown.show {
        Show::Uncommitted => format!("the uncommitted changes of {folder}"),
        Show::Commit if compare::is_empty_tree(&shown.base) => match &shown.subject {
            Some(subject) => format!("commit {head} ({}), the repository's first, against nothing", clip(subject)),
            None => format!("commit {head}, the repository's first, against nothing"),
        },
        Show::Commit => match &shown.subject {
            Some(subject) => format!("commit {head} ({}) against its parent {base}", clip(subject)),
            None => format!("commit {head} against its parent {base}"),
        },
        Show::Branch if shown.uncommitted => format!("{head} with its uncommitted changes, against {base}, in {folder}"),
        Show::Branch => format!("{head} against {base}"),
    }
}

/// That nothing differs, as a clause: "the main checkout has no uncommitted change".
fn nothing(shown: &Shown, folder: &str) -> String {
    let (base, head) = (brief(&shown.base), brief(&shown.head));
    match shown.show {
        Show::Uncommitted => format!("{folder} has no uncommitted change"),
        Show::Commit if compare::is_empty_tree(&shown.base) => format!("commit {head} adds no file"),
        Show::Commit => format!("commit {head} changes no file against its parent {base}"),
        Show::Branch if shown.uncommitted => format!("{head} has no change against {base}, committed or not, in {folder}"),
        Show::Branch => format!("{head} has no change against {base}"),
    }
}

/// The whole change of a source: its files' paths and its counts.
struct Listed {
    paths: Vec<String>,
    added: u64,
    removed: u64,
    /// git's own output was cut: there are more files than `paths` names.
    cut: bool,
    /// The untracked files whose lines `added` lacks (`review_folder::folder_list`).
    uncounted: u64,
}

/// Why the counts are a minimum, in a sentence; None when every file and line was counted.
fn minimum(listed: &Listed) -> Option<String> {
    let mut why = Vec::new();
    if listed.cut {
        why.push("git's list of the changed files was cut, so more files changed".to_owned());
    }
    match listed.uncounted {
        0 => {}
        1 => why.push("the lines of 1 untracked file were not counted (too large, or not readable)".to_owned()),
        many => why.push(format!("the lines of {many} untracked files were not counted (too large, or not readable)")),
    }
    (!why.is_empty()).then(|| format!("The counts are a minimum: {}.", why.join(", and ")))
}

/// Lists every changed file of `source` in the folder `git` runs in, without `maxStatusFiles`' cut.
fn list(git: &mut Git, limits: &Limits, source: &Source) -> Result<Listed, String> {
    let said = |answer: &Value| answer["message"].as_str().unwrap_or("the two sides cannot be compared").to_owned();
    let target = match review::target(git, source)? {
        Ok(target) => target,
        Err(answer) => return Err(said(&answer)),
    };
    let whole = Limits { max_status_files: usize::MAX, ..limits.clone() };
    let out =
        if source.working() { folder_list(git, &whole, &target, None)? } else { compare::compare(git, &whole, &target.base_name, &target.head_name, None)? };
    if out["state"] != json!("ok") {
        return Err(said(&out));
    }
    let paths = out["files"].as_array().map(|rows| rows.iter().filter_map(|row| row["path"].as_str().map(str::to_owned)).collect()).unwrap_or_default();
    let count = |key: &str| out[key].as_u64().unwrap_or(0);
    Ok(Listed { paths, added: count("added"), removed: count("removed"), cut: out["more"] == json!(true), uncounted: count("uncounted") })
}

/// Why a folder cannot be shown, for the agent: with the worktrees there are when one is gone.
fn refused(git: &mut Git, workspace: &str, refused: Refused) -> String {
    let (slug, ended) = match refused {
        Refused::Other(message) => return message,
        Refused::Unborn { folder } => return format!("{folder} has no commit yet: there is nothing to compare"),
        Refused::Gone { slug, ended } => (slug, ended),
    };
    let folder = worktree::folder(&slug);
    let why = if ended {
        format!("the worktree {folder} was removed when its conversation ended, so it has no folder to show any more")
    } else {
        format!("there is no worktree {folder}")
    };
    let record = worktree::read_record(git);
    let slugs: Vec<String> = worktree::list(git)
        .map(|listed| {
            listed
                .iter()
                .filter(|l| !l.prunable)
                .filter_map(|l| relative_to(&l.path, workspace))
                .filter_map(|path| worktree::slug_of_path(&path).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let named: Vec<String> = slugs
        .iter()
        .take(NAMED)
        .map(|slug| match record.get(slug).and_then(|entry| entry["title"].as_str()).filter(|t| !t.trim().is_empty()) {
            Some(title) => format!("{slug} (“{}”)", clip(title.trim())),
            None => slug.clone(),
        })
        .collect();
    let now = match (named.is_empty(), slugs.len().saturating_sub(named.len())) {
        (true, _) => "No conversation has a worktree now".to_owned(),
        (false, 0) => format!("The worktrees now: {}", named.join(", ")),
        (false, more) => format!("The worktrees now: {} and {more} more", named.join(", ")),
    };
    format!("{why}. {now}. Give folder `.` for the main checkout, or show: commit with a commit it made")
}

/// Runs `show_changes`. `own` is the folder the call works in (`show::own_folder`), read only
/// when the call names none; `git` starts in the workspace folder.
pub fn call(git: &mut Git, workspace: &str, limits: &Limits, arguments: &Value, own: Result<Option<String>, String>) -> Result<ToolResult, String> {
    let args = Args::new(arguments);
    let slug = match args.opt_string("folder")? {
        Some(text) => show::folder_arg(text)?,
        None => own?,
    };
    let kind = match args.opt_string("show")? {
        None => None,
        Some(text) => Some(Show::parse(text).ok_or_else(|| format!("show must be uncommitted, branch or commit, not {}", clip(text)))?),
    };
    let owned = |key: &str| args.opt_string(key).map(|value| value.map(str::to_owned));
    let ask = Ask { show: kind, base: owned("base")?, head: owned("head")?, rev: owned("rev")? };
    let path = args.opt_string("path")?.map(repo_path).transpose()?;

    let place = match show::open(git, workspace, slug.as_deref()) {
        Ok(place) => place,
        Err(why) => return Err(refused(git, workspace, why)),
    };
    let shown =
        show::resolve(git, &place, &ask).map_err(|message| if message == show::NO_BASE { format!("{message}. Name the base with `base`") } else { message })?;
    let listed = list(git, limits, &shown.source)?;

    let folder = show::folder_name(place.slug.as_deref());
    let what = compared(&shown, &folder);
    let files = u64::try_from(listed.paths.len()).unwrap_or(u64::MAX);
    let mut answer = json!({
        "card": false,
        "folder": place.slug.as_deref().map_or_else(|| ".".to_owned(), worktree::folder),
        "conversation": place.title,
        "show": shown.show.name(),
        "base": shown.base,
        "head": shown.head,
        "uncommitted": shown.uncommitted,
        "compared": what,
        "files": files,
        "added": listed.added,
        "removed": listed.removed,
        "cut": listed.cut,
        "uncounted": listed.uncounted,
        "path": path,
    });
    if files == 0 {
        answer["message"] = json!(format!("Nothing changed: {}. No card was shown: tell the person there is nothing to see.", nothing(&shown, &folder)));
        return Ok(ToolResult::json(&answer));
    }
    if let Some(path) = &path
        && !listed.paths.iter().any(|p| p == path)
    {
        if listed.cut {
            return Err(format!("{path} could not be checked: git's list of the changed files was cut ({what}). Call again without path"));
        }
        let some: Vec<&str> = listed.paths.iter().take(NAMED).map(String::as_str).collect();
        let more = listed.paths.len().saturating_sub(some.len());
        let rest = if more == 0 { String::new() } else { format!(" and {more} more") };
        return Err(format!(
            "{path} is not one of the {} changed ({what}). Changed: {}{rest}. Give one of them as path, or leave path out",
            files_text(files),
            some.join(", ")
        ));
    }
    if let Some(path) = path.as_deref().filter(|path| !show::routable(path)) {
        return Err(format!(
            "{} holds a control character in its name, which the Review screen's address cannot carry: a card could not open on it. Call again without path",
            clip(&path.escape_debug().to_string())
        ));
    }

    let data = json!({
        "v": CARD_VERSION,
        "route": show::route(&shown.source, shown.folder.as_deref(), path.as_deref()),
        "folder": { "slug": place.slug, "title": place.title },
        "show": shown.show.name(),
        "base": shown.base,
        "head": shown.head,
        "uncommitted": shown.uncommitted,
        "subject": shown.subject.as_deref().map(clip),
        "files": files,
        "added": listed.added,
        "removed": listed.removed,
        "cut": listed.cut,
        "uncounted": listed.uncounted,
        "path": path,
    });
    let on = path.as_ref().map_or_else(String::new, |p| format!(", opening on {p}"));
    let counts = format!("{} changed, +{} −{}", files_text(files), listed.added, listed.removed);
    let least = minimum(&listed).map_or_else(String::new, |why| format!(" {why}"));
    let fallback = format!("Changes to see: {what} ({counts}{on}).{least} Open the Git tab's Review pane to read them.");
    answer["card"] = json!(true);
    answer["message"] = json!(format!(
        "A card with a See diff button is shown to the person in the conversation. Nothing was opened: the Review screen opens when the person clicks See diff. Tell them to click it; do not list steps or paste the patch instead.{least}"
    ));
    Ok(ToolResult::json(&answer).with_card(CARD, data, fallback))
}
