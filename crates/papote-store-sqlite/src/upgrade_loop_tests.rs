//! Starts that fail over and over (a crash loop on a broken migration), snapshots cut off
//! mid-copy, and a database another program holds while the migration runs.

use super::schema::MIGRATIONS;
use super::upgrade::{OpenError, open_file};
use super::upgrade_tests::{STAMP, contents, database_at, noon, snapshots};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

/// The real steps up to 3, then a step that succeeds and one that always fails.
fn broken() -> Vec<&'static str> {
    let mut scripts = MIGRATIONS[..3].to_vec();
    scripts.push("CREATE TABLE added (a)");
    scripts.push("CREATE TABLE broken (a); THIS IS NOT SQL");
    scripts
}

/// The snapshot a failed migration reports, or a panic.
fn restored_from(error: OpenError) -> PathBuf {
    match error {
        OpenError::MigrationFailed { snapshot, .. } => snapshot,
        other => panic!("{other:?}"),
    }
}

fn an_hour_later() -> jiff::Timestamp {
    noon() + jiff::SignedDuration::from_hours(1)
}

#[test]
fn a_start_that_fails_again_reuses_the_snapshot_it_restored() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("papote.db");
    database_at(&db, 3, false);

    let first = restored_from(open_file(&db, &broken(), noon()).unwrap_err());
    let second = restored_from(open_file(&db, &broken(), an_hour_later()).unwrap_err());
    let third = restored_from(open_file(&db, &broken(), an_hour_later()).unwrap_err());

    assert_eq!(
        first,
        dir.path()
            .join(format!("papote.db.before-v3.{STAMP}.sqlite"))
    );
    assert_eq!((&second, &third), (&first, &first), "no new copy per start");
    assert_eq!(snapshots(dir.path()).len(), 1);
    assert_eq!(contents(&db), (3, vec!["dev".into()]));
}

#[test]
fn a_database_changed_since_the_failed_start_gets_a_new_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("papote.db");
    database_at(&db, 3, false);
    let first = restored_from(open_file(&db, &broken(), noon()).unwrap_err());

    // The older build runs again in between and writes.
    let conn = Connection::open(&db).unwrap();
    conn.execute(
        "INSERT INTO workspaces (slug, body) VALUES ('later', '{\"slug\":\"later\"}')",
        [],
    )
    .unwrap();
    drop(conn);

    let second = restored_from(open_file(&db, &broken(), an_hour_later()).unwrap_err());
    assert_ne!(second, first, "the old snapshot lacks the new row");
    assert_eq!(contents(&second), (3, vec!["dev".into(), "later".into()]));
    assert_eq!(contents(&db), (3, vec!["dev".into(), "later".into()]));
}

#[test]
fn a_failed_migration_prunes_no_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("papote.db");
    let old = [
        "papote.db.before-v1.20251101T000000Z.sqlite",
        "papote.db.before-v2.20260301T000000Z.sqlite",
        "papote.db.before-v2.20260601T000000Z.sqlite",
    ];
    for name in old {
        std::fs::write(dir.path().join(name), b"").unwrap();
    }
    database_at(&db, 3, false);

    open_file(&db, &broken(), noon()).unwrap_err();

    let mut kept: Vec<String> = old.iter().map(|s| s.to_string()).collect();
    kept.push(format!("papote.db.before-v3.{STAMP}.sqlite"));
    kept.sort();
    assert_eq!(snapshots(dir.path()), kept);

    // Once a migration succeeds, the oldest go.
    drop(open_file(&db, MIGRATIONS, an_hour_later()).unwrap());
    assert_eq!(snapshots(dir.path()).len(), 3);
}

#[test]
fn a_copy_cut_off_mid_way_is_never_a_snapshot_and_is_cleared() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("papote.db");
    database_at(&db, 3, false);
    // What a start killed during `VACUUM INTO` leaves.
    let cut = dir
        .path()
        .join("papote.db.before-v3.20260101T000000Z.sqlite.partial");
    std::fs::write(&cut, b"half a database").unwrap();

    drop(open_file(&db, MIGRATIONS, noon()).unwrap());

    assert!(!cut.exists(), "the partial copy is removed");
    let names = snapshots(dir.path());
    assert_eq!(names, [format!("papote.db.before-v3.{STAMP}.sqlite")]);
    assert!(names.iter().all(|n| !n.ends_with(".partial")));
    assert_eq!(
        contents(&dir.path().join(&names[0])),
        (3, vec!["dev".into()])
    );
}

#[test]
fn a_database_held_by_another_program_is_not_restored_over_it() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("papote.db");
    database_at(&db, 3, false);
    let mut scripts = MIGRATIONS[..3].to_vec();
    scripts.push("CREATE TABLE added (a)");
    let other = Connection::open(&db).unwrap();
    other.pragma_update(None, "journal_mode", "WAL").unwrap();
    // Another program writing, and holding the write lock past SQLite's wait.
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    other
        .execute(
            "INSERT INTO workspaces (slug, body) VALUES ('theirs', '{\"slug\":\"theirs\"}')",
            [],
        )
        .unwrap();

    let error = open_file(&db, &scripts, noon()).unwrap_err();
    let OpenError::MigrationBusy {
        from: 3,
        at: 3,
        to: 4,
        ref cause,
    } = error
    else {
        panic!("{error:?}");
    };
    assert!(cause.starts_with("step 4: "), "{cause}");
    assert!(error.for_the_person());
    assert!(error.to_string().contains("Nothing was lost"), "{error}");

    // Their write lands: the file and its `-wal` were left in place.
    other.execute_batch("COMMIT").unwrap();
    drop(other);
    assert!(wal_or_file_holds(&db, "theirs"));
}

fn wal_or_file_holds(db: &Path, slug: &str) -> bool {
    contents(db).1.iter().any(|s| s == slug)
}
