//! The backend's tests, natively, on temp folders: doc, store, search, lock,
//! tools, handlers, and the test on this repository's own wiki.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod compat_tests;
mod doc_tests;
mod fsio_tests;
mod hostile_store_tests;
mod hostile_tests;
mod integrity_tests;
mod layout_tests;
mod orphan_tests;
mod palette_tests;
mod protocol_tests;
mod rpc_tests;
mod search_tests;
mod store_tests;
mod tools_tests;
mod working_tests;
mod worktree_tests;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use crate::doc::{DocDetails, Limits};
use crate::layout::{DEFAULT_FOLDER, Layout};
use crate::lock::Clock;
use crate::store::{DocError, Orphan, Store, StoredDoc};

/// A new empty folder under the system's temp folder, removed when dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("papote-wiki-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A clock whose sleep advances it at once, counting the sleeps.
#[derive(Default)]
pub struct FakeClock {
    pub at: Duration,
    pub slept: u32,
}

impl Clock for FakeClock {
    fn now(&mut self) -> Duration {
        self.at
    }

    fn sleep(&mut self, duration: Duration) {
        self.at += duration;
        self.slept += 1;
    }
}

/// A store of the wiki in `folder` under `root`, with the default limits, a fake clock and real ids.
pub fn store_in(root: &Path, folder: &str) -> Store {
    Store {
        layout: Layout::new(root, folder).unwrap(),
        limits: Limits::default(),
        rewrite_links: true,
        clock: Box::new(FakeClock::default()),
        mint: Box::new(papote_plugin_sdk::ids::new_uuid),
    }
}

/// A workspace folder with `.papote/` (as the runner makes it) and its wiki at the default folder.
pub struct Fixture {
    pub store: Store,
    pub dir: TempDir,
}

impl Fixture {
    pub fn new() -> Self {
        Self::with_folder(DEFAULT_FOLDER)
    }

    pub fn with_folder(folder: &str) -> Self {
        let dir = TempDir::new();
        let store = store_in(dir.path(), folder);
        std::fs::create_dir_all(store.layout.state()).unwrap();
        Self { store, dir }
    }

    pub fn file(&self) -> PathBuf {
        self.store.layout.index_file()
    }

    pub fn page(&self, page: &str) -> PathBuf {
        self.store.layout.page_file(page)
    }

    pub fn index(&self) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(self.file()).expect("written")).expect("json")
    }

    pub fn read_page(&self, page: &str) -> String {
        std::fs::read_to_string(self.page(page)).expect("written")
    }

    /// Writes `text` as the page `page`, folders and all, as an agent would.
    pub fn write_page(&self, page: &str, text: &str) {
        let path = self.page(page);
        std::fs::create_dir_all(path.parent().expect("in a folder")).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

/// The parts of a store's [`Store::overview`] a test looks at alone.
pub trait Overviews {
    /// The docs and what is wrong with the entries skipped.
    fn list_checked(&mut self) -> Result<(Vec<StoredDoc>, Vec<String>), DocError>;
    /// The unlisted pages.
    fn orphans(&mut self) -> Result<Vec<Orphan>, DocError>;
}

impl Overviews for Store {
    fn list_checked(&mut self) -> Result<(Vec<StoredDoc>, Vec<String>), DocError> {
        self.overview().map(|overview| (overview.docs, overview.problems))
    }

    fn orphans(&mut self) -> Result<Vec<Orphan>, DocError> {
        self.overview().map(|overview| overview.orphans)
    }
}

pub fn details(name: &str, description: &str) -> DocDetails {
    DocDetails {
        name: name.to_owned(),
        description: description.to_owned(),
        dir: String::new(),
        sources: Vec::new(),
        documentation: String::new(),
    }
}
