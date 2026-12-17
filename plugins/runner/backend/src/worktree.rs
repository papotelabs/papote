//! Runs in an agent's own working folder (wiki: Runner plugin, Worktree runs): a script marked
//! `worktree` that an agent starts from a conversation with a folder of its own inside the
//! workspace (a Git worktree, `.papote/work/<slug>`) runs in that folder, as a run of its own
//! beside the workspace's run of the same script and the other folders'.
//!
//! **Where.** The core names, on every tool call, the caller's working folder in
//! `_meta["papote/workingFolder"]` (the conversation's own folder, else the workspace folder) and
//! the workspace folder in `_meta["papote/workspaceFolder"]`, both absolute and displayed alike
//! (the SDK's `WORKING_FOLDER_META` and `WORKSPACE_FOLDER_META`). The plugin places the former in
//! the latter ([`place`]): the workspace folder itself runs the script as written; a folder strictly inside
//! it gives the run's `cwd` relative to the workspace, `<folder>/<script cwd>` ([`run_cwd`]),
//! which the core checks again (no `..`, no link leading out). Anything else is refused, never
//! guessed. Nothing an agent writes is read for it: only the core's `_meta`.
//!
//! **Which run.** The core keeps one live run per script name, so a worktree run starts under a
//! name of its own, `<script>@<folder name>` ([`run_name`]). The plugin notes each such name with
//! its script and folder (`${data}/worktrees.json`) and labels every run record the core answers
//! ([`Labelling`]): `script` becomes the script's name, `worktree` the folder (relative to the
//! workspace) and `runName` the core's name, so the list, the history, the tools and the views
//! see a worktree run as a run of its script, marked with its folder.

use crate::core::Core;
use crate::file::write_atomic;
use crate::script::{MAX_CWD_BYTES, MAX_NAME_CHARS, check_cwd, key_of};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::rc::Rc;

/// Where the worktree runs' names are kept in the data folder.
pub const NAMES_FILE: &str = "worktrees.json";
const FORMAT: u64 = 1;
/// Names kept at most, the least recently started going first: a run's history row keeps its own
/// label, so a name forgotten only loses the label of a live run started long before.
const KEPT: usize = 256;
/// Where Papote's worktrees are: a folder there is named by its own name alone.
const WORK: &str = ".papote/work";

/// Where a caller's working folder is in the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// The workspace folder itself.
    Workspace,
    /// A folder strictly inside it, relative, its names joined by `/`.
    Inside(String),
}

/// An absolute path: Windows' or not, its root (`C:`, `\\` or `/`), its names (`.` left out).
struct Absolute {
    windows: bool,
    root: String,
    names: Vec<String>,
}

/// `path` cut into an [`Absolute`]; `None` when it is not absolute, an error when it holds `..`.
fn absolute(path: &str) -> Result<Option<Absolute>, String> {
    let path = match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => path.strip_prefix(r"\\?\").unwrap_or(path).to_owned(),
    };
    let b = path.as_bytes();
    let (windows, root, rest) = if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/') {
        (true, path[..2].to_ascii_uppercase(), &path[3..])
    } else if path.starts_with(r"\\") || path.starts_with("//") {
        (true, r"\\".to_owned(), &path[2..])
    } else if let Some(rest) = path.strip_prefix('/') {
        (false, "/".to_owned(), rest)
    } else {
        return Ok(None);
    };
    let seps: &[char] = if windows { &['/', '\\'] } else { &['/'] };
    let names: Vec<String> = rest.split(seps).filter(|n| !n.is_empty() && *n != ".").map(str::to_owned).collect();
    if names.iter().any(|n| n == "..") {
        return Err(format!("{path} holds .."));
    }
    Ok(Some(Absolute { windows, root, names }))
}

/// Where the working folder `working` is in the workspace folder `workspace`, both absolute as
/// the core gives them. On Windows (a drive or a network root) the names are compared ignoring
/// case and `/` and `\` are both separators; elsewhere only `/` is, and case counts. Refused: a
/// path that is not absolute, holds `..`, or is not the workspace folder or inside it.
pub fn place(workspace: &str, working: &str) -> Result<Place, String> {
    let ws = absolute(workspace)?.ok_or_else(|| format!("the workspace folder {workspace} is not an absolute path"))?;
    let wf = absolute(working)?.ok_or_else(|| format!("the working folder {working} is not an absolute path"))?;
    let same = |a: &str, b: &str| if ws.windows { a.to_lowercase() == b.to_lowercase() } else { a == b };
    let inside =
        ws.windows == wf.windows && same(&ws.root, &wf.root) && wf.names.len() >= ws.names.len() && ws.names.iter().zip(&wf.names).all(|(a, b)| same(a, b));
    if !inside {
        return Err(format!("the working folder {working} is not inside the workspace folder {workspace}"));
    }
    let rest = &wf.names[ws.names.len()..];
    if rest.is_empty() {
        return Ok(Place::Workspace);
    }
    match check_cwd(&rest.join("/")) {
        Ok(Some(rel)) => Ok(Place::Inside(rel)),
        Ok(None) => Ok(Place::Workspace),
        Err(why) => Err(format!("the working folder {working} cannot be a run's folder: {why}")),
    }
}

/// The folder a worktree run of a script whose `cwd` is `cwd` starts in, relative to the
/// workspace: `rel`, then the script's own folder inside it.
pub fn run_cwd(rel: &str, cwd: Option<&str>) -> Result<String, String> {
    let joined = match cwd {
        Some(c) => format!("{rel}/{}", c.trim_start_matches(['/', '\\'])),
        None => rel.to_owned(),
    };
    if joined.len() > MAX_CWD_BYTES {
        return Err(format!("its folder in {rel} is longer than {} KiB", MAX_CWD_BYTES / 1024));
    }
    Ok(joined)
}

/// The first `n` hex digits of the SHA-256 of `text`.
fn short_hash(text: &str, n: usize) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>()[..n].to_owned()
}

/// The core's name of the run of `script` in the folder `rel`: `<script>@<folder name>` for a
/// folder of `.papote/work`, else with `~<hash>` of the whole folder so two folders of one name
/// differ; past 60 characters, cut and ended by `~<hash>` of the script and the folder.
pub fn run_name(script: &str, rel: &str) -> String {
    let (parent, last) = rel.rsplit_once('/').unwrap_or(("", rel));
    let mut name = format!("{script}@{last}");
    if !parent.eq_ignore_ascii_case(WORK) {
        name = format!("{name}~{}", short_hash(&key_of(rel), 6));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        let kept: String = name.chars().take(MAX_NAME_CHARS - 9).collect();
        name = format!("{kept}~{}", short_hash(&key_of(&format!("{script}\n{rel}")), 8));
    }
    name
}

/// The worktree runs' names, in the data folder.
pub struct Worktrees {
    dir: PathBuf,
    /// The names by key, `{ script, worktree, at }`, read once.
    names: Option<Map<String, Value>>,
}

impl Worktrees {
    pub fn new(data: impl Into<PathBuf>) -> Worktrees {
        Worktrees { dir: data.into(), names: None }
    }

    fn read(&self) -> Value {
        match std::fs::read_to_string(self.dir.join(NAMES_FILE)) {
            Ok(text) => serde_json::from_str::<Value>(&text).ok().filter(|v| v["version"] == FORMAT).unwrap_or(Value::Null),
            Err(e) if e.kind() == ErrorKind::NotFound => Value::Null,
            Err(e) => {
                eprintln!("runner: could not read {NAMES_FILE}: {e}");
                Value::Null
            }
        }
    }

    fn names(&mut self) -> &mut Map<String, Value> {
        if self.names.is_none() {
            let read = self.read()["runs"].as_object().cloned().unwrap_or_default();
            self.names = Some(read);
        }
        self.names.get_or_insert_with(Map::new)
    }

    /// Notes that the core's run `name` is `script`'s run in the folder `rel`, at `at`.
    pub fn remember(&mut self, name: &str, script: &str, rel: &str, at: u64) -> Result<(), String> {
        let names = self.names();
        names.insert(key_of(name), json!({ "script": script, "worktree": rel, "at": at }));
        while names.len() > KEPT {
            let oldest = names.iter().min_by_key(|(_, v)| v["at"].as_u64().unwrap_or(0)).map(|(k, _)| k.clone());
            match oldest {
                Some(k) => names.remove(&k),
                None => break,
            };
        }
        let text = json!({ "version": FORMAT, "runs": names }).to_string();
        write_atomic(&self.dir, NAMES_FILE, text.as_bytes()).map_err(|e| format!("could not note the worktree run: {e}"))
    }

    /// Labels a run record of the core that is a worktree run: `script` its script's name,
    /// `worktree` its folder, `runName` the core's name. Once only: a labelled record is left.
    pub fn label(&mut self, run: &mut Value) {
        if run.get("runName").is_some() {
            return;
        }
        let Some(name) = run.get("script").and_then(Value::as_str).map(str::to_owned) else { return };
        let Some(known) = self.names().get(&key_of(&name)) else { return };
        let (Some(script), Some(rel)) = (known["script"].as_str(), known["worktree"].as_str()) else { return };
        let (script, rel) = (script.to_owned(), rel.to_owned());
        run["runName"] = json!(name);
        run["script"] = json!(script);
        run["worktree"] = json!(rel);
    }

    /// Whether no worktree run was ever noted: nothing to label.
    fn is_empty(&mut self) -> bool {
        self.names().is_empty()
    }
}

/// The core, its run records labelled ([`Worktrees::label`]) in the answers that hold them:
/// `run.list`'s `runs`, `run.read`'s `run`, `run.start`'s and `run.stop`'s record.
pub struct Labelling {
    pub inner: Box<dyn Core>,
    pub worktrees: Rc<RefCell<Worktrees>>,
}

impl Core for Labelling {
    fn request(&mut self, method: &str, params: &str) -> Result<String, String> {
        let text = self.inner.request(method, params)?;
        if !matches!(method, "run.list" | "run.read" | "run.start" | "run.stop") {
            return Ok(text);
        }
        let mut worktrees = self.worktrees.borrow_mut();
        if worktrees.is_empty() {
            return Ok(text);
        }
        let Ok(mut answer) = serde_json::from_str::<Value>(&text) else { return Ok(text) };
        match method {
            "run.list" => {
                if let Some(runs) = answer.get_mut("runs").and_then(Value::as_array_mut) {
                    runs.iter_mut().for_each(|r| worktrees.label(r));
                }
            }
            "run.read" => {
                if let Some(run) = answer.get_mut("run").filter(|r| r.is_object()) {
                    worktrees.label(run);
                }
            }
            _ if answer.is_object() => worktrees.label(&mut answer),
            _ => {}
        }
        Ok(answer.to_string())
    }
}

#[cfg(test)]
#[path = "worktree_tests.rs"]
mod tests;
