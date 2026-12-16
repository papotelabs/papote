//! Migrations 30 and 31 over a database at 29: each workspace's levels as its overrides made
//! them, its core grant's Blocked items as its Always deny list, the Granted ones left out, the
//! shared levels kept as the template, and the core grants' table dropped once read.

#![allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test

use crate::schema::{MIGRATIONS, run_steps};
use papote_core::permission_items::{ApprovalLevel, Item, Preset, Rule, SizeCondition, State};
use rusqlite::{Connection, params};
use serde_json::json;

/// A database at version 29, with `workspaces` and the shared levels `stored`.
fn at_29(workspaces: &[&str], stored: &[ApprovalLevel]) -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    run_steps(&mut conn, &MIGRATIONS[..29], 0).unwrap();
    for ws in workspaces {
        conn.execute(
            "INSERT INTO workspaces (slug, body) VALUES (?1, '{}')",
            [ws],
        )
        .unwrap();
    }
    for (position, level) in stored.iter().enumerate() {
        conn.execute(
            "INSERT INTO approval_levels (id, position, body) VALUES (?1, ?2, ?3)",
            params![
                level.id,
                position as i64,
                serde_json::to_string(level).unwrap()
            ],
        )
        .unwrap();
    }
    conn
}

fn add_override(conn: &Connection, ws: &str, level: &str, body: serde_json::Value) {
    conn.execute(
        "INSERT INTO level_overrides (workspace, level, body) VALUES (?1, ?2, ?3)",
        params![ws, level, body.to_string()],
    )
    .unwrap();
}

fn migrated(mut conn: Connection) -> Connection {
    run_steps(&mut conn, MIGRATIONS, 29).unwrap();
    conn
}

fn levels_of(conn: &Connection, ws: &str) -> Vec<ApprovalLevel> {
    let mut stmt = conn
        .prepare("SELECT body FROM workspace_levels WHERE workspace = ?1 ORDER BY position")
        .unwrap();
    let rows = stmt.query_map([ws], |r| r.get::<_, String>(0)).unwrap();
    rows.map(|b| serde_json::from_str(&b.unwrap()).unwrap())
        .collect()
}

fn denied_of(conn: &Connection, ws: &str) -> Vec<String> {
    let mut stmt = conn
        .prepare("SELECT item FROM workspace_always_deny WHERE workspace = ?1 ORDER BY position")
        .unwrap();
    let rows = stmt.query_map([ws], |r| r.get::<_, String>(0)).unwrap();
    rows.map(Result::unwrap).collect()
}

fn rule(item: &str, state: State) -> Rule {
    Rule {
        item: Item::parse(item).unwrap(),
        size: SizeCondition::Any,
        state,
        once_a_turn: false,
    }
}

fn mine() -> ApprovalLevel {
    ApprovalLevel {
        id: "mine".into(),
        name: "Mine".into(),
        description: String::new(),
        rules: vec![rule("program:cargo", State::Allow)],
        everything_else: State::Deny,
    }
}

fn table_exists(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [name],
        |r| r.get::<_, i64>(0),
    )
    .unwrap()
        == 1
}

#[test]
fn an_override_of_a_built_in_level_becomes_the_workspaces_own_level() {
    // The person edited Ask for shells everywhere; `dev` changed Never ask (as shipped) and
    // that edited Ask for shells.
    let mut shells = ApprovalLevel::preset(Preset::AskForShells);
    shells.everything_else = State::Ask;
    let conn = at_29(&["dev", "other"], std::slice::from_ref(&shells));
    add_override(
        &conn,
        "dev",
        "never",
        json!({ "added": [ { "item": "program:docker", "state": "ask" } ],
            "everythingElse": "deny" }),
    );
    add_override(
        &conn,
        "dev",
        "ask-large",
        json!({ "states": [
            { "item": "program:*", "size": "large", "state": "deny" },
            { "item": "program:gone", "state": "allow" } ] }),
    );
    let conn = migrated(conn);

    let dev = levels_of(&conn, "dev");
    let ids: Vec<&str> = dev.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, ["ask-every", "ask-large", "important-only", "never"]);
    let never = &dev[3];
    assert_eq!(never.rules, [rule("program:docker", State::Ask)]);
    assert_eq!(never.everything_else, State::Deny);
    // The edited level, with the state changed on its row; a row it no longer has: nothing.
    let shells_here = &dev[1];
    assert_eq!(shells_here.everything_else, State::Ask, "the person's edit");
    assert_eq!(shells_here.rules.len(), shells.rules.len());
    assert_eq!(shells_here.rules[0].item.to_string(), "program:*");
    assert_eq!(shells_here.rules[0].state, State::Deny);
    assert!(shells_here.rules[1..].iter().all(|r| r.state == State::Ask));
    // Unchanged levels are written whole: Papote's rows where the person never edited one.
    assert_eq!(dev[0], ApprovalLevel::preset(Preset::AskEvery));

    // Another workspace gets the shared levels as they were.
    let other = levels_of(&conn, "other");
    assert_eq!(other[1], shells);
    assert_eq!(other[3], ApprovalLevel::preset(Preset::NeverAsk));
    // The shared levels stay as the template; the overlay goes.
    let template: i64 = conn
        .query_row("SELECT count(*) FROM approval_levels", [], |r| r.get(0))
        .unwrap();
    assert_eq!(template, 1);
    assert!(!table_exists(&conn, "level_overrides"));
    assert!(
        !table_exists(&conn, "core_grants"),
        "Papote's own grant goes with migration 31"
    );
    let template_denied: i64 = conn
        .query_row("SELECT count(*) FROM template_always_deny", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(template_denied, 0);
}

#[test]
fn a_custom_level_is_given_to_every_workspace_with_its_own_changes() {
    let conn = at_29(&["dev", "site"], &[mine()]);
    add_override(
        &conn,
        "site",
        "mine",
        json!({ "added": [ { "item": "program:docker", "state": "deny" } ],
            "states": [ { "item": "program:cargo", "state": "ask" } ] }),
    );
    // A level deleted since: its override is dropped, not turned into a level.
    add_override(&conn, "site", "gone", json!({ "everythingElse": "allow" }));
    // A workspace deleted since: its rows go nowhere.
    add_override(&conn, "ghost", "mine", json!({ "everythingElse": "allow" }));
    let conn = migrated(conn);

    let dev = levels_of(&conn, "dev");
    assert_eq!(dev.len(), 5);
    assert_eq!(dev[4], mine());
    let site = levels_of(&conn, "site");
    let ids: Vec<&str> = site.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(
        ids,
        ["ask-every", "ask-large", "important-only", "never", "mine"]
    );
    assert_eq!(
        site[4].rules,
        [
            rule("program:docker", State::Deny),
            rule("program:cargo", State::Ask)
        ]
    );
    assert_eq!(site[4].everything_else, State::Deny);
    assert!(levels_of(&conn, "ghost").is_empty());
}

#[test]
fn blocked_items_become_the_always_deny_list_and_granted_ones_no_rule() {
    let conn = at_29(&["dev", "clean"], &[]);
    let grant = json!({
        "programs": ["cargo"],
        "programPaths": { "cargo": "/usr/bin/cargo" },
        "network": ["https://crates.io"],
        "blocked": ["program:docker", "network:https://*.example.com", "program:docker"]
    });
    conn.execute(
        "INSERT INTO core_grants (workspace, body) VALUES ('dev', ?1)",
        [grant.to_string()],
    )
    .unwrap();
    let conn = migrated(conn);

    assert_eq!(
        denied_of(&conn, "dev"),
        ["program:docker", "network:https://*.example.com"],
        "in order, each once"
    );
    assert!(denied_of(&conn, "clean").is_empty());
    // Granted programs and hosts are dropped: no level gains an allow row from them.
    let dev = levels_of(&conn, "dev");
    let shipped: Vec<ApprovalLevel> = Preset::ALL.into_iter().map(ApprovalLevel::preset).collect();
    assert_eq!(dev, shipped);
}

#[test]
fn a_database_with_no_workspace_needs_no_copy() {
    let conn = migrated(at_29(&[], &[mine()]));
    let count: i64 = conn
        .query_row("SELECT count(*) FROM workspace_levels", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0);
}
