//! Atomic replacement of a published metadata file.
//!
//! The release server serves the `metadata/` folder while `papote-publish` rewrites it (every
//! change, and `refresh` from a timer). `tough` truncates and rewrites in place, so a client
//! could read half a file; here the new bytes go to a temporary file in the same folder (same
//! filesystem, so the rename is atomic) and replace the target only once complete and synced. A
//! reader sees the old file or the new one, never a mix.
//!
//! The temporary file has a name no one can guess (`.<name>.<random>.tmp`) and is created with
//! `create_new`, which refuses a name that exists, a link included: nothing planted beside the
//! target is ever opened or written through (the approach of the server's `atomic_file`).

use crate::Error;
use crate::staged::random_suffix;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A temporary file older than this was left by a crashed run, not a concurrent one.
const STALE_AFTER: Duration = Duration::from_secs(3600);

/// Writes `bytes` to `dir/name`, replacing any file there atomically. A leftover temporary file
/// of a crashed run is swept once stale; a fresh one may be a concurrent run's and is left.
///
/// On Unix the file is made `0664` explicitly: the folder is setgid and group-writable, so the
/// new file takes the folder's group, and the group must be able to replace it next time
/// whatever the umask of the process. `std::fs::rename` replaces an existing file on Windows too.
pub async fn write_atomic(dir: &Path, name: &str, bytes: Vec<u8>) -> Result<(), Error> {
    let dir = dir.to_owned();
    let name = name.to_owned();
    tokio::task::spawn_blocking(move || write_blocking(&dir, &name, &bytes))
        .await
        .map_err(|e| Error::Invalid(format!("The metadata write was interrupted: {e}")))?
}

fn write_blocking(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), Error> {
    fs::create_dir_all(dir).map_err(Error::io(dir))?;
    sweep_stale(dir, name);
    let tmp = dir.join(format!(".{name}.{}.tmp", random_suffix()?));
    let target = dir.join(name);
    let result = write_tmp(&tmp, bytes)
        .map_err(Error::io(&tmp))
        .and_then(|()| fs::rename(&tmp, &target).map_err(Error::io(&target)));
    if result.is_err() {
        // Best effort: the target was not touched, and the next run sweeps what stays.
        let _ = fs::remove_file(&tmp);
        return result;
    }
    sync_dir(dir);
    Ok(())
}

/// Creates `tmp`, which must not exist (not even as a link), and writes, flushes and syncs
/// `bytes` to it.
fn write_tmp(tmp: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(tmp)?;
    file.write_all(bytes)?;
    file.flush()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o664))?;
    }
    file.sync_all()
}

/// Removes stale `.{name}.*.tmp` files of crashed runs (and `.{name}.tmp-<pid>` ones of
/// earlier builds). Failures are ignored: a leftover is harmless, only untidy.
fn sweep_stale(dir: &Path, name: &str) {
    let prefix = format!(".{name}.");
    let ours = |file: &str| {
        file.strip_prefix(&prefix)
            .is_some_and(|rest| rest.ends_with(".tmp") || rest.starts_with("tmp-"))
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path: PathBuf = entry.path();
        let stale = ours(&entry.file_name().to_string_lossy())
            && entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| SystemTime::now().duration_since(t).ok())
                .is_some_and(|age| age > STALE_AFTER);
        if stale {
            let _ = fs::remove_file(path);
        }
    }
}

/// Syncs the folder so the rename survives a power cut (Unix only; best effort).
fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(handle) = fs::File::open(dir) {
        let _ = handle.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[tokio::test]
    async fn replaces_the_target_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("timestamp.json"), b"old").unwrap();
        write_atomic(dir.path(), "timestamp.json", b"new".to_vec())
            .await
            .unwrap();
        assert_eq!(fs::read(dir.path().join("timestamp.json")).unwrap(), b"new");
        assert_eq!(names(dir.path()), ["timestamp.json"]);
    }

    #[tokio::test]
    async fn creates_the_target_when_absent() {
        let dir = tempfile::tempdir().unwrap();
        write_atomic(dir.path(), "snapshot.json", b"x".to_vec())
            .await
            .unwrap();
        assert_eq!(names(dir.path()), ["snapshot.json"]);
    }

    #[tokio::test]
    async fn a_stale_leftover_is_swept_and_a_fresh_one_left_to_its_run() {
        let dir = tempfile::tempdir().unwrap();
        let stale = [
            ".timestamp.json.0123456789abcdef.tmp",
            ".timestamp.json.tmp-42",
        ];
        for name in stale {
            let file = fs::File::create(dir.path().join(name)).unwrap();
            let old = SystemTime::now() - STALE_AFTER - Duration::from_secs(60);
            file.set_modified(old).unwrap();
        }
        let fresh = ".timestamp.json.fedcba9876543210.tmp";
        fs::write(dir.path().join(fresh), b"a concurrent run's").unwrap();
        write_atomic(dir.path(), "timestamp.json", b"new".to_vec())
            .await
            .unwrap();
        assert_eq!(fs::read(dir.path().join("timestamp.json")).unwrap(), b"new");
        assert_eq!(names(dir.path()), [fresh, "timestamp.json"]);
    }

    #[tokio::test]
    async fn a_failed_replace_leaves_the_target_and_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        // A non-empty folder at the target path makes the rename fail after the temp file is
        // complete: the target must be untouched and the temp file removed.
        let target = dir.path().join("timestamp.json");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("keep"), b"k").unwrap();
        let err = write_atomic(dir.path(), "timestamp.json", b"new".to_vec()).await;
        assert!(err.is_err());
        assert_eq!(fs::read(target.join("keep")).unwrap(), b"k");
        assert_eq!(names(dir.path()), ["timestamp.json"]);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_file_is_group_writable_whatever_the_umask() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        write_atomic(dir.path(), "timestamp.json", b"x".to_vec())
            .await
            .unwrap();
        let mode = fs::metadata(dir.path().join("timestamp.json"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o664);
    }
}
