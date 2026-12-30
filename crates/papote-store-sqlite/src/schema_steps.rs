//! Running the schema's steps ([`super::MIGRATIONS`]): each script in its own transaction with
//! the version it brings the database to, and the code some steps run after their script.

use super::MIGRATIONS;
use papote_core::store::StoreError;
use rusqlite::Connection;

/// What a step does that its script cannot: run right after it, in its transaction.
type CodeStep = fn(&Connection) -> rusqlite::Result<()>;

/// The steps that run code after their script, by the version they bring the database to.
const CODE_STEPS: &[(usize, CodeStep)] = &[
    (30, crate::levels_migration::per_workspace),
    (34, crate::presets_migration::current_presets),
    (35, crate::presets_migration::current_presets),
    (40, crate::locked_rows_migration::locked_rows_of_their_own),
];

/// The data version this build writes: the number of [`MIGRATIONS`].
const LATEST: usize = MIGRATIONS.len();

/// The data version the database is at (SQLite's `user_version`; 0 for a new file).
pub(crate) fn version(conn: &Connection) -> rusqlite::Result<usize> {
    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    // A negative user_version is not one this build wrote; read it as newer than known.
    Ok(usize::try_from(version).unwrap_or(usize::MAX))
}

/// Brings the database to the latest version, one transaction per step. A database newer
/// than this build is refused rather than misread. The file store goes through
/// [`crate::upgrade`], which snapshots first; this is the in-memory path.
pub fn migrate(conn: &mut Connection) -> Result<(), StoreError> {
    let backend = |e: rusqlite::Error| StoreError::Backend(e.to_string());
    let current = version(conn).map_err(backend)?;
    if current > LATEST {
        return Err(StoreError::Backend(
            crate::OpenError::NewerData {
                found: current,
                known: LATEST,
            }
            .to_string(),
        ));
    }
    run_steps(conn, MIGRATIONS, current).map_err(backend)
}

/// Runs `scripts[from..]`, each in its own transaction with the version it brings the
/// database to, and the code of that version ([`CODE_STEPS`]) after its script, so a failed
/// step leaves the database at the last step that succeeded. `scripts` is [`MIGRATIONS`]
/// except in tests, which add a step that fails.
pub(crate) fn run_steps(
    conn: &mut Connection,
    scripts: &[&str],
    from: usize,
) -> rusqlite::Result<()> {
    for (i, script) in scripts.iter().enumerate().skip(from) {
        let tx = conn.transaction()?;
        tx.execute_batch(script)?;
        for (_, code) in CODE_STEPS.iter().filter(|(v, _)| *v == i + 1) {
            code(&tx)?;
        }
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}
