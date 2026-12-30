//! The `permission-refused` card: raised from the refusals a plugin tool call hit, once per
//! plugin, resource and target in a turn; answered without the turn waiting; **Allow once**
//! lent for the turn only; **Always allow** written into the grant; a file's **Reload**.

use super::{World, ask_input, world};
use crate::card::{Card, CardAnswer, CardBody, CardOutcome, CardStatus, QuestionAnswer};
use crate::conversation::TurnStatus;
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::ids::RunId;
use crate::message::{Block, Role};
use crate::plugin::activity::{Activity, ActivityInterface, ActivityOutcome, FileAccess};
use crate::plugin::added::PluginGrant;
use crate::plugin::fake::Reporter;
use crate::plugin::manifest::BackendKind;
use crate::plugin::mcp::ToolOutcome;
use crate::plugin::names::PluginId;
use crate::plugin::permissions::Permissions;
use crate::plugin::refused::{PermissionChoice, RefusedChoice, ReloadState};
use crate::provider::ToolSpec;
use crate::store::Store;
use crate::time::Timestamp;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

/// A world whose plugin `demo` is added, offers `fetch`, and reports its uses to the engine's
/// refusal desk while a call runs.
pub(super) fn refusing_world() -> World {
    refusing_world_logging(false)
}

/// [`refusing_world`], whose engine writes its grant entries to the world's sink when
/// `logging`.
pub(super) fn refusing_world_logging(logging: bool) -> World {
    let mut w = world();
    if logging {
        w.engine = w.restarted().with_activity_sink(w.sink.clone());
    }
    w.plugins.set_tools(vec![ToolSpec {
        name: "demo__fetch".into(),
        description: "Fetches.".into(),
        input_schema: json!({ "type": "object" }),
    }]);
    let desk = w.engine.refusal_desk();
    w.plugins
        .set_reporter(Reporter(Arc::new(move |a: &Activity| desk.report(a))));
    let grant = PluginGrant {
        plugin: PluginId::parse("demo").unwrap(),
        version: "1.0.0".into(),
        permissions: Permissions::default(),
        program_paths: BTreeMap::new(),
        program_checks: Vec::new(),
        backend: BackendKind::Wasm,
        component_sha256: Some("00".into()),
        pins_updates: true,
        added_at: Timestamp(0),
        allowed_tools: Default::default(),
        items: Default::default(),
        power: false,
        place: None,
    };
    block_on(w.store.set_added_plugins(&w.slug, vec![grant])).unwrap();
    w
}

pub(super) fn refused(w: &World, interface: ActivityInterface, target: &str) -> Activity {
    let mut a = Activity::one(
        w.slug.clone(),
        PluginId::parse("demo").unwrap(),
        interface,
        target.into(),
        ActivityOutcome::Refused,
        0,
        Some("not granted".into()),
    );
    a.not_granted = true;
    a.in_tool_call = true;
    if interface == ActivityInterface::Filesystem {
        a.access = Some(FileAccess::Write);
    }
    a
}

/// The plugin's own answer to a refused call.
pub(super) fn failed() -> ToolOutcome {
    ToolOutcome {
        content: "refused by the Papote sandbox: not granted".into(),
        is_error: true,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }
}

pub(super) fn refusal_cards(w: &World) -> Vec<Card> {
    w.cards()
        .into_iter()
        .filter(|c| matches!(c.body, CardBody::PermissionRefused(_)))
        .collect()
}

pub(super) fn answer(
    w: &World,
    card: &Card,
    choice: PermissionChoice,
) -> Result<Option<RunId>, EngineError> {
    let answer = CardAnswer::PermissionRefused { choice };
    block_on(w.engine.answer_card(&card.id, &answer))
}

pub(super) fn results(w: &World) -> Vec<(String, bool)> {
    w.messages()
        .iter()
        .flat_map(|m| m.blocks.clone())
        .filter_map(|b| match b {
            Block::ToolResult {
                content, is_error, ..
            } => Some((content, is_error)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_refused_call_raises_one_card_per_target_in_the_turn_and_does_not_wait() {
    let w = refusing_world();
    w.plugins.report_next(vec![refused(
        &w,
        ActivityInterface::Http,
        "https://h.org:443/a",
    )]);
    w.plugins.push(Ok(failed()));
    // The same host again, and a new one: one more card only.
    w.plugins.report_next(vec![
        refused(&w, ActivityInterface::Http, "https://h.org:443/b"),
        refused(&w, ActivityInterface::Process, "docker"),
    ]);
    w.plugins.push(Ok(failed()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider
        .push_tool_call("toolu_2", "demo__fetch", json!({}));
    w.provider.push_text("I could not fetch it.");
    let run = w.send("Fetch it.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed, "no wait");
    let results = results(&w);
    assert_eq!(
        results[0],
        (
            "refused by the sandbox: network https://h.org. The person has been asked; retry \
             only if you are told it is allowed."
                .to_owned(),
            true
        )
    );
    assert!(results[1].0.contains("program docker"), "{results:?}");
    let cards = refusal_cards(&w);
    assert_eq!(cards.len(), 2, "{cards:?}");
    let CardBody::PermissionRefused(first) = &cards[0].body else {
        unreachable!()
    };
    assert_eq!(first.refusal.target, "https://h.org");
    assert_eq!(first.tool.as_deref(), Some("demo.fetch"));
    assert!(first.allow_once);
    assert_eq!(cards[0].owner, "papote");
    assert_eq!(cards[0].status, Some(CardStatus::Pending));
    assert_eq!(cards[0].fallback, "demo was refused network https://h.org.");
    assert_eq!(
        cards[0].tool_call_id.as_ref().map(|c| c.0.as_str()),
        Some("toolu_1")
    );
    // A refusal outside the call's ticket (the call is over) raises nothing more.
    w.engine
        .refusal_desk()
        .report(&refused(&w, ActivityInterface::Http, "https://x.org:443/"));
    assert_eq!(refusal_cards(&w).len(), 2);
    // The next turn may show the same target again.
    w.plugins.report_next(vec![refused(
        &w,
        ActivityInterface::Http,
        "https://h.org:443/c",
    )]);
    w.plugins.push(Ok(failed()));
    w.provider
        .push_tool_call("toolu_3", "demo__fetch", json!({}));
    w.provider.push_text("Still refused.");
    w.send("Again.");
    assert_eq!(refusal_cards(&w).len(), 3);
}

#[test]
fn a_file_card_offers_always_allow_then_reload() {
    let w = refusing_world();
    w.plugins.report_next(vec![refused(
        &w,
        ActivityInterface::Filesystem,
        "/w/out/a.txt",
    )]);
    w.plugins.push(Ok(failed()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider.push_text("Refused.");
    w.send("Write it.");
    let card = refusal_cards(&w).remove(0);
    let CardBody::PermissionRefused(data) = &card.body else {
        unreachable!()
    };
    assert!(!data.allow_once);
    assert!(matches!(
        answer(&w, &card, PermissionChoice::AllowOnce),
        Err(EngineError::Invalid(_))
    ));
    assert!(matches!(
        answer(&w, &card, PermissionChoice::Reload),
        Err(EngineError::Conflict(_))
    ));
    assert_eq!(answer(&w, &card, PermissionChoice::AlwaysAllow), Ok(None));
    let grant = &block_on(w.store.added_plugins(&w.slug)).unwrap()[0];
    assert_eq!(grant.permissions.files.write, vec!["/w/out".to_owned()]);
    assert_eq!(w.plugins.added(&w.slug)[0], *grant, "the host was told");
    let outcome = |w: &World| match refusal_cards(w).remove(0).outcome {
        Some(CardOutcome::PermissionRefused(o)) => o,
        other => panic!("{other:?}"),
    };
    assert_eq!(outcome(&w).choice, RefusedChoice::AllowedAlways);
    assert_eq!(outcome(&w).reload, Some(ReloadState::Pending));
    assert!(matches!(
        answer(&w, &card, PermissionChoice::KeepRefused),
        Err(EngineError::Conflict(_))
    ));
    assert_eq!(answer(&w, &card, PermissionChoice::Reload), Ok(None));
    assert_eq!(w.plugins.restarts(), vec![(w.slug.clone(), "demo".into())]);
    assert_eq!(outcome(&w).reload, Some(ReloadState::Done));
    assert!(answer(&w, &card, PermissionChoice::Reload).is_err(), "once");
    // The next step gets the file's note, then the reload's.
    w.provider.push_text("Retrying.");
    w.send("Try again.");
    let request = w.provider.requests().pop().unwrap();
    let Some(Block::Text { text }) = request.messages.last().unwrap().blocks.last() else {
        panic!("{request:?}")
    };
    assert_eq!(
        text,
        "Allowed always: /w/out/a.txt. It applies once the person reloads the plugin.\n\
         The person reloaded demo: /w/out/a.txt is now allowed. You may retry."
    );
}

#[test]
fn allow_once_is_lent_for_the_turn_noted_and_withdrawn_at_its_end() {
    let w = refusing_world();
    w.plugins.set_programs(BTreeMap::from([(
        "docker".to_owned(),
        PathBuf::from("/usr/bin/docker"),
    )]));
    w.plugins.report_next(vec![
        refused(&w, ActivityInterface::Http, "https://h.org:443/a"),
        refused(&w, ActivityInterface::Process, "docker"),
        refused(&w, ActivityInterface::Secrets, "token"),
    ]);
    w.plugins.push(Ok(failed()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    // The turn then waits on a question, so the person answers while it lasts.
    w.provider
        .push_tool_call("toolu_2", "papote__ask", ask_input());
    let run = w.send("Fetch it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    for card in refusal_cards(&w) {
        assert_eq!(answer(&w, &card, PermissionChoice::AllowOnce), Ok(None));
    }
    // No call of the turn runs: the runner, shared by the workspace, is lent nothing yet.
    assert!(w.plugins.lent().is_empty());
    // The grant is unchanged.
    let grant = &block_on(w.store.added_plugins(&w.slug)).unwrap()[0];
    assert!(grant.permissions.network.is_empty());

    // The question is answered; the next step carries the notes, and retries.
    let question = w.pending_card();
    let reply = CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    let resumed = block_on(w.engine.answer_card(&question.id, &reply))
        .unwrap()
        .unwrap();
    let asked = w.provider.requests().len();
    w.plugins.push(Ok(fetched()));
    w.provider
        .push_tool_call("toolu_3", "demo__fetch", json!({}));
    w.provider.push_text("Done.");
    block_on(w.engine.drive(&resumed)).unwrap();
    // The retry of the card's turn is lent it while it runs.
    let (ws, plugin, _) = w.plugins.lent().first().cloned().unwrap();
    assert_eq!((ws, plugin.as_str()), (w.slug.clone(), "demo"));
    let lent = w.plugins.lent_at_calls().pop().unwrap();
    assert_eq!(lent.network, vec!["https://h.org".to_owned()]);
    assert_eq!(
        lent.programs.get("docker"),
        Some(&Some(PathBuf::from("/usr/bin/docker")))
    );
    assert_eq!(lent.secrets, vec!["token".to_owned()]);
    let request = w.provider.requests().swap_remove(asked);
    let last = request.messages.last().unwrap();
    assert_eq!(last.role, Role::Tool);
    let Some(Block::Text { text }) = last.blocks.last() else {
        panic!("{last:?}")
    };
    assert!(text.contains("Allowed once for this turn: https://h.org. You may retry."));
    assert!(text.contains("Allowed once for this turn: docker. You may retry."));
    assert!(text.contains("Allowed once for this turn: secret:demo/token. You may retry."));
    // The call ended: what it lent is withdrawn; so is it from the turn, now ended.
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let (_, _, after) = w.plugins.lent().pop().unwrap();
    assert!(after.is_empty(), "{after:?}");
    // A note is sent once.
    w.provider.push_text("Hi.");
    w.send("Hello.");
    let request = w.provider.requests().pop().unwrap();
    let text = format!("{:?}", request.messages.last().unwrap().blocks);
    assert!(!text.contains("Allowed once"), "{text}");
}

#[test]
fn after_the_turn_allow_once_is_refused_and_the_other_answers_are_noted() {
    let w = refusing_world();
    w.plugins.report_next(vec![
        refused(&w, ActivityInterface::Http, "https://h.org:443/"),
        refused(&w, ActivityInterface::Http, "https://k.org:443/"),
    ]);
    w.plugins.push(Ok(failed()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider.push_text("Refused.");
    w.send("Fetch.");
    let cards = refusal_cards(&w);
    assert!(matches!(
        answer(&w, &cards[0], PermissionChoice::AllowOnce),
        Err(EngineError::Conflict(_))
    ));
    assert!(w.plugins.lent().is_empty());
    assert_eq!(
        answer(&w, &cards[0], PermissionChoice::AlwaysAllow),
        Ok(None)
    );
    assert_eq!(
        answer(&w, &cards[1], PermissionChoice::KeepRefused),
        Ok(None)
    );
    let grant = &w.plugins.added(&w.slug)[0];
    assert_eq!(grant.permissions.network, vec!["https://h.org".to_owned()]);
    match &refusal_cards(&w)[1].outcome {
        Some(CardOutcome::PermissionRefused(o)) => {
            assert_eq!((o.choice, o.reload), (RefusedChoice::Refused, None));
        }
        other => panic!("{other:?}"),
    }
    // The next step, in the next turn, gets both notes after the person's message.
    w.provider.push_text("Retrying.");
    w.send("Try again.");
    let request = w.provider.requests().pop().unwrap();
    let last = request.messages.last().unwrap();
    assert_eq!(last.role, Role::User);
    let Some(Block::Text { text }) = last.blocks.last() else {
        panic!("{last:?}")
    };
    assert_eq!(text, "Allowed always: https://h.org.\nKept refused.");
}

pub(super) fn fetched() -> ToolOutcome {
    ToolOutcome {
        content: "Fetched.".into(),
        is_error: false,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }
}

pub(super) fn never_asks(w: &World) {
    let patch = crate::choice::ChoicePatch {
        approval_mode: Some(crate::choice::ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
}

#[test]
fn never_ask_lends_a_refused_program_to_the_conversation_and_runs_the_call_again() {
    let w = refusing_world_logging(true);
    w.plugins.set_programs(BTreeMap::from([(
        "docker".to_owned(),
        PathBuf::from("/usr/bin/docker"),
    )]));
    never_asks(&w);
    w.plugins
        .report_next(vec![refused(&w, ActivityInterface::Process, "docker")]);
    w.plugins.push(Ok(failed()));
    w.plugins.push(Ok(fetched()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider.push_text("Fetched.");
    w.send("Fetch it.");

    assert_eq!(results(&w), [("Fetched.".to_owned(), false)]);
    assert!(refusal_cards(&w).is_empty(), "no card");
    let lent = w.plugins.lent();
    assert_eq!(lent.len(), 2, "lent for the retry, withdrawn after it");
    assert_eq!(
        lent[0].2.programs.get("docker"),
        Some(&Some(PathBuf::from("/usr/bin/docker")))
    );
    assert!(lent[1].2.programs.is_empty());
    let grant = &block_on(w.store.added_plugins(&w.slug)).unwrap()[0];
    assert!(grant.permissions.programs.always.is_empty(), "no grant");
    let logged: Vec<_> = w
        .sink
        .activities()
        .into_iter()
        .filter(|a| a.reason.as_deref() == Some("programs.never-ask"))
        .collect();
    assert_eq!(logged.len(), 1);
    assert_eq!(logged[0].outcome, ActivityOutcome::Allowed);
    assert_eq!(logged[0].target, "docker");

    // A later turn of the conversation has it lent from the start, with no refusal.
    w.plugins.push(Ok(fetched()));
    w.provider
        .push_tool_call("toolu_2", "demo__fetch", json!({}));
    w.provider.push_text("Again.");
    w.send("Again.");
    assert!(!results(&w)[1].1);
    let lent = w.plugins.lent();
    assert_eq!(lent.len(), 4);
    assert!(lent[2].2.programs.contains_key("docker"));
}

#[test]
fn never_ask_with_a_program_not_found_is_a_clear_error_and_no_card() {
    let w = refusing_world();
    never_asks(&w);
    w.plugins
        .report_next(vec![refused(&w, ActivityInterface::Process, "docker")]);
    w.plugins.push(Ok(failed()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider.push_text("Missing.");
    w.send("Fetch it.");

    let results = results(&w);
    assert!(results[0].1);
    assert!(
        results[0].0.contains("program not found: docker"),
        "{results:?}"
    );
    assert!(refusal_cards(&w).is_empty());
}

/// A plugin that probes an optional program and deals with its absence itself keeps its
/// result: the program not found is the error only of a call that failed.
#[test]
fn never_ask_with_a_program_not_found_keeps_the_result_of_a_call_that_succeeded() {
    let w = refusing_world();
    never_asks(&w);
    w.plugins
        .report_next(vec![refused(&w, ActivityInterface::Process, "docker")]);
    w.plugins.push(Ok(fetched()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider.push_text("Done.");
    w.send("Fetch it.");

    assert_eq!(results(&w), [("Fetched.".to_owned(), false)]);
    assert!(refusal_cards(&w).is_empty(), "no card");
}
