//! OpenStreetMap's tiles, fetched by the backend (the views' images are `data:` only) and kept
//! in the plugin's cache folder, as the tile usage policy asks
//! (<https://operations.osmfoundation.org/policies/tiles/>): a tile younger than [`FRESH`] is
//! never fetched again, an older one is fetched again and still drawn when the network fails.
//! The fetch itself is given (`wasi:http` in the component, a fake in the tests).
//!
//! The cache holds at most [`CAP`] bytes of tiles: past it, the tiles used longest ago are
//! deleted first. A tile's last use is its file's access time, set on each use (its modification
//! time stays the fetch's, for [`FRESH`]), so the order outlives a restart; the sizes and uses
//! are read from the folder once, then kept in memory. The cap is applied when the folder is
//! read and after each tile written.

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Where the tiles come from; the manifest grants this origin's `network` item.
pub const ORIGIN: &str = "https://tile.openstreetmap.org";
/// How long a cached tile is used without asking the server again: a week, the policy's least.
pub const FRESH: Duration = Duration::from_secs(7 * 24 * 3600);
/// The most bytes of tiles the cache keeps: about 50 MB, some 2,000 to 5,000 tiles.
pub const CAP: u64 = 50 * 1000 * 1000;
/// The first bytes of a PNG: anything else (an error page) is neither drawn nor kept.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Fetches a URL's body: `Err` says why in words.
pub type Fetch = Box<dyn FnMut(&str) -> Result<Vec<u8>, String>>;

/// The address of tile `zoom/x/y`.
pub fn url(zoom: u8, x: u32, y: u32) -> String {
    format!("{ORIGIN}/{zoom}/{x}/{y}.png")
}

/// A cached tile's size and last use; `order` breaks ties between uses within the clock's step.
#[derive(Debug, Clone, Copy)]
struct Entry {
    size: u64,
    used: SystemTime,
    order: u64,
}

/// What the cache folder holds, read once.
#[derive(Default)]
struct Index {
    entries: HashMap<PathBuf, Entry>,
    total: u64,
    next: u64,
}

impl Index {
    fn put(&mut self, path: PathBuf, size: u64, used: SystemTime) {
        self.next += 1;
        let entry = Entry {
            size,
            used,
            order: self.next,
        };
        if let Some(old) = self.entries.insert(path, entry) {
            self.total -= old.size;
        }
        self.total += size;
    }

    fn touch(&mut self, path: &Path, used: SystemTime) {
        self.next += 1;
        if let Some(entry) = self.entries.get_mut(path) {
            entry.used = used;
            entry.order = self.next;
        }
    }

    /// Every tile, used longest ago first.
    fn oldest_first(&self) -> Vec<PathBuf> {
        let mut by_use: Vec<(&PathBuf, &Entry)> = self.entries.iter().collect();
        by_use.sort_by_key(|(_, e)| (e.used, e.order));
        by_use.into_iter().map(|(path, _)| path.clone()).collect()
    }

    fn forget(&mut self, path: &Path) {
        if let Some(old) = self.entries.remove(path) {
            self.total -= old.size;
        }
    }
}

/// The tiles, through the cache folder.
pub struct Tiles {
    cache: PathBuf,
    fetch: Fetch,
    cap: u64,
    /// Read from the folder at the first tile kept or used; `None` before.
    index: Option<Index>,
}

impl Tiles {
    pub fn new(cache: impl Into<PathBuf>, fetch: Fetch) -> Tiles {
        Tiles::with_cap(cache, fetch, CAP)
    }

    /// A cache of at most `cap` bytes of tiles.
    pub fn with_cap(cache: impl Into<PathBuf>, fetch: Fetch, cap: u64) -> Tiles {
        Tiles {
            cache: cache.into(),
            fetch,
            cap,
            index: None,
        }
    }

    /// The bytes of tiles the cache holds, as it counts them, once kept to its cap.
    pub fn cached_bytes(&mut self) -> u64 {
        self.trim();
        self.index().total
    }

    fn index(&mut self) -> &mut Index {
        let root = self.cache.join("tiles");
        self.index.get_or_insert_with(|| read_index(&root))
    }

    fn path(&self, zoom: u8, x: u32, y: u32) -> PathBuf {
        self.cache
            .join("tiles")
            .join(zoom.to_string())
            .join(x.to_string())
            .join(format!("{y}.png"))
    }

    /// Tile `zoom/x/y` as PNG bytes: from the cache when fresh, else from the server when
    /// `online` (kept in the cache), else a stale copy; `None` when there is none.
    pub fn get(&mut self, zoom: u8, x: u32, y: u32, online: bool) -> Option<Vec<u8>> {
        let path = self.path(zoom, x, y);
        let cached = fs::read(&path).ok().filter(|b| b.starts_with(PNG));
        if cached.is_some() && is_fresh(&path) {
            self.used(&path);
            return cached;
        }
        if online {
            match (self.fetch)(&url(zoom, x, y)) {
                Ok(bytes) if bytes.starts_with(PNG) => {
                    if keep(&path, &bytes) {
                        self.kept(path, bytes.len() as u64);
                    }
                    return Some(bytes);
                }
                Ok(_) => eprintln!("map: {} is not a PNG", url(zoom, x, y)),
                Err(why) => eprintln!("map: could not fetch {}: {why}", url(zoom, x, y)),
            }
        }
        if cached.is_some() {
            self.used(&path);
        }
        cached
    }

    /// A cached tile was drawn: it is now the last one used. The folder, when this use is the
    /// first to read it, may hold more than the cap (a version before the cap left it so, or the
    /// cap was lowered): it is kept to the cap then, this tile the last to go; its bytes are
    /// read already either way.
    fn used(&mut self, path: &Path) {
        let first = self.index.is_none();
        let now = SystemTime::now();
        mark_used(path, now);
        self.index().touch(path, now);
        if first {
            self.trim();
        }
    }

    /// A tile was written to the cache: counted, then the cache is kept to its cap.
    fn kept(&mut self, path: PathBuf, size: u64) {
        let now = SystemTime::now();
        mark_used(&path, now);
        self.index().put(path, size, now);
        self.trim();
    }

    /// Deletes the tiles used longest ago while the cache holds more than its cap. A tile that
    /// cannot be deleted stays counted, to be tried again the next time, and the next one goes
    /// in its place.
    fn trim(&mut self) {
        let cap = self.cap;
        let index = self.index();
        if index.total <= cap {
            return;
        }
        for old in index.oldest_first() {
            if index.total <= cap {
                break;
            }
            match fs::remove_file(&old) {
                Ok(()) => index.forget(&old),
                Err(e) if e.kind() == ErrorKind::NotFound => index.forget(&old),
                Err(e) => eprintln!("map: could not delete the tile {}: {e}", old.display()),
            }
        }
    }
}

/// Every `tiles/<zoom>/<x>/<y>.png` under `root`, with its size and last use (its access time,
/// else its modification time).
fn read_index(root: &Path) -> Index {
    let mut found = Vec::new();
    for zoom in folders(root) {
        for column in folders(&zoom) {
            let Ok(files) = fs::read_dir(&column) else {
                continue;
            };
            for file in files.flatten() {
                let path = file.path();
                let Ok(meta) = file.metadata() else { continue };
                if !meta.is_file() || path.extension().is_none_or(|e| e != "png") {
                    continue;
                }
                let used = meta
                    .accessed()
                    .or_else(|_| meta.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                found.push((path, meta.len(), used));
            }
        }
    }
    found.sort_by_key(|(_, _, used)| *used);
    let mut index = Index::default();
    for (path, size, used) in found {
        index.put(path, size, used);
    }
    index
}

fn folders(path: &Path) -> Vec<PathBuf> {
    fs::read_dir(path)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default()
}

/// Sets a tile's access time to `now`, its last use; its modification time stays its fetch's.
/// A file system that cannot only costs the order after a restart.
fn mark_used(path: &Path, now: SystemTime) {
    let set = fs::File::options()
        .write(true)
        .open(path)
        .and_then(|f| f.set_times(fs::FileTimes::new().set_accessed(now)));
    if let Err(e) = set {
        eprintln!("map: could not mark the tile {} used: {e}", path.display());
    }
}

fn is_fresh(path: &Path) -> bool {
    let modified = fs::metadata(path).and_then(|m| m.modified());
    match modified {
        Ok(at) => SystemTime::now()
            .duration_since(at)
            .is_ok_and(|age| age < FRESH),
        // A clock or a file system that cannot tell: use the copy rather than fetch again.
        Err(_) => true,
    }
}

/// Writes the tile beside its place, then renames it over: a failure only costs a fetch later.
/// Whether it was kept.
fn keep(path: &Path, bytes: &[u8]) -> bool {
    let written = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| {
            let temporary = path.with_extension("png.tmp");
            fs::write(&temporary, bytes)?;
            fs::rename(&temporary, path)
        });
    if let Err(e) = &written {
        eprintln!("map: could not keep the tile {}: {e}", path.display());
    }
    written.is_ok()
}

#[cfg(test)]
#[path = "tiles_tests.rs"]
mod tests;
