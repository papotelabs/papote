//! What an unattended run leaves behind, and what it holds while it opens: the note's text as
//! the agent wrote it, the page its agent drove closed however the run ended, the update
//! policy told once the run is no longer going, a run whose end could not be written closed
//! later, and a workspace deletion serialized with an opening.

use super::unattended::{failed, open, run};
use super::{World, both, engine_over, world};
use crate::automation::unattended::STOPPED;
use crate::automation::{Automation, AutomationRef, RunOutcome};
use crate::conversation::TurnStatus;
use crate::engine::{Engine, EngineError, OpenFailed};
use crate::fakes::{Script, block_on};
use crate::ids::ConversationId;
use crate::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, PageAccess, PageOwner,
};
use crate::plugin::names::PluginId;
use crate::provider::{ProviderError, ProviderErrorKind, ProviderEvent};
use crate::store::Store;
use async_trait::async_trait;
use serde_json::json;
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// A browser that records the pages it is asked to close.
#[derive(Default)]
struct Pages(Mutex<Vec<PageOwner>>);

#[async_trait]
impl BrowserSource for Pages {
    async fn call(
        &self,
        _owner: PageOwner,
        _access: PageAccess,
        _request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        Err(BrowserFailure::Failed("not in this test".into()))
    }

    async fn close(&self, owner: &PageOwner) {
        self.0.lock().unwrap().push(owner.clone());
    }
}

fn with_pages(mut w: World) -> (World, Arc<Pages>) {
    let pages = Arc::new(Pages::default());
    w.engine = w.engine.with_browser(pages.clone());
    (w, pages)
}

fn page_of(id: &ConversationId) -> PageOwner {
    PageOwner::Conversation(id.clone())
}

#[test]
fn the_note_keeps_the_answers_whitespace() {
    let mut w = world();
    let note = "    indented code\n\n- an item\n";
    w.provider.push_text(note);
    let opened = open(&mut w);
    assert_eq!(
        run(&w, &opened),
        RunOutcome::Done {
            text: note.to_owned()
        }
    );
}

#[test]
fn a_stopped_or_failed_run_closes_its_page_as_a_completed_one_does() {
    let (mut w, pages) = with_pages(world());
    // Stopped while it streams.
    let half = Script::Hang(vec![Ok(ProviderEvent::TextDelta("Half".into()))]);
    w.provider.push(half);
    let stopped = open(&mut w);
    let id = stopped.conversation.clone();
    let (outcome, _) = both(w.engine.run_unattended(&stopped), w.engine.stop(&id));
    assert_eq!(outcome, failed(STOPPED));
    assert!(pages.0.lock().unwrap().contains(&page_of(&id)));
    // Failed on the model's error.
    let limited = ProviderError::new(ProviderErrorKind::RateLimit, "Slow down.");
    w.provider.push(Script::Refuse(limited));
    let refused = open(&mut w);
    assert!(matches!(run(&w, &refused), RunOutcome::Failed { .. }));
    assert!(
        pages
            .0
            .lock()
            .unwrap()
            .contains(&page_of(&refused.conversation))
    );
    // Stopped before it was driven.
    let early = open(&mut w);
    block_on(w.engine.stop(&early.conversation)).unwrap();
    assert!(
        pages
            .0
            .lock()
            .unwrap()
            .contains(&page_of(&early.conversation))
    );
}

#[test]
fn the_release_hook_is_told_once_the_run_is_no_longer_going() {
    let w = world();
    let me: Arc<OnceLock<Weak<Engine>>> = Arc::default();
    let seen: Arc<Mutex<Vec<usize>>> = Arc::default();
    let (cell, record, slug) = (me.clone(), seen.clone(), w.slug.clone());
    let engine = Arc::new(
        engine_over(&w.store, &w.provider, &w.sink, &w.ids, &w.clock, &w.plugins)
            .with_release_hook(Arc::new(move || {
                if let Some(engine) = cell.get().and_then(Weak::upgrade) {
                    let going = engine.unattended_going_in(&slug).len();
                    record.lock().unwrap().push(going);
                }
            })),
    );
    me.set(Arc::downgrade(&engine)).unwrap();
    w.provider.push_text("Note.");
    let opened = block_on(engine.open_unattended(&at(&w), &automation(), "Markets")).unwrap();
    let outcome = block_on(engine.run_unattended(&opened));
    assert!(matches!(outcome, RunOutcome::Done { .. }), "{outcome:?}");
    // The last time a postponed update was told to try again, nothing was going.
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.last(), Some(&0), "{seen:?}");
}

#[test]
fn a_run_whose_end_could_not_be_written_is_closed_later_and_holds_nothing() {
    let mut w = world();
    w.provider.push_text("Note.");
    let opened = open(&mut w);
    w.store.fail_commits(true);
    let outcome = run(&w, &opened);
    assert!(matches!(outcome, RunOutcome::Failed { .. }), "{outcome:?}");
    // Still open in the store, but no longer going: it holds the workspace back no more.
    assert!(matches!(
        w.turn(&opened.run).status,
        TurnStatus::Running | TurnStatus::Waiting
    ));
    assert!(w.engine.unattended_going_in(&w.slug).is_empty());
    // Still failing: kept for later.
    block_on(w.engine.close_unattended_left());
    assert!(matches!(
        w.turn(&opened.run).status,
        TurnStatus::Running | TurnStatus::Waiting
    ));
    // The store answers again: the next try closes it.
    w.store.fail_commits(false);
    block_on(w.engine.close_unattended_left());
    assert_eq!(w.turn(&opened.run).status, TurnStatus::Stopped);
    // Closed once: nothing is left to try.
    block_on(w.engine.close_unattended_left());
    assert_eq!(w.turn(&opened.run).status, TurnStatus::Stopped);
}

fn automation() -> Automation {
    serde_json::from_value(json!({ "key": "p_1", "title": "Markets",
        "prompt": "Recap the markets.", "agent": "assistant",
        "trigger": { "kind": "manual" } }))
    .unwrap()
}

fn at(w: &World) -> AutomationRef {
    AutomationRef {
        workspace: w.slug.clone(),
        plugin: PluginId::parse("dashboard").unwrap(),
        key: "p_1".into(),
    }
}

#[test]
fn an_opening_and_a_workspace_deletion_never_cross() {
    // The opening first: the deletion finds the run going.
    let w = world();
    w.store.pause_reads(true);
    let (opened, deleted) = both(
        w.engine.open_unattended(&at(&w), &automation(), "Markets"),
        w.engine.delete_workspace(&w.slug, false),
    );
    let opened = opened.unwrap();
    let Err(EngineError::WorkspaceRunning { conversations, .. }) = deleted else {
        panic!("not refused: {deleted:?}");
    };
    assert_eq!(conversations, [opened.conversation]);

    // The deletion first: the opening finds no workspace, and leaves nothing behind.
    let w = world();
    w.store.pause_reads(true);
    let (deleted, opened) = both(
        w.engine.delete_workspace(&w.slug, false),
        w.engine.open_unattended(&at(&w), &automation(), "Markets"),
    );
    deleted.unwrap();
    assert!(
        matches!(
            opened,
            Err(OpenFailed {
                error: EngineError::NotFound { .. },
                left: None
            })
        ),
        "{opened:?}"
    );
    assert!(w.engine.unattended_going_in(&w.slug).is_empty());
}

#[test]
fn an_opening_that_cannot_remove_its_conversation_says_which() {
    let w = world();
    // An empty prompt: the conversation is saved, then its turn refused.
    let mut blank = automation();
    blank.prompt = "   ".into();
    let Err(removed) = block_on(w.engine.open_unattended(&at(&w), &blank, "Markets")) else {
        panic!("opened");
    };
    assert!(removed.left.is_none(), "removed at once: {removed:?}");
    // The store refuses the removal too: the conversation left is named, with a run id of
    // its own, for the caller to mark.
    w.store.fail_purges(true);
    let Err(failed) = block_on(w.engine.open_unattended(&at(&w), &blank, "Markets")) else {
        panic!("opened");
    };
    assert!(
        matches!(failed.error, EngineError::Conflict(_)),
        "{failed:?}"
    );
    let Some(left) = failed.left else {
        panic!("no conversation named as left");
    };
    let conv = block_on(w.store.conversation(&left.conversation)).unwrap();
    assert!(conv.is_some_and(|c| c.automation.is_some()));
    assert!(block_on(w.store.turn(&left.run)).unwrap().is_none());
}
