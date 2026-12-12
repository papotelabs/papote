//! The tab's layout, kept in the plugin's data folder (wiki: Terminal plugin, What happens to a
//! session; Decision 7): the open tabs in their order, each with its session, profile, name and
//! folder. The order is the strip's: a new session's tab goes at the end, and the view sends the
//! order after a drag, a move or a Duplicate (handler `order`). **Never any output.** Sessions
//! die with a server restart; the layout outlives it, so the tab shows them as ended: `restart`
//! starts a new session from a tab and puts it in the tab's place, `forget` drops tabs.
//!
//! The file is `layout.json` in the data folder (`/data` inside the component), written through
//! a temporary file and a rename. A file that cannot be read or parsed counts as no layout, and an
//! entry of the wrong shape is skipped: the folder is the plugin's, but a broken file must not stop
//! the tab.

use crate::versioned;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The file's name in the data folder.
pub const FILE: &str = "layout.json";
/// The version of the file's shape.
const VERSION: u64 = 1;
/// The most tabs kept: the core's largest `maxSessions`.
pub const MAX_TABS: usize = 64;
/// The longest name kept, in characters, as the core cuts a session's name.
const MAX_NAME: usize = 60;
/// The longest session id, profile id or folder kept, in bytes; longer entries are skipped.
const MAX_FIELD: usize = 4096;
/// A larger file is not read.
const MAX_FILE: u64 = 1024 * 1024;

/// One tab: what a Restart needs, and nothing the program printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    /// The core's session id (`t_7`).
    pub session: String,
    /// The profile id it was started with.
    pub profile: String,
    /// The session's own name; `None` for the automatic one.
    pub name: Option<String>,
    /// The folder it started in, as the core answered it.
    pub cwd: String,
    /// An agent's session the person moved (decision 23): the id of its conversation, so the tab
    /// keeps its mark after a restart. `None` for the person's.
    pub conversation: Option<String>,
}

impl Tab {
    /// The tab of a session as the core describes it (`terminal.create`'s answer, a
    /// `terminal.list_sessions` row, whose `owner` names an agent's conversation) or as the file
    /// keeps it (`conversation`): `None` when a field is missing or too long.
    pub fn from_core(value: &Value) -> Option<Tab> {
        let text = |v: &Value| v.as_str().filter(|s| !s.is_empty() && s.len() <= MAX_FIELD).map(str::to_owned);
        let field = |key: &str| text(&value[key]);
        let name = value["name"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(|s| s.chars().take(MAX_NAME).collect());
        let owner = &value["owner"];
        let conversation = field("conversation").or_else(|| if owner["kind"] == "agent" { text(&owner["conversation"]) } else { None });
        Some(Tab { session: field("session")?, profile: field("profile")?, name, cwd: field("cwd")?, conversation })
    }

    fn to_json(&self) -> Value {
        let mut tab = json!({ "session": self.session, "profile": self.profile, "name": self.name, "cwd": self.cwd });
        if let Some(conversation) = &self.conversation {
            tab["conversation"] = json!(conversation);
        }
        tab
    }
}

/// The layout and where it is kept.
#[derive(Debug)]
pub struct Layout {
    folder: PathBuf,
    tabs: Vec<Tab>,
    /// The sessions the core listed last ([`Layout::sync`]) and those added since: a tab of one
    /// of them is never dropped to make room.
    live: HashSet<String>,
}

impl Layout {
    /// The layout kept in `folder`, read now.
    pub fn open(folder: impl Into<PathBuf>) -> Layout {
        let folder = folder.into();
        let tabs = read(&folder);
        Layout { folder, tabs, live: HashSet::new() }
    }

    /// The tabs, in their order.
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    /// Whether a new tab must make room first.
    pub fn is_full(&self) -> bool {
        self.tabs.len() >= MAX_TABS
    }

    /// The layout as a view reads it: `{ tabs: [ { session, profile, name, cwd } ] }`.
    pub fn to_json(&self) -> Value {
        json!({ "tabs": self.tabs.iter().map(Tab::to_json).collect::<Vec<_>>() })
    }

    /// Adds a tab at the end, or updates the one of the same session in place. At [`MAX_TABS`]
    /// the oldest tab whose session is not running makes room; when every one runs, the new tab
    /// is not kept (answers `false`). Saved.
    pub fn add(&mut self, tab: Tab) -> bool {
        if let Some(known) = self.tabs.iter_mut().find(|t| t.session == tab.session) {
            *known = tab;
        } else {
            if !self.make_room() {
                eprintln!("terminal: {MAX_TABS} tabs of running sessions are kept; the tab of {} is not", tab.session);
                return false;
            }
            self.live.insert(tab.session.clone());
            self.tabs.push(tab);
        }
        self.save();
        true
    }

    /// Drops the oldest tab whose session is not running when the layout is full; `false` when
    /// none can go.
    fn make_room(&mut self) -> bool {
        if !self.is_full() {
            return true;
        }
        match self.tabs.iter().position(|t| !self.live.contains(&t.session)) {
            Some(at) => {
                self.tabs.remove(at);
                true
            }
            None => false,
        }
    }

    /// Forgets the tab of `session`, if any. Saved when it changed.
    pub fn remove(&mut self, session: &str) {
        let before = self.tabs.len();
        self.tabs.retain(|t| t.session != session);
        self.live.remove(session);
        if self.tabs.len() != before {
            self.save();
        }
    }

    /// The tab of `session`, if any.
    pub fn find(&self, session: &str) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.session == session)
    }

    /// Puts `tab` (a Restart's new session) in the place of the tab of `old`, which goes; at the
    /// end when `old` has no tab, room made as [`Layout::add`] does. Saved.
    pub fn replace(&mut self, old: &str, tab: Tab) {
        self.tabs.retain(|t| t.session != tab.session);
        match self.tabs.iter().position(|t| t.session == old) {
            Some(at) => {
                self.live.insert(tab.session.clone());
                self.tabs[at] = tab;
                self.save();
            }
            None => {
                self.add(tab);
            }
        }
    }

    /// Forgets the tabs of `sessions` (ended tabs closed by the person: no core session to close).
    /// Saved when it changed.
    pub fn forget(&mut self, sessions: &[&str]) {
        let before = self.tabs.len();
        self.tabs.retain(|t| !sessions.contains(&t.session.as_str()));
        if self.tabs.len() != before {
            self.save();
        }
    }

    /// The ids of `sessions` that have no tab (an agent's session the person just moved, one
    /// closed meanwhile).
    pub fn untabbed<'a>(&self, sessions: &[&'a str]) -> Vec<&'a str> {
        sessions.iter().copied().filter(|s| self.find(s).is_none()).collect()
    }

    /// Puts the tabs of `sessions` in that order (the strip's, after a drag, a move or a
    /// Duplicate). Only the places those tabs already hold are shuffled: a tab not named keeps
    /// its place, and an id without a tab (one closed meanwhile) is ignored: an agent's session
    /// the person moved is [`Layout::add`]ed first. Saved when it changed.
    pub fn reorder(&mut self, sessions: &[&str]) {
        let rank = |tab: &Tab| sessions.iter().position(|s| *s == tab.session);
        let mut named: Vec<Tab> = self.tabs.iter().filter(|t| rank(t).is_some()).cloned().collect();
        named.sort_by_key(rank);
        let mut named = named.into_iter();
        let next: Vec<Tab> = self.tabs.iter().map(|t| if rank(t).is_some() { named.next().unwrap_or_else(|| t.clone()) } else { t.clone() }).collect();
        if next != self.tabs {
            self.tabs = next;
            self.save();
        }
    }

    /// Takes the core's present view of the sessions (`terminal.list_sessions`'s rows): a tab
    /// whose session is listed gets its name, profile and folder. Tabs of sessions not listed are
    /// kept (they ended with a restart: the tab shows them as ended, with Restart), and sessions
    /// without a tab are not added (an agent's, until the person moves it: decision 23). The
    /// running ones are remembered, so that making room never drops their tabs. Saved when it changed.
    pub fn sync(&mut self, rows: &[Value]) {
        self.live = rows.iter().filter(|r| r["state"] != "ended").filter_map(|r| r["session"].as_str()).map(str::to_owned).collect();
        let mut changed = false;
        for row in rows.iter().filter_map(Tab::from_core) {
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.session == row.session)
                && *tab != row
            {
                *tab = row;
                changed = true;
            }
        }
        if changed {
            self.save();
        }
    }

    /// Writes the file; a failure is logged, and the layout in memory stays.
    fn save(&self) {
        let value = json!({ "version": VERSION, "tabs": self.tabs.iter().map(Tab::to_json).collect::<Vec<_>>() });
        let _ = versioned::write(&self.folder, FILE, &value, "the tab layout");
    }
}

/// The tabs in the file of `folder`; none when it is missing, too large or not a layout.
fn read(folder: &Path) -> Vec<Tab> {
    let Some(value) = versioned::read(folder, FILE, VERSION, MAX_FILE, "the tab layout") else { return Vec::new() };
    let mut tabs: Vec<Tab> = Vec::new();
    for tab in value["tabs"].as_array().into_iter().flatten().filter_map(Tab::from_core) {
        if !tabs.iter().any(|t| t.session == tab.session) {
            tabs.push(tab);
        }
    }
    let extra = tabs.len().saturating_sub(MAX_TABS);
    tabs.drain(..extra);
    tabs
}
