//! What the Review screen shows when something other than its own picker opens it: the agent's
//! `git.show_changes` (`show_tool.rs`), which leaves a card with a **See diff** button, and **See
//! diff** in a conversation's menu ([`MENU`], the manifest's `shell.menu` at `conversation/item`).
//! Both resolve what to show (a folder, and which of its changes) into a review [`Source`] here,
//! and both spell the Review screen's address with [`route`], the one place that writes it: the
//! menu's handler answers it, the card's data carries it, and `test/fixtures/reviewRoutes.json`
//! ties it to what the views read and write (`views/reviewModel.ts`).
//!
//! A folder is the main checkout (`None`) or a conversation's worktree by its slug, which is only
//! ever resolved through `git worktree list` (`viewed.rs`), never as a path.
//!
//! **What is shown** ([`Show`]):
//! - `uncommitted`: the folder's working tree against its HEAD, a Folder source.
//! - `branch`: what the folder has checked out, uncommitted work included, against a base. In a
//!   worktree that is the pair the Review picker's conversation pick makes (`views/reviewPair.ts`:
//!   its branch, its uncommitted changes, its folder); in the main checkout a Folder source, which
//!   always reads the main checkout whatever folder the person looks at. A `head` names another
//!   branch instead, then without any uncommitted work and with no folder in the address: both
//!   sides are then made to mean the same commits in any folder (`show_pin.rs`: `HEAD` becomes the
//!   branch checked out, a name only this folder has its full hash). The base, when none is named
//!   ([`default_base`]): the branch the worktree's record says it started from if it is still
//!   there, else the commit it started from, else the repository's default branch.
//! - `commit`: one commit against its first parent (the empty tree for the repository's first
//!   commit), both as full hashes, so the address names no folder and outlives the worktree it was
//!   asked from. A shallow clone's oldest commit, whose parent was not fetched, is refused.

use serde_json::{Map, Value, json};

use crate::compare;
use crate::git::{Git, Kind, Repo, short};
use crate::paths::{clip, relative_to, revision};
use crate::review::Source;
use crate::show_pin;
use crate::viewed;
use crate::worktree;

/// The handler of **See diff** in a conversation's menu.
pub const MENU: &str = "conversation.diff";
/// The plugin's tab, and its pane the address keeps open beside it.
pub const TAB: &str = "git";
pub const PANE: &str = "review";
/// Why no base was found when none was named ([`default_base`]): the caller adds what to do.
pub const NO_BASE: &str = "there is no branch to compare with: nothing says what this folder started from, origin names no default branch, and there is no main, master, develop or dev";

/// Which change of a folder is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    Uncommitted,
    Branch,
    Commit,
}

impl Show {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "uncommitted" => Some(Self::Uncommitted),
            "branch" => Some(Self::Branch),
            "commit" => Some(Self::Commit),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Uncommitted => "uncommitted",
            Self::Branch => "branch",
            Self::Commit => "commit",
        }
    }
}

/// What to show, as asked: anything left out is decided by the folder ([`resolve`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ask {
    pub show: Option<Show>,
    pub base: Option<String>,
    pub head: Option<String>,
    pub rev: Option<String>,
}

/// Why a folder cannot be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Git lists no worktree at `.papote/work/<slug>`; `ended`: the record says it was removed
    /// when its conversation ended.
    Gone { slug: String, ended: bool },
    /// The folder has no commit yet.
    Unborn { folder: String },
    /// Git's own sentence: not a repository, git missing, out of time.
    Other(String),
}

/// A folder opened to be shown: `git` runs in it from then on.
#[derive(Debug, Clone)]
pub struct Place {
    /// The worktree's slug; None: the main checkout.
    pub slug: Option<String>,
    /// The title of the worktree's conversation, as the record keeps it.
    pub title: Option<String>,
    pub repo: Repo,
    /// The worktree's entry in the record; `null` for the main checkout or a worktree with none.
    entry: Value,
}

/// The folder as a sentence names it.
pub fn folder_name(slug: Option<&str>) -> String {
    slug.map_or_else(|| "the main checkout".to_owned(), |s| format!("the worktree {}", worktree::folder(s)))
}

/// What an [`Ask`] resolved to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub show: Show,
    pub source: Source,
    /// The worktree the source reads, the address's `folder`; None: the main checkout, or a pair
    /// of commits, which any folder of the repository reads.
    pub folder: Option<String>,
    /// The two sides as the person reads them: a branch's name, `HEAD`, or a full hash.
    pub base: String,
    pub head: String,
    /// The head side also holds the folder's uncommitted changes.
    pub uncommitted: bool,
    /// The commit's subject, for `commit`.
    pub subject: Option<String>,
}

/// The `folder` an agent names: `.` for the main checkout, or a worktree as `.papote/work/<name>`
/// or `<name>` (a worktree may itself be named `main`, hence `.`). Never a path to open.
pub fn folder_arg(text: &str) -> Result<Option<String>, String> {
    let given = text.trim().replace('\\', "/");
    let given = given.trim_end_matches('/');
    let given = given.strip_prefix("./").unwrap_or(given);
    if given == "." {
        return Ok(None);
    }
    let name = given.strip_prefix(crate::branches::PAPOTE_WORKTREES).unwrap_or(given);
    if worktree::is_slug(name) {
        return Ok(Some(name.to_owned()));
    }
    Err(format!(
        "{} is not a folder Git can show: give `.` for the main checkout, or a conversation's worktree as `.papote/work/<name>` or `<name>`",
        clip(text)
    ))
}

/// The folder the call works in (`_meta["papote/workingFolder"]`, already placed inside the
/// workspace by `git::working_folder` as its host path `top`): the main checkout or a worktree.
/// Any other folder is refused, never taken for the main checkout.
pub fn own_folder(workspace: &str, top: &str) -> Result<Option<String>, String> {
    match relative_to(top, workspace) {
        Some(rest) if rest.is_empty() => Ok(None),
        Some(rest) => match worktree::slug_of_path(&rest) {
            Some(slug) => Ok(Some(slug.to_owned())),
            None => Err(format!(
                "this conversation works in {}, which is neither the main checkout nor a conversation's worktree: say which folder to show with `folder` (`.` for the main checkout)",
                clip(&rest)
            )),
        },
        None => {
            Err("this conversation's working folder is outside the workspace folder: say which folder to show with `folder` (`.` for the main checkout)"
                .to_owned())
        }
    }
}

/// Opens the folder to show: the main checkout, or the worktree git lists at `.papote/work/<slug>`.
pub fn open(git: &mut Git, workspace: &str, slug: Option<&str>) -> Result<Place, Refused> {
    let repo = match viewed::open(git, workspace, slug) {
        Ok(repo) => repo,
        Err(refusal) if refusal.kind == Kind::WorktreeGone => {
            let slug = slug.unwrap_or_default().to_owned();
            let ended = worktree::read_record(git).get(&slug).is_some_and(worktree::is_removed);
            return Err(Refused::Gone { slug, ended });
        }
        Err(refusal) => return Err(Refused::Other(refusal.message)),
    };
    if repo.unborn {
        return Err(Refused::Unborn { folder: folder_name(slug) });
    }
    let entry = slug.and_then(|s| worktree::read_record(git).remove(s)).unwrap_or(Value::Null);
    let title = entry["title"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned);
    Ok(Place { slug: slug.map(str::to_owned), title, repo, entry })
}

/// Whether the repository has the commit `name` names (a branch, a tag, a hash, or the one
/// remote-tracking branch of that name, as a review resolves it).
fn exists(git: &mut Git, name: &str) -> Result<bool, String> {
    Ok(compare::resolve(git, name)?.is_some())
}

/// The repository's default branch: the one `origin/HEAD` names (the local branch of that name
/// when there is one, else the remote-tracking one), else the first of main, master, develop and
/// dev the repository has. Err([`NO_BASE`]) when none.
fn default_branch(git: &mut Git) -> Result<String, String> {
    let named = git.run(&["symbolic-ref", "-q", "--short", "refs/remotes/origin/HEAD"], None)?;
    let tracked = String::from_utf8_lossy(&named.stdout).trim().to_owned();
    if named.exit_code == Some(0)
        && let Some(name) = tracked.strip_prefix("origin/").filter(|n| compare::ref_name(n).is_ok())
    {
        if compare::verify(git, &format!("refs/heads/{name}"))?.is_some() {
            return Ok(name.to_owned());
        }
        if exists(git, &tracked)? {
            return Ok(tracked);
        }
    }
    for name in ["main", "master", "develop", "dev"] {
        if exists(git, name)? {
            return Ok(name.to_owned());
        }
    }
    Err(NO_BASE.to_owned())
}

/// The base a folder's branch is compared with when none is named, from its worktree's record
/// `entry` (`null` when it has none): see the module's text.
fn default_base(git: &mut Git, entry: &Value) -> Result<String, String> {
    if let Some(branch) = entry["baseBranch"].as_str().filter(|b| compare::ref_name(b).is_ok())
        && exists(git, branch)?
    {
        return Ok(branch.to_owned());
    }
    if let Some(commit) = entry["base"].as_str().filter(|c| compare::commit_id(c).is_ok())
        && exists(git, commit)?
    {
        return Ok(commit.to_owned());
    }
    default_branch(git)
}

/// A side an agent named, checked as a review takes it and found in the repository.
fn named(git: &mut Git, which: &str, text: &str) -> Result<String, String> {
    let name = compare::ref_name(text.trim()).map_err(|why| format!("{which}: {why}"))?;
    if exists(git, &name)? {
        return Ok(name);
    }
    Err(format!(
        "{which} {name} is not a branch, a tag or a commit of this repository: check the name (git.status lists the branches), or have it fetched first"
    ))
}

/// Which change is shown: the one asked; else the one the other arguments imply (`rev`: a commit;
/// `base` or `head`: a branch); else a worktree's branch, the main checkout's uncommitted changes.
/// An argument that does not go with it is refused.
fn show_of(place: &Place, ask: &Ask) -> Result<Show, String> {
    let sided = ask.base.is_some() || ask.head.is_some();
    let show = ask.show.unwrap_or(match (ask.rev.is_some(), sided) {
        (true, _) => Show::Commit,
        (false, true) => Show::Branch,
        (false, false) if place.slug.is_some() => Show::Branch,
        (false, false) => Show::Uncommitted,
    });
    let refuse = |argument: &str, takes: &str| Err(format!("{argument} does not go with show: {}, which {takes}", show.name()));
    match show {
        Show::Uncommitted if sided => refuse("base and head", "compares the folder's files with its last commit: use show: branch to compare with a branch"),
        Show::Uncommitted | Show::Branch if ask.rev.is_some() => refuse("rev", "takes no revision: use show: commit to show one commit"),
        Show::Commit if sided => refuse("base and head", "compares one commit (rev) with its parent: use show: branch to compare two branches"),
        _ => Ok(show),
    }
}

/// What the folder has checked out, as the person reads it: its branch, else its commit.
fn checked_out(git: &mut Git, place: &Place) -> Result<String, String> {
    let branch = worktree::current_branch(git).map_err(|f| f.message)?;
    Ok(branch.unwrap_or_else(|| place.repo.head.clone().unwrap_or_default()))
}

/// Resolves what `ask` shows in `place`, where `git` runs ([`open`]).
pub fn resolve(git: &mut Git, place: &Place, ask: &Ask) -> Result<Shown, String> {
    let show = show_of(place, ask)?;
    match show {
        Show::Uncommitted => Ok(Shown {
            show,
            source: Source::Folder { base: "HEAD".to_owned() },
            folder: place.slug.clone(),
            base: "HEAD".to_owned(),
            head: checked_out(git, place)?,
            uncommitted: true,
            subject: None,
        }),
        Show::Commit => commit(git, ask.rev.as_deref().unwrap_or("HEAD")),
        Show::Branch => branch(git, place, ask),
    }
}

/// One commit against its first parent (else the empty tree), both as full hashes.
fn commit(git: &mut Git, rev: &str) -> Result<Shown, String> {
    let rev = revision(rev)?;
    let Some(head) = compare::verify(git, &rev)? else {
        return Err(format!("{} is not a commit of this repository: give a branch, a tag or a commit hash (git.log lists them)", clip(&rev)));
    };
    let base = match compare::verify(git, &format!("{head}^1"))? {
        Some(parent) => parent,
        // A shallow clone's oldest commit names a parent that was not fetched: nothing to compare with.
        None if !crate::history::recorded_parents(git, &head)?.is_empty() => {
            return Err(format!(
                "commit {} cannot be shown: its parent was not fetched, as {}. Show a later commit, or tell the person",
                short(&head),
                crate::history::UNSHALLOW
            ));
        }
        // The repository's first commit has no parent: it is compared with the empty tree.
        None => compare::empty_tree_for(&head).to_owned(),
    };
    let subject = git.ok(&["log", "-1", "--format=%s", &head]).ok().map(|out| String::from_utf8_lossy(&out).trim().to_owned()).filter(|s| !s.is_empty());
    let source = Source::Branches { base: base.clone(), head: head.clone(), uncommitted: false };
    Ok(Shown { show: Show::Commit, source, folder: None, base, head, uncommitted: false, subject })
}

/// What the folder has checked out with its uncommitted work, or the `head` named, against a base.
fn branch(git: &mut Git, place: &Place, ask: &Ask) -> Result<Shown, String> {
    let base = match &ask.base {
        Some(base) => named(git, "base", base)?,
        None => default_base(git, &place.entry)?,
    };
    if let Some(head) = &ask.head {
        let head = named(git, "head", head)?;
        // This address names no folder: both sides are made to mean the same commits in any of them.
        let (base, head) = (show_pin::pinned(git, &base)?, show_pin::pinned(git, &head)?);
        let source = Source::Branches { base: base.clone(), head: head.clone(), uncommitted: false };
        return Ok(Shown { show: Show::Branch, source, folder: None, base, head, uncommitted: false, subject: None });
    }
    let shown = |source, folder, head: String, uncommitted| Shown { show: Show::Branch, source, folder, base: base.clone(), head, uncommitted, subject: None };
    let head = checked_out(git, place)?;
    Ok(match &place.slug {
        // A Folder source reads the main checkout whatever folder the person looks at.
        None => shown(Source::Folder { base: base.clone() }, None, head, true),
        Some(slug) => shown(Source::Branches { base: base.clone(), head: head.clone(), uncommitted: true }, Some(slug.clone()), head, true),
    })
}

/// The Review screen's address for `source`, read in the worktree `folder` when it names one, on
/// the file `path` (None: its list): `{ tab, path, query, pane }`, a handler's `route` (wiki:
/// Plugin manifest › shell.menu). The views read `query` with `readTarget` and write the same
/// with `reviewHref` (`views/reviewModel.ts`).
pub fn route(source: &Source, folder: Option<&str>, path: Option<&str>) -> Value {
    let mut query = Map::new();
    let mut put = |key: &str, value: &str| {
        query.insert(key.to_owned(), json!(value));
    };
    put("view", "review");
    match source {
        Source::Pull { number, base, .. } => {
            put("kind", "pr");
            put("number", &number.to_string());
            if let Some(base) = base {
                put("base", base);
            }
        }
        Source::Branches { base, head, uncommitted } => {
            put("kind", "branches");
            put("base", base);
            put("head", head);
            if *uncommitted {
                put("uncommitted", "1");
            }
        }
        Source::Folder { base } => {
            put("kind", "folder");
            put("base", base);
        }
    }
    // A pull request reads no folder of its own.
    if let Some(folder) = folder.filter(|_| !matches!(source, Source::Pull { .. })) {
        put("folder", folder);
    }
    let segments: Vec<&str> = path.map(|p| p.split('/').filter(|s| !s.is_empty()).collect()).unwrap_or_default();
    json!({ "tab": TAB, "path": segments, "query": query, "pane": PANE })
}

/// Whether the shell opens an address on the file `path`. Its router refuses a path segment that
/// is `.` or `..`, or that holds a control character once decoded (`badSegment` in
/// `shell/src/state/routes.ts`): a link to such a file leads to no page.
pub fn routable(path: &str) -> bool {
    !path.split('/').any(|segment| segment == "." || segment == ".." || segment.chars().any(|c| c.is_ascii_control()))
}

/// The longest conversation id taken, as `worktree.rs` takes it.
const MAX_ID: usize = 200;

/// The worktree a conversation's menu names in `context.folder`: `.papote/work/<slug>`, as the
/// core keeps a working folder (relative to the workspace folder).
fn menu_slug(context: &Value) -> Result<String, String> {
    let Some(folder) = context["folder"].as_str().filter(|f| !f.is_empty()) else {
        return Err("Git was not told which folder this conversation works in, so it has no diff to show.".to_owned());
    };
    let given = folder.replace('\\', "/");
    match worktree::slug_of_path(given.trim_end_matches('/')) {
        Some(slug) => Ok(slug.to_owned()),
        None => Err(format!("This conversation works in {}, which is not a worktree Git made: Git has no diff to show for it.", clip(folder))),
    }
}

/// `conversation.diff { workspace, place, context: { conversation, title, workPlace, folder? },
/// item }`: `{ route }`, the Review screen on what the conversation changed. A conversation in a
/// worktree (its own, or another conversation's it shares): that worktree's branch with its
/// uncommitted work, against what it started from. One in the workspace folder: the main
/// checkout's uncommitted changes. It only resolves the two sides and never lists the diff, so it
/// answers well inside a handler's 15 s. A refusal is an error whose message the shell shows the
/// person as a toast.
pub fn menu(git: &mut Git, workspace: &str, params: &Value) -> Result<Value, String> {
    let context = &params["context"];
    let known = context["conversation"].as_str().is_some_and(|id| !id.is_empty() && id.len() <= MAX_ID && !id.chars().any(char::is_control));
    if !known {
        return Err("Git was not told which conversation this is, so it has no diff to show.".to_owned());
    }
    let slug = match context["workPlace"].as_str() {
        Some("workspace") => None,
        Some("own-pending") => {
            return Err("This conversation has no worktree yet: Git makes it with the conversation's first message, so there is nothing to show.".to_owned());
        }
        Some("own" | "shared") => Some(menu_slug(context)?),
        _ => return Err("Git was not told where this conversation works, so it has no diff to show.".to_owned()),
    };
    let place = open(git, workspace, slug.as_deref()).map_err(|refused| match refused {
        Refused::Gone { slug, .. } => {
            format!("The worktree of this conversation ({}) was removed, so there is nothing left to compare.", worktree::folder(&slug))
        }
        Refused::Unborn { .. } => "The repository has no commit yet: there is nothing to compare.".to_owned(),
        Refused::Other(message) => message,
    })?;
    let show = if place.slug.is_some() { Show::Branch } else { Show::Uncommitted };
    let shown = resolve(git, &place, &Ask { show: Some(show), ..Ask::default() }).map_err(|message| {
        if message == NO_BASE {
            "Git found no branch to compare this conversation's work with: pick the two sides in the Git tab's Review pane.".to_owned()
        } else {
            message
        }
    })?;
    Ok(json!({ "route": route(&shown.source, shown.folder.as_deref(), None) }))
}
