//! `papote.run_trimmed` over the fake command ports: the tools offered, programs found on `PATH`
//! at run time, and what the conversation's level and its workspace's Always deny list answer
//! (spec: Approval levels per workspace › Cards). Papote keeps no grant of its own. The gate's
//! card and its three answers, the network and Stop: `command_gate`. The saved output, `rtk`:
//! `command_output`.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::approval_levels::{LevelScope, MemoryLevels};
use crate::card::Card;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::command::fake::FakeCommands;
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::permission_items::{Item, Rule, SizeCondition, State};
use crate::plugin::activity::{ActivityInterface, ActivityOutcome};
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

/// A world whose workspace has a folder and whose engine serves the command tools, with a level
/// store in memory (what **Always allow** and **Never** write).
pub(super) fn cmd_world() -> Cmd {
    let mut w = world();
    let fake = Arc::new(FakeCommands::default());
    w.engine = (w.restarted().with_commands(fake.ports()))
        .with_activity_sink(w.sink.clone())
        .with_levels(Arc::new(MemoryLevels::default()));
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
    /// Puts `programs` on `PATH`, each at `/bin/<name>`, where the command tool finds them.
    pub fn on_path(&self, programs: &[&str]) {
        self.w.plugins.set_programs(
            programs
                .iter()
                .map(|p| ((*p).to_owned(), PathBuf::from(format!("/bin/{p}"))))
                .collect(),
        );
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

    /// The workspace's own levels and Always deny list.
    pub fn scope(&self) -> LevelScope {
        LevelScope::Workspace(self.w.slug.clone())
    }

    /// The rules of the level `mode` in the workspace.
    pub fn rules(&self, mode: &ApprovalMode) -> Vec<Rule> {
        let view = block_on(self.w.engine.level_in(&self.scope(), mode)).unwrap();
        view.level.level.rules
    }

    /// The workspace's Always deny list, as written.
    pub fn always_deny(&self) -> Vec<String> {
        let items = block_on(self.w.engine.always_deny(&self.scope())).unwrap();
        items.iter().map(Item::to_string).collect()
    }

    /// Puts `rule` first in the level `mode` of the workspace.
    pub fn first_rule(&self, mode: &ApprovalMode, rule: Rule) {
        let scope = self.scope();
        let mut level = block_on(self.w.engine.level_in(&scope, mode))
            .unwrap()
            .level
            .level;
        level.rules.insert(0, rule);
        block_on(self.w.engine.save_level(&scope, level)).unwrap();
    }
}

pub(super) fn row(item: &str, state: State) -> Rule {
    Rule {
        item: Item::parse(item).unwrap(),
        size: SizeCondition::Any,
        state,
        once_a_turn: false,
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
fn a_program_found_on_path_runs_at_the_default_level_with_no_card_and_no_grant() {
    let c = cmd_world();
    c.on_path(&["cargo"]);
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Ran.");
    let run = c.w.send("Test it.");

    assert_eq!(c.w.turn(&run).status, TurnStatus::Completed);
    assert!(!result_of(&c.w, "t1").1);
    let ran = c.fake.requests();
    assert_eq!(ran.len(), 1);
    assert_eq!(ran[0].path, PathBuf::from("/bin/cargo"));
    assert_eq!(ran[0].program_dirs, [PathBuf::from("/bin")]);
    assert!(c.w.cards().is_empty(), "no card of any kind");
    let logged = c.fake.activities();
    assert_eq!(logged.len(), 1);
    assert_eq!(logged[0].outcome, ActivityOutcome::Allowed);
    assert_eq!(logged[0].reason, None);
    // Nothing was written: the level answered.
    assert!(c.always_deny().is_empty());
}

#[test]
fn a_program_found_nowhere_fails_with_no_card() {
    let c = cmd_world();
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Missing.");
    c.w.send("Test it.");

    assert_eq!(
        result_of(&c.w, "t1"),
        ("program not found: cargo".to_owned(), true)
    );
    assert!(c.fake.requests().is_empty());
    assert!(c.w.cards().is_empty());
}

#[test]
fn a_program_is_looked_for_at_each_call_and_path_keeps_those_already_run() {
    let c = cmd_world();
    c.w.plugins.set_programs(BTreeMap::from([
        ("cargo".to_owned(), PathBuf::from("/tools/cargo")),
        ("git".to_owned(), PathBuf::from("/usr/bin/git")),
    ]));
    c.call("t1", json!({ "argv": ["cargo", "build"] }));
    c.call("t2", json!({ "argv": ["git", "status"] }));
    c.w.provider.push_text("Ran.");
    c.w.send("Go.");
    let ran = c.fake.requests();
    assert_eq!(ran[1].path, PathBuf::from("/usr/bin/git"));
    assert_eq!(
        ran[1].program_dirs,
        [PathBuf::from("/usr/bin"), PathBuf::from("/tools")],
        "the program called first, then those already run"
    );

    // Gone from the machine: found nowhere now, whatever ran before.
    c.w.plugins.set_programs(BTreeMap::new());
    c.call("t3", json!({ "argv": ["cargo", "build"] }));
    c.w.provider.push_text("Missing.");
    c.w.send("Again.");
    assert_eq!(
        result_of(&c.w, "t3"),
        ("program not found: cargo".to_owned(), true)
    );
}

#[test]
fn a_level_that_denies_refuses_with_no_card_and_names_the_level() {
    let c = cmd_world();
    c.on_path(&["docker"]);
    c.first_rule(
        &ApprovalMode::ImportantOnly,
        row("program:docker", State::Deny),
    );
    c.call("t1", json!({ "argv": ["docker", "ps"] }));
    c.w.provider.push_text("Refused.");
    let run = c.w.send("List containers.");

    assert_eq!(c.w.turn(&run).status, TurnStatus::Completed, "no wait");
    assert_eq!(
        result_of(&c.w, "t1"),
        (
            "refused by the approval level Only most important of this workspace: \
             program:docker is not allowed here. Only the person can change it, in Settings › Agents & models › \
             Approval levels."
                .to_owned(),
            true
        )
    );
    assert!(c.fake.requests().is_empty(), "nothing ran");
    assert!(c.w.cards().is_empty());
    let refused = c.fake.activities();
    assert_eq!(refused.len(), 1, "the refusal is logged");
    assert!(refused[0].plugin.is_core());
    assert_eq!(refused[0].outcome, ActivityOutcome::Refused);
    assert_eq!(refused[0].interface, ActivityInterface::Process);
    assert!(!refused[0].not_granted, "no grant could cure it");
}

#[test]
fn always_deny_refuses_above_every_level_and_says_so() {
    let c = cmd_world();
    c.on_path(&["docker"]);
    c.mode(ApprovalMode::Never);
    let denied = vec![Item::parse("program:docker").unwrap()];
    block_on(c.w.engine.save_always_deny(&c.scope(), denied)).unwrap();
    c.call("t1", json!({ "argv": ["docker", "ps"] }));
    c.w.provider.push_text("Refused.");
    c.w.send("List containers.");

    let (text, is_error) = result_of(&c.w, "t1");
    assert!(is_error);
    assert_eq!(
        text,
        "refused by this workspace's Always deny list: program:docker. Only the person can \
         change it, in Settings › Agents & models › Approval levels."
    );
    assert!(c.fake.requests().is_empty());
    assert!(c.w.cards().is_empty());
}

#[test]
fn never_ask_runs_a_found_program_with_no_card() {
    let c = cmd_world();
    c.on_path(&["bash"]);
    c.mode(ApprovalMode::Never);
    c.call("t1", json!({ "argv": ["bash", "-c", "ls"] }));
    c.w.provider.push_text("Ran.");
    c.w.send("List.");
    assert!(!result_of(&c.w, "t1").1);
    assert_eq!(c.fake.requests().len(), 1);
    assert!(c.w.cards().is_empty());
}
