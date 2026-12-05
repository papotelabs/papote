//! Opening the database file: refusing data newer than this build, and snapshotting it before
//! a data migration so that a failed step is undone whole ([`crate::snapshot`]).

use crate::file_mode;
use crate::schema;
use crate::snapshot;
use papote_core::store::StoreError;
use rusqlite::Connection;
use std::path::{Path, PathBuf};

/// Why [`crate::SqliteStore::open`] failed. Every variant but [`OpenError::Store`] is written
/// for the person or the operator: the server shows its text as is, after "Papote couldn't
/// start:", and the desktop app shows it from there.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    /// The data was written by a newer Papote: misreading it could lose it, so it is left
    /// untouched and this build does not start.
    #[error(
        "this data was written by a newer Papote (data version {found}; this build knows up to \
         {known}). Run a newer Papote, or restore a backup made by this version."
    )]
    NewerData {
        /// The data version of the database.
        found: usize,
        /// The newest data version this build knows.
        known: usize,
    },
    /// The snapshot before a migration could not be written (a full disk, a read-only folder),
    /// so nothing was migrated: the data is as it was.
    #[error(
        "the data could not be saved before its migration from version {from} ({cause}), so it \
         was left as it was."
    )]
    SnapshotFailed {
        /// The data version of the database, unchanged.
        from: usize,
        /// Why, from SQLite.
        cause: String,
    },
    /// A migration step failed and the database was put back from its snapshot: it is at
    /// `from` again, as before the start.
    #[error(
        "the data migration from version {from} to {to} failed, so the data was restored from \
         {} (cause: {cause}).",
        snapshot.display()
    )]
    MigrationFailed {
        /// The data version before, and again now.
        from: usize,
        /// The version the migration was to reach.
        to: usize,
        /// The snapshot the data was restored from; it is kept.
        snapshot: PathBuf,
        /// Which step failed and why, in SQLite's words (`step 17: table x already exists`).
        cause: String,
    },
    /// A migration step could not run because another program held the database (an
    /// `sqlite3` shell, a backup tool) past SQLite's wait. Nothing was restored: the steps
    /// before it are committed, the data is consistent at `at`, and the next start goes on.
    #[error(
        "the data migration from version {from} to {to} stopped at version {at}: another \
         program is using the database ({cause}). Nothing was lost; close that program and \
         start Papote again."
    )]
    MigrationBusy {
        /// The data version before the start.
        from: usize,
        /// The data version reached, every step up to it committed.
        at: usize,
        /// The version the migration was to reach.
        to: usize,
        /// Which step was refused and SQLite's words.
        cause: String,
    },
    /// A migration step failed and putting the snapshot back failed too: the database may be
    /// half migrated, and the snapshot is the copy to put back by hand.
    #[error(
        "the data migration from version {from} to {to} failed ({cause}), and restoring the \
         data failed too ({restore}). With Papote stopped, copy {} by hand over the database \
         file in the same folder (its name up to .before-v).",
        snapshot.display()
    )]
    RestoreFailed {
        /// The data version before the migration.
        from: usize,
        /// The version the migration was to reach.
        to: usize,
        /// The snapshot holding the data at `from`.
        snapshot: PathBuf,
        /// Which step failed and why, in SQLite's words.
        cause: String,
        /// Why the restore failed.
        restore: String,
    },
    /// Anything else: the file cannot be opened or read as a database.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl OpenError {
    /// Whether the text says what happened and what to do, for the person: every variant but
    /// [`OpenError::Store`], whose text is SQLite's.
    pub fn for_the_person(&self) -> bool {
        !matches!(self, OpenError::Store(_))
    }
}

fn backend(e: rusqlite::Error) -> OpenError {
    OpenError::Store(StoreError::Backend(e.to_string()))
}

/// Opens (or creates) the database at `db` in WAL mode and brings it to `scripts.len()`, the
/// steps being `scripts` ([`schema::MIGRATIONS`] but in tests). A database with data, below
/// that version, is first snapshotted beside the file (named with `now`), or the snapshot a
/// failed start left is reused when the file still holds exactly it ([`snapshot::reusable`]).
/// A failed step puts the snapshot back; one that failed only because another program held
/// the database ([`busy`]) does not, as the file is still in use. Snapshots past
/// [`snapshot::KEEP`] are pruned only once the migration succeeded, so a start that fails over
/// and over never removes the older ones. A new or empty database is not snapshotted, and one
/// already up to date is not touched. The file is made owner-only first ([`file_mode`]).
///
/// The caller holds the data folder's lock (`papote-server`'s `papote.lock`): restoring
/// replaces the file and its `-wal`, which would lose what another process writes to it.
pub(crate) fn open_file(
    db: &Path,
    scripts: &[&str],
    now: jiff::Timestamp,
) -> Result<Connection, OpenError> {
    file_mode::make_private(db)
        .map_err(|e| OpenError::Store(StoreError::Backend(format!("{}: {e}", db.display()))))?;
    let mut conn = Connection::open(db).map_err(backend)?;
    // Read before anything writes: a newer database is left untouched, and a failed start's
    // snapshot is compared with the file as it was restored.
    let from = schema::version(&conn).map_err(backend)?;
    let to = scripts.len();
    if from > to {
        return Err(OpenError::NewerData {
            found: from,
            known: to,
        });
    }
    let reused = (from < to && from > 0)
        .then(|| snapshot::reusable(db, from))
        .flatten();
    conn.pragma_update(None, "journal_mode", "WAL")
        .map_err(backend)?;
    conn.pragma_update(None, "synchronous", "NORMAL")
        .map_err(backend)?;
    if from == to {
        return Ok(conn);
    }
    if from == 0 && is_empty(&conn).map_err(backend)? {
        schema::run_steps(&mut conn, scripts, 0).map_err(backend)?;
        return Ok(conn);
    }
    let snapshot = match reused {
        Some(path) => path,
        None => snapshot::take(&conn, db, from, now)
            .map_err(|cause| OpenError::SnapshotFailed { from, cause })?,
    };
    let Err(e) = schema::run_steps(&mut conn, scripts, from) else {
        snapshot::prune(db, snapshot::KEEP);
        return Ok(conn);
    };
    // The step that failed is the one after the last committed.
    let done = schema::version(&conn).ok();
    let cause = match done {
        Some(done) => format!("step {}: {}", done + 1, sqlite_words(&e)),
        None => sqlite_words(&e),
    };
    if busy(&e) {
        // The failed step was rolled back whole and the steps before it are committed: the
        // data is consistent at `done`, and the next start goes on from there.
        return Err(OpenError::MigrationBusy {
            from,
            at: done.unwrap_or(from),
            to,
            cause,
        });
    }
    // Closed first: the restore replaces the file and removes its `-wal` and `-shm`.
    drop(conn);
    Err(match snapshot::restore(db, &snapshot) {
        Ok(()) => OpenError::MigrationFailed {
            from,
            to,
            snapshot,
            cause,
        },
        Err(restore) => OpenError::RestoreFailed {
            from,
            to,
            snapshot,
            cause,
            restore,
        },
    })
}

/// Whether `e` says another connection held the database (`SQLITE_BUSY`, `SQLITE_LOCKED`),
/// after the wait rusqlite gives every connection (5 s), rather than that a step is wrong.
fn busy(e: &rusqlite::Error) -> bool {
    matches!(
        e.sqlite_error_code(),
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
    )
}

/// SQLite's message for `e`, without the SQL it was running: a migration's script is long
/// and spans lines, and the message is shown on one.
fn sqlite_words(e: &rusqlite::Error) -> String {
    match e {
        rusqlite::Error::SqliteFailure(_, Some(message)) => message.clone(),
        rusqlite::Error::SqlInputError { msg, .. } => msg.clone(),
        other => other.to_string(),
    }
}

/// Whether the database holds nothing at all (a new file): nothing to snapshot.
fn is_empty(conn: &Connection) -> rusqlite::Result<bool> {
    let objects: i64 =
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))?;
    Ok(objects == 0)
}
