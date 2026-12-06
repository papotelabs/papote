//! `papote.run_trimmed` and its two companions over the fake command ports: the core's grant
//! and its `permission-refused` card (plugin `papote`), the saved output and `rtk`, and
//! Settings changing the grant. The gate, the network and Stop: `command_gate`.

use super::confirm_notify::result_of;
use super::{World, ask_input, world};
use crate::card::{Card, CardAnswer, QuestionAnswer};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::command::fake::{FakeCommands, RunScript};
use crate::command::grant::CoreGrant;
use crate::command::runner::{CommandError, CommandFinished, CompactError};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::message::{Block, Role};
use crate::plugin::activity::{ActivityInterface, ActivityOutcome};
use crate::plugin::refused::PermissionChoice;
use crate::store::{ChangeSet, Store};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

pub(super) struct Cmd {
    pub w: World,
    pub fake: Arc<FakeCommands>,
    pub folder: PathBuf,
}

fn folder() -> PathBuf {
    std::env::temp_dir().join("papote-ws")
}

/// A world whose workspace has a folder and whose engine serves the command tools.
pub(super) fn cmd_world() -> Cmd {
    let mut w = world();
    let fake = Arc::new(FakeCommands::default());
    w.engine = (w.restarted().with_commands(fake.ports())).with_activity_sink(w.sink.clone());
    let mut ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    ws.folder = Some(folder().to_string_lossy().into_owned());
    block_on(w.store.commit(ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    }))
    .unwrap();
    Cmd {
        w,
        fake,
        folder: folder(),
    }
}

impl Cmd {
    pub fn grant(&self, programs: &[&str], network: &[&str]) {
        let mut g = CoreGrant::default();
        for p in programs {
            g.add_program(p, Some(PathBuf::from(format!("/bin/{p}"))))
                .unwrap();
        }
        for h in network {
            g.add_host(h).unwrap();
        }
        self.fake.grant(&self.w.slug, g);
    }

    pub fn call(&self, id: &str, input: Value) {
        self.w
            .provider
            .push_tool_call(id, "papote__run_trimmed", input);
    }

    pub fn mode(&self, mode: ApprovalMode) {
        let patch = ChoicePatch {
            approval_mode: Some(mode),
            ..Default::default()
        };
        block_on(self.w.engine.choose(&self.w.conv, &patch)).unwrap();
    }

    pub fn cards_of(&self, kind: &str) -> Vec<Card> {
        self.w
            .cards()
            .into_iter()
            .filter(|c| c.kind() == kind)
            .collect()
    }
}

fn meta_of(w: &World, id: &str) -> Option<Value> {
    w.messages()
        .iter()
        .filter(|m| m.role == Role::Tool)
        .flat_map(|m| m.blocks.iter())
        .find_map(|b| match b {
            Block::ToolResult {
                tool_call_id,
                command,
                ..
            } if tool_call_id.0 == id => Some(serde_json::to_value(command).unwrap()),
            _ => None,
        })
}

#[test]
fn the_tools_are_offered_in_a_workspace_with_command_ports_only() {
    let c = cmd_world();
    c.w.provider.push_text("Hi.");
    c.w.send("Hello.");
    let names: Vec<String> = c.w.provider.requests()[0]
        .tools
        .iter()
        .map(|t| t.name.clone())
        .collect();
    for t in [
        "papote__run_trimmed",
        "papote__trim_log",
        "papote__read_output",
    ] {
        assert!(names.contains(&t.to_owned()), "{t} in {names:?}");
    }
    let plain = world();
    plain.provider.push_text("Hi.");
    plain.send("Hello.");
    let tools = &plain.provider.requests()[0].tools;
    assert!(tools.iter().all(|t| !t.name.contains("run_trimmed")));
}

#[test]
fn a_program_not_granted_fails_at_once_and_raises_the_card_for_papote() {
    let c = cmd_world();
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.call("t2", json!({ "argv": ["cargo", "build"] }));
    c.w.provider.push_text("Asked.");
    let run = c.w.send("Test it.");

    assert_eq!(c.w.turn(&run).status, TurnStatus::Completed, "no wait");
    let (text, is_error) = result_of(&c.w, "t1");
    assert!(is_error);
    assert_eq!(
        text,
        "refused by the sandbox: program cargo. The person has been asked; retry only if you \
         are told it is allowed."
    );
    assert!(c.fake.requests().is_empty(), "nothing ran");
    let cards = c.cards_of("permission-refused");
    assert_eq!(cards.len(), 1, "once per target per turn");
    let data = serde_json::to_value(&cards[0]).unwrap()["data"].clone();
    assert_eq!(
        data,
        json!({ "plugin": "papote", "resource": "program", "target": "cargo",
                "tool": "papote.run_trimmed", "allowOnce": true })
    );
    let refused = c.fake.activities();
    assert_eq!(refused.len(), 2, "each refusal is logged");
    assert!(refused[0].plugin.is_core());
    assert_eq!(refused[0].outcome, ActivityOutcome::Refused);
    assert_eq!(refused[0].interface, ActivityInterface::Process);
}

#[test]
fn always_allow_writes_the_core_grant_with_the_path_found() {
    let c = cmd_world();
    c.w.plugins.set_programs(BTreeMap::from([(
        "cargo".to_owned(),
        PathBuf::from("/tools/cargo"),
    )]));
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Asked.");
    c.w.send("Test it.");
    let card = c.cards_of("permission-refused").remove(0);
    let answer = CardAnswer::PermissionRefused {
        choice: PermissionChoice::AlwaysAllow,
    };
    block_on(c.w.engine.answer_card(&card.id, &answer)).unwrap();

    let view = block_on(c.w.engine.core_grant(&c.w.slug)).unwrap();
    assert_eq!(view.programs.len(), 1);
    assert_eq!(view.programs[0].name, "cargo");
    assert_eq!(
        view.programs[0].path.as_deref(),
        Some(PathBuf::from("/tools/cargo").to_string_lossy().as_ref())
    );
    assert!(c.w.plugins.added(&c.w.slug).is_empty(), "no plugin row");
    let logged = c.w.sink.activities();
    assert_eq!(logged.len(), 1);
    assert_eq!(logged[0].plugin.as_str(), "papote");
    assert_eq!(
        (logged[0].target.as_str(), logged[0].reason.as_deref()),
        ("cargo", Some("programs.always"))
    );
    assert_eq!(
        logged[0].outcome,
        crate::plugin::activity::ActivityOutcome::Allowed
    );

    c.call("t2", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Ran.");
    c.w.send("Again.");
    let ran = c.fake.requests();
    assert_eq!(ran.len(), 1);
    assert_eq!(ran[0].path, PathBuf::from("/tools/cargo"));
    assert_eq!(ran[0].program_dirs, [PathBuf::from("/tools")]);
    let first = c.w.provider.requests()[2].messages.clone();
    let sent = serde_json::to_string(&first).unwrap();
    assert!(sent.contains("Allowed always: cargo."), "{sent}");
}

#[test]
fn allow_once_lends_the_program_for_the_rest_of_the_turn() {
    let c = cmd_world();
    c.w.plugins.set_programs(BTreeMap::from([(
        "cargo".to_owned(),
        PathBuf::from("/tools/cargo"),
    )]));
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider
        .push_tool_call("q1", "papote__ask", ask_input());
    c.call("t2", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Done.");
    let run = c.w.send("Test it.");
    assert_eq!(c.w.turn(&run).status, TurnStatus::Waiting);

    let refused = c.cards_of("permission-refused").remove(0);
    let once = CardAnswer::PermissionRefused {
        choice: PermissionChoice::AllowOnce,
    };
    block_on(c.w.engine.answer_card(&refused.id, &once)).unwrap();
    let question = c.w.pending_card();
    let answer = CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
        }],
    };
    block_on(c.w.engine.answer_card(&question.id, &answer)).unwrap();
    block_on(c.w.engine.drive(&run)).unwrap();

    assert!(!result_of(&c.w, "t2").1);
    assert_eq!(c.fake.requests()[0].path, PathBuf::from("/tools/cargo"));
    let grant = block_on(c.w.engine.core_grant(&c.w.slug)).unwrap();
    assert!(grant.programs.is_empty(), "only lent, not granted");

    // The next turn has it no more.
    c.call("t3", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Refused again.");
    c.w.send("Again.");
    assert!(result_of(&c.w, "t3").1);
    assert_eq!(c.fake.requests().len(), 1);
}

fn found(c: &Cmd, program: &str) {
    c.w.plugins.set_programs(BTreeMap::from([(
        program.to_owned(),
        PathBuf::from(format!("/tools/{program}")),
    )]));
}

#[test]
fn never_ask_runs_an_ungranted_program_with_no_card_and_no_grant() {
    let c = cmd_world();
    found(&c, "cargo");
    c.mode(ApprovalMode::Never);
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Ran.");
    let run = c.w.send("Test it.");

    assert_eq!(c.w.turn(&run).status, TurnStatus::Completed);
    assert!(!result_of(&c.w, "t1").1);
    let ran = c.fake.requests();
    assert_eq!(ran.len(), 1);
    assert_eq!(ran[0].path, PathBuf::from("/tools/cargo"));
    assert!(c.cards_of("permission-refused").is_empty());
    let grant = block_on(c.w.engine.core_grant(&c.w.slug)).unwrap();
    assert!(grant.programs.is_empty(), "never written to the grant");
    let logged = c.fake.activities();
    assert_eq!(logged.len(), 1);
    assert_eq!(logged[0].outcome, ActivityOutcome::Allowed);
    assert_eq!(logged[0].target, "cargo");
    assert_eq!(logged[0].reason.as_deref(), Some("programs.never-ask"));
}

#[test]
fn never_ask_still_needs_the_program_to_be_found() {
    let c = cmd_world();
    c.mode(ApprovalMode::Never);
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Missing.");
    c.w.send("Test it.");

    let (text, is_error) = result_of(&c.w, "t1");
    assert!(is_error);
    assert_eq!(text, "program not found: cargo");
    assert!(c.fake.requests().is_empty());
    assert!(c.cards_of("permission-refused").is_empty());
}

#[test]
fn the_never_ask_allowance_lasts_the_conversation_but_not_another_one() {
    let c = cmd_world();
    found(&c, "cargo");
    c.mode(ApprovalMode::Never);
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Ran.");
    c.w.send("Test it.");
    assert_eq!(c.fake.requests().len(), 1);

    // A later turn of the conversation runs it again, even if it can no longer be found.
    c.w.plugins.set_programs(BTreeMap::new());
    c.call("t2", json!({ "argv": ["cargo", "build"] }));
    c.w.provider.push_text("Ran again.");
    c.w.send("Again.");
    assert!(!result_of(&c.w, "t2").1);
    assert_eq!(c.fake.requests().len(), 2);
    assert_eq!(c.fake.requests()[1].path, PathBuf::from("/tools/cargo"));

    // Back to the default mode, the allowance is not honoured.
    c.mode(ApprovalMode::ImportantOnly);
    c.call("t3", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Refused.");
    c.w.send("Once more.");
    assert!(result_of(&c.w, "t3").1);
    assert_eq!(c.fake.requests().len(), 2);
    assert_eq!(c.cards_of("permission-refused").len(), 1);

    // Another conversation that never asks has nothing lent: it looks the program up itself.
    let other = block_on(
        c.w.engine
            .create_conversation(Some(&c.w.slug), &Default::default()),
    )
    .unwrap()
    .id;
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(c.w.engine.choose(&other, &patch)).unwrap();
    c.w.provider
        .push_tool_call("t4", "papote__run_trimmed", json!({ "argv": ["cargo"] }));
    c.w.provider.push_text("Missing.");
    let run = block_on(c.w.engine.send(&other, "Hi.")).unwrap();
    block_on(c.w.engine.drive(&run)).unwrap();
    assert_eq!(c.fake.requests().len(), 2, "nothing ran there");
    let sent = serde_json::to_string(&block_on(c.w.store.messages(&other)).unwrap()).unwrap();
    assert!(sent.contains("program not found: cargo"), "{sent}");
}

#[test]
fn the_output_is_saved_first_then_compacted_and_read_back() {
    let c = cmd_world();
    c.grant(&["cargo"], &[]);
    let raw: String = (1..=212).map(|n| format!("line {n}\n")).collect();
    c.fake.push_exit(1, &raw);
    c.fake.set_rtk(Ok("FAILED a\n".repeat(18)));
    c.call("t1", json!({ "argv": ["cargo", "test"], "cwd": "crates" }));
    c.w.provider.push_tool_call(
        "r1",
        "papote__read_output",
        json!({ "output": "out_1", "from": 211, "to": 400 }),
    );
    c.w.provider.push_tool_call(
        "l1",
        "papote__trim_log",
        json!({ "output": "out_1", "maxLines": 3 }),
    );
    c.w.provider.push_text("Two tests fail.");
    c.w.send("Test it.");

    let (text, is_error) = result_of(&c.w, "t1");
    assert!(!is_error, "a non-zero exit is not an error");
    assert!(
        text.starts_with(
            "[compacted: 212 → 18 lines, 194 left out · exit code 1 · output out_1]\nFAILED a"
        ),
        "{text}"
    );
    assert_eq!(
        meta_of(&c.w, "t1").unwrap(),
        json!({ "argv": ["cargo", "test"], "exitCode": 1, "output": "out_1" })
    );
    assert_eq!(
        c.fake.outputs()[0].text,
        raw,
        "the raw output is kept whole"
    );
    assert_eq!(c.fake.compacted()[0].0, "cargo-test");
    let req = &c.fake.requests()[0];
    assert_eq!(req.cwd, c.folder.join("crates"));
    assert_eq!(req.args, ["test"]);
    assert_eq!(
        result_of(&c.w, "r1"),
        ("211: line 211\n212: line 212".into(), false)
    );
    assert_eq!(
        result_of(&c.w, "l1"),
        ("No error lines found in 212 lines.".into(), false)
    );
}

#[test]
fn without_rtk_the_raw_output_is_shown_and_marked() {
    let c = cmd_world();
    c.grant(&["cargo"], &[]);
    c.fake.push_exit(0, "a\nb\n");
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Fine.");
    c.w.send("Test it.");
    assert_eq!(
        result_of(&c.w, "t1"),
        (
            "[not compacted: rtk unavailable (not bundled) · exit code 0 · 2 lines · output \
             out_1]\na\nb"
                .into(),
            false
        )
    );
    // A crash of rtk, or raw asked, likewise.
    c.fake.set_rtk(Err(CompactError::Failed("exit 101".into())));
    c.fake.push_exit(0, "a\n");
    c.fake.push_exit(0, "a\n");
    c.call("t2", json!({ "argv": ["cargo", "test"] }));
    c.call("t3", json!({ "argv": ["cargo", "test"], "raw": true }));
    c.w.provider.push_text("Fine.");
    c.w.send("Again.");
    assert!(
        result_of(&c.w, "t2")
            .0
            .starts_with("[not compacted: rtk failed (exit 101)")
    );
    assert!(
        result_of(&c.w, "t3")
            .0
            .starts_with("[not compacted: raw output asked")
    );
}

#[test]
fn what_stops_a_program_running_is_an_error() {
    let c = cmd_world();
    c.grant(&["cargo"], &[]);
    c.fake.push(RunScript::Ends(Ok(CommandFinished {
        exit_code: None,
        timed_out: true,
        stdout: "half\n".into(),
        ..Default::default()
    })));
    c.fake
        .push(RunScript::Ends(Err(CommandError::ProgramMissing {
            name: "cargo".into(),
            path: "/bin/cargo".into(),
        })));
    c.call(
        "t1",
        json!({ "argv": ["cargo", "build"], "timeoutSeconds": 5 }),
    );
    c.call("t2", json!({ "argv": ["cargo", "build"] }));
    c.call("t3", json!({ "argv": ["cargo"], "cwd": "../elsewhere" }));
    c.w.provider.push_text("Hm.");
    c.w.send("Build.");

    let (text, err) = result_of(&c.w, "t1");
    assert!(err && text.starts_with("[timed out after 5 s"), "{text}");
    assert_eq!(meta_of(&c.w, "t1").unwrap()["exitCode"], Value::Null);
    assert_eq!(
        c.fake.outputs()[0].text,
        "half\n",
        "the partial output is kept"
    );
    assert_eq!(
        result_of(&c.w, "t2"),
        (
            "program-missing: cargo is no longer at /bin/cargo".into(),
            true
        )
    );
    assert!(result_of(&c.w, "t3").0.starts_with("bad cwd"));
    assert_eq!(c.fake.requests().len(), 2);
}

#[test]
fn settings_change_the_core_grant_and_refuse_bad_entries_whole() {
    let c = cmd_world();
    c.w.plugins.set_programs(BTreeMap::from([(
        "pnpm".to_owned(),
        PathBuf::from("/tools/pnpm"),
    )]));
    let change = crate::command::grant::CoreGrantChange {
        add_programs: vec!["pnpm".into(), "nowhere".into()],
        add_network: vec!["https://registry.npmjs.org".into()],
        ..Default::default()
    };
    let view = block_on(c.w.engine.change_core_grant(&c.w.slug, &change)).unwrap();
    assert_eq!(view.programs.len(), 2);
    assert_eq!(view.programs[1].path, None);
    let bad = crate::command::grant::CoreGrantChange {
        add_programs: vec!["/bin/sh".into()],
        remove_network: vec!["https://registry.npmjs.org".into()],
        ..Default::default()
    };
    assert!(block_on(c.w.engine.change_core_grant(&c.w.slug, &bad)).is_err());
    let view = block_on(c.w.engine.core_grant(&c.w.slug)).unwrap();
    assert_eq!(view.network, ["https://registry.npmjs.org"]);

    // A granted name found nowhere: not found, nothing runs.
    c.call("t1", json!({ "argv": ["nowhere"] }));
    c.w.provider.push_text("Hm.");
    c.w.send("Go.");
    assert_eq!(
        result_of(&c.w, "t1"),
        ("program not found: nowhere".into(), true)
    );
}

#[test]
fn the_panel_reads_a_saved_output_by_page() {
    let c = cmd_world();
    c.grant(&["cargo"], &[]);
    c.fake.push_exit(0, "a\nb\nc\n");
    c.call("t1", json!({ "argv": ["cargo", "build"] }));
    c.w.provider.push_text("Built.");
    c.w.send("Build.");
    let id = crate::command::output::OutputId::parse("out_1").unwrap();
    let page = block_on(c.w.engine.read_output(&c.w.conv, &id, Some(2), None)).unwrap();
    assert_eq!((page.total_lines, page.from, page.to), (3, 2, 3));
    assert_eq!(page.text, "b\nc");
    let missing = crate::command::output::OutputId::parse("out_9").unwrap();
    assert!(block_on(c.w.engine.read_output(&c.w.conv, &missing, None, None)).is_err());
}

#[test]
fn an_empty_output_read_from_a_huge_line_is_an_empty_page() {
    let c = cmd_world();
    c.grant(&["cargo"], &[]);
    c.fake.push_exit(0, "");
    c.call("t1", json!({ "argv": ["cargo", "build"] }));
    c.w.provider.push_text("Built.");
    c.w.send("Build.");
    let id = crate::command::output::OutputId::parse("out_1").unwrap();
    let page = block_on(c.w.engine.read_output(&c.w.conv, &id, Some(u64::MAX), None)).unwrap();
    assert_eq!((page.total_lines, page.to), (0, 0));
    assert_eq!(page.text, "");
}

#[test]
fn trim_log_reads_a_path_through_the_runner_with_the_workspace_folder() {
    let c = cmd_world();
    c.fake
        .put_file(c.folder.join("ci.log"), "compiling\nerror: it broke\ndone");
    c.w.provider
        .push_tool_call("l1", "papote__trim_log", json!({ "path": "ci.log" }));
    c.w.provider
        .push_tool_call("l2", "papote__trim_log", json!({ "path": "../x.log" }));
    c.w.provider.push_text("It broke.");
    c.w.send("Read the CI log.");
    // The fake refuses a path outside the root it is given: the engine gave the workspace's.
    let (text, is_error) = result_of(&c.w, "l1");
    assert!(!is_error, "{text}");
    assert!(text.contains("error: it broke"), "{text}");
    assert!(result_of(&c.w, "l2").1, "outside the folder");
}
