//! Migration 30's code (spec: Approval levels per workspace › Migration): every workspace is
//! given its own levels and its Always deny list, so nothing the person set is lost.
//!
//! 1. **Levels**: the shared ones (Papote's four as stored where the person edited one, else
//!    Papote's rows; then the person's own, in their order), each with the workspace's override
//!    applied as it read before: the rows it added first, the inherited rows with the states it
//!    changed (found by item and size; a change naming a row the level no longer has does
//!    nothing), and its Everything else. An override of a level that no longer exists is
//!    dropped.
//! 2. **Always deny**: the workspace's core grant Blocked items, in order, each once.
//! 3. The core grant's Granted programs and hosts are **not** turned into rules: a grant never
//!    stopped a level from asking, so allow rows would loosen the person's levels.
//! 4. **Hosts ask**: a level that would let a host it does not name through gets `network:*` →
//!    Ask after its rules (unless it has a `network:*` row), so a host still raises a card as
//!    it did when the grant lacked it. The template's stored levels get it too. Papote's own
//!    *Never ask*, as this build ships it, never asks and is left as it is.
//!
//! The shared levels stay as the template, whose Always deny list starts empty; then
//! `level_overrides` is dropped. `core_grants` is read here and dropped by migration 31.

use papote_core::approval_levels::all;
use papote_core::permission_items::{
    ApprovalLevel, Item, Preset, Rule, Size, SizeCondition, State,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;

/// A workspace's change of one level as migrations 22 to 29 kept it (`level_overrides`), read
/// once to fold it into the workspace's own levels.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldOverride {
    #[serde(default)]
    added: Vec<Rule>,
    #[serde(default)]
    states: Vec<OldState>,
    #[serde(default)]
    everything_else: Option<State>,
}

/// One inherited row whose state an [`OldOverride`] changed.
#[derive(Debug, Deserialize)]
struct OldState {
    item: Item,
    #[serde(default)]
    size: SizeCondition,
    state: State,
}

/// `level` as `change` made it in its workspace.
fn with_override(level: &ApprovalLevel, change: &OldOverride) -> ApprovalLevel {
    let mut rules: Vec<Rule> = change.added.clone();
    rules.extend(level.rules.iter().map(|rule| {
        let mut rule = rule.clone();
        if let Some(over) = change
            .states
            .iter()
            .find(|o| o.item == rule.item && o.size == rule.size)
        {
            rule.state = over.state;
        }
        rule
    }));
    ApprovalLevel {
        rules,
        everything_else: change.everything_else.unwrap_or(level.everything_else),
        ..level.clone()
    }
}

/// `level` with `network:*` → Ask (any size) appended after its rules when it would let a host
/// it does not name through and has no `network:*` row yet. Before 30, a host of
/// `papote.run_trimmed` Papote's own grant did not hold raised a card whatever the level said;
/// the grant's hosts are not migrated, so this row keeps an unlisted host asking. "Unlisted"
/// is the glob itself: a rule answers it only when it covers every host, so the precise rows
/// above (an allow row for one host) are kept as they are and still win.
fn asking_for_hosts(mut level: ApprovalLevel) -> ApprovalLevel {
    // Papote's own *Never ask* never asks, by design: a host goes through it as everything does.
    if level == ApprovalLevel::preset(Preset::NeverAsk) {
        return level;
    }
    let Ok(any_host) = Item::parse("network:*") else {
        return level;
    };
    let named = level.rules.iter().any(|r| r.item == any_host);
    let lets_through = [Size::Small, Size::Medium, Size::Large]
        .into_iter()
        .any(|size| level.decide_item(&any_host, &[], size).state == State::Allow);
    if lets_through && !named {
        level.rules.push(Rule {
            item: any_host,
            size: SizeCondition::Any,
            state: State::Ask,
            once_a_turn: false,
        });
    }
    level
}

/// The template's stored levels (`approval_levels`), each given [`asking_for_hosts`]; a level
/// not stored is Papote's, whose rows already have it.
fn template_asking_for_hosts(conn: &Connection, stored: &[ApprovalLevel]) -> rusqlite::Result<()> {
    for level in stored {
        let asking = asking_for_hosts(level.clone());
        if asking != *level {
            let body = serde_json::to_string(&asking).map_err(failed)?;
            conn.execute(
                "UPDATE approval_levels SET body = ?1 WHERE id = ?2",
                params![body, asking.id],
            )?;
        }
    }
    Ok(())
}

/// A value this step cannot read or write, as SQLite's error: the step fails and the database
/// stays at 29.
fn failed(e: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(e.into())
}

/// The first column of every row `sql` returns for `param`.
fn column<P: rusqlite::Params, T: rusqlite::types::FromSql>(
    conn: &Connection,
    sql: &str,
    param: P,
) -> rusqlite::Result<Vec<T>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(param, |row| row.get(0))?;
    rows.collect()
}

/// The core grant Blocked items of `body` (the `CoreGrant` JSON), in order, each once. An entry
/// that is no item any more is left out: it could never match an act.
fn blocked(body: &str) -> rusqlite::Result<Vec<Item>> {
    let grant: serde_json::Value = serde_json::from_str(body).map_err(failed)?;
    let mut items: Vec<Item> = Vec::new();
    let texts = grant["blocked"].as_array().into_iter().flatten();
    for item in texts.filter_map(|t| t.as_str().and_then(|t| Item::parse(t).ok())) {
        if !items.contains(&item) {
            items.push(item);
        }
    }
    Ok(items)
}

/// The step: see the module's documentation.
pub(crate) fn per_workspace(conn: &Connection) -> rusqlite::Result<()> {
    let bodies: Vec<String> = column(
        conn,
        "SELECT body FROM approval_levels ORDER BY position",
        [],
    )?;
    let stored = bodies
        .iter()
        .map(|b| serde_json::from_str::<ApprovalLevel>(b).map_err(failed))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let shared = all(&stored);
    let workspaces: Vec<String> = column(conn, "SELECT slug FROM workspaces ORDER BY slug", [])?;
    for ws in &workspaces {
        let mut stmt =
            conn.prepare("SELECT level, body FROM level_overrides WHERE workspace = ?1")?;
        let overrides = stmt
            .query_map([ws], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (position, level) in shared.iter().enumerate() {
            let own = overrides.iter().find(|(id, _)| *id == level.id);
            let level = asking_for_hosts(match own {
                Some((_, body)) => {
                    let change: OldOverride = serde_json::from_str(body).map_err(failed)?;
                    with_override(level, &change)
                }
                None => level.clone(),
            });
            let body = serde_json::to_string(&level).map_err(failed)?;
            conn.execute(
                "INSERT INTO workspace_levels (workspace, id, position, body) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![ws, level.id, position as i64, body],
            )?;
        }
        let grant: Option<String> = conn
            .query_row(
                "SELECT body FROM core_grants WHERE workspace = ?1",
                [ws],
                |row| row.get(0),
            )
            .optional()?;
        let denied = match grant {
            Some(body) => blocked(&body)?,
            None => Vec::new(),
        };
        for (position, item) in denied.iter().enumerate() {
            conn.execute(
                "INSERT INTO workspace_always_deny (workspace, position, item) \
                 VALUES (?1, ?2, ?3)",
                params![ws, position as i64, item.to_string()],
            )?;
        }
    }
    template_asking_for_hosts(conn, &stored)?;
    conn.execute_batch("DROP TABLE level_overrides;")
}

#[cfg(test)]
#[path = "levels_migration_tests.rs"]
mod tests;
