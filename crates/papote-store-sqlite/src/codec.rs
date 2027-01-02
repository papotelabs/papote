//! Reading and writing a row's JSON `body`, and the indexed text of a serde enum.

use super::backend;
use papote_core::store::StoreError;
use rusqlite::Connection;
use serde::Serialize;
use serde::de::DeserializeOwned;

/// The decoded `body` of every row `sql` returns. A row whose body no longer decodes (one
/// written before a type changed without a migration) is **skipped and reported** on the
/// server's error output, not failed: one bad row must not make a whole listing (a
/// workspace's conversations, a conversation's messages, the bell) unreadable. Nothing is
/// lost on disk. A read of one record by its key ([`SqliteStore::one`]) and the tables of
/// settings (levels, defaults, presets, key bindings) still fail on a bad row: there a
/// skipped row would silently stand for a different setting.
pub(crate) fn bodies<T: DeserializeOwned>(
    conn: &mut Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<T>, StoreError> {
    let mut stmt = conn.prepare_cached(sql).map_err(backend)?;
    let rows = stmt
        .query_map(params, |row| row.get::<_, String>(0))
        .map_err(backend)?;
    let mut out = Vec::new();
    for row in rows {
        match decode(&row.map_err(backend)?) {
            Ok(value) => out.push(value),
            Err(e) => skipped(&sql.split_whitespace().collect::<Vec<_>>().join(" "), &e),
        }
    }
    Ok(out)
}

/// Reports a row the listing `what` skipped because its body no longer decodes.
pub(crate) fn skipped(what: &str, error: &StoreError) {
    eprintln!("papote-store-sqlite: a row that no longer decodes was skipped ({what}): {error}");
}

pub(crate) fn decode<T: DeserializeOwned>(body: &str) -> Result<T, StoreError> {
    serde_json::from_str(body).map_err(|e| StoreError::Corrupt(e.to_string()))
}

pub(crate) fn encode(value: &impl Serialize) -> Result<String, StoreError> {
    serde_json::to_string(value).map_err(|e| StoreError::Corrupt(e.to_string()))
}

/// The text a serde enum serializes to (`running`), for indexed columns.
pub(crate) fn tag(value: &impl Serialize) -> Result<String, StoreError> {
    match serde_json::to_value(value).map_err(|e| StoreError::Corrupt(e.to_string()))? {
        serde_json::Value::String(s) => Ok(s),
        serde_json::Value::Null => Ok(String::new()),
        other => Ok(other.to_string()),
    }
}
