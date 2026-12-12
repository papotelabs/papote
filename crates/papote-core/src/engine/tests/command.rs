//! `papote.run_trimmed` over the fake command ports: the tools offered, the core's grant and its
//! `permission-refused` card (plugin `papote`), and the never-ask allowance. The saved output,
//! `rtk` and Settings: `command_output`. The gate, the network and Stop: `command_gate`.

use super::confirm_notify::result_of;
use super::{World, ask_input, world};
use crate::card::{Card, CardAnswer, QuestionAnswer};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::command::fake::FakeCommands;
use crate::command::grant::CoreGrant;
use crate::conversation::TurnStatus;
use crate::fakes::block_on;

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
                "tool": "papote.run_trimmed", "allowOnce": true, "size": "medium" })
    );
    let refused = c.fake.activities();
    assert_eq!(refused.len(), 2, "each refusal is logged");
    assert!(refused[0].plugin.is_core());
    assert_eq!(refused[0].outcome, ActivityOutcome::Refused);
    assert_eq!(refused[0].interface, ActivityInterface::Process);
}

#[test]
fn never_blocks_the_program_for_the_core_and_a_later_command_is_refused_with_no_card() {
    let c = cmd_world();
    c.call("t1", json!({ "argv": ["docker", "ps"] }));
    c.w.provider.push_text("Asked.");
    c.w.send("List containers.");
    let card = c.cards_of("permission-refused").remove(0);
    let answer = CardAnswer::PermissionRefused {
        choice: PermissionChoice::Never,
    };
    block_on(c.w.engine.answer_card(&card.id, &answer)).unwrap();
    let view = block_on(c.w.engine.core_grant(&c.w.slug)).unwrap();
    assert!(view.programs.is_empty());
    assert_eq!(view.blocked, ["program:docker"]);

    c.call("t2", json!({ "argv": ["docker", "ps"] }));
    c.w.provider.push_text("Blocked.");
    c.w.send("Again.");
    assert_eq!(c.cards_of("permission-refused").len(), 1, "no new card");
    let result = result_of(&c.w, "t2");
    assert!(
        result.0.contains("blocked by the person: program:docker"),
        "{result:?}"
    );
    assert!(result.1);

    // Settings lifts the block: a command asks again.
    let lift = crate::command::grant::CoreGrantChange {
        unblock: vec!["program:docker".into()],
        ..Default::default()
    };
    let view = block_on(c.w.engine.change_core_grant(&c.w.slug, &lift)).unwrap();
    assert!(view.blocked.is_empty());
    c.call("t3", json!({ "argv": ["docker", "ps"] }));
    c.w.provider.push_text("Asked again.");
    c.w.send("Once more.");
    assert_eq!(c.cards_of("permission-refused").len(), 2);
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
