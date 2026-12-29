//! `papote.delete_conversation`: another conversation of the workspace is deleted by id as the
//! person deletes one (hidden at once, the purge timer told, purged after the undo window);
//! refused for the calling conversation, while a turn runs there, for another workspace's and
//! an unknown id, and outside any workspace; large, and offered only where an agent's file
//! names it.

use super::agents::start_with;
use super::confirm_notify::result_of;
use super::request_tool::offered;
use super::set_conversation_state::{agents_naming, another};
use super::tag_other::{new_conversation, other_workspace, result_in, saved};
use super::{World, ask_input, world};
use crate::agent_file::ToolFilter;
use crate::conversation::{Conversation, ConversationState};
use crate::delete_conversation::{DELETE_CONVERSATION, SELF_REFUSED};
use crate::engine::PurgeTimer;
use crate::engine::lifecycle::DEFAULT_UNDO_WINDOW_MS;
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::path;
use crate::permission_items::{Item, RiskSizes, Size};
use crate::store::Store;
use crate::tools::offered_to;
use crate::view::{PatchOp, Topic};
use serde_json::json;
use std::sync::{Arc, Mutex};

const UNKNOWN: &str = "c_01JD3X9A2KZZZZZZZZZZZZZZZZ";

/// The undo windows the engine told its purge timer of, one per deletion.
#[derive(Default)]
struct Told(Mutex<Vec<i64>>);

impl PurgeTimer for Told {
    fn deleted(&self, undo_ms: i64) {
        self.0.lock().unwrap().push(undo_ms);
    }
}

impl Told {
    fn windows(&self) -> Vec<i64> {
        self.0.lock().unwrap().clone()
    }
}

/// A conversation of the agent `agent` (`named` names the tool, `globber` has `papote.*`,
/// `helper` every tool), on an engine that tells a purge timer of its deletions.
fn world_of(agent: &str) -> (World, Arc<Told>) {
    let (mut w, files) = agents_naming(DELETE_CONVERSATION);
    let told = Arc::new(Told::default());
    w.engine = w
        .restarted()
        .with_agent_files(files)
        .with_purge_timer(told.clone());
    start_with(&mut w, agent);
    (w, told)
}

fn delete(w: &World, call: &str, id: &str) {
    w.provider.push_tool_call(
        call,
        "papote__delete_conversation",
        json!({ "conversation": id }),
    );
}

fn stored(w: &World, id: &ConversationId) -> Option<Conversation> {
    block_on(w.store.conversation(id)).unwrap()
}

fn pending(w: &World) -> Vec<ConversationId> {
    block_on(w.store.deleted_conversations())
        .unwrap()
        .into_iter()
        .map(|d| d.conversation.id)
        .collect()
}

#[test]
fn it_hides_the_conversation_at_once_and_it_is_purged_after_the_window() {
    let (w, told) = world_of("named");
    let other = another(&w, "Old notes");
    let kept = another(&w, "Kept");
    delete(&w, "t1", other.as_str());
    // Gone for the second call, as for any other action on it.
    delete(&w, "t2", other.as_str());
    w.provider.push_text("Deleted.");
    w.send("Delete it.");

    let (text, is_error) = result_in(&w, &w.conv, "t1");
    assert!(!is_error, "{text}");
    assert!(
        text.starts_with(&format!("Deleted the conversation \"Old notes\" ({other})")),
        "{text}"
    );
    let (text, is_error) = result_in(&w, &w.conv, "t2");
    assert!(
        is_error && text.starts_with(&format!("unknown conversation {other}")),
        "{text}"
    );

    // Hidden: in no lookup nor list, and the lists were told.
    assert_eq!(stored(&w, &other), None);
    let ws = block_on(w.engine.workspace_snapshot(&w.slug)).unwrap();
    assert!(!ws.conversations.contains_key(&other));
    assert!(ws.conversations.contains_key(&kept));
    let gone = PatchOp::set(
        path!["conversations", other.to_string()],
        &None::<Conversation>,
    );
    let ops = w.sink.ops();
    assert!(ops.contains(&(Topic::Conversations, gone.clone())));
    assert!(ops.contains(&(Topic::Workspace(w.slug.clone()), gone)));

    // The purge is scheduled by the engine, once: nobody else knows of an agent's deletion.
    assert_eq!(told.windows(), [DEFAULT_UNDO_WINDOW_MS]);
    assert_eq!(pending(&w), std::slice::from_ref(&other));
    w.clock.advance(DEFAULT_UNDO_WINDOW_MS);
    assert_eq!(block_on(w.engine.purge_due()).unwrap(), [other]);
    assert!(pending(&w).is_empty());
    assert!(stored(&w, &kept).is_some());
    assert!(stored(&w, &w.conv).is_some());
}

#[test]
fn the_person_can_still_undo_it_within_the_window() {
    let (w, _) = world_of("named");
    let other = another(&w, "Old notes");
    let before = saved(&w, &other);
    delete(&w, "t1", other.as_str());
    w.provider.push_text("Deleted.");
    w.send("Delete it.");
    w.clock.advance(DEFAULT_UNDO_WINDOW_MS - 100);

    assert!(block_on(w.engine.purge_due()).unwrap().is_empty());
    assert_eq!(block_on(w.engine.restore(&other)).unwrap(), before);
    assert_eq!(stored(&w, &other), Some(before));
}

#[test]
fn the_calling_conversation_is_refused() {
    let (w, told) = world_of("named");
    delete(&w, "t1", w.conv.as_str());
    w.provider.push_text("Refused.");
    w.send("Delete yourself.");

    assert_eq!(result_of(&w, "t1"), (SELF_REFUSED.to_owned(), true));
    assert!(stored(&w, &w.conv).is_some());
    assert!(pending(&w).is_empty());
    assert!(told.windows().is_empty());
}

#[test]
fn it_is_refused_while_a_turn_runs_there_and_takes_one_waiting_on_a_card() {
    let (w, told) = world_of("named");
    let working = another(&w, "Working");
    let waiting = another(&w, "Waiting");
    w.provider
        .push_tool_call("ask_1", "papote__ask", ask_input());
    let asked = block_on(w.engine.send(&waiting, "Pick one.")).unwrap();
    block_on(w.engine.drive(&asked)).unwrap();
    assert_eq!(saved(&w, &waiting).state, ConversationState::NeedsYou);
    block_on(w.engine.send(&working, "Hi.")).unwrap();

    delete(&w, "t1", working.as_str());
    delete(&w, "t2", waiting.as_str());
    w.provider.push_text("One deleted.");
    w.send("Delete them.");

    let (text, is_error) = result_in(&w, &w.conv, "t1");
    assert!(
        is_error && text.starts_with("refused: a turn is running"),
        "{text}"
    );
    assert_eq!(saved(&w, &working).state, ConversationState::Working);
    // As the person's delete: a conversation waiting on a card goes, its turn with it.
    assert!(!result_in(&w, &w.conv, "t2").1);
    assert_eq!(pending(&w), [waiting]);
    assert_eq!(told.windows().len(), 1);
}

#[test]
fn another_workspaces_and_unknown_conversations_are_refused_as_unknown() {
    let (w, told) = world_of("named");
    let elsewhere = new_conversation(&w, Some(&other_workspace(&w)));
    let outside = new_conversation(&w, None);
    let ids = [
        ("t1", elsewhere.to_string()),
        ("t2", outside.to_string()),
        ("t3", UNKNOWN.to_owned()),
        ("t4", "not-an-id".to_owned()),
    ];
    for (call, id) in &ids {
        delete(&w, call, id);
    }
    w.provider.push_text("Refused.");
    w.send("Delete them.");

    for (call, id) in &ids[..3] {
        let (text, is_error) = result_in(&w, &w.conv, call);
        assert!(is_error, "{call}: {text}");
        assert!(
            text.starts_with(&format!(
                "unknown conversation {id}: this workspace has none"
            )),
            "{call}: {text}"
        );
    }
    let (text, is_error) = result_in(&w, &w.conv, "t4");
    assert!(is_error && text.contains("invalid params"), "{text}");
    for other in [&elsewhere, &outside] {
        assert!(stored(&w, other).is_some());
    }
    assert!(told.windows().is_empty());
}

#[test]
fn outside_any_workspace_it_is_not_offered_nor_served() {
    let w = world();
    let home = new_conversation(&w, None);
    let other = new_conversation(&w, None);
    delete(&w, "t1", other.as_str());
    w.provider.push_text("Done.");
    let run = block_on(w.engine.send(&home, "Delete it.")).unwrap();
    block_on(w.engine.drive(&run)).unwrap();

    assert!(result_in(&w, &home, "t1").1);
    assert!(!offered(&w.provider.requests()[0]).contains(&DELETE_CONVERSATION.to_owned()));
    assert!(stored(&w, &other).is_some());
}

#[test]
fn it_is_large_and_offered_only_where_the_agents_file_names_it() {
    let sizes = RiskSizes::shipped();
    let size = |t: &str| sizes.size_of(&Item::parse(t).unwrap());
    assert_eq!(size("tool:papote.delete_conversation"), Size::Large);
    assert_eq!(size("tool.add:papote.delete_conversation"), Size::Large);
    // A table saved before the tool shipped has no row for it: it must not be small there.
    let old = RiskSizes::empty();
    let item = Item::parse("tool.add:papote.delete_conversation").unwrap();
    assert_eq!(old.size_of(&item), Size::Large);

    let filter = |tools: Option<&[&str]>| {
        let tools = tools.map(|t| t.iter().map(|s| (*s).to_owned()).collect());
        ToolFilter::new(tools, Vec::new())
    };
    assert!(!offered_to(&filter(None), DELETE_CONVERSATION));
    assert!(!offered_to(
        &filter(Some(&["papote.*"])),
        DELETE_CONVERSATION
    ));
    assert!(offered_to(
        &filter(Some(&[DELETE_CONVERSATION])),
        DELETE_CONVERSATION
    ));

    for (agent, has) in [("globber", false), ("helper", false), ("named", true)] {
        let (w, _) = world_of(agent);
        let other = another(&w, "Other");
        delete(&w, "t1", other.as_str());
        w.provider.push_text("Done.");
        w.send("Go.");
        let requests = w.provider.requests();
        assert_eq!(
            offered(&requests[0]).contains(&DELETE_CONVERSATION.to_owned()),
            has,
            "{agent}"
        );
        let (text, is_error) = result_of(&w, "t1");
        assert_eq!(is_error, !has, "{agent}: {text}");
        assert_eq!(stored(&w, &other).is_none(), has, "{agent}");
    }
}
