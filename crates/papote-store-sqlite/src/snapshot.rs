//! Snapshots of the database file taken before a data migration: written beside it, used to
//! restore it when a step fails, and the oldest pruned.
//!
//! A snapshot is `<db file name>.before-v<N>.<UTC time>.sqlite`, `N` the data version it holds
//! (`papote.db.before-v16.20261122T101500Z.sqlite`); a second one in the same second gets
//! `-2`, `-3` before `.sqlite`. It is written by `VACUUM INTO`, which reads through SQLite, so
//! what sits in the `-wal` file is in it too, and the result is a whole database of its own.

use crate::file_mode;
use rusqlite::Connection;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// How many snapshots of one database are kept: those of its last three migrations. The wiki
/// leaves retention open; three lets an operator step back over a few updates without the
/// copies growing without bound.
pub(crate) const KEEP: usize = 3;

/// The format of the time in a snapshot's name: UTC, fixed width, so names sort by time.
const STAMP: &str = "%Y%m%dT%H%M%SZ";

/// The part of every snapshot name of `db` before the version: `<file name>.before-v`.
fn prefix(db: &Path) -> Result<String, String> {
    let name = db
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("{} has no file name in UTF-8", db.display()))?;
    Ok(format!("{name}.before-v"))
}

/// The folder `db` is in (`.` for a bare file name).
fn folder(db: &Path) -> &Path {
    match db.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// `db`'s path with `suffix` appended to its file name (`-wal`, `-shm`).
fn beside(db: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(db.as_os_str());
    name.push(suffix);
    PathBuf::from(name)
}

/// The suffix of a snapshot being written: never a snapshot's name, so [`prune`] and
/// [`reusable`] never count one cut off half way.
const PARTIAL: &str = ".partial";

/// The suffix of the copy [`restore`] puts beside the database before renaming it over it.
const RESTORING: &str = ".restoring";

/// Writes a snapshot of the database open on `conn`, at data version `version`, beside `db`,
/// and returns its path. Never overwrites a file: a name taken gets the next number. The copy
/// is written under a `.partial` name, created new and owner-only ([`file_mode`]), and renamed
/// once whole, so a snapshot's name always holds a whole database. Partial copies left by an
/// earlier start cut off mid-copy are removed first (the data folder's lock is held: no other
/// Papote writes one).
pub(crate) fn take(
    conn: &Connection,
    db: &Path,
    version: usize,
    now: jiff::Timestamp,
) -> Result<PathBuf, String> {
    let prefix = prefix(db)?;
    remove_partials(db, &prefix);
    let base = format!("{prefix}{version}.{}", now.strftime(STAMP));
    let dir = folder(db);
    let mut n = 1u32;
    let path = loop {
        let name = match n {
            1 => format!("{base}.sqlite"),
            _ => format!("{base}-{n}.sqlite"),
        };
        let path = dir.join(name);
        if !path.exists() {
            break path;
        }
        n += 1;
    };
    let partial = beside(&path, PARTIAL);
    let shown = |e: std::io::Error, what: &Path| format!("{}: {e}", what.display());
    // `VACUUM INTO` writes into an existing file only when it is empty, as this one is.
    file_mode::create_new_private(&partial).map_err(|e| shown(e, &partial))?;
    let written = partial
        .to_str()
        .ok_or_else(|| format!("{} is not UTF-8", partial.display()))
        .and_then(|target| {
            conn.execute("VACUUM INTO ?1", [target])
                .map_err(|e| e.to_string())
        })
        .and_then(|_| std::fs::rename(&partial, &path).map_err(|e| shown(e, &path)));
    if let Err(e) = written {
        // Best effort: a partial copy left behind is removed at the next snapshot.
        let _ = std::fs::remove_file(&partial);
        return Err(e);
    }
    Ok(path)
}

/// Removes the `.partial` copies of `db`'s snapshots, and a restore's copy left by a start
/// cut off mid-restore. Best effort, as [`prune`].
fn remove_partials(db: &Path, prefix: &str) {
    let _ = std::fs::remove_file(beside(db, RESTORING));
    let Ok(entries) = std::fs::read_dir(folder(db)) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.starts_with(prefix) && name.ends_with(PARTIAL) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The newest snapshot of `db` at data version `version` that holds exactly what `db` holds:
/// the same bytes, and no pending `-wal`. That is the state a failed migration leaves (the
/// snapshot was copied over the file), so a start that fails the same way again reuses it
/// instead of copying the whole database once more. Read before anything writes `db`.
pub(crate) fn reusable(db: &Path, version: usize) -> Option<PathBuf> {
    let prefix = prefix(db).ok()?;
    let wal = std::fs::metadata(beside(db, "-wal")).map_or(0, |m| m.len());
    if wal > 0 {
        return None;
    }
    let newest = snapshots_of(db, &prefix)
        .into_iter()
        .filter(|(key, _)| key.version == version)
        .max_by(|a, b| a.0.cmp(&b.0))?
        .1;
    same_bytes(db, &newest).ok()?.then_some(newest)
}

/// Whether files `a` and `b` hold the same bytes, read in chunks.
fn same_bytes(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let (mut fa, mut fb) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    if fa.metadata()?.len() != fb.metadata()?.len() {
        return Ok(false);
    }
    let (mut ba, mut bb) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let n = fa.read(&mut ba)?;
        if n == 0 {
            return Ok(true);
        }
        fb.read_exact(&mut bb[..n])?;
        if ba[..n] != bb[..n] {
            return Ok(false);
        }
    }
}

/// Puts `snapshot` back as `db`. Every connection to `db` must be closed: its `-wal` and `-shm`
/// files belong to the half-migrated database and are removed. The snapshot is copied beside
/// `db` first and renamed over it, so `db` is never left half written, and the snapshot stays.
/// A restore that fails removes its copy (a disk filled part-way through it must not stay so).
pub(crate) fn restore(db: &Path, snapshot: &Path) -> Result<(), String> {
    let temporary = beside(db, RESTORING);
    let restored = put_back(db, snapshot, &temporary);
    if restored.is_err() {
        // Best effort: what is left is removed at the next snapshot.
        let _ = std::fs::remove_file(&temporary);
    }
    restored
}

/// [`restore`]'s steps, through `temporary`.
fn put_back(db: &Path, snapshot: &Path, temporary: &Path) -> Result<(), String> {
    let shown = |e: std::io::Error, what: &Path| format!("{}: {e}", what.display());
    std::fs::copy(snapshot, temporary).map_err(|e| shown(e, temporary))?;
    for suffix in ["-wal", "-shm"] {
        let side = beside(db, suffix);
        match std::fs::remove_file(&side) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(shown(e, &side)),
        }
    }
    std::fs::rename(temporary, db).map_err(|e| shown(e, db))
}

/// Removes the snapshots of `db` beyond the newest `keep`, by the time in their names. Best
/// effort: a snapshot that cannot be listed or removed stays, which costs only its space.
pub(crate) fn prune(db: &Path, keep: usize) {
    let Ok(prefix) = prefix(db) else { return };
    let mut found = snapshots_of(db, &prefix);
    found.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in found.into_iter().skip(keep) {
        // Best effort, as said above.
        let _ = std::fs::remove_file(path);
    }
}

/// The snapshots of `db` in its folder, with their keys; none when it cannot be listed.
fn snapshots_of(db: &Path, prefix: &str) -> Vec<(Key, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(folder(db)) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let key = parse(name.strip_prefix(prefix)?)?;
            Some((key, entry.path()))
        })
        .collect()
}

/// What a snapshot's name says, ordered by time, then number in that second.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    stamp: String,
    n: u32,
    version: usize,
}

/// The key of a snapshot by what follows its prefix, `<N>.<stamp>[-n].sqlite`. `None`: not a
/// snapshot's name.
fn parse(rest: &str) -> Option<Key> {
    let (version, rest) = rest.split_once('.')?;
    let version = version.parse::<usize>().ok()?;
    let rest = rest.strip_suffix(".sqlite")?;
    let (stamp, n) = match rest.split_once('-') {
        Some((stamp, n)) => (stamp, n.parse().ok()?),
        None => (rest, 1),
    };
    jiff::fmt::strtime::parse(STAMP, stamp).ok()?;
    Some(Key {
        stamp: stamp.to_owned(),
        n,
        version,
    })
}

#[cfg(test)]
mod tests {
    // Test setup panics on a broken fixture: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::{Key, RESTORING, beside, parse, restore, take};
    use rusqlite::Connection;

    #[test]
    fn a_failed_restore_leaves_no_copy_behind_and_a_snapshot_clears_an_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let (db, snapshot) = (dir.path().join("papote.db"), dir.path().join("snap.sqlite"));
        std::fs::write(&db, b"half migrated").unwrap();
        std::fs::write(&snapshot, b"before").unwrap();
        // A `-wal` that cannot be removed fails the restore after its copy was made.
        let wal = beside(&db, "-wal");
        std::fs::create_dir(&wal).unwrap();
        std::fs::write(wal.join("x"), b"x").unwrap();
        assert!(restore(&db, &snapshot).is_err());
        assert!(!beside(&db, RESTORING).exists(), "the copy is removed");
        assert_eq!(std::fs::read(&db).unwrap(), b"half migrated");

        // One left by a start cut off mid-restore goes at the next snapshot.
        let fresh = dir.path().join("fresh.db");
        let conn = Connection::open(&fresh).unwrap();
        std::fs::write(beside(&fresh, RESTORING), b"left").unwrap();
        take(&conn, &fresh, 1, jiff::Timestamp::UNIX_EPOCH).unwrap();
        assert!(!beside(&fresh, RESTORING).exists());
    }

    fn order(rest: &str) -> Option<(String, u32)> {
        parse(rest).map(|Key { stamp, n, .. }| (stamp, n))
    }

    #[test]
    fn only_snapshot_names_have_an_order() {
        assert_eq!(
            order("16.20261122T101500Z.sqlite"),
            Some(("20261122T101500Z".into(), 1))
        );
        assert_eq!(
            order("9.20261122T101500Z-3.sqlite"),
            Some(("20261122T101500Z".into(), 3))
        );
        assert_eq!(
            parse("9.20261122T101500Z-3.sqlite").map(|k| k.version),
            Some(9)
        );
        for not in [
            "16.20261122T101500Z.sqlite-wal",
            "16.20261122T101500Z.sqlite.partial",
            "x.20261122T101500Z.sqlite",
            "16.yesterday.sqlite",
            "16.20261122T101500Z-x.sqlite",
        ] {
            assert_eq!(order(not), None, "{not}");
        }
    }
}
