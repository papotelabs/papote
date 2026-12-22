//! Files the server writes whole and reads back: `general.json`, `experimental.json`, a
//! workspace's lessons and agent overrides. One way to write them and one to read them, so the
//! three never drift apart.
//!
//! **Writing.** The text goes to a file beside the target under a name no one can guess
//! (`.<name>.<ULID>.tmp`), created with `create_new`: `O_CREAT | O_EXCL` on Unix and `CREATE_NEW`
//! on Windows both refuse a name that exists, a symbolic link, a dangling one or a hard link
//! included, so nothing planted beside the target is ever opened, let alone written through.
//! The file is then renamed over the target, which a reader therefore never sees half written.
//! Whether the folder itself may be trusted is the caller's question (`agent_files` refuses a
//! linked `.papote`).

use std::io::Write;
use std::path::{Path, PathBuf};

/// Writes `bytes` as the whole of `path`: written beside it under a fresh name, then renamed
/// over it. The folder must exist. On failure the file beside is removed and `path` is as it
/// was.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = beside(path)?;
    let written = write_new(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// A fresh name in `path`'s folder, hidden (a leading dot) and ending `.tmp`, so no reader of
/// the folder takes it for one of its files.
fn beside(path: &Path) -> std::io::Result<PathBuf> {
    let invalid = || std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a file path");
    let name = path.file_name().ok_or_else(invalid)?.to_string_lossy();
    let dir = path.parent().ok_or_else(invalid)?;
    Ok(dir.join(format!(".{name}.{}.tmp", ulid::Ulid::new())))
}

/// Creates `tmp`, which must not exist (not even as a link), and writes `bytes` to disk.
fn write_new(tmp: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(tmp)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// The value saved in `path`, read with `parse`: the default when the file is missing. A file
/// that cannot be parsed is moved aside (`<name>.bad-<timestamp>`) so the defaults written next
/// do not overwrite it: the default then comes with the warning to log. A file that cannot be
/// read at all (any error but "not found"), or moved aside, is an `Err`: the caller must not
/// write defaults over it. Blocking.
pub(crate) fn read_or_default<T: Default>(
    path: &Path,
    parse: impl FnOnce(&str) -> Result<T, String>,
) -> Result<(T, Option<String>), String> {
    match std::fs::read_to_string(path) {
        Ok(text) => match parse(&text) {
            Ok(value) => Ok((value, None)),
            Err(why) => {
                let aside = move_aside(path)
                    .map_err(|e| format!("{} could not be moved aside: {e}", path.display()))?;
                let name = aside.file_name().unwrap_or_default().to_string_lossy();
                Ok((T::default(), Some(format!("{why} (kept as {name})"))))
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((T::default(), None)),
        Err(e) => Err(format!("{} could not be read: {e}", path.display())),
    }
}

/// Renames `path` to `<name>.bad-<seconds since the epoch>` (a counter after it when that name
/// exists) and returns the new path.
fn move_aside(path: &Path) -> std::io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a file path"))?
        .to_string_lossy();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut target = path.with_file_name(format!("{name}.bad-{stamp}"));
    let mut n = 1;
    while target.exists() {
        target = path.with_file_name(format!("{name}.bad-{stamp}-{n}"));
        n += 1;
    }
    std::fs::rename(path, &target)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    // Test helpers panic on a broken setup: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_write_replaces_the_file_whole_and_leaves_nothing_beside() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.json");
        write(&file, b"one").unwrap();
        write(&file, b"two").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "two");
        let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().collect();
        assert_eq!(names.len(), 1, "no temporary file is left");
        // A missing folder is not made: the target is as it was, nothing beside.
        assert!(write(&dir.path().join("missing").join("a"), b"x").is_err());
    }

    #[test]
    fn a_name_planted_beside_is_never_opened() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside.txt");
        std::fs::write(&outside, "keep").unwrap();
        // A hard link needs no privilege on any system: `create_new` refuses it as it refuses
        // a symbolic link.
        let planted = dir.path().join("planted.tmp");
        std::fs::hard_link(&outside, &planted).unwrap();
        assert!(write_new(&planted, b"lesson").is_err());
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "keep");
    }

    #[test]
    fn a_missing_or_damaged_file_reads_as_the_default_and_the_damaged_one_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("n.json");
        let parse = |t: &str| t.trim().parse::<u32>().map_err(|e| e.to_string());
        assert_eq!(read_or_default(&file, parse), Ok((0, None)));
        std::fs::write(&file, "7").unwrap();
        assert_eq!(read_or_default(&file, parse), Ok((7, None)));
        std::fs::write(&file, "x").unwrap();
        let (value, warning) = read_or_default(&file, parse).unwrap();
        assert_eq!(value, 0);
        assert!(warning.unwrap().contains("n.json.bad-"));
        assert!(!file.exists(), "the damaged file was moved aside");
        let kept: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("n.json.bad-"))
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read_to_string(kept[0].path()).unwrap(), "x");
        // A second damaged file the same second does not replace the first.
        std::fs::write(&file, "y").unwrap();
        assert!(read_or_default(&file, parse).unwrap().1.is_some());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_an_error_not_the_default() {
        let dir = tempfile::tempdir().unwrap();
        // A folder where the file should be: reading it fails with something but "not found".
        let err = read_or_default(dir.path(), |_| Ok(1u32)).unwrap_err();
        assert!(err.contains("could not be read"));
        assert!(dir.path().exists());
    }
}
