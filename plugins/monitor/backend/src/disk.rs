//! Papote's storage by category, measured by walking the folders (wiki: Monitor plugin › The
//! data folder). The keys are `monitor.disk`'s:
//!
//! | key | what | where | `items` counts |
//! |---|---|---|---|
//! | `store` | `papote.db`, `-wal`, `-shm`, migration snapshots | `papote.db*` in the data folder | files |
//! | `plugin-data` | each plugin's `${data}` and `${cache}` | `plugin-data/`, `plugin-cache/` | workspaces |
//! | `plugins` | installed packages, compiled code | `plugins/`, `compiled/`, `plugin-dev/`, `plugin-incoming/` | plugins |
//! | `claude-tmp` | Claude Code's temporary files | `claude-code/tmp/` | conversations |
//! | `logs` | `papote.log`, `papote.old.log` | the app's log folder | files |
//! | `other` | anything else in the data folder | | entries |
//! | `worktrees` | conversations' worktrees, per workspace | `.papote/work/` | worktrees |
//! | `mockups` | the Mockups plugin's files, per workspace | `.papote/mockups/` | files |
//!
//! The last two are in the workspaces, not in the data folder, and not in its total. Mockups
//! are where the Mockups plugin keeps them (`plugins/mockups/backend/src/store.rs`), not the
//! wiki's `.papote/design/`. The log folder is outside the data folder on Windows and macOS;
//! its two files count in the data folder's total as Papote's own storage.

use crate::places::Source;
use crate::walk::{Node, Walked, walk};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

/// A workspace's mockups, below its folder (the Mockups plugin's `FOLDER`).
pub const MOCKUPS_FOLDER: &str = "mockups";
/// The app's log files, in its log folder (`crates/papote-app/src/log_file.rs`).
pub const LOG_FILES: [&str; 2] = ["papote.log", "papote.old.log"];
/// Levels below a category's root down to which items are kept for "largest": the data folder's
/// `plugin-cache/<workspace>/<plugin>`, a worktree's `.papote/work/<name>/target`.
pub const ITEM_LEVELS: usize = 3;
/// Smaller items are not kept: "largest" never lists them, and memory stays small.
pub const ITEM_FLOOR: u64 = 1024 * 1024;

/// A part of Papote's storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Store,
    PluginData,
    Plugins,
    ClaudeTmp,
    Logs,
    Other,
    Worktrees,
    Mockups,
}

impl Category {
    /// In the Disk page's order: the data folder's, then the workspaces'.
    pub const ALL: [Category; 8] = [
        Category::Store,
        Category::PluginData,
        Category::Plugins,
        Category::ClaudeTmp,
        Category::Logs,
        Category::Other,
        Category::Worktrees,
        Category::Mockups,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Category::Store => "store",
            Category::PluginData => "plugin-data",
            Category::Plugins => "plugins",
            Category::ClaudeTmp => "claude-tmp",
            Category::Logs => "logs",
            Category::Other => "other",
            Category::Worktrees => "worktrees",
            Category::Mockups => "mockups",
        }
    }

    pub fn parse(s: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|c| c.as_str() == s)
    }

    /// Whether it counts in the data folder's total (not `worktrees` and `mockups`).
    pub fn in_data_folder(self) -> bool {
        !matches!(self, Category::Worktrees | Category::Mockups)
    }

    /// The category of an entry directly in the data folder; `claude-code` is split below.
    fn of_entry(name: &str) -> Category {
        match name {
            "plugin-data" | "plugin-cache" => Category::PluginData,
            "plugins" | "compiled" | "plugin-dev" | "plugin-incoming" => Category::Plugins,
            n if n.starts_with("papote.db") => Category::Store,
            _ => Category::Other,
        }
    }
}

/// A category's size and how many of its units it holds (see the module's table).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Part {
    pub size: u64,
    pub items: u64,
}

/// What to measure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    pub data_folder: PathBuf,
    pub source: Source,
    pub log_folder: Option<PathBuf>,
    /// Workspace folders, each with its slug when known.
    pub workspaces: Vec<(PathBuf, Option<String>)>,
}

/// One workspace's share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    pub folder: PathBuf,
    pub slug: Option<String>,
    pub worktrees: Part,
    pub mockups: Part,
}

/// The volume holding the data folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub mount: String,
    pub total: u64,
    pub free: u64,
}

/// A large file or folder and its category.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub node: Node,
    pub category: Category,
}

/// One measurement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measurement {
    /// Seconds since the Unix epoch.
    pub at: u64,
    pub took_ms: u64,
    pub places: Places,
    /// Whether the data folder exists.
    pub found: bool,
    /// Every category, summed over the workspaces for the last two.
    pub parts: BTreeMap<Category, Part>,
    pub workspaces: Vec<Workspace>,
    pub volume: Option<Volume>,
    /// Files and folders of [`ITEM_FLOOR`] bytes or more, down to [`ITEM_LEVELS`].
    pub items: Vec<Item>,
    /// Entries that could not be read.
    pub unreadable: u64,
}

impl Measurement {
    /// The data folder's total: its categories' sizes.
    pub fn data_folder_size(&self) -> u64 {
        self.parts
            .iter()
            .filter(|(c, _)| c.in_data_folder())
            .map(|(_, p)| p.size)
            .sum()
    }

    /// The workspaces' total.
    pub fn workspaces_size(&self) -> u64 {
        self.workspaces
            .iter()
            .map(|w| w.worktrees.size + w.mockups.size)
            .sum()
    }
}

/// Collects one measurement.
#[derive(Default)]
struct Tally {
    parts: BTreeMap<Category, Part>,
    items: Vec<Item>,
    unreadable: u64,
}

impl Tally {
    /// Adds a walk to `category`; its nodes become items.
    fn add(&mut self, category: Category, walked: Walked, items: u64) {
        let part = self.parts.entry(category).or_default();
        part.size += walked.size;
        part.items += items;
        self.unreadable += walked.unreadable;
        self.items
            .extend(walked.nodes.into_iter().map(|node| Item { node, category }));
    }
}

/// Measures `places` now (`at`, seconds since the epoch). Never fails: what cannot be read is
/// counted in `unreadable`; a missing folder is 0. The volume is the caller's to fill.
pub fn measure(places: &Places, at: u64) -> Measurement {
    let started = std::time::Instant::now();
    let mut tally = Tally::default();
    for c in Category::ALL {
        tally.parts.insert(c, Part::default());
    }
    let found = places.data_folder.is_dir();
    if found {
        measure_data_folder(&places.data_folder, &mut tally);
    }
    if let Some(logs) = &places.log_folder {
        for name in LOG_FILES {
            if let Some(w) = walk(&logs.join(name), 0, ITEM_FLOOR) {
                tally.add(Category::Logs, w, 1);
            }
        }
    }
    let workspaces = places
        .workspaces
        .iter()
        .map(|(folder, slug)| measure_workspace(folder, slug.clone(), &mut tally))
        .collect();
    Measurement {
        at,
        took_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        places: places.clone(),
        found,
        parts: tally.parts,
        workspaces,
        volume: None,
        items: tally.items,
        unreadable: tally.unreadable,
    }
}

fn measure_data_folder(data: &Path, tally: &mut Tally) {
    let Ok(entries) = fs::read_dir(data) else {
        tally.unreadable += 1;
        return;
    };
    // Plugin data is per workspace, plugins by id: count the distinct names.
    let mut workspaces = BTreeSet::new();
    let mut plugins = BTreeSet::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if name == "claude-code" {
            measure_claude_code(&path, tally);
            continue;
        }
        let category = Category::of_entry(&name);
        let Some(walked) = walk(&path, ITEM_LEVELS - 1, ITEM_FLOOR) else {
            tally.unreadable += 1;
            continue;
        };
        let items = match category {
            Category::PluginData => {
                workspaces.extend(child_names(&path));
                0
            }
            Category::Plugins => {
                plugins.extend(child_names(&path));
                0
            }
            Category::Store => walked.files,
            _ => 1,
        };
        tally.add(category, walked, items);
    }
    add_items(tally, Category::PluginData, workspaces.len());
    add_items(tally, Category::Plugins, plugins.len());
}

/// `claude-code/tmp/` is `claude-tmp`, one item per conversation; the rest of `claude-code/`
/// is `other`. The folder itself is kept as an item too.
fn measure_claude_code(path: &Path, tally: &mut Tally) {
    let mut size = 0;
    for entry in fs::read_dir(path).into_iter().flatten().flatten() {
        let child = entry.path();
        let Some(walked) = walk(&child, ITEM_LEVELS - 2, ITEM_FLOOR) else {
            tally.unreadable += 1;
            continue;
        };
        size += walked.size;
        if entry.file_name() == OsStr::new("tmp") {
            let conversations = child_names(&child).len() as u64;
            tally.add(Category::ClaudeTmp, walked, conversations);
        } else {
            tally.add(Category::Other, walked, 1);
        }
    }
    if size >= ITEM_FLOOR {
        let node = Node {
            path: path.to_path_buf(),
            size,
            folder: true,
        };
        tally.items.push(Item {
            node,
            category: Category::Other,
        });
    }
}

fn measure_workspace(folder: &Path, slug: Option<String>, tally: &mut Tally) -> Workspace {
    let papote = folder.join(".papote");
    let mut one = |category, sub: &str| {
        let path = papote.join(sub);
        let Some(walked) = walk(&path, ITEM_LEVELS - 1, ITEM_FLOOR) else {
            return Part::default();
        };
        let items = match category {
            Category::Worktrees => child_names(&path).len() as u64,
            _ => walked.files,
        };
        let part = Part {
            size: walked.size,
            items,
        };
        tally.add(category, walked, items);
        part
    };
    let worktrees = one(Category::Worktrees, "work");
    let mockups = one(Category::Mockups, MOCKUPS_FOLDER);
    Workspace {
        folder: folder.to_path_buf(),
        slug,
        worktrees,
        mockups,
    }
}

fn add_items(tally: &mut Tally, category: Category, n: usize) {
    tally.parts.entry(category).or_default().items += n as u64;
}

/// The names of a folder's entries, links included (a listing, nothing followed).
fn child_names(path: &Path) -> Vec<String> {
    fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
#[path = "disk_tests.rs"]
pub(crate) mod tests;
