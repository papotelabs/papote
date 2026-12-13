//! Owner-only files on Unix. SQLite creates a database, and the output of `VACUUM INTO`, with
//! mode `0644` minus the umask (`SQLITE_DEFAULT_FILE_PERMISSIONS`), readable by every user of
//! the box; its `-wal` and `-shm` copy the database's mode. Papote's database holds the
//! person's conversations, so it and its snapshots are made `0600`, which the `-wal` and `-shm`
//! then inherit. On Windows the files inherit the ACL of the data folder (under the person's
//! profile), and nothing is changed.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

/// Creates `path`, which must not exist, readable and writable by its owner only (Unix).
pub(crate) fn create_new_private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// Makes the database `db` owner-only before SQLite opens it: created empty with mode `0600`
/// when missing (SQLite takes an empty file as a new database), its group and other bits
/// cleared when present, and those of its `-wal` and `-shm` too. Nothing on Windows.
pub(crate) fn make_private(db: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        match create_new_private(db) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        for suffix in ["", "-wal", "-shm"] {
            let mut name = db.as_os_str().to_owned();
            name.push(suffix);
            restrict(Path::new(&name))?;
        }
    }
    #[cfg(not(unix))]
    let _ = db;
    Ok(())
}

/// Clears the group and other bits of `path`, if it exists.
#[cfg(unix)]
fn restrict(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let metadata = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let mode = metadata.permissions().mode();
    if mode & 0o077 != 0 {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode & 0o700))?;
    }
    Ok(())
}

// Two attributes, not `cfg(all(test, unix))`: clippy's allow-unwrap-in-tests only knows a bare
// `#[cfg(test)]`.
#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn a_new_database_and_its_side_files_are_owner_only() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("papote.db");
        make_private(&db).unwrap();
        assert_eq!(mode(&db), 0o600);
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        conn.execute("CREATE TABLE t (a)", []).unwrap();
        for side in ["-wal", "-shm"] {
            assert_eq!(
                mode(&dir.path().join(format!("papote.db{side}"))),
                0o600,
                "{side}"
            );
        }
    }

    #[test]
    fn an_existing_readable_database_is_made_owner_only() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("papote.db");
        std::fs::write(&db, b"").unwrap();
        std::fs::set_permissions(&db, std::fs::Permissions::from_mode(0o644)).unwrap();
        make_private(&db).unwrap();
        assert_eq!(mode(&db), 0o600);
    }
}
