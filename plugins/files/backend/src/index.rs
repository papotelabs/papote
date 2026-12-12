//! A file's version and line index, kept between calls (wiki: Files plugin › files.read,
//! "Files keeps the hash with the file's size and modification time and recomputes it only when
//! either changes"; Find in one file, "the index of line offsets").
//!
//! The version is still decision 16's: SHA-256 of the whole content. Hashing it costs a read of
//! the whole file, so the editor's `read` and `find` on a large file would read it all at each
//! call. Instead the first full scan keeps, per path, the version, the line count and the byte
//! offset of every [`STEP`]th line, under the file's size and modification time; a later call
//! whose `stat` gives the same two uses them, and seeks to the part it needs.
//!
//! A change that keeps both the size and the modification time would go unseen. Two guards, as
//! Git's "racily clean" rule: a scan is kept only when the file's modification time is more
//! than [`SETTLED`] in the past (so a write in the same clock tick as the scan, on a file system
//! with coarse times, is never trusted), and a caller re-checks the `stat` after reading.
//! Files' own writes (edit, write, save) do not use the cache: they hash what they read.

use crate::workspace::{Hasher, read_line};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime};

/// Lines between two offsets kept.
pub const STEP: usize = 1024;

/// How old a modification must be before a scan of it is kept.
pub const SETTLED: Duration = Duration::from_secs(2);

/// Files kept at most; the oldest kept is dropped first.
const KEPT: usize = 16;

/// What `stat` says of a file: a kept scan holds while it is the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    pub modified: Option<SystemTime>,
}

impl Stamp {
    pub fn of(path: &Path) -> std::io::Result<Stamp> {
        let meta = std::fs::metadata(path)?;
        Ok(Stamp {
            size: meta.len(),
            modified: meta.modified().ok(),
        })
    }

    /// Whether a scan made now may be kept: the modification is known and settled.
    fn settled(&self) -> bool {
        let now = SystemTime::now();
        self.modified.is_some_and(|m| now.duration_since(m).is_ok_and(|age| age > SETTLED))
    }
}

/// A file's version and where its lines start.
#[derive(Debug)]
pub struct Index {
    pub stamp: Stamp,
    pub version: String,
    /// Lines read (a final line without a line break counted, the empty one after a final
    /// break not).
    pub raw_lines: usize,
    /// Whether the last line read ends with `\n` (true for an empty file).
    pub ended: bool,
    /// `offsets[k]`: where line `k * STEP + 1` starts.
    pub offsets: Vec<u64>,
}

impl Index {
    /// Lines as the editor counts them: an empty file, or one ending with a line break, has one
    /// more (empty) line.
    pub fn lines(&self) -> usize {
        if self.ended { self.raw_lines + 1 } else { self.raw_lines }
    }

    /// The nearest line at or before `line` (1-based) whose offset is kept, and that offset.
    pub fn seek_point(&self, line: usize) -> (usize, u64) {
        let k = ((line.max(1) - 1) / STEP).min(self.offsets.len().saturating_sub(1));
        (k * STEP + 1, self.offsets.get(k).copied().unwrap_or(0))
    }
}

/// The kept scans by path, each with the tick it was kept at; and the clock of those ticks.
#[derive(Default)]
struct Kept {
    clock: u64,
    scans: HashMap<PathBuf, (u64, Rc<Index>)>,
}

thread_local! {
    static KEPT_SCANS: RefCell<Kept> = RefCell::new(Kept::default());
}

/// Reads the whole file line by line, hashing it and noting where lines start: `each` gets the
/// line number and the raw line (with its ending), as [`crate::workspace::scan`]'s does, and
/// answers whether it still wants lines. `each` gets at most `cap` bytes of a line: the editor,
/// which holds a file under `maxOpenMB` whole, asks all of it; any other reader
/// [`crate::workspace::LINE_MAX`]. The index is kept when the file is settled.
pub fn scan(path: &Path, cap: usize, mut each: impl FnMut(usize, &[u8]) -> bool) -> std::io::Result<Rc<Index>> {
    let stamp = Stamp::of(path)?;
    let mut reader = BufReader::with_capacity(64 * 1024, File::open(path)?);
    let mut hasher = Hasher::default();
    let mut buf = Vec::new();
    let (mut n, mut at, mut ended, mut wanted) = (0usize, 0u64, true, true);
    let mut offsets = vec![0];
    loop {
        let mut last = 0u8;
        let seen = |b: &[u8]| {
            hasher.update(b);
            last = b.last().copied().unwrap_or(last);
        };
        let (read, _) = read_line(&mut reader, &mut buf, if wanted { cap } else { 0 }, seen)?;
        if read == 0 {
            break;
        }
        n += 1;
        if n > 1 && (n - 1) % STEP == 0 {
            offsets.push(at);
        }
        at += read as u64;
        ended = last == b'\n';
        if wanted {
            wanted = each(n, &buf);
        }
    }
    let index = Rc::new(Index {
        stamp,
        version: hasher.finish(),
        raw_lines: n,
        ended,
        offsets,
    });
    // A file that changed while it was read: the hash may mix two contents, so keep nothing.
    if stamp.settled() && Stamp::of(path)? == stamp {
        keep(path, &index);
    }
    Ok(index)
}

fn keep(path: &Path, index: &Rc<Index>) {
    KEPT_SCANS.with_borrow_mut(|Kept { clock, scans: map }| {
        *clock += 1;
        if map.len() >= KEPT && !map.contains_key(path) {
            let oldest = map.iter().min_by_key(|(_, (t, _))| *t).map(|(p, _)| p.clone());
            if let Some(p) = oldest {
                map.remove(&p);
            }
        }
        map.insert(path.to_owned(), (*clock, Rc::clone(index)));
    });
}

/// The file's index: the kept one while its size and modification time are unchanged, else a
/// new scan.
pub fn index(path: &Path) -> std::io::Result<Rc<Index>> {
    let stamp = Stamp::of(path)?;
    let kept = KEPT_SCANS.with_borrow(|k| k.scans.get(path).map(|(_, i)| Rc::clone(i)));
    match kept {
        Some(i) if i.stamp == stamp && stamp.modified.is_some() => Ok(i),
        _ => scan(path, 0, |_, _| false),
    }
}

/// Drops what is kept of every file.
#[cfg(test)]
pub fn forget_all() {
    KEPT_SCANS.with_borrow_mut(|k| k.scans.clear());
}

/// A reader at the start of line `line` (1-based, at most the file's raw lines + 1): the line
/// number it is at and the reader.
pub fn reader_at(path: &Path, index: &Index, line: usize) -> std::io::Result<(usize, BufReader<File>)> {
    let (mut n, offset) = index.seek_point(line);
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut buf = Vec::new();
    while n < line {
        if read_line(&mut reader, &mut buf, 0, |_| {})?.0 == 0 {
            break;
        }
        n += 1;
    }
    Ok((n, reader))
}
