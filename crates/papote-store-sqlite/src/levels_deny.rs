//! The Always deny list's rows (`template_always_deny`, `workspace_always_deny`): one item's
//! text per row, in order. A child of [`super`].
//!
//! An item that no longer parses (the item grammar changed since it was saved) must never stop
//! denying what the person denied, so it is never skipped:
//!
//! - when its kind still reads and takes a glob, it is enforced as `<kind>:*` ([`stand_in`]):
//!   everything of that kind is refused until the person edits the list;
//! - when even its kind does not read, the list fails to read ([`StoreError::Corrupt`]) and
//!   the engine fails closed (*Ask every*, with no Always deny list to answer from).
//!
//! Either way its text is kept: a save of the list writes it back in the place of its
//! `<kind>:*`, so another change (a **Never**, an edit of another item) never drops it, and the
//! person removing that `<kind>:*` removes it. One with no kind that reads is always kept.

use papote_core::permission_items::{Item, Kind};
use papote_core::store::StoreError;
use rusqlite::{Connection, params};

/// The Always deny list of `ws` (the template for `None`), in order, as it is enforced: each
/// item, or its [`stand_in`] when it no longer parses. [`StoreError::Corrupt`] when one has no
/// stand-in.
pub(super) fn denied_in(conn: &Connection, ws: Option<&str>) -> Result<Vec<Item>, StoreError> {
    denied_texts(conn, ws)?
        .iter()
        .map(|text| read_denied(text))
        .collect()
}

/// The texts of the rows of `ws` (the template for `None`), in order.
pub(super) fn denied_texts(conn: &Connection, ws: Option<&str>) -> Result<Vec<String>, StoreError> {
    let mut stmt = match ws {
        None => conn.prepare("SELECT item FROM template_always_deny ORDER BY position"),
        Some(_) => conn.prepare(
            "SELECT item FROM workspace_always_deny WHERE workspace = ?1 ORDER BY position",
        ),
    }
    .map_err(crate::backend)?;
    let text = |row: &rusqlite::Row<'_>| row.get::<_, String>(0);
    let found = match ws {
        None => stmt.query_map([], text),
        Some(ws) => stmt.query_map([ws], text),
    }
    .map_err(crate::backend)?;
    found.collect::<Result<_, _>>().map_err(crate::backend)
}

/// The item the row `text` is enforced as: itself, else its [`stand_in`], else corrupt.
fn read_denied(text: &str) -> Result<Item, StoreError> {
    Item::parse(text).or_else(|e| match stand_in(text) {
        Some(any) => {
            eprintln!(
                "papote-store: the Always deny item {text:?} no longer reads ({e}): every {} \
                 is denied in its place until the list is edited",
                any.kind()
            );
            Ok(any)
        }
        None => Err(StoreError::Corrupt(format!("Always deny item {text}: {e}"))),
    })
}

/// `<kind>:*` for the text of an item that does not parse, when its kind reads and takes a
/// glob; `None` otherwise.
fn stand_in(text: &str) -> Option<Item> {
    let (name, _) = text.split_once(':')?;
    let kind = Kind::from_name(name).filter(|k| k.takes_glob())?;
    Item::parse(&format!("{kind}:*")).ok()
}

/// Writes `items` as the Always deny list of `ws` (the template for `None`), whole. A row that
/// does not parse is written back in the place of the first of `items` that is its stand-in
/// (none: the person removed it, and it goes); one with no stand-in is always kept, last.
pub(super) fn write_denied(
    conn: &Connection,
    ws: Option<&str>,
    items: &[Item],
) -> Result<(), StoreError> {
    let mut kept: Vec<(Option<Item>, String)> = denied_texts(conn, ws)?
        .into_iter()
        .filter(|text| Item::parse(text).is_err())
        .map(|text| (stand_in(&text), text))
        .collect();
    let mut texts = Vec::with_capacity(items.len() + kept.len());
    for item in items {
        let (mine, rest): (Vec<_>, Vec<_>) = kept
            .into_iter()
            .partition(|(any, _)| any.as_ref() == Some(item));
        kept = rest;
        if mine.is_empty() {
            texts.push(item.to_string());
        } else {
            texts.extend(mine.into_iter().map(|(_, text)| text));
        }
    }
    texts.extend(
        kept.into_iter()
            .filter(|(any, _)| any.is_none())
            .map(|(_, text)| text),
    );
    write_texts(conn, ws, &texts)
}

/// Replaces the rows of `ws` (the template for `None`) by `texts`, in order, as they are.
pub(super) fn write_texts(
    conn: &Connection,
    ws: Option<&str>,
    texts: &[String],
) -> Result<(), StoreError> {
    match ws {
        None => conn.execute("DELETE FROM template_always_deny", []),
        Some(ws) => conn.execute(
            "DELETE FROM workspace_always_deny WHERE workspace = ?1",
            [ws],
        ),
    }
    .map_err(crate::backend)?;
    for (position, text) in texts.iter().enumerate() {
        let at = position as i64;
        match ws {
            None => conn.execute(
                "INSERT INTO template_always_deny (position, item) VALUES (?1, ?2)",
                params![at, text],
            ),
            Some(ws) => conn.execute(
                "INSERT INTO workspace_always_deny (workspace, position, item) \
                 VALUES (?1, ?2, ?3)",
                params![ws, at, text],
            ),
        }
        .map_err(crate::backend)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "levels_deny_tests.rs"]
mod tests;
