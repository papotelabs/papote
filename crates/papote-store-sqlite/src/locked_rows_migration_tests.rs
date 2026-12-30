//! Migration 40 on a database as 0.1.17 left it (its last step was 33): a level with no Ask
//! row, edited in 0.1.17 or of the person's own, asks again before the three acts the locked
//! rows answered then; every other level keeps its stored text.

use crate::schema::{MIGRATIONS, run_steps};
use papote_core::permission_items::former::former_presets;
use papote_core::permission_items::{
    Act, ApprovalLevel, Item, Preset, RiskSizes, Rule, SizeCondition, State, locked_rules,
};
use rusqlite::{Connection, params};

/// The data version 0.1.17 wrote: `MIGRATIONS[..33]`.
const AT_0_1_17: usize = 33;

/// One act each locked row answers: a large grant, deleting a workspace, a large tool added.
const LOCKED_ACTS: [&str; 3] = [
    "plugin.grant:docker:program:bash",
    "workspace.delete:site",
    "tool.add:papote.send_message",
];

/// The SQL reading one workspace level's body, by workspace and id.
const WS: &str = "SELECT body FROM workspace_levels WHERE workspace = ?1 AND id = ?2";

/// The SQL reading one template level's body, by id.
const TEMPLATE: &str = "SELECT body FROM approval_levels WHERE id = ?1";

/// *Ask every* as stored text, spaced as no serializer writes it: kept byte for byte.
const ASK_EVERY_TEXT: &str = r#"{ "id": "ask-every", "name": "Ask every",
    "description": "Asks before every act.", "rules": [], "everythingElse": "ask" }"#;

/// A level of the person's own that asks before bash and denies `rm`, as stored text.
const CAREFUL_TEXT: &str = r#"{ "id": "careful", "name": "Careful", "description": "",
    "rules": [ { "item": "program:rm", "state": "deny" },
               { "item": "program:bash", "state": "ask" } ],
    "everythingElse": "allow" }"#;

fn rule(item: &str, state: State) -> Rule {
    Rule {
        item: Item::parse(item).unwrap(),
        size: SizeCondition::Any,
        state,
        once_a_turn: false,
    }
}

/// The former *Never ask* with its `network:*` row set to `state`, or removed (`None`).
fn edited_never(state: Option<State>) -> ApprovalLevel {
    let mut never = former_presets().pop().unwrap();
    match state {
        Some(state) => never.rules[0].state = state,
        None => never.rules.clear(),
    }
    never
}

/// A level of the person's own with only Deny rows, Everything else Allow.
fn mine() -> ApprovalLevel {
    ApprovalLevel {
        id: "mine".into(),
        name: "Mine".into(),
        description: "Everything but two things.".into(),
        rules: vec![
            rule("program:rm", State::Deny),
            rule("network:https://evil.example", State::Deny),
        ],
        everything_else: State::Allow,
    }
}

fn text(conn: &Connection, sql: &str, p: &[&str]) -> String {
    conn.query_row(sql, rusqlite::params_from_iter(p), |r| r.get(0))
        .unwrap()
}

fn read(conn: &Connection, sql: &str, p: &[&str]) -> ApprovalLevel {
    serde_json::from_str(&text(conn, sql, p)).unwrap()
}

/// Every stored level, template first, as `(workspace, id, body)`.
fn every_body(conn: &Connection) -> Vec<(String, String, String)> {
    let mut stmt = conn
        .prepare(
            "SELECT '', id, body FROM approval_levels \
             UNION ALL SELECT workspace, id, body FROM workspace_levels ORDER BY 1, 2",
        )
        .unwrap();
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

/// Stores `body` as the level `id` of workspace `ws`, or of the template when `ws` is empty.
fn insert(conn: &Connection, ws: &str, id: &str, body: &str) {
    if ws.is_empty() {
        conn.execute(
            "INSERT INTO approval_levels (id, position, body) \
             VALUES (?1, (SELECT COUNT(*) FROM approval_levels), ?2)",
            params![id, body],
        )
    } else {
        conn.execute(
            "INSERT INTO workspace_levels (workspace, id, position, body) VALUES \
             (?1, ?2, (SELECT COUNT(*) FROM workspace_levels WHERE workspace = ?1), ?3)",
            params![ws, id, body],
        )
    }
    .unwrap();
}

/// A database at data version `at` holding `quiet` (levels with no Ask row).
fn database_at(at: usize, quiet: &[(&str, ApprovalLevel)]) -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    run_steps(&mut conn, &MIGRATIONS[..at], 0).unwrap();
    for (ws, level) in quiet {
        insert(&conn, ws, &level.id, &serde_json::to_string(level).unwrap());
    }
    conn
}

/// A database as 0.1.17 left it, holding `quiet` (levels with no Ask row) and the levels that
/// must come out as before.
fn database_of_0_1_17(quiet: &[(&str, ApprovalLevel)]) -> Connection {
    let conn = database_at(AT_0_1_17, quiet);
    let [important, never] = <[ApprovalLevel; 2]>::try_from(former_presets()).unwrap();
    let shells = ApprovalLevel::preset(Preset::AskForShells);
    for ws in ["", "kept"] {
        let important = serde_json::to_string(&important).unwrap();
        insert(&conn, ws, "important-only", &important);
        insert(&conn, ws, "ask-every", ASK_EVERY_TEXT);
        insert(
            &conn,
            ws,
            "ask-large",
            &serde_json::to_string(&shells).unwrap(),
        );
        insert(&conn, ws, "careful", CAREFUL_TEXT);
    }
    insert(
        &conn,
        "kept",
        "never",
        &serde_json::to_string(&never).unwrap(),
    );
    conn
}

/// Each of `quiet` as stored in `conn` asks before the locked acts, its rows after the locked
/// rows unchanged.
fn assert_given_rows(conn: &Connection, quiet: &[(&str, ApprovalLevel)]) {
    let sizes = RiskSizes::shipped();
    for (ws, before) in quiet {
        let after = if ws.is_empty() {
            read(conn, TEMPLATE, &[&before.id])
        } else {
            read(conn, WS, &[ws, &before.id])
        };
        let at = format!("{ws}/{}", before.id);
        assert!(!after.never_asks(), "{at}: still never asks");
        for act in LOCKED_ACTS {
            let v = after.decide(&Act::parse(act).unwrap(), &[], &sizes);
            assert_eq!(v.state, State::Ask, "{at}: {act}");
        }
        let mut expected = before.clone();
        expected.rules.splice(0..0, locked_rules());
        assert_eq!(after, expected, "{at}: the person's rows follow unchanged");
    }
}

#[test]
fn a_level_with_no_ask_row_asks_again_before_the_locked_acts() {
    let quiet = [
        ("allowed", edited_never(Some(State::Allow))),
        ("allowed", mine()),
        ("denied", edited_never(Some(State::Deny))),
        ("removed", edited_never(None)),
        ("", edited_never(Some(State::Allow))),
        ("", mine()),
    ];
    for (_, level) in &quiet {
        assert!(level.never_asks(), "{}: the case under test", level.id);
    }
    let mut conn = database_of_0_1_17(&quiet);
    run_steps(&mut conn, MIGRATIONS, AT_0_1_17).unwrap();
    assert_given_rows(&conn, &quiet);
}

#[test]
fn a_level_denying_everything_else_with_no_ask_row_gets_the_rows_too() {
    let mut shut = mine();
    shut.id = "shut".into();
    shut.rules = vec![rule("program:cargo", State::Allow)];
    shut.everything_else = State::Deny;
    let quiet = [("dev", shut.clone()), ("", shut)];
    let mut conn = database_of_0_1_17(&quiet);
    run_steps(&mut conn, MIGRATIONS, AT_0_1_17).unwrap();
    assert_given_rows(&conn, &quiet);
}

#[test]
fn a_beta_database_at_39_gets_the_rows_at_40() {
    let quiet = [("beta", mine()), ("", edited_never(None))];
    let mut conn = database_at(MIGRATIONS.len() - 1, &quiet);
    let never = serde_json::to_string(&ApprovalLevel::preset(Preset::NeverAsk)).unwrap();
    insert(&conn, "beta", "never", &never);
    run_steps(&mut conn, MIGRATIONS, MIGRATIONS.len() - 1).unwrap();
    assert_given_rows(&conn, &quiet);
    assert_eq!(
        text(&conn, WS, &["beta", "never"]),
        never,
        "today's Never ask"
    );
}

#[test]
fn a_body_that_is_no_level_comes_out_byte_for_byte() {
    // Under an id steps 34 and 35 do not read, so only step 40 meets it.
    let mut conn = database_at(AT_0_1_17, &[("dev", mine())]);
    for ws in ["", "dev"] {
        insert(&conn, ws, "broken", "not a level {");
    }
    run_steps(&mut conn, MIGRATIONS, AT_0_1_17).unwrap();
    assert_eq!(text(&conn, TEMPLATE, &["broken"]), "not a level {");
    assert_eq!(text(&conn, WS, &["dev", "broken"]), "not a level {");
    assert_given_rows(&conn, &[("dev", mine())]);
}

#[test]
fn every_other_level_comes_out_as_before_and_a_second_run_changes_no_byte() {
    let mut conn = database_of_0_1_17(&[]);
    run_steps(&mut conn, MIGRATIONS, AT_0_1_17).unwrap();
    assert_eq!(
        read(&conn, WS, &["kept", "never"]),
        ApprovalLevel::preset(Preset::NeverAsk)
    );
    for ws in ["", "kept"] {
        let body = |id: &str| {
            if ws.is_empty() {
                text(&conn, TEMPLATE, &[id])
            } else {
                text(&conn, WS, &[ws, id])
            }
        };
        let important: ApprovalLevel = serde_json::from_str(&body("important-only")).unwrap();
        assert_eq!(important, ApprovalLevel::preset(Preset::OnlyMostImportant));
        assert_eq!(body("ask-every"), ASK_EVERY_TEXT, "{ws}");
        assert_eq!(body("careful"), CAREFUL_TEXT, "{ws}");
        let shells = serde_json::to_string(&ApprovalLevel::preset(Preset::AskForShells)).unwrap();
        assert_eq!(body("ask-large"), shells, "{ws}");
    }
    // Run again, quiet levels included: nothing moves.
    let mut conn = database_of_0_1_17(&[("a", mine()), ("", edited_never(None))]);
    run_steps(&mut conn, MIGRATIONS, AT_0_1_17).unwrap();
    let once = every_body(&conn);
    run_steps(&mut conn, MIGRATIONS, MIGRATIONS.len() - 1).unwrap();
    assert_eq!(every_body(&conn), once);
}
