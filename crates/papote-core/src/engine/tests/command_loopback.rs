//! `papote.run_trimmed` refused hosts of the local machine: a test server's port changes at every
//! run, so the refusals fold per scheme and host into one `permission-refused` card whose item
//! is the port glob (`network:http://127.0.0.1:*`), and its answers cover every port.

use super::command::{Cmd, cmd_world, row};
use super::confirm_notify::result_of;
use crate::card::{CardAnswer, CardBody};
use crate::choice::ApprovalMode;
use crate::command::fake::RunScript;
use crate::command::reach::HostVerdict;
use crate::command::runner::CommandFinished;
use crate::fakes::block_on;
use crate::permission_items::State;
use crate::plugin::refused::PermissionChoice;
use serde_json::json;

/// A world on Ask every whose first run was refused `hosts`.
fn refused(hosts: &[&str]) -> Cmd {
    let c = cmd_world();
    c.on_path(&["cargo"]);
    c.mode(ApprovalMode::AskEvery);
    c.first_rule(&ApprovalMode::AskEvery, row("program:cargo", State::Allow));
    c.fake.push(RunScript::Ends(Ok(CommandFinished {
        exit_code: Some(101),
        refused_hosts: hosts.iter().map(|h| (*h).to_owned()).collect(),
        ..Default::default()
    })));
    c
}

fn targets(c: &Cmd) -> Vec<String> {
    c.cards_of("permission-refused")
        .iter()
        .map(|card| match &card.body {
            CardBody::PermissionRefused(d) => d.refusal.target.clone(),
            other => panic!("not a permission-refused card: {other:?}"),
        })
        .collect()
}

fn answer_with(c: &Cmd, choice: PermissionChoice) {
    let card = c.cards_of("permission-refused").remove(0);
    let answer = CardAnswer::PermissionRefused { choice };
    block_on(c.w.engine.answer_card(&card.id, &answer)).unwrap();
}

const PORTS: [&str; 6] = [
    "http://127.0.0.1:5123",
    "http://127.0.0.1:5124",
    "http://127.0.0.1:61997",
    "http://127.0.0.1:61998",
    "http://127.0.0.1:61999",
    "http://127.0.0.1:62000",
];

#[test]
fn many_loopback_ports_raise_one_card_per_scheme_and_host() {
    let mut hosts = PORTS.to_vec();
    hosts.extend([
        "https://127.0.0.1:7000",
        "http://[::1]:7001",
        "http://[::1]:7002",
        "http://localhost:8080",
        "http://localhost:8081",
        "https://static.crates.io",
        "https://crates.io",
    ]);
    let c = refused(&hosts);
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Blocked.");
    c.w.send("Test.");
    assert_eq!(
        targets(&c),
        [
            "http://127.0.0.1:*",
            "https://127.0.0.1:*",
            "http://[::1]:*",
            "http://localhost:*",
            "https://static.crates.io",
            "https://crates.io",
        ]
    );
    let (text, _) = result_of(&c.w, "t1");
    assert!(text.contains("network http://127.0.0.1:*"), "{text}");
    assert!(!text.contains("127.0.0.1:5123"), "{text}");
}

#[test]
fn always_allow_on_the_folded_card_covers_the_next_runs_random_port() {
    let c = refused(&PORTS);
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Blocked.");
    c.w.send("Test.");
    assert_eq!(targets(&c), ["http://127.0.0.1:*"]);
    answer_with(&c, PermissionChoice::AlwaysAllow);
    assert_eq!(
        c.rules(&ApprovalMode::AskEvery)[0],
        row("network:http://127.0.0.1:*", State::Allow)
    );
    c.call("t2", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Ran.");
    c.w.send("Again.");
    let hosts = &c.fake.requests()[1].hosts;
    assert_eq!(hosts.verdict("http://127.0.0.1:54321"), HostVerdict::Allow);
    assert_eq!(hosts.verdict("http://127.0.0.1:9"), HostVerdict::Allow);
    assert_eq!(
        hosts.verdict("https://127.0.0.1:54321"),
        HostVerdict::Ask,
        "another scheme"
    );
    assert_eq!(hosts.verdict("http://localhost:54321"), HostVerdict::Ask);
}

#[test]
fn always_allow_on_the_folded_card_never_overrides_a_narrower_deny_row() {
    let c = refused(&PORTS);
    c.first_rule(
        &ApprovalMode::AskEvery,
        row("network:http://127.0.0.1:5432", State::Deny),
    );
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Blocked.");
    c.w.send("Test.");
    assert_eq!(targets(&c), ["http://127.0.0.1:*"]);
    answer_with(&c, PermissionChoice::AlwaysAllow);
    c.call("t2", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Ran.");
    c.w.send("Again.");
    let hosts = &c.fake.requests()[1].hosts;
    assert_eq!(hosts.verdict("http://127.0.0.1:5432"), HostVerdict::Deny);
    assert_eq!(hosts.verdict("http://127.0.0.1:54321"), HostVerdict::Allow);
}

#[test]
fn allow_once_on_the_folded_card_lends_every_port_for_the_turn() {
    let c = refused(&PORTS);
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider
        .push_tool_call("q1", "papote__ask", super::ask_input());
    c.call("t2", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Ran.");
    let run = c.w.send("Test.");
    answer_with(&c, PermissionChoice::AllowOnce);
    let question = c.w.pending_card();
    let answer = CardAnswer::Question {
        answers: vec![crate::card::QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    block_on(c.w.engine.answer_card(&question.id, &answer)).unwrap();
    block_on(c.w.engine.drive(&run)).unwrap();
    let ran = c.fake.requests();
    assert_eq!(ran.len(), 2);
    assert_eq!(
        ran[0].hosts.verdict("http://127.0.0.1:5123"),
        HostVerdict::Ask
    );
    assert_eq!(
        ran[1].hosts.verdict("http://127.0.0.1:40000"),
        HostVerdict::Allow
    );
    assert_eq!(c.rules(&ApprovalMode::AskEvery).len(), 1, "no row written");
}

#[test]
fn a_deny_row_or_always_deny_on_the_host_refuses_with_no_card() {
    let c = refused(&PORTS);
    c.first_rule(
        &ApprovalMode::AskEvery,
        row("network:http://127.0.0.1:*", State::Deny),
    );
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Blocked.");
    c.w.send("Test.");
    assert!(
        targets(&c).is_empty(),
        "a host the level denies gets no card"
    );
    let (text, _) = result_of(&c.w, "t1");
    assert_eq!(text.matches("is not allowed here").count(), 1, "{text}");
    let hosts = &c.fake.requests()[0].hosts;
    assert_eq!(hosts.verdict("http://127.0.0.1:54321"), HostVerdict::Deny);
}

#[test]
fn never_on_the_folded_card_denies_every_port_of_the_host() {
    let c = refused(&PORTS);
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Blocked.");
    c.w.send("Test.");
    answer_with(&c, PermissionChoice::Never);
    assert_eq!(c.always_deny(), ["network:http://127.0.0.1:*"]);
    c.call("t2", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Ran.");
    c.w.send("Again.");
    let hosts = &c.fake.requests()[1].hosts;
    assert_eq!(hosts.verdict("http://127.0.0.1:54321"), HostVerdict::Deny);
    assert_eq!(
        hosts.verdict("https://crates.io"),
        HostVerdict::Ask,
        "other hosts are unchanged"
    );
}
