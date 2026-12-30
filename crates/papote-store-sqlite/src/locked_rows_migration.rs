//! The code of migration 40: a level with no Ask row asks again before a large permission for
//! a plugin, deleting a workspace and adding a large tool.
//!
//! Up to 0.1.17 the locked rows asked on every level; since then they apply only to a level
//! that has an Ask row ([`papote_core::permission_items::ApprovalLevel::never_asks`]), and steps
//! 34 and 35 kept every edited level as it was. A level edited in 0.1.17 to ask nothing (the
//! `network:*` row of *Never ask* set to Allow or Deny, or removed) or one of the person's own
//! with no Ask row would then ask nothing at all, Papote's own cards included. Each stored
//! level, of every id, in the template and in every workspace, that has no Ask row and is not
//! today's *Never ask* word for word gets the locked rows first as rules of its own
//! ([`with_locked_rows`], whose documentation says why a level made on a beta to ask nothing
//! gets them too). Such a level then also asks before a large tool only Everything else
//! allows, as every level that asks has done since 0.2.0 (0.1.17 did not); an Allow row on the
//! tool stops that.
//!
//! Every other level is not written: its stored text stays byte for byte. A level given the
//! rows asks, so running the step again changes nothing. A body that is no level is left to
//! its reader, which fails on it as it did before: the step does not stop the start for it.
//! The rows may take a level past the 200 rules a save allows (`MAX_RULES`); a read does not
//! check that number, and the person's next save of it asks them to remove rows.

use crate::presets_migration::{failed, rewrite_levels};
use papote_core::permission_items::ApprovalLevel;
use papote_core::permission_items::former::with_locked_rows;
use rusqlite::Connection;

/// The step: see the module's documentation.
pub(crate) fn locked_rows_of_their_own(conn: &Connection) -> rusqlite::Result<()> {
    rewrite_levels(conn, "", given_rows)
}

/// The new body of a level that gets the locked rows; `None` to keep `body` as it is.
fn given_rows(body: &str) -> rusqlite::Result<Option<String>> {
    let Ok(level) = serde_json::from_str::<ApprovalLevel>(body) else {
        return Ok(None);
    };
    with_locked_rows(&level)
        .map(|asking| serde_json::to_string(&asking).map_err(failed))
        .transpose()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
#[path = "locked_rows_migration_tests.rs"]
mod tests;
