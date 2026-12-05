//! Where a wiki's files are, from the **Folder** setting `F` (wiki: Wiki plugin › Files): the
//! pages under `F/`, the index `F.json` and the lock `F.lock` beside it. A page's path as the index
//! names it (`page`) is relative to the folder that holds `F`, its first segment `F`'s own name, so
//! `wiki/x.md` for `.papote/wiki` and for any other folder named `wiki`. And how a page's file is
//! named from its doc's folder and name.

use std::path::{Path, PathBuf};

use crate::doc::{Doc, clean_segments};

/// The Folder setting's default (decided 1).
pub const DEFAULT_FOLDER: &str = ".papote/wiki";

/// Longest a page's file name, or a folder of it, is made from a doc's name or folder, in
/// characters: enough to tell docs apart, and well short of Windows' limit on a whole path.
pub const MAX_FILE_NAME_LENGTH: usize = 60;

/// A wiki's place in a workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// The workspace folder (or the working folder a tool call names), as this code reaches it:
    /// `/workspace` in the component.
    root: PathBuf,
    /// The segments of the folder that holds the pages' folder: `[".papote"]`.
    parent: Vec<String>,
    /// The pages' folder's own name: `wiki`.
    name: String,
}

impl Layout {
    /// The wiki whose pages are in `folder`, relative to `root`, `/`-separated. Refused when it is
    /// empty, absolute, or climbs: the setting's format already refuses those.
    pub fn new(root: impl Into<PathBuf>, folder: &str) -> Result<Self, String> {
        let slashed = folder.trim().replace('\\', "/");
        let refused = || format!("the wiki's folder {folder:?} is not a folder inside the workspace, like .papote/wiki");
        if slashed.starts_with('/') || slashed.chars().nth(1) == Some(':') {
            return Err(refused());
        }
        let mut segments: Vec<String> = clean_segments(slashed.split('/')).ok_or_else(refused)?.into_iter().map(str::to_owned).collect();
        let name = segments.pop().ok_or_else(refused)?;
        Ok(Self {
            root: root.into(),
            parent: segments,
            name,
        })
    }

    /// The folder that holds the index, the lock and the pages' folder.
    pub fn state(&self) -> PathBuf {
        self.parent.iter().fold(self.root.clone(), |path, segment| path.join(segment))
    }

    /// The pages' folder's own name, a page's first segment.
    pub fn pages_name(&self) -> &str {
        &self.name
    }

    pub fn index_file(&self) -> PathBuf {
        self.state().join(format!("{}.json", self.name))
    }

    pub fn lock_file(&self) -> PathBuf {
        self.state().join(format!("{}.lock", self.name))
    }

    /// The pages' folder.
    pub fn pages_dir(&self) -> PathBuf {
        self.state().join(&self.name)
    }

    /// Where `page`, `/`-separated and relative to [`Self::state`], is.
    pub fn page_file(&self, page: &str) -> PathBuf {
        page.split('/').fold(self.state(), |path, segment| path.join(segment))
    }

    /// `relative` (to [`Self::state`]) as a path relative to the workspace folder:
    /// `wiki/x.md` is `.papote/wiki/x.md`. What the tools and the tab show.
    pub fn in_workspace(&self, relative: &str) -> String {
        let mut path = self.parent.join("/");
        if !path.is_empty() {
            path.push('/');
        }
        path.push_str(relative);
        path
    }

    /// The index's path relative to the workspace folder: `.papote/wiki.json`.
    pub fn index_in_workspace(&self) -> String {
        self.in_workspace(&format!("{}.json", self.name))
    }

    /// The pages' folder relative to the workspace folder: `.papote/wiki`.
    pub fn folder_in_workspace(&self) -> String {
        self.in_workspace(&self.name)
    }

    /// `path`, a file under the root, shown relative to the workspace folder for a message.
    pub fn shown(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .map_or_else(|_| path.display().to_string(), |relative| relative.to_string_lossy().replace('\\', "/"))
    }

    /// Checks a page's path as the index gives it: relative to [`Self::state`], inside the pages'
    /// folder, a `.md` file. Backslashes are read as `/`, and `.` and empty segments dropped;
    /// anything else is refused rather than fixed, for the plugin writes and removes pages, and
    /// must not do so outside the folder that is its own.
    pub fn page_path(&self, raw: &str) -> Result<String, String> {
        let slashed = raw.trim().replace('\\', "/");
        let name = &self.name;
        if slashed.starts_with('/') || slashed.chars().nth(1) == Some(':') {
            return Err(format!("page {raw:?} is not relative to the folder that holds {name}/"));
        }
        let segments = clean_segments(slashed.split('/')).ok_or_else(|| format!("page {raw:?} climbs out of {name}/ with .."))?;
        if segments.len() < 2 || segments[0] != name.as_str() {
            return Err(format!("page {raw:?} is not in {name}/"));
        }
        if let Some(unsafe_segment) = segments.iter().find(|segment| is_unsafe_segment(segment)) {
            return Err(format!(
                "page {raw:?} names {unsafe_segment:?}, which a file system may read as a device or a stream, not a file"
            ));
        }
        let is_markdown = segments
            .last()
            .is_some_and(|file| file.len() > ".md".len() && file.to_lowercase().ends_with(".md"));
        if !is_markdown {
            return Err(format!("page {raw:?} is not a .md file"));
        }
        Ok(segments.join("/"))
    }

    /// A page for `doc` that is none of `taken`: `wiki/<folder>/<name>.md`, each part made a file
    /// name, with `-2`, `-3`... before `.md` while the first choice is taken.
    pub fn page_for(&self, doc: &Doc, taken: &[&str]) -> String {
        let mut base = self.name.clone();
        for segment in doc.dir().split('/').filter(|segment| !segment.is_empty()) {
            base.push('/');
            base.push_str(&file_name_for(segment));
        }
        let stem = file_name_for(doc.name());
        let mut page = format!("{base}/{stem}.md");
        let mut count = 1;
        while taken.iter().any(|other| same_page(other, &page)) {
            count += 1;
            page = format!("{base}/{stem}-{count}.md");
        }
        page
    }
}

/// Whether two pages are one file: Windows and macOS file systems ignore case.
pub fn same_page(left: &str, right: &str) -> bool {
    left.to_lowercase() == right.to_lowercase()
}

/// `text` as a file name that reads the same on every system: lowercase letters and digits, each
/// run of anything else one `-`. Never empty, and never a name Windows keeps for a device.
pub fn file_name_for(text: &str) -> String {
    let mut name = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            name.push(c);
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
    }
    let name: String = name.chars().take(MAX_FILE_NAME_LENGTH).collect();
    let name = name.trim_end_matches('-');
    match name {
        "" => "doc".to_owned(),
        name if is_device_name(name) => format!("{name}-doc"),
        name => name.to_owned(),
    }
}

/// Whether Windows keeps `stem` (lowercase) for a device, whatever extension follows: `con`, `prn`,
/// `aux`, `nul`, `com1`..`com9`, `lpt1`..`lpt9`, and the superscript digits `com¹`..`lpt³`.
fn is_device_name(stem: &str) -> bool {
    matches!(stem, "con" | "prn" | "aux" | "nul") || ["com", "lpt"].iter().any(|prefix| stem.strip_prefix(prefix).is_some_and(is_device_number))
}

/// A single digit `1`..`9` or `¹`, `²`, `³`.
fn is_device_number(rest: &str) -> bool {
    let mut chars = rest.chars();
    matches!((chars.next(), chars.next()), (Some('1'..='9' | '¹' | '²' | '³'), None))
}

/// A page's file or folder name that a file system would not read as a plain file: one with a `:`
/// (a drive, or an NTFS stream), a control character, or a device's name before its first `.`.
fn is_unsafe_segment(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or_default().trim_end().to_lowercase();
    segment.chars().any(|c| c == ':' || c.is_control()) || is_device_name(&stem)
}

/// What a page is called: its first `# ` heading, or else its file name without `.md`.
pub fn title_of(text: &str, page: &str) -> String {
    text.trim_start_matches('\u{feff}')
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .map(str::trim)
        .filter(|heading| !heading.is_empty())
        .map_or_else(
            || {
                let name = page.rsplit('/').next().unwrap_or(page);
                name[..name.len() - ".md".len()].to_owned()
            },
            str::to_owned,
        )
}
