//! OpenStreetMap's tiles, fetched by the backend (the views' images are `data:` only) and kept
//! in the plugin's cache folder, as the tile usage policy asks
//! (<https://operations.osmfoundation.org/policies/tiles/>): a tile younger than [`FRESH`] is
//! never fetched again, an older one is fetched again and still drawn when the network fails.
//! The fetch itself is given (`wasi:http` in the component, a fake in the tests).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Where the tiles come from; the manifest grants this origin's `network` item.
pub const ORIGIN: &str = "https://tile.openstreetmap.org";
/// How long a cached tile is used without asking the server again: a week, the policy's least.
pub const FRESH: Duration = Duration::from_secs(7 * 24 * 3600);
/// The first bytes of a PNG: anything else (an error page) is neither drawn nor kept.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Fetches a URL's body: `Err` says why in words.
pub type Fetch = Box<dyn FnMut(&str) -> Result<Vec<u8>, String>>;

/// The address of tile `zoom/x/y`.
pub fn url(zoom: u8, x: u32, y: u32) -> String {
    format!("{ORIGIN}/{zoom}/{x}/{y}.png")
}

/// The tiles, through the cache folder.
pub struct Tiles {
    cache: PathBuf,
    fetch: Fetch,
}

impl Tiles {
    pub fn new(cache: impl Into<PathBuf>, fetch: Fetch) -> Tiles {
        Tiles {
            cache: cache.into(),
            fetch,
        }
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
            return cached;
        }
        if online {
            match (self.fetch)(&url(zoom, x, y)) {
                Ok(bytes) if bytes.starts_with(PNG) => {
                    keep(&path, &bytes);
                    return Some(bytes);
                }
                Ok(_) => eprintln!("map: {} is not a PNG", url(zoom, x, y)),
                Err(why) => eprintln!("map: could not fetch {}: {why}", url(zoom, x, y)),
            }
        }
        cached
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
fn keep(path: &Path, bytes: &[u8]) {
    let written = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| {
            let temporary = path.with_extension("png.tmp");
            fs::write(&temporary, bytes)?;
            fs::rename(&temporary, path)
        });
    if let Err(e) = written {
        eprintln!("map: could not keep the tile {}: {e}", path.display());
    }
}

#[cfg(test)]
#[path = "tiles_tests.rs"]
mod tests;
