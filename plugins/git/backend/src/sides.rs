//! The diff view of the Git tab (wiki: Git plugin › The tab and the panes; Code editor widget ›
//! The diff view). `file { path, from?, side, whitespace? }` says what one file's diff compares,
//! on its staged side (HEAD against the index), its unstaged side (the index against the working
//! folder), as untracked (nothing against the working folder) or in a conflict (HEAD against the
//! working folder), with its counts, binary, the sides' sizes against `maxDiffKB` and whether the
//! change is none once whitespace is ignored. `ui-diff` then reads each side itself through
//! `side.open { path, ref }` and `side.read`, as the editor reads a file: `ref` is `head`, `index`,
//! `worktree` or `empty`. The diff is computed in the shell, on the whole texts.

use serde_json::{Value, json};

use crate::changes::fingerprint;
use crate::diff::parse_numstat;
use crate::git::{Git, Repo};
use crate::limits::{Limits, Whitespace};

/// Text given whole in `side.open`; above it `ui-diff` reads it with `side.read` (the editor's rule).
pub const OPEN_TEXT_MAX: usize = 512 * 1024;
/// Text in one `side.read` answer.
pub const READ_TEXT_MAX: usize = 1024 * 1024;
/// A side larger than this is not read: `ui-diff` draws no pair over 2 MB, and says so.
pub const SIDE_MAX: u64 = 2 * 1024 * 1024;

/// Where one side's text is read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ref {
    Head,
    Index,
    Worktree,
    Empty,
}

impl Ref {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "head" => Some(Self::Head),
            "index" => Some(Self::Index),
            "worktree" => Some(Self::Worktree),
            "empty" => Some(Self::Empty),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Head => "head",
            Self::Index => "index",
            Self::Worktree => "worktree",
            Self::Empty => "empty",
        }
    }

    /// The object git names for `path` on this side (`HEAD:src/a.rs`, `:src/a.rs`).
    fn object(self, path: &str) -> Option<String> {
        match self {
            Self::Head => Some(format!("HEAD:{path}")),
            Self::Index => Some(format!(":{path}")),
            Self::Worktree | Self::Empty => None,
        }
    }
}

/// Which change of a file the diff shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Staged,
    Unstaged,
    Untracked,
    Conflict,
}

impl Side {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "staged" => Some(Self::Staged),
            "unstaged" => Some(Self::Unstaged),
            "untracked" => Some(Self::Untracked),
            "conflict" => Some(Self::Conflict),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Staged => "staged",
            Self::Unstaged => "unstaged",
            Self::Untracked => "untracked",
            Self::Conflict => "conflict",
        }
    }

    /// The two sides compared, before knowing whether each exists.
    pub fn refs(self, unborn: bool) -> (Ref, Ref) {
        let head = if unborn { Ref::Empty } else { Ref::Head };
        match self {
            Self::Staged => (head, Ref::Index),
            Self::Unstaged => (Ref::Index, Ref::Worktree),
            Self::Untracked => (Ref::Empty, Ref::Worktree),
            Self::Conflict => (head, Ref::Worktree),
        }
    }
}

/// What `git cat-file --batch-check='%(objecttype) %(objectsize)'` said of one object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Object {
    Missing,
    Blob(u64),
    /// A submodule's commit, or a tree: no text to compare.
    Other,
}

/// Parses `--batch-check` output, one line per object asked, in order.
pub fn parse_batch_check(output: &[u8]) -> Vec<Object> {
    String::from_utf8_lossy(output)
        .lines()
        .map(|line| {
            let mut parts = line.split(' ');
            match (parts.next(), parts.next()) {
                (Some("blob"), Some(size)) => size.trim().parse().map_or(Object::Other, Object::Blob),
                (_, Some("missing")) | (_, Some("ambiguous")) => Object::Missing,
                _ => Object::Other,
            }
        })
        .collect()
}

/// The arguments of `file`, checked.
pub struct FileArgs {
    pub path: String,
    pub from: Option<String>,
    pub side: Side,
    pub whitespace: Whitespace,
}

fn diff_base(whitespace: Whitespace) -> Vec<&'static str> {
    let mut args = vec!["diff", "--no-ext-diff", "--no-textconv", "--no-color", "-M"];
    if let Some(flag) = whitespace.diff_flag() {
        args.push(flag);
    }
    args
}

/// `git diff` of this file's change on `side`, with `extra` (`--numstat -z`, `--quiet`).
fn diff_args<'a>(args: &'a FileArgs, whitespace: Whitespace, extra: &[&'a str]) -> Vec<&'a str> {
    let mut all = diff_base(whitespace);
    match args.side {
        Side::Staged => all.push("--cached"),
        Side::Conflict => all.push("HEAD"),
        Side::Untracked => all.push("--no-index"),
        Side::Unstaged => {}
    }
    all.extend_from_slice(extra);
    all.push("--");
    match (args.side, &args.from) {
        (Side::Untracked, _) => all.push("/dev/null"),
        (Side::Staged, Some(from)) => all.push(from),
        _ => {}
    }
    all.push(&args.path);
    all
}

/// A side's size, or None when the file is not there on that side.
fn side_size(git: &mut Git, objects: &mut std::vec::IntoIter<Object>, side: Ref, path: &str) -> (Ref, Option<u64>, bool) {
    match side {
        Ref::Empty => (Ref::Empty, Some(0), false),
        Ref::Worktree => match git.host().file_size(&format!("{}/{path}", git.cwd)) {
            Some(size) => (Ref::Worktree, Some(size), false),
            None => (Ref::Empty, Some(0), git.host().exists(&format!("{}/{path}", git.cwd))),
        },
        Ref::Head | Ref::Index => match objects.next() {
            Some(Object::Blob(size)) => (side, Some(size), false),
            Some(Object::Other) => (Ref::Empty, None, true),
            _ => (Ref::Empty, Some(0), false),
        },
    }
}

/// The handler `file`.
pub fn file(git: &mut Git, repo: &Repo, limits: &Limits, args: &FileArgs) -> Result<Value, String> {
    let (a_ref, b_ref) = args.side.refs(repo.unborn);
    let a_path = if args.side == Side::Staged { args.from.clone().unwrap_or_else(|| args.path.clone()) } else { args.path.clone() };
    let asked: Vec<String> = [(a_ref, &a_path), (b_ref, &args.path)].iter().filter_map(|(r, p)| r.object(p)).collect();
    let mut objects = if asked.is_empty() {
        Vec::new()
    } else {
        let stdin = asked.iter().map(|o| format!("{o}\n")).collect::<String>();
        parse_batch_check(&git.ok_with(&["cat-file", "--batch-check=%(objecttype) %(objectsize)"], Some(stdin.as_bytes()))?)
    }
    .into_iter();
    let (a_ref, a_size, a_other) = side_size(git, &mut objects, a_ref, &a_path);
    let (b_ref, b_size, b_other) = side_size(git, &mut objects, b_ref, &args.path);
    let counts = git.run(&diff_args(args, args.whitespace, &["--numstat", "-z"]), None)?;
    if counts.exit_code.is_none_or(|code| code > 1) {
        return Err(crate::git::failure("diff", &counts));
    }
    let stat = parse_numstat(&counts.stdout).into_iter().next();
    let binary = stat.as_ref().is_some_and(|s| s.binary());
    // Under an ignore option, a change git then sees as none is shown as such, not drawn: ui-diff
    // compares the texts as they are.
    let no_change = args.whitespace != Whitespace::All && !binary && args.side != Side::Untracked && {
        let quiet = git.run(&diff_args(args, args.whitespace, &["--quiet"]), None)?;
        quiet.exit_code == Some(0)
    };
    let largest = a_size.unwrap_or(0).max(b_size.unwrap_or(0));
    let mut answer = json!({
        "path": args.path,
        "side": args.side.name(),
        "a": { "ref": a_ref.name(), "path": a_path, "size": a_size },
        "b": { "ref": b_ref.name(), "path": args.path, "size": b_size },
        "added": stat.as_ref().and_then(|s| s.added).unwrap_or(0),
        "removed": stat.as_ref().and_then(|s| s.removed).unwrap_or(0),
        "binary": binary,
        "submodule": a_other || b_other,
        "tooLarge": largest > limits.max_diff_bytes as u64,
        "maxDiffKB": limits.max_diff_bytes / 1024,
        "whitespace": args.whitespace.name(),
        "noChange": no_change,
    });
    if let Some(from) = &args.from {
        answer["from"] = json!(from);
    }
    Ok(answer)
}

/// The text of one side, as `side.open` and `side.read` see it.
pub struct SideText {
    pub version: String,
    pub size: u64,
    pub text: Option<String>,
    pub binary: bool,
    /// Over [`SIDE_MAX`]: not read.
    pub too_large: bool,
}

/// Reads one side: from git (`cat-file blob`) or the working folder, as it is: `ui-diff` applies
/// the whitespace option itself.
pub fn read_side(git: &mut Git, side: Ref, path: &str) -> Result<SideText, String> {
    let bytes = match side {
        Ref::Empty => Vec::new(),
        Ref::Worktree => {
            let name = format!("{}/{path}", git.cwd);
            let size = git.host().file_size(&name).ok_or_else(|| format!("{path} is not a file in the working folder"))?;
            if size > SIDE_MAX {
                return Ok(SideText { version: format!("size-{size}"), size, text: None, binary: false, too_large: true });
            }
            git.host().read(&name).ok_or_else(|| format!("{path} could not be read"))?
        }
        Ref::Head | Ref::Index => return read_object(git, &side.object(path).unwrap_or_default()),
    };
    Ok(side_text(&bytes))
}

/// Reads a blob git names (`HEAD:src/a.rs`, `:src/a.rs`, `<commit>:src/a.rs`), as [`read_side`] does,
/// in the form a checkout writes it (`--filters`: the line endings of `core.autocrlf` or `eol`), so
/// that it compares with the working file as `git diff` compares them; as stored when that fails (a
/// filter the machine lacks).
pub fn read_object(git: &mut Git, object: &str) -> Result<SideText, String> {
    let mut output = git.run(&["cat-file", "--filters", object], None)?;
    if output.exit_code != Some(0) {
        output = git.run(&["cat-file", "blob", object], None)?;
    }
    if output.exit_code != Some(0) {
        return Err(crate::git::failure("cat-file", &output));
    }
    let size = output.stdout.len() as u64 + output.dropped;
    if size > SIDE_MAX {
        return Ok(SideText { version: format!("size-{size}"), size, text: None, binary: false, too_large: true });
    }
    Ok(side_text(&output.stdout))
}

/// A side's bytes as text: binary when a NUL is in its first 8000 bytes, as git decides.
pub fn side_text(bytes: &[u8]) -> SideText {
    let version = fingerprint(&[bytes]);
    let size = bytes.len() as u64;
    if crate::paths::is_binary(bytes) {
        return SideText { version, size, text: None, binary: true, too_large: false };
    }
    let text = String::from_utf8_lossy(bytes).into_owned();
    SideText { version, size, text: Some(text), binary: false, too_large: false }
}

/// `side.open`'s answer, as the editor's `open` (`EditorOpenResult`): read-only, the text whole
/// up to [`OPEN_TEXT_MAX`]; `mode: window` for a side too large, which `ui-diff` reports.
pub fn open_answer(side: &SideText) -> Value {
    if side.binary {
        return json!({ "binary": true });
    }
    let text = side.text.as_deref().unwrap_or_default();
    let lines = text.matches('\n').count() + 1;
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mode = if side.too_large { "window" } else { "buffer" };
    let mut answer = json!({ "version": side.version, "size": side.size, "lines": lines, "eol": eol, "encoding": "utf-8", "mode": mode, "readOnly": true });
    if !side.too_large && text.len() <= OPEN_TEXT_MAX {
        answer["text"] = json!(text);
    }
    answer
}

/// `side.read`'s answer: lines `from` to `to` (1-based, inclusive) joined by `\n`, at most
/// [`READ_TEXT_MAX`] of them (`to` is then lower than asked, never below `from`).
pub fn read_answer(side: &SideText, from: usize, to: usize) -> Value {
    let text = side.text.as_deref().unwrap_or_default();
    let mut out = String::new();
    let mut last = from.saturating_sub(1);
    for (n, line) in text.split('\n').enumerate().skip(from.saturating_sub(1)) {
        let number = n + 1;
        if number > to || (number > from && out.len() + line.len() + 1 > READ_TEXT_MAX) {
            break;
        }
        if number > from {
            out.push('\n');
        }
        out.push_str(line);
        last = number;
    }
    json!({ "version": side.version, "from": from, "to": last.max(from), "text": out })
}
