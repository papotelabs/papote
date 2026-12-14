//! The root a call works in: the workspace folder, or a folder inside it such as a
//! conversation's worktree, `.papote/work/<slug>` (wiki: Core slot handlers › How the path
//! reaches tools; Files plugin › Following a viewed worktree).
//!
//! A tool call names its working folder as a **host path**, `_meta["papote/workingFolder"]`,
//! while the component reaches the workspace folder only as the pre-open `/workspace` and is
//! never told its host path (wiki: Plugin sandbox › Names inside the component). Files learns it
//! as the Git plugin does, from a program: the runner puts the folder in place of `${workspace}`
//! in a program's argument, and `rg` names a missing path back in its error
//! ([`probe_args`], [`parse_probe`]). The working folder's part under it is then a folder under
//! `/workspace` ([`Workspace::within`]), checked as any path Files changes is.

use crate::workspace::{Workspace, normalize, refuse_git};

/// The key the core sets on a tool call to the conversation's working folder.
pub const WORKING_FOLDER: &str = "papote/workingFolder";

/// The missing name the probe asks `rg` for: its error names it after the workspace folder.
const PROBE: &str = "papote-files-workspace-probe";

impl Workspace {
    /// The folder `rel` (relative to this root, `/`-separated) as a root of its own, its
    /// [`Workspace::folder`] the path from the workspace folder. Refused when it leaves the root,
    /// names Git's own folder, goes through a link, or is not a folder: a root is checked as a
    /// path Files changes is, since every change under it would go there.
    pub fn within(&self, rel: &str) -> Result<Workspace, String> {
        let text = rel.trim().replace('\\', "/");
        let parts = normalize(&text).ok_or_else(|| format!("{rel}: not a folder inside the workspace folder"))?;
        let rel = parts.join("/");
        if rel.is_empty() {
            return Ok(self.clone());
        }
        refuse_git(&rel).map_err(|why| format!("{rel}: {why}"))?;
        self.refuse_links(&rel, true, "nothing was read or changed")?;
        let root = parts.iter().fold(self.root.clone(), |at, seg| at.join(seg));
        if !root.is_dir() {
            return Err(format!(
                "the folder {rel} is not there (a worktree ended or deleted?): nothing was read or changed"
            ));
        }
        let folder = if self.folder.is_empty() { rel } else { format!("{}/{rel}", self.folder) };
        Ok(Workspace { root, folder })
    }

    /// The worktree `slug` as a root, `.papote/work/<slug>`: the root a Files view shows while
    /// the address holds `wt=<slug>`. The slug is checked again (the shell checks its form
    /// first), the folders on the way must be real folders, and the worktree must hold its
    /// `.git` entry. Any refusal starts with [`WORKTREE_GONE`], which the view acts on.
    pub fn under(&self, slug: &str) -> Result<Workspace, String> {
        if !is_slug(slug) {
            return Err(format!("{WORKTREE_GONE}: {slug:?} is not the name of a worktree"));
        }
        let root = self
            .within(&format!("{WORKTREES}/{slug}"))
            .map_err(|why| format!("{WORKTREE_GONE}: the worktree {slug} is not there ({why})"))?;
        if std::fs::symlink_metadata(root.root.join(".git")).is_err() {
            return Err(format!("{WORKTREE_GONE}: {WORKTREES}/{slug} is not a worktree (it has no .git)"));
        }
        Ok(root)
    }
}

/// The folder of the conversations' worktrees, in the workspace folder.
pub const WORKTREES: &str = ".papote/work";

/// The start of a view handler's error when the worktree it names is not there.
pub const WORKTREE_GONE: &str = "worktree-gone";

/// A worktree's slug: `[a-z0-9-]`, 1 to 64, not starting or ending with `-`.
pub fn is_slug(slug: &str) -> bool {
    (1..=64).contains(&slug.len())
        && slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !slug.starts_with('-')
        && !slug.ends_with('-')
}

/// The handler prefix of the editor of a worktree's file: `wt.s<slug>.` with each `-` written
/// `_`, since a handler name holds no `-` (the editor widget calls `<source>.open` with the
/// path only, so its source carries the root). A slug never holds `_`; the `s` is there because
/// each segment of a source starts with a letter, and a slug may start with a digit.
pub const EDITOR_PREFIX: &str = "wt.s";

/// A view handler's name and the worktree it names: `wt.s<slug>.<name>` is `<name>` in the
/// worktree `<slug>`, any other name is itself with none.
pub fn split_worktree(method: &str) -> (&str, Option<String>) {
    let Some(rest) = method.strip_prefix(EDITOR_PREFIX) else {
        return (method, None);
    };
    match rest.split_once('.') {
        Some((slug, name)) if !slug.is_empty() && !name.is_empty() => (name, Some(slug.replace('_', "-"))),
        _ => (method, None),
    }
}

/// The root of a tool call: the workspace folder `ws` when `meta` (the call's working folder,
/// a host path) is absent or is that folder, else the folder it names inside it. `host` is the
/// workspace folder's host path, or why Files could not learn it.
///
/// With `host` known, a working folder outside the workspace folder is refused, never replaced
/// by the workspace folder. Without it (`rg` missing or failing), Files cannot tell outside from
/// inside: a worktree's folder (`…/.papote/work/<slug>`) is refused, since Files cannot tell whose
/// it is, and any other folder is taken as the workspace folder, which is what every conversation
/// without a worktree of its own names. Refusing those too would stop every tool where `rg` is
/// not installed, which Files only uses when it is.
pub fn working_root(ws: &Workspace, host: Result<&str, &str>, meta: Option<&str>) -> Result<Workspace, String> {
    let Some(given) = meta.map(str::trim).filter(|m| !m.is_empty()) else {
        return Ok(ws.clone());
    };
    match host {
        Ok(host) => match relative_to(given, host) {
            Some(rel) => ws.within(&rel),
            None => Err(format!(
                "the conversation's working folder {given} is outside the workspace folder, the only one Files reaches: nothing was read or changed"
            )),
        },
        Err(why) if is_worktree(given) => Err(format!(
            "Files cannot tell whether the conversation's working folder {given} is inside the workspace folder: it learns where that folder is from its program rg, which failed ({why}). Nothing was read or changed"
        )),
        Err(_) => Ok(ws.clone()),
    }
}

/// Whether a host path is a worktree's folder: its last two parents are `.papote/work`.
fn is_worktree(host: &str) -> bool {
    let text = normalize_host(host);
    let parts: Vec<&str> = text.rsplit('/').take(3).collect();
    matches!(parts.as_slice(), [slug, "work", ".papote"] if !slug.is_empty())
}

/// The arguments of the probe, run in the workspace folder: `rg` fails on the missing name and
/// names it, with `${workspace}` replaced by the runner.
pub fn probe_args() -> Vec<String> {
    ["--no-config", "--files", "--", &format!("${{workspace}}/{PROBE}")].map(String::from).to_vec()
}

/// The workspace folder's host path from the probe's standard error,
/// `rg: C:\ws/papote-files-workspace-probe: …`; `None` when it names no absolute path (the
/// runner left `${workspace}` as written, or rg said something else).
pub fn parse_probe(stderr: &str) -> Option<String> {
    let marker = format!("/{PROBE}");
    let line = stderr.lines().find(|l| l.contains(&marker))?;
    let start = line.find("rg: ").map_or(0, |i| i + 4);
    let end = line[start..].find(&marker)? + start;
    let path = normalize_host(&line[start..end]);
    let absolute = path.starts_with('/') || is_windows_path(&path);
    absolute.then_some(path)
}

/// `/`-separated, without a trailing `/`; a drive letter upper-cased (`c:\x\` → `C:/x`).
pub fn normalize_host(host: &str) -> String {
    let mut text = host.trim().replace('\\', "/");
    while text.len() > 1 && text.ends_with('/') && !text.ends_with(":/") {
        text.pop();
    }
    if is_windows_path(&text) {
        text[..1].make_ascii_uppercase();
    }
    text
}

/// A drive path (`C:/…`) or a UNC path (`//server/…`): compared without regard to case.
fn is_windows_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':') || text.starts_with("//")
}

/// The part of the host path `path` under `base`, `""` when they are the same folder; `None`
/// when `path` is not inside `base` or leaves it with `..`.
pub fn relative_to(path: &str, base: &str) -> Option<String> {
    let (path, base) = (normalize_host(path), normalize_host(base));
    let fold = is_windows_path(&base);
    let same = |a: &str, b: &str| if fold { a.eq_ignore_ascii_case(b) } else { a == b };
    if same(&path, &base) {
        return Some(String::new());
    }
    let prefix = if base.ends_with('/') { base.clone() } else { format!("{base}/") };
    // `get`, not an index: a multibyte character can straddle the prefix's end.
    if path.len() <= prefix.len() || !path.get(..prefix.len()).is_some_and(|head| same(head, &prefix)) {
        return None;
    }
    let rest = &path[prefix.len()..];
    if rest.split('/').any(|s| s == ".." || s == "." || s.is_empty()) {
        return None;
    }
    Some(rest.to_owned())
}
