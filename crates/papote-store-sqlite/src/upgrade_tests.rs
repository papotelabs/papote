//! The snapshot before a data migration, the restore when a step fails, the refusal of a newer
//! database and the pruning of old snapshots, on files in a temporary folder.

use super::schema::{self, MIGRATIONS};
use super::snapshot;
use super::upgrade::{OpenError, open_file};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

/// 2026-11-22 10:15:00 UTC, the time in the snapshots' names.
pub(crate) fn noon() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_795_342_500).unwrap()
}

pub(crate) const STAMP: &str = "20261122T101500Z";

/// A database file at `version`, written in WAL mode as the store writes it, holding one
/// workspace. The last row is left in the `-wal` file (the connection is leaked, not closed,
/// so nothing checkpoints it) when `in_wal`.
pub(crate) fn database_at(db: &Path, version: usize, in_wal: bool) {
    let mut conn = Connection::open(db).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    conn.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
    schema::run_steps(&mut conn, &MIGRATIONS[..version], 0).unwrap();
    conn.execute(
        "INSERT INTO workspaces (slug, body) VALUES ('dev', '{\"slug\":\"dev\"}')",
        [],
    )
    .unwrap();
    if in_wal {
        assert!(Path::new(&format!("{}-wal", db.display())).exists());
        // Closing would checkpoint the row into the file; the test then holds what SQLite
        // holds after a crash.
        std::mem::forget(conn);
    }
}

/// The workspaces and version a database file holds, read on a connection of its own.
pub(crate) fn contents(db: &Path) -> (usize, Vec<String>) {
    let conn = Connection::open(db).unwrap();
    let version = schema::version(&conn).unwrap();
    let mut stmt = conn
        .prepare("SELECT slug FROM workspaces ORDER BY slug")
        .unwrap();
    let slugs = stmt
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    (version, slugs)
}

/// The snapshots in `dir`, by name.
pub(crate) fn snapshots(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.contains(".before-v"))
        .collect();
    names.sort();
    names
}

#[test]
fn a_migration_is_preceded_by_a_snapshot_of_the_old_data() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("papote.db");
    database_at(&db, 16, true);

    let conn = open_file(&db, MIGRATIONS, noon()).unwrap();
    assert_eq!(schema::version(&conn).unwrap(), MIGRATIONS.len());
    drop(conn);

    let name = format!("papote.db.before-v16.{STAMP}.sqlite");
    assert_eq!(snapshots(dir.path()), std::slice::from_ref(&name));
    // The row still in the `-wal` file is in the snapshot, at the old version.
    assert_eq!(contents(&dir.path().join(name)), (16, vec!["dev".into()]));
    assert_eq!(contents(&db), (MIGRATIONS.len(), vec!["dev".into()]));
}

#[test]
fn a_new_or_current_database_gets_no_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("papote.db");
    drop(open_file(&db, MIGRATIONS, noon()).unwrap());
    drop(open_file(&db, MIGRATIONS, noon()).unwrap());
    // An empty file, as a crash at creation leaves it.
    let empty = dir.path().join("empty.db");
    std::fs::write(&empty, b"").unwrap();
    drop(open_file(&empty, MIGRATIONS, noon()).unwrap());
    assert!(snapshots(dir.path()).is_empty());
}

#[test]
fn a_failed_step_puts_the_snapshot_back() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("papote.db");
    database_at(&db, 3, false);
    // A step that succeeds and is committed, then one that fails.
    let mut scripts = MIGRATIONS[..3].to_vec();
    scripts.push("CREATE TABLE added (a)");
    scripts.push("CREATE TABLE broken (a); THIS IS NOT SQL");

    let error = open_file(&db, &scripts, noon()).unwrap_err();
    let snapshot = dir
        .path()
        .join(format!("papote.db.before-v3.{STAMP}.sqlite"));
    let OpenError::MigrationFailed {
        from: 3,
        to: 5,
        snapshot: ref used,
        ref cause,
    } = error
    else {
        panic!("{error:?}");
    };
    assert_eq!(used, &snapshot);
    assert_eq!(cause, "step 5: near \"THIS\": syntax error");
    assert_eq!(
        error.to_string(),
        format!(
            "the data migration from version 3 to 5 failed, so the data was restored from {} \
             (cause: {cause}).",
            snapshot.display()
        )
    );
    assert!(error.for_the_person());

    // The file is the snapshot's bytes, with no `-wal` or `-shm` of the half-migrated one.
    assert_eq!(
        std::fs::read(&db).unwrap(),
        std::fs::read(&snapshot).unwrap()
    );
    for side in ["-wal", "-shm", ".restoring"] {
        assert!(
            !PathBuf::from(format!("{}{side}", db.display())).exists(),
            "{side}"
        );
    }
    assert_eq!(contents(&db), (3, vec!["dev".into()]));
    let conn = Connection::open(&db).unwrap();
    let added: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name = 'added'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(added, 0, "the committed step is undone too");
    drop(conn);

    // The real migrations then run on it as on any database at 3.
    drop(open_file(&db, MIGRATIONS, noon()).unwrap());
    assert_eq!(contents(&db), (MIGRATIONS.len(), vec!["dev".into()]));
}

#[test]
fn a_newer_database_is_refused_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("papote.db");
    database_at(&db, MIGRATIONS.len(), false);
    let conn = Connection::open(&db).unwrap();
    conn.pragma_update(None, "user_version", (MIGRATIONS.len() + 1) as i64)
        .unwrap();
    drop(conn);

    let error = open_file(&db, MIGRATIONS, noon()).unwrap_err();
    assert!(matches!(
        error,
        OpenError::NewerData { found, known } if found == MIGRATIONS.len() + 1 && known == MIGRATIONS.len()
    ));
    assert_eq!(
        error.to_string(),
        format!(
            "this data was written by a newer Papote (data version {}; this build knows up to \
             {}). Run a newer Papote, or restore a backup made by this version.",
            MIGRATIONS.len() + 1,
            MIGRATIONS.len()
        )
    );
    assert!(snapshots(dir.path()).is_empty());
    assert_eq!(contents(&db).0, MIGRATIONS.len() + 1);
    // The public entry point gives the same variant.
    assert!(matches!(
        crate::SqliteStore::open(&db),
        Err(OpenError::NewerData { .. })
    ));
}

#[test]
fn only_the_last_snapshots_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("papote.db");
    let old = [
        "papote.db.before-v9.20251101T000000Z.sqlite",
        "papote.db.before-v12.20260301T000000Z.sqlite",
        "papote.db.before-v14.20260601T000000Z.sqlite",
        "papote.db.before-v14.20260601T000000Z-2.sqlite",
    ];
    // Not snapshots of this database: never removed.
    let others = [
        "other.db.before-v1.20200101T000000Z.sqlite",
        "papote.db.before-v1.notes.txt",
    ];
    for name in old.iter().chain(&others) {
        std::fs::write(dir.path().join(name), b"").unwrap();
    }
    database_at(&db, 16, false);

    drop(open_file(&db, MIGRATIONS, noon()).unwrap());

    let mut kept = vec![
        "papote.db.before-v14.20260601T000000Z-2.sqlite".to_owned(),
        "papote.db.before-v14.20260601T000000Z.sqlite".to_owned(),
        format!("papote.db.before-v16.{STAMP}.sqlite"),
    ];
    kept.extend(others.iter().map(|s| s.to_string()));
    kept.sort();
    assert_eq!(snapshots(dir.path()), kept);
    assert_eq!(snapshot::KEEP, 3);
}

#[test]
fn a_snapshot_never_overwrites_one_of_the_same_second() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("papote.db");
    database_at(&db, 16, false);
    let taken = format!("papote.db.before-v16.{STAMP}.sqlite");
    std::fs::write(dir.path().join(&taken), b"keep me").unwrap();

    drop(open_file(&db, MIGRATIONS, noon()).unwrap());

    assert_eq!(std::fs::read(dir.path().join(&taken)).unwrap(), b"keep me");
    let second = dir
        .path()
        .join(format!("papote.db.before-v16.{STAMP}-2.sqlite"));
    assert_eq!(contents(&second), (16, vec!["dev".into()]));
}
