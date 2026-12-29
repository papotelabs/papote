//! The terminal gate judges the program a held `terminal.create` would run, and the Always deny
//! list, as the run gate does: a Deny refuses with no card, a program the level lets through
//! opens with no card. A run again after a hold lets through only the request that was judged,
//! a stop is judged as a stop, and a name no level can judge never shows a card on Never ask.

use super::World;
use super::confirm_notify::result_of;
use super::run_gate::{runner_world_in, verdicts};
use super::run_gate_program::denying;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::plugin::added::Found;
use crate::plugin::fake::DuringCall;
use crate::plugin::hold_desk::HoldVerdict;
use crate::plugin::manifest::parse;
use crate::plugin::mcp::ToolOutcome;
use crate::plugin::run::RunAction;
use crate::plugin::terminal::CreateHold;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

type Seen = Arc<Mutex<Vec<(String, HoldVerdict)>>>;

/// The Terminal plugin in `w`, set to `mode`, whose one `create_session` call asks the desk to
/// open `programs[n]` on its `n`th run (the last one after that); what the desk answered.
fn terminal_in(w: World, mode: ApprovalMode, programs: &[&str]) -> (World, Seen) {
    let m = parse(
        &json!({ "id": "terminal", "name": "Terminal", "version": "0.1.0", "api": 1,
            "tools": ["create_session"] })
        .to_string(),
    )
    .unwrap();
    w.plugins.set_found(Found {
        valid: vec![m],
        refused: Default::default(),
    });
    let patch = ChoicePatch {
        approval_mode: Some(mode),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    let desk = w.engine.terminal_desk();
    let seen = Seen::default();
    let said = seen.clone();
    let programs: Vec<String> = programs.iter().map(|p| (*p).to_owned()).collect();
    let runs = AtomicUsize::new(0);
    w.plugins
        .set_during_call(DuringCall(Arc::new(move |conv, plugin, _tool| {
            let n = runs.fetch_add(1, Ordering::SeqCst).min(programs.len() - 1);
            let hold = CreateHold {
                profile: "p".into(),
                profile_name: "P".into(),
                argv: vec![programs[n].clone(), "-x".into()],
                cwd: "C:\\work".into(),
            };
            let verdict = desk.ask(conv, plugin, hold);
            said.lock().unwrap().push((programs[n].clone(), verdict));
        })));
    for i in 0..4 {
        w.plugins.push(Ok(ToolOutcome {
            content: format!("session t_{i}"),
            is_error: false,
            card: None,
            secret_store_locked: false,
            images: Vec::new(),
        }));
    }
    w.provider
        .push_tool_call("toolu_1", "terminal__create_session", json!({}));
    w.provider.push_text("Done.");
    (w, seen)
}

fn seen(s: &Seen) -> Vec<(String, HoldVerdict)> {
    s.lock().unwrap().clone()
}

fn pair(program: &str, verdict: HoldVerdict) -> (String, HoldVerdict) {
    (program.to_owned(), verdict)
}

#[test]
fn a_terminal_of_a_program_on_the_always_deny_list_is_refused_with_no_card() {
    let (w, s) = terminal_in(
        denying(&["program:pwsh"]),
        ApprovalMode::Never,
        &["pwsh.exe"],
    );
    let run = w.send("Open a shell.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(
        seen(&s),
        [pair("pwsh.exe", HoldVerdict::Held)],
        "not run again"
    );
    assert!(w.cards().is_empty(), "no card: {:?}", w.cards());
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(
        is_error && text.contains("program:pwsh") && text.contains("Always deny"),
        "{text}"
    );
}

#[test]
fn a_terminal_of_a_program_the_level_allows_opens_with_no_card() {
    let (w, s) = terminal_in(
        denying(&["program:docker"]),
        ApprovalMode::Never,
        &["pwsh.exe"],
    );
    let run = w.send("Open a shell.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(
        seen(&s),
        [
            pair("pwsh.exe", HoldVerdict::Held),
            pair("pwsh.exe", HoldVerdict::Go)
        ]
    );
    assert!(w.cards().is_empty(), "no card: {:?}", w.cards());
    assert_eq!(result_of(&w, "toolu_1"), ("session t_1".to_owned(), false));
}

#[test]
fn a_run_again_that_asks_for_another_program_is_judged_too() {
    // Judged on `pwsh`, the plugin asks for `docker` on its run again: held and refused.
    let (w, s) = terminal_in(
        denying(&["program:docker"]),
        ApprovalMode::Never,
        &["pwsh.exe", "docker"],
    );
    let run = w.send("Open a shell.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(
        seen(&s),
        [
            pair("pwsh.exe", HoldVerdict::Held),
            pair("docker", HoldVerdict::Held)
        ]
    );
    assert!(w.cards().is_empty(), "no card: {:?}", w.cards());
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error && text.contains("program:docker"), "{text}");
}

#[test]
fn a_program_name_no_level_can_judge_shows_no_card_on_never_ask() {
    let (w, s) = terminal_in(
        denying(&["program:docker"]),
        ApprovalMode::Never,
        &["my tool.exe"],
    );
    let run = w.send("Open a shell.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(seen(&s), [pair("my tool.exe", HoldVerdict::Held)]);
    assert!(w.cards().is_empty(), "no card: {:?}", w.cards());
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error && text.contains("cannot be judged"), "{text}");
}

#[test]
fn a_stop_is_judged_as_a_stop_not_as_a_shell() {
    // A shell denied says nothing of stopping a run.
    let (w, v) = runner_world_in(
        denying(&["program:bash"]),
        ApprovalMode::Never,
        1,
        RunAction::Stop,
    );
    let run = w.send("Stop dev.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(verdicts(&v), [HoldVerdict::Held, HoldVerdict::Go]);
    assert!(w.cards().is_empty(), "no card: {:?}", w.cards());
    assert_eq!(result_of(&w, "toolu_1"), ("run x_1".to_owned(), false));
}
