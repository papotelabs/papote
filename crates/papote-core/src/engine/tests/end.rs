//! End actions of `conversation.workingFolder`: `end_plan` asks the filler that made the folder
//! and changes nothing; `end_conversation` holds the conversation, checks its state, calls the
//! filler's `end`, then clears the folder and ends the conversation, or leaves it as it was.

use super::working_folder::{add_plugins, grant, made, set_folder};
use super::{World, world};
use crate::conversation::ConversationState;
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::plugin::PluginError;
use crate::plugin::added::Found;
use crate::plugin::manifest::{Manifest, parse};
use crate::plugin::working_folder_end::END_TIMEOUT;
use crate::store::Store;
use serde_json::{Value, json};

pub(super) fn ending_manifest(id: &str) -> Manifest {
    let m = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "plugin.wasm" },
        "contribute": { "conversation.workingFolder": [{ "handler": "worktree", "end": [
            { "id": "discard", "title": "End and discard", "danger": true },
            { "id": "merge", "title": "End and merge into the current branch" },
        ] }] } });
    parse(&m.to_string()).unwrap()
}

/// A conversation of `dev` whose folder `.papote/work/a` the filler `wt` made on its first
/// turn, now on the person's turn.
pub(super) fn with_folder() -> World {
    let mut w = world();
    set_folder(&w);
    add_plugins(&w, &[("wt", true)]);
    w.plugins.set_found(Found {
        valid: vec![ending_manifest("wt")],
        refused: Default::default(),
    });
    w.conv = block_on(w.engine.create_conversation_with(
        Some(&w.slug),
        &Default::default(),
        Some(true),
    ))
    .unwrap()
    .id;
    w.plugins
        .answer_method("wt", "worktree.create", Ok(made(".papote/work/a")));
    w.provider.push_text("done");
    w.send("Fix it.");
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
    w
}

pub(super) fn calls_of(w: &World, method: &str) -> Vec<Value> {
    w.plugins
        .handler_calls()
        .into_iter()
        .filter(|(_, m, _)| m == method)
        .map(|(_, _, args)| args)
        .collect()
}

#[test]
fn the_plan_comes_from_the_filler_and_changes_nothing() {
    let w = with_folder();
    let plan = json!({ "summary": "Removes `papote/a` and **2 commits**.",
        "options": [{ "id": "understand", "title": "I understand", "kind": "check",
                     "value": false, "required": true }] });
    w.plugins.answer_method("wt", "worktree.endPlan", Ok(plan));
    let options = json!({ "understand": true });
    let got = block_on(w.engine.end_plan(&w.conv, "discard", Some(&options))).unwrap();
    assert_eq!(got.summary, "Removes `papote/a` and **2 commits**.");
    assert_eq!(got.options[0].id, "understand");
    assert_eq!(
        calls_of(&w, "worktree.endPlan"),
        [
            json!({ "conversation": w.conv, "path": ".papote/work/a", "action": "discard",
                 "options": { "understand": true } })
        ]
    );
    let conv = w.conversation();
    assert_eq!(conv.state, ConversationState::YourTurn);
    assert!(conv.working_folder.is_some());

    // A filler out of shape, or failing, is a plugin error.
    w.plugins
        .answer_method("wt", "worktree.endPlan", Ok(json!({ "options": 3 })));
    let bad = block_on(w.engine.end_plan(&w.conv, "discard", None));
    assert!(
        matches!(bad, Err(EngineError::Plugin(PluginError::Protocol(_)))),
        "{bad:?}"
    );
}

#[test]
fn an_end_that_removed_the_folder_clears_it_and_ends_the_conversation() {
    let w = with_folder();
    w.plugins.answer_method(
        "wt",
        "worktree.end",
        Ok(
            json!({ "ok": true, "removed": true, "message": "Merged into develop",
                   "link": { "title": "Pull request #7", "url": "https://example.com/pr/7" } }),
        ),
    );
    let before = w.sink.ops().len();
    let (conv, done) = block_on(w.engine.end_conversation(&w.conv, "merge", None)).unwrap();
    assert_eq!(done.message.as_deref(), Some("Merged into develop"));
    assert_eq!(
        done.link.map(|l| l.url).as_deref(),
        Some("https://example.com/pr/7")
    );
    assert_eq!(conv.state, ConversationState::Ended);
    assert_eq!(conv.working_folder, None);
    assert!(
        conv.own_working_folder,
        "kept, so a reopen makes a new folder"
    );
    let saved = block_on(w.store.conversation(&w.conv)).unwrap().unwrap();
    assert_eq!(saved, conv);
    assert!(w.sink.ops().len() > before, "published");
    assert_eq!(
        calls_of(&w, "worktree.end"),
        [
            json!({ "conversation": w.conv, "path": ".papote/work/a", "action": "merge",
                 "options": {} })
        ]
    );
    assert!(
        w.plugins
            .handler_timeouts()
            .contains(&("worktree.end".to_owned(), END_TIMEOUT))
    );

    // Reopened, the next turn makes a new folder: the session forgot the old one.
    block_on(w.engine.set_state(&w.conv, ConversationState::YourTurn)).unwrap();
    w.plugins
        .answer_method("wt", "worktree.create", Ok(made(".papote/work/a-2")));
    w.provider.push_text("again");
    w.send("More.");
    assert_eq!(calls_of(&w, "worktree.create").len(), 2);
    assert_eq!(
        w.conversation().working_folder.map(|f| f.path),
        Some(".papote/work/a-2".into())
    );
}

#[test]
fn an_end_that_kept_the_folder_ends_the_conversation_with_it() {
    let w = with_folder();
    block_on(w.engine.set_state(&w.conv, ConversationState::Done)).unwrap();
    w.plugins.answer_method(
        "wt",
        "worktree.end",
        Ok(json!({ "ok": true, "removed": false })),
    );
    let (conv, _) = block_on(w.engine.end_conversation(&w.conv, "merge", None)).unwrap();
    assert_eq!(conv.state, ConversationState::Ended);
    assert_eq!(
        conv.working_folder.map(|f| f.path),
        Some(".papote/work/a".into())
    );
}

#[test]
fn a_refused_failed_or_timed_out_end_leaves_the_conversation_as_it_was() {
    let refusals = [
        (
            Ok(json!({ "ok": false, "reason": "conflicts", "message": "src/a.rs" })),
            "conflicts",
        ),
        (Err(PluginError::Timeout("end".into())), "timeout"),
        (Err(PluginError::Unavailable("exited".into())), "failed"),
        (Ok(json!({ "ok": true })), "failed"),
    ];
    for (answer, reason) in refusals {
        let w = with_folder();
        let before = w.conversation();
        w.plugins.answer_method("wt", "worktree.end", answer);
        let err = block_on(w.engine.end_conversation(&w.conv, "discard", None)).unwrap_err();
        let EngineError::EndRefused(refusal) = err else {
            panic!("{reason}: {err:?}");
        };
        assert_eq!(refusal.reason, reason);
        assert_eq!(w.conversation(), before, "{reason}");
    }
}

#[test]
fn only_a_conversation_on_the_person_s_turn_ends_and_only_with_a_declared_action() {
    let w = with_folder();
    let end = |action: &str| block_on(w.engine.end_conversation(&w.conv, action, None));
    let invalid = |r: Result<_, EngineError>| matches!(r, Err(EngineError::Invalid(_)));
    assert!(invalid(end("push")), "not declared");
    assert!(invalid(end("")));
    let bad_options = json!({ "how": 3 });
    let r = block_on(
        w.engine
            .end_conversation(&w.conv, "merge", Some(&bad_options)),
    );
    assert!(invalid(r));
    assert!(
        calls_of(&w, "worktree.end").is_empty(),
        "the filler was never asked"
    );

    block_on(w.engine.set_state(&w.conv, ConversationState::Ended)).unwrap();
    assert!(matches!(end("merge"), Err(EngineError::Ended)));

    // Held by another action: busy.
    block_on(w.engine.set_state(&w.conv, ConversationState::YourTurn)).unwrap();
    let hold = w.engine.hold(&w.conv).unwrap();
    assert!(matches!(end("merge"), Err(EngineError::Busy)));
    drop(hold);
    assert!(calls_of(&w, "worktree.end").is_empty());

    // Unknown conversation.
    let unknown = crate::ids::ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap();
    let r = block_on(w.engine.end_plan(&unknown, "merge", None));
    assert!(matches!(r, Err(EngineError::NotFound { .. })), "{r:?}");
}

#[test]
fn a_conversation_waiting_on_a_card_does_not_end() {
    let mut w = world();
    set_folder(&w);
    add_plugins(&w, &[("wt", true)]);
    w.plugins.set_found(Found {
        valid: vec![ending_manifest("wt")],
        refused: Default::default(),
    });
    w.conv = block_on(w.engine.create_conversation_with(
        Some(&w.slug),
        &Default::default(),
        Some(true),
    ))
    .unwrap()
    .id;
    // `create` fails: the turn waits on a `working-folder-failed` card.
    w.plugins.answer_method(
        "wt",
        "worktree.create",
        Err(PluginError::Unavailable("no git".into())),
    );
    w.send("Go.");
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);
    let r = block_on(w.engine.end_conversation(&w.conv, "merge", None));
    assert!(matches!(r, Err(EngineError::Conflict(_))), "{r:?}");
}

#[test]
fn without_its_maker_the_folder_has_no_end_actions() {
    // A conversation without a folder of its own.
    let mut w = world();
    set_folder(&w);
    w.conv = block_on(
        w.engine
            .create_conversation_with(Some(&w.slug), &Default::default(), None),
    )
    .unwrap()
    .id;
    let r = block_on(w.engine.end_plan(&w.conv, "merge", None));
    assert!(matches!(r, Err(EngineError::Invalid(_))), "{r:?}");

    // The maker removed from the workspace: the saved folder stays, with no actions.
    let w = with_folder();
    block_on(w.store.set_added_plugins(&w.slug, vec![grant("other")])).unwrap();
    let r = block_on(w.engine.end_plan(&w.conv, "merge", None));
    assert!(matches!(r, Err(EngineError::Invalid(_))), "{r:?}");

    // The maker no longer declares end actions.
    let w = with_folder();
    add_plugins(&w, &[("wt", true)]);
    let r = block_on(w.engine.end_conversation(&w.conv, "merge", None));
    assert!(matches!(r, Err(EngineError::Invalid(_))), "{r:?}");
    assert!(calls_of(&w, "worktree.end").is_empty());
}
