//! The mockups on disk: one file each under `.papote/mockups/`, in folders, no index. A write goes
//! through a staging file renamed over the mockup's, so a write cut off leaves the old one whole; a
//! name is unique in its folder whatever its kind and case (Windows and macOS do not tell `Login`
//! from `login`). Each failure is a sentence naming the file relative to the workspace.

use std::fmt;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use crate::check::MAX_SOURCE;
use crate::names::{Kind, check_dir, check_mockup_name, check_name, id_of, split_id};

/// The mockups' folder, relative to the workspace folder.
pub const FOLDER: &str = ".papote/mockups";
/// The most mockups listed.
pub const MAX_MOCKUPS: usize = 5000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mockup {
    pub name: String,
    pub dir: String,
    pub kind: Kind,
    pub bytes: u64,
}

impl Mockup {
    pub fn id(&self) -> String {
        id_of(&self.dir, &self.name)
    }

    /// Its file, relative to the workspace folder, `/`-separated.
    pub fn path(&self) -> String {
        format!("{FOLDER}/{}{}", self.id(), self.kind.extension())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    Invalid(String),
    NotFound(String),
    Taken(String),
    Storage(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Invalid(m) | StoreError::NotFound(m) | StoreError::Taken(m) | StoreError::Storage(m) => f.write_str(m),
        }
    }
}

impl From<String> for StoreError {
    fn from(message: String) -> Self {
        StoreError::Invalid(message)
    }
}

pub struct Store {
    /// The workspace folder as this code reaches it: `/workspace` in the component.
    root: PathBuf,
}

/// A mockup written: where, and whether it was new.
pub struct Written {
    pub mockup: Mockup,
    pub created: bool,
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Whether the workspace has a folder (its `.papote/mockups`, the only folder granted, is
    /// pre-opened; the runner creates it at start): else it has no mockups. A workspace that added
    /// the plugin when it asked for all of `.papote` keeps that recorded grant, under which
    /// `.papote/mockups` may not exist yet: its `.papote` counts too, and the first write makes
    /// the folder.
    pub fn has_folder(&self) -> bool {
        self.folder().is_dir() || self.root.join(".papote").is_dir()
    }

    fn folder(&self) -> PathBuf {
        self.root.join(FOLDER)
    }

    fn file(&self, mockup: &Mockup) -> PathBuf {
        self.root.join(mockup.path())
    }

    fn shown(&self, path: &Path) -> String {
        path.strip_prefix(&self.root).map_or_else(|_| path.display().to_string(), |p| p.to_string_lossy().replace('\\', "/"))
    }

    fn storage(&self, what: &str, path: &Path, error: std::io::Error) -> StoreError {
        StoreError::Storage(format!("failed to {what} {}: {error}", self.shown(path)))
    }

    /// The mockups of one folder and its subfolders' ids, from one reading of it; empty when the
    /// folder is not there.
    fn read_folder(&self, dir: &str) -> Result<(Vec<Mockup>, Vec<String>), StoreError> {
        let folder = if dir.is_empty() { self.folder() } else { self.folder().join(dir) };
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok((Vec::new(), Vec::new())),
            Err(error) => return Err(self.storage("list", &folder, error)),
        };
        let (mut mockups, mut folders) = (Vec::new(), Vec::new());
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().into_owned();
            let Ok(file_type) = entry.file_type() else { continue };
            if file_type.is_dir() {
                if check_name(&file_name, "").is_ok() {
                    folders.push(id_of(dir, &file_name));
                }
                continue;
            }
            let Some((kind, name)) = Kind::of_file(&file_name) else { continue };
            if check_name(name, "").is_err() || !file_type.is_file() {
                continue;
            }
            let bytes = entry.metadata().map_or(0, |m| m.len());
            mockups.push(Mockup { name: name.to_owned(), dir: dir.to_owned(), kind, bytes });
        }
        Ok((mockups, folders))
    }

    /// The mockups of one folder; none when the folder is not there.
    fn in_folder(&self, dir: &str) -> Result<Vec<Mockup>, StoreError> {
        self.read_folder(dir).map(|(mockups, _)| mockups)
    }

    /// Every mockup, by id. Folders are walked down to [`MAX_DEPTH`](crate::names::MAX_DEPTH) deep,
    /// the deepest an id may name, so every mockup listed can be opened.
    pub fn list(&self) -> Result<Vec<Mockup>, StoreError> {
        let mut all = Vec::new();
        let mut folders = vec![String::new()];
        while let Some(dir) = folders.pop() {
            let (mockups, subfolders) = self.read_folder(&dir)?;
            all.extend(mockups);
            if all.len() < MAX_MOCKUPS && depth(&dir) < crate::names::MAX_DEPTH {
                folders.extend(subfolders);
            }
        }
        all.truncate(MAX_MOCKUPS);
        all.sort_by_key(|m| m.id().to_lowercase());
        Ok(all)
    }

    /// The mockup `reference` names: its id (any case), or its file's path, from the workspace or
    /// from the mockups' folder, with or without its extension. The text is tried as a whole id
    /// first, so a mockup whose name ends like a file (`Home.html`, written before such names were
    /// refused) is still found by its own id.
    pub fn find(&self, reference: &str) -> Result<Mockup, StoreError> {
        let text = reference.trim().replace('\\', "/");
        let text = text.strip_prefix("mockup:").unwrap_or(&text);
        let text = text.strip_prefix(FOLDER).map_or(text, |rest| rest.trim_start_matches('/'));
        let id = text.trim_matches('/');
        if id.is_empty() {
            return Err(StoreError::Invalid("name a mockup by its id, as list gives it (folder/name)".to_owned()));
        }
        if let Some(found) = self.find_in(id, None)? {
            return Ok(found);
        }
        if let Some((kind, stem)) = Kind::of_file(id)
            && let Some(found) = self.find_in(stem.trim_matches('/'), Some(kind))?
        {
            return Ok(found);
        }
        Err(StoreError::NotFound(format!("there is no mockup {id:?}; list gives the mockups' ids")))
    }

    /// The mockup of id `id` (of `kind` when given): each segment matched exactly first, then in
    /// any case.
    fn find_in(&self, id: &str, kind: Option<Kind>) -> Result<Option<Mockup>, StoreError> {
        let (dir, name) = split_id(id);
        let real = check_dir(dir).ok().and_then(|dir| self.real_dir(&dir));
        let here = real.map(|dir| self.in_folder(&dir)).transpose()?.unwrap_or_default();
        let wanted = name.trim().to_lowercase();
        let matching = |m: &&Mockup| m.name.to_lowercase() == wanted && kind.is_none_or(|k| k == m.kind);
        Ok(here.iter().find(|m| m.name == name.trim() && kind.is_none_or(|k| k == m.kind)).or_else(|| here.iter().find(matching)).cloned())
    }

    /// The mockup's text. A file over [`MAX_SOURCE`] bytes, which no write makes, is refused
    /// before it is read, and read at most one byte past the cap if it grew since: a huge file
    /// dropped in the folder must not exhaust the component's memory or its answer's size.
    pub fn read(&self, mockup: &Mockup) -> Result<String, StoreError> {
        let file = self.file(mockup);
        let too_large = |bytes: u64| {
            StoreError::Storage(format!(
                "{} is {bytes} bytes, more than the {MAX_SOURCE} a mockup may hold: shorten it outside Papote, or delete it",
                self.shown(&file)
            ))
        };
        let opened = std::fs::File::open(&file).map_err(|e| self.storage("read", &file, e))?;
        let size = opened.metadata().map_err(|e| self.storage("read", &file, e))?.len();
        if size > MAX_SOURCE as u64 {
            return Err(too_large(size));
        }
        let mut bytes = Vec::with_capacity(size as usize);
        opened.take(MAX_SOURCE as u64 + 1).read_to_end(&mut bytes).map_err(|e| self.storage("read", &file, e))?;
        if bytes.len() > MAX_SOURCE {
            return Err(too_large(bytes.len() as u64));
        }
        String::from_utf8(bytes).map_err(|_| StoreError::Storage(format!("{} is not UTF-8 text", self.shown(&file))))
    }

    /// `dir` as the folders on disk spell it, each segment matched exactly first, then in any
    /// case; none when a segment is not there. So an id in another case finds the mockup, and
    /// answers its real id, on every file system.
    fn real_dir(&self, dir: &str) -> Option<String> {
        let mut real = String::new();
        for segment in dir.split('/').filter(|s| !s.is_empty()) {
            let path = if real.is_empty() { self.folder() } else { self.folder().join(&real) };
            let names: Vec<String> = std::fs::read_dir(&path)
                .ok()?
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            let wanted = segment.to_lowercase();
            let found = names.iter().find(|n| *n == segment).or_else(|| names.iter().find(|n| n.to_lowercase() == wanted))?;
            real = id_of(&real, found);
        }
        Some(real)
    }

    /// The mockup of that name in `dir`, whatever its kind and case.
    fn named(&self, dir: &str, name: &str) -> Result<Option<Mockup>, StoreError> {
        let wanted = name.to_lowercase();
        Ok(self.in_folder(dir)?.into_iter().find(|m| m.name.to_lowercase() == wanted))
    }

    fn replace_file(&self, file: &Path, contents: &[u8]) -> Result<(), StoreError> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| self.storage("create", dir, e))?;
        }
        let staging = file.with_file_name(format!(".{}.tmp", file.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()));
        std::fs::write(&staging, contents).map_err(|e| self.storage("write", &staging, e))?;
        std::fs::rename(&staging, file).map_err(|e| {
            let _ = std::fs::remove_file(&staging);
            self.storage("replace", file, e)
        })
    }

    /// Writes a mockup. One already of that name in that folder is replaced only when `replace`
    /// says so, keeping its name's case; written as another kind, its old file goes.
    pub fn write(&self, name: &str, dir: &str, kind: Kind, source: &str, replace: bool) -> Result<Written, StoreError> {
        let name = check_mockup_name(name, "the name")?;
        let dir = check_dir(dir)?;
        let existing = self.named(&dir, &name)?;
        if let Some(old) = &existing
            && !replace
        {
            return Err(StoreError::Taken(format!(
                "a mockup named {:?} is already in {} ({}): pass replace: true to write over it, or choose another name",
                old.name,
                if dir.is_empty() { "the top level".to_owned() } else { format!("the folder {dir:?}") },
                old.path()
            )));
        }
        let name = existing.as_ref().filter(|old| old.kind == kind).map_or(name, |old| old.name.clone());
        let mockup = Mockup { name, dir, kind, bytes: source.len() as u64 };
        self.replace_file(&self.file(&mockup), source.as_bytes())?;
        if let Some(old) = &existing
            && old.kind != kind
        {
            let file = self.file(old);
            if let Err(error) = std::fs::remove_file(&file) {
                eprintln!("mockups: failed to remove {}, the mockup's old kind: {error}", self.shown(&file));
            }
        }
        Ok(Written { mockup, created: existing.is_none() })
    }

    /// Renames or moves a mockup; what is not given stays.
    pub fn rename(&self, reference: &str, name: Option<&str>, dir: Option<&str>) -> Result<Mockup, StoreError> {
        let old = self.find(reference)?;
        let name = name.map_or_else(|| Ok(old.name.clone()), |n| check_mockup_name(n, "the name"))?;
        let dir = dir.map_or_else(|| Ok(old.dir.clone()), check_dir)?;
        let moved = Mockup { name, dir, kind: old.kind, bytes: old.bytes };
        if moved == old {
            return Ok(old);
        }
        let same = moved.dir.to_lowercase() == old.dir.to_lowercase() && moved.name.to_lowercase() == old.name.to_lowercase();
        if !same && let Some(other) = self.named(&moved.dir, &moved.name)? {
            return Err(StoreError::Taken(format!("a mockup named {:?} is already there ({})", other.name, other.path())));
        }
        let (from, to) = (self.file(&old), self.file(&moved));
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| self.storage("create", parent, e))?;
        }
        std::fs::rename(&from, &to).map_err(|e| self.storage("move", &from, e))?;
        self.remove_empty_folders(&from);
        Ok(moved)
    }

    pub fn delete(&self, reference: &str) -> Result<Mockup, StoreError> {
        let mockup = self.find(reference)?;
        let file = self.file(&mockup);
        std::fs::remove_file(&file).map_err(|e| self.storage("delete", &file, e))?;
        self.remove_empty_folders(&file);
        Ok(mockup)
    }

    /// Removes the folders above `file` while they are empty, up to the mockups' folder (kept).
    fn remove_empty_folders(&self, file: &Path) {
        let top = self.folder();
        let mut dir = file.parent();
        while let Some(folder) = dir.filter(|folder| folder.starts_with(&top) && *folder != top) {
            if std::fs::remove_dir(folder).is_err() {
                break;
            }
            dir = folder.parent();
        }
    }
}

/// How many folders deep `dir` is: 0 for the top level.
fn depth(dir: &str) -> usize {
    if dir.is_empty() { 0 } else { dir.matches('/').count() + 1 }
}

/// What a new mockup of `kind` holds before anyone fills it: a small screen named `name`.
pub fn starter(kind: Kind, name: &str) -> String {
    match kind {
        Kind::Ui => {
            let tree = serde_json::json!({
                "width": 960,
                "root": { "tag": "ui-stack", "props": { "gap": 3, "pad": 4 }, "children": [
                    { "tag": "ui-heading", "props": { "level": 1 }, "children": [name] },
                    { "tag": "ui-text", "props": { "emphasis": "low" }, "children": ["What this screen is for, in a sentence."] },
                    { "tag": "ui-panel", "children": [
                        { "tag": "ui-stack", "props": { "gap": 2, "pad": 3 }, "children": [
                            { "tag": "ui-text-field", "props": { "label": "Name", "placeholder": "A name" } },
                            { "tag": "ui-checkbox", "props": { "label": "Keep it", "checked": true } },
                        ] },
                    ] },
                    { "tag": "ui-row", "props": { "gap": 2, "justify": "end" }, "children": [
                        { "tag": "ui-button", "children": ["Cancel"] },
                        { "tag": "ui-button", "props": { "tone": "primary" }, "children": ["Save"] },
                    ] },
                ] },
            });
            serde_json::to_string_pretty(&tree).unwrap_or_default() + "\n"
        }
        Kind::Wireframe => format!(
            "{{\n  {}\n  ==\n  Name     | \"              \"\n  Password | \"****          \"\n  Role     | ^Editor^\n  [X] Remember me\n  {{+ [Cancel] | [  Save  ] }}\n}}\n",
            name.replace(['{', '}', '|', '"', '[', ']', '^', '(', ')', '\''], " ").trim()
        ),
        Kind::Html => {
            let title = name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            format!(
                "<!doctype html>\n<meta name=\"mockup-size\" content=\"1024x640\">\n<style>\n  body {{ font-family: system-ui, sans-serif; margin: 0; padding: 32px; }}\n  .card {{ max-width: 420px; border: 1px solid #ccc; border-radius: 8px; padding: 24px; }}\n  .actions {{ display: flex; gap: 8px; justify-content: flex-end; margin-top: 16px; }}\n  button.primary {{ background: #3d32a8; color: white; border: 0; border-radius: 6px; padding: 6px 14px; }}\n</style>\n<div class=\"card\">\n  <h1>{title}</h1>\n  <p>What this screen is for, in a sentence.</p>\n  <label>Name <input placeholder=\"A name\"></label>\n  <div class=\"actions\"><button>Cancel</button><button class=\"primary\">Save</button></div>\n</div>\n"
            )
        }
    }
}
