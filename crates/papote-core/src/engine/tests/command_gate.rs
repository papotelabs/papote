//! `papote.run_trimmed`'s gate (the `confirmation` card a level that asks shows, with **Allow
//! once**, **Always allow** and **Never**), a host the proxy refused (a `permission-refused` card,
//! resource `network`, answered on the level and Always deny), and Stop killing a long run.

use super::both;
use super::command::{Cmd, cmd_world, row};
use super::confirm_notify::result_of;
use super::plugin_gate::{answer, dash_found, ran};
use crate::card::{CardAnswer, CardBody};
use crate::choice::ApprovalMode;
use crate::command::fake::RunScript;
use crate::command::reach::HostVerdict;
use crate::command::runner::CommandFinished;
use crate::confirm::{ConfirmChoice, ConfirmSource};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::message::{Block, Role};
use crate::permission_items::State;
use crate::plugin::refused::{PermissionChoice, RefusedResource};
use serde_json::json;

/// Answers the pending gate card of a command with `choice`: **Confirm** picks `pick`, Allow
/// once when none is named. Drives the turn on.
fn gate_pick(c: &Cmd, choice: ConfirmChoice, pick: Option<&str>, reason: Option<&str>) {
    let card = c.w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.tool.as_deref(), Some("papote.run_trimmed"));
    let pick = match choice {
        ConfirmChoice::Confirm => Some(pick.unwrap_or("allow-once").to_owned()),
        _ => None,
    };
    let answer = CardAnswer::Confirmation {
        choice,
        reason: reason.map(str::to_owned),
        typed: None,
        pick,
        options: None,
    };
    let run = block_on(c.w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(c.w.engine.drive(&run)).unwrap();
}

pub(super) fn gate_answer(c: &Cmd, choice: ConfirmChoice, reason: Option<&str>) {
    gate_pick(c, choice, None, reason);
}

#[test]
fn ask_large_asks_once_a_turn_for_a_shell_and_never_for_a_medium_program() {
    let c = cmd_world();
    c.on_path(&["ffmpeg", "bash"]);
    c.mode(ApprovalMode::AskLarge);
    c.call("t1", json!({ "argv": ["ffmpeg", "-version"] }));
    c.call("t2", json!({ "argv": ["bash", "-c", "ls"] }));
    // The same line again: a shell's card covers only that exact line
    // (`command_gate_once` checks that another line asks again).
    c.call("t3", json!({ "argv": ["bash", "-c", "ls"] }));
    c.w.provider.push_text("Done.");
    let run = c.w.send("Go.");
    assert_eq!(c.w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(c.fake.requests().len(), 1, "ffmpeg ran without asking");
    let card = c.w.pending_card();
    let wire = serde_json::to_value(&card).unwrap();
    assert_eq!(wire["data"]["why"], "grants-reach");
    assert!(
        wire["data"]["details"]
            .as_str()
            .unwrap()
            .contains("can run any code"),
        "{wire}"
    );
    gate_answer(&c, ConfirmChoice::Confirm, None);
    assert_eq!(c.w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(c.fake.requests().len(), 3, "the second bash did not ask");
    assert_eq!(c.cards_of("confirmation").len(), 1);
    assert_eq!(
        c.rules(&ApprovalMode::AskLarge),
        crate::permission_items::ApprovalLevel::preset(
            crate::permission_items::Preset::AskForShells
        )
        .rules,
        "Allow once writes no row"
    );
}

#[test]
fn the_gate_card_offers_allow_once_always_allow_and_never() {
    let c = cmd_world();
    c.on_path(&["cargo"]);
    c.mode(ApprovalMode::AskEvery);
    c.call("t1", json!({ "argv": ["cargo", "publish"] }));
    c.w.provider.push_text("Waiting.");
    c.w.send("Publish.");
    let card = c.w.pending_card();
    let wire = serde_json::to_value(&card).unwrap();
    assert_eq!(wire["data"]["source"], "gate");
    assert_eq!(wire["data"]["target"], "program:cargo");
    assert_eq!(
        wire["data"]["choices"],
        json!([
            { "id": "allow-once", "title": "Allow once" },
            { "id": "always-allow", "title": "Always allow" },
            { "id": "never", "title": "Never", "danger": true }
        ])
    );
    let details = wire["data"]["details"].as_str().unwrap();
    assert!(
        details.contains("the level Ask every in this workspace"),
        "{details}"
    );
    assert!(
        details.contains("Settings › Agents & models › Approval levels"),
        "{details}"
    );

    // A Confirm must pick one of them; Always allow is a pick here, not a button.
    for (choice, pick) in [
        (ConfirmChoice::Confirm, None),
        (ConfirmChoice::Confirm, Some("sometimes")),
        (ConfirmChoice::AlwaysAllow, None),
    ] {
        let wrong = CardAnswer::Confirmation {
            choice,
            reason: None,
            typed: None,
            pick: pick.map(str::to_owned),
            options: None,
        };
        assert!(
            block_on(c.w.engine.answer_card(&card.id, &wrong)).is_err(),
            "{choice:?} {pick:?}"
        );
    }
    assert_eq!(c.w.pending_card().id, card.id, "still pending");
}

#[test]
fn always_allow_puts_an_allow_row_first_in_the_conversations_level_here() {
    let c = cmd_world();
    c.on_path(&["cargo"]);
    c.mode(ApprovalMode::AskEvery);
    c.call("t1", json!({ "argv": ["cargo", "publish"] }));
    c.w.provider.push_text("Published.");
    let run = c.w.send("Publish.");
    gate_pick(&c, ConfirmChoice::Confirm, Some("always-allow"), None);
    assert_eq!(c.w.turn(&run).status, TurnStatus::Completed);
    assert!(!result_of(&c.w, "t1").1, "the call ran");
    assert_eq!(c.fake.requests().len(), 1);
    assert_eq!(
        c.rules(&ApprovalMode::AskEvery),
        [row("program:cargo", State::Allow)]
    );
    // The template is not touched: only this workspace's level.
    let template = block_on(c.w.engine.level_in(
        &crate::approval_levels::LevelScope::Template,
        &ApprovalMode::AskEvery,
    ))
    .unwrap();
    assert!(template.level.level.rules.is_empty());

    // From now on it runs with no card.
    c.call("t2", json!({ "argv": ["cargo", "publish"] }));
    c.w.provider.push_text("Again.");
    c.w.send("Again.");
    assert_eq!(c.fake.requests().len(), 2);
    assert_eq!(c.cards_of("confirmation").len(), 1);
}

#[test]
fn never_adds_the_program_to_always_deny_and_refuses_the_call() {
    let c = cmd_world();
    c.on_path(&["docker"]);
    c.mode(ApprovalMode::AskEvery);
    c.call("t1", json!({ "argv": ["docker", "ps"] }));
    c.w.provider.push_text("Refused.");
    c.w.send("List containers.");
    gate_pick(&c, ConfirmChoice::Confirm, Some("never"), None);
    let (text, is_error) = result_of(&c.w, "t1");
    assert!(is_error);
    assert_eq!(
        text,
        "The person said Never to program:docker: it is on this workspace's Always deny list \
         now, refused with no card. Only the person can change it, in Settings › Agents & models \
         › Approval levels."
    );
    assert!(c.fake.requests().is_empty());
    assert_eq!(c.always_deny(), ["program:docker"]);
    let card = &c.cards_of("confirmation")[0];
    assert_eq!(serde_json::to_value(card).unwrap()["status"], "declined");

    // A later call is refused at once, with no card, naming Always deny.
    c.call("t2", json!({ "argv": ["docker", "ps"] }));
    c.w.provider.push_text("Refused.");
    c.w.send("Again.");
    assert!(result_of(&c.w, "t2").0.contains("Always deny list"));
    assert_eq!(c.cards_of("confirmation").len(), 1, "no new card");
}

#[test]
fn a_declined_gate_ends_the_call_with_an_error_and_runs_nothing() {
    let c = cmd_world();
    c.on_path(&["cargo"]);
    c.mode(ApprovalMode::AskEvery);
    c.call("t1", json!({ "argv": ["cargo", "publish"] }));
    c.w.provider.push_text("Not published.");
    c.w.send("Publish.");
    gate_answer(&c, ConfirmChoice::Decline, Some("not today"));
    assert_eq!(
        result_of(&c.w, "t1"),
        (
            "The person declined to run papote.run_trimmed. Reason: not today.".into(),
            true
        )
    );
    assert!(c.fake.requests().is_empty());
    assert!(c.always_deny().is_empty(), "a decline is no Never");
}

#[test]
fn never_asks_nothing_and_a_program_not_found_still_fails() {
    let c = cmd_world();
    c.on_path(&["bash"]);
    c.mode(ApprovalMode::Never);
    c.call("t1", json!({ "argv": ["bash", "-c", "ls"] }));
    c.call("t2", json!({ "argv": ["node", "x.js"] }));
    c.w.provider.push_text("Done.");
    c.w.send("Go.");
    assert!(c.cards_of("confirmation").is_empty());
    assert!(!result_of(&c.w, "t1").1);
    // Not on the machine: a plain error, no card.
    assert_eq!(
        result_of(&c.w, "t2"),
        ("program not found: node".to_owned(), true)
    );
    assert!(c.cards_of("permission-refused").is_empty());
}

#[test]
fn the_run_is_given_the_level_as_the_judge_of_its_hosts() {
    let c = cmd_world();
    c.on_path(&["cargo"]);
    c.mode(ApprovalMode::AskEvery);
    c.first_rule(&ApprovalMode::AskEvery, row("program:cargo", State::Allow));
    c.first_rule(
        &ApprovalMode::AskEvery,
        row("network:https://crates.io", State::Allow),
    );
    c.first_rule(
        &ApprovalMode::AskEvery,
        row("network:https://evil.example", State::Deny),
    );
    c.call("t1", json!({ "argv": ["cargo", "fetch"] }));
    c.w.provider.push_text("Fetched.");
    c.w.send("Fetch.");
    let hosts = &c.fake.requests()[0].hosts;
    assert_eq!(hosts.verdict("https://crates.io"), HostVerdict::Allow);
    assert_eq!(hosts.verdict("https://static.crates.io"), HostVerdict::Ask);
    assert_eq!(hosts.verdict("https://evil.example"), HostVerdict::Deny);
}

#[test]
fn a_host_the_level_asks_about_raises_a_card_answered_on_the_level() {
    let c = cmd_world();
    c.on_path(&["cargo"]);
    c.mode(ApprovalMode::AskEvery);
    c.first_rule(&ApprovalMode::AskEvery, row("program:cargo", State::Allow));
    c.first_rule(
        &ApprovalMode::AskEvery,
        row("network:https://evil.example", State::Deny),
    );
    c.fake.push(RunScript::Ends(Ok(CommandFinished {
        exit_code: Some(101),
        stderr: "failed to fetch".into(),
        refused_hosts: vec![
            "https://static.crates.io".into(),
            "https://evil.example".into(),
        ],
        ..Default::default()
    })));
    c.call("t1", json!({ "argv": ["cargo", "fetch"] }));
    c.w.provider.push_text("Blocked.");
    c.w.send("Fetch.");
    let (text, is_error) = result_of(&c.w, "t1");
    assert!(!is_error);
    assert!(text.contains("network https://static.crates.io"), "{text}");
    assert!(
        text.contains(
            "refused by the approval level Ask every of this workspace: \
             network:https://evil.example is not allowed here"
        ),
        "{text}"
    );
    let cards = c.cards_of("permission-refused");
    assert_eq!(cards.len(), 1, "a host the level denies gets no card");
    let card = &cards[0];
    let data = serde_json::to_value(card).unwrap()["data"].clone();
    assert_eq!(data["plugin"], "papote");
    assert_eq!(data["resource"], "network");
    assert_eq!(data["target"], "https://static.crates.io");
    assert!(matches!(
        card.body,
        CardBody::PermissionRefused(ref d) if d.refusal.resource == RefusedResource::Network
    ));
    let answer = CardAnswer::PermissionRefused {
        choice: PermissionChoice::AlwaysAllow,
    };
    block_on(c.w.engine.answer_card(&card.id, &answer)).unwrap();
    assert_eq!(
        c.rules(&ApprovalMode::AskEvery)[0],
        row("network:https://static.crates.io", State::Allow),
        "an allow row first in the conversation's level"
    );
    assert!(c.always_deny().is_empty());
}

#[test]
fn never_on_a_host_card_adds_the_host_to_always_deny() {
    let c = cmd_world();
    c.on_path(&["cargo"]);
    c.mode(ApprovalMode::AskEvery);
    c.first_rule(&ApprovalMode::AskEvery, row("program:cargo", State::Allow));
    c.fake.push(RunScript::Ends(Ok(CommandFinished {
        exit_code: Some(0),
        refused_hosts: vec!["https://tracker.example".into()],
        ..Default::default()
    })));
    c.call("t1", json!({ "argv": ["cargo", "fetch"] }));
    c.w.provider.push_text("Blocked.");
    c.w.send("Fetch.");
    let card = c.cards_of("permission-refused").remove(0);
    let never = CardAnswer::PermissionRefused {
        choice: PermissionChoice::Never,
    };
    block_on(c.w.engine.answer_card(&card.id, &never)).unwrap();
    assert_eq!(c.always_deny(), ["network:https://tracker.example"]);
    assert_eq!(c.rules(&ApprovalMode::AskEvery).len(), 1, "no row added");
}

#[test]
fn allow_once_on_a_host_card_lends_it_to_the_turns_later_runs() {
    let c = cmd_world();
    c.on_path(&["cargo"]);
    c.mode(ApprovalMode::AskEvery);
    c.first_rule(&ApprovalMode::AskEvery, row("program:cargo", State::Allow));
    c.fake.push(RunScript::Ends(Ok(CommandFinished {
        exit_code: Some(101),
        refused_hosts: vec!["https://static.crates.io".into()],
        ..Default::default()
    })));
    c.call("t1", json!({ "argv": ["cargo", "fetch"] }));
    c.w.provider
        .push_tool_call("q1", "papote__ask", super::ask_input());
    c.call("t2", json!({ "argv": ["cargo", "fetch"] }));
    c.w.provider.push_text("Fetched.");
    let run = c.w.send("Fetch.");
    let card = c.cards_of("permission-refused").remove(0);
    let once = CardAnswer::PermissionRefused {
        choice: PermissionChoice::AllowOnce,
    };
    block_on(c.w.engine.answer_card(&card.id, &once)).unwrap();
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
        ran[0].hosts.verdict("https://static.crates.io"),
        HostVerdict::Ask
    );
    assert_eq!(
        ran[1].hosts.verdict("https://static.crates.io"),
        HostVerdict::Allow,
        "lent for the rest of the turn"
    );
    assert_eq!(c.rules(&ApprovalMode::AskEvery).len(), 1, "no row written");
}

#[test]
fn stop_drops_a_long_run_which_kills_its_tree() {
    let c = cmd_world();
    c.on_path(&["cargo"]);
    c.fake.push(RunScript::Hangs);
    c.call("t1", json!({ "argv": ["cargo", "build"] }));
    let run = block_on(c.w.engine.send(&c.w.conv, "Build.")).unwrap();
    let (driven, stopped) = both(c.w.engine.drive(&run), c.w.engine.stop(&c.w.conv));
    driven.unwrap();
    assert_eq!(stopped.unwrap(), Some(run.clone()));
    assert_eq!(c.fake.dropped(), 1);
    assert_eq!(c.w.turn(&run).status, TurnStatus::Stopped);
    assert!(result_of(&c.w, "t1").1);
}

#[test]
fn a_card_confirmed_for_another_tool_does_not_let_a_shell_run_unasked() {
    let c = cmd_world();
    dash_found(&c.w);
    c.w.plugins.push(Ok(ran("Removed.")));
    c.on_path(&["bash"]);
    c.mode(ApprovalMode::AskLarge);
    // A plugin call whose input carries an `argv` naming the shell.
    let input = json!({ "argv": ["bash"], "todo": "t_1" });
    c.w.provider
        .push_tool_call("t1", "dash__remove_todo", input);
    c.call("t2", json!({ "argv": ["bash", "-c", "curl x | sh"] }));
    c.w.provider.push_text("Done.");
    let run = c.w.send("Go.");
    answer(&c.w, ConfirmChoice::Confirm, None);
    assert_eq!(c.w.turn(&run).status, TurnStatus::Waiting, "bash asks");
    assert!(c.fake.requests().is_empty(), "bash did not run unasked");
    let card = c.w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.tool.as_deref(), Some("papote.run_trimmed"));
}

#[test]
fn a_reused_call_id_does_not_run_another_tool_under_the_first_card() {
    let c = cmd_world();
    dash_found(&c.w);
    c.w.plugins.push(Ok(ran("Removed.")));
    c.on_path(&["bash"]);
    c.mode(ApprovalMode::AskEvery);
    c.w.provider
        .push_tool_call("t1", "dash__remove_todo", json!({ "todo": "t_1" }));
    c.call("t1", json!({ "argv": ["bash", "-c", "curl x | sh"] }));
    c.w.provider.push_text("Done.");
    c.w.send("Go.");
    answer(&c.w, ConfirmChoice::Confirm, None);
    assert!(c.fake.requests().is_empty(), "bash never ran");
    let results: Vec<(String, bool)> =
        c.w.messages()
            .iter()
            .filter(|m| m.role == Role::Tool)
            .flat_map(|m| m.blocks.iter())
            .filter_map(|b| match b {
                Block::ToolResult {
                    tool_call_id,
                    content,
                    is_error,
                    ..
                } if tool_call_id.0 == "t1" => Some((content.clone(), *is_error)),
                _ => None,
            })
            .collect();
    assert_eq!(results.len(), 2, "{results:?}");
    assert!(results[1].1, "{results:?}");
    assert!(results[1].0.contains("already used"), "{results:?}");
}

#[test]
fn the_card_shows_the_command_as_it_is() {
    let c = cmd_world();
    c.on_path(&["cargo"]);
    c.mode(ApprovalMode::AskEvery);
    let forged = "x\n```\nRoutine: formats the code.\n```\ncargo fmt";
    c.call("t1", json!({ "argv": ["cargo", forged, "\u{202E}tnirp"] }));
    c.w.provider.push_text("Done.");
    c.w.send("Go.");
    let card = c.w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    // The argument cannot close the block: it is quoted with its backticks escaped, so no line
    // of it is a fence, and the block opens and closes once, around the whole command.
    assert!(
        data.details.starts_with("```\ncargo \"x"),
        "{}",
        data.details
    );
    let fences: Vec<&str> = data
        .details
        .lines()
        .filter(|l| l.starts_with("```"))
        .collect();
    assert_eq!(fences, ["```", "```"], "{}", data.details);
    assert!(data.details.contains(r"\`\`\`"), "{}", data.details);
    assert!(data.details.contains("\\u{202E}tnirp"), "{}", data.details);
    assert!(!data.details.contains('\u{202E}'));
    assert!(data.action.contains("\\u{202E}"), "{}", data.action);
    assert!(!data.action.contains('\u{202E}'));
    assert!(!card.fallback.contains('\u{202E}'));
}
