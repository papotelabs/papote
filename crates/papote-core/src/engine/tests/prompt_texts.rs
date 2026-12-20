//! The exact texts a model call was given ([`crate::prompt_texts`]): kept with the answer the
//! call made, once however many calls were given them, read back only through a conversation
//! they were given in, and dropped when the last conversation naming them is purged.

use super::outside::cc;
use super::outside_fake::Do;
use super::{World, world};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::message::{Message, Role};
use crate::prompt_sources::{
    PERMISSIONS_FILE, PromptSourceKind as Kind, PromptSources, RULES_FILE, fingerprint,
};
use crate::store::{ChangeSet, Store};
use std::collections::BTreeSet;

/// One more turn: the record on its answer, and the text its call sent.
fn turn(w: &World) -> (PromptSources, String) {
    w.provider.push_text("Ok.");
    w.send("Hi");
    let system = w.provider.requests().pop().unwrap().system;
    let answer = w.messages().pop().unwrap();
    assert_eq!(answer.role, Role::Assistant);
    (answer.prompt_sources.expect("its record"), system)
}

fn text_in(w: &World, conv: &ConversationId, fingerprint: &str) -> Option<String> {
    block_on(w.engine.prompt_text(conv, fingerprint)).unwrap()
}

fn text(w: &World, fingerprint: &str) -> Option<String> {
    text_in(w, &w.conv, fingerprint)
}

#[test]
fn the_text_sent_and_each_file_are_kept_and_read_back_exactly() {
    let w = world();
    let (record, system) = turn(&w);

    assert_eq!(text(&w, &record.fingerprint), Some(system));
    assert_eq!(record.sources.len(), 3, "rules, permissions, the Assistant");
    for source in &record.sources {
        let kept = text(&w, &source.fingerprint).expect(&source.path);
        assert_eq!(fingerprint(&kept), source.fingerprint, "{}", source.path);
        match source.kind {
            Kind::Rules => assert_eq!(kept, RULES_FILE),
            Kind::Permissions => assert_eq!(kept, PERMISSIONS_FILE),
            Kind::Agent => assert_eq!(kept, crate::agents::ASSISTANT_FILE),
            Kind::WorkspaceInstructions => panic!("none is written here"),
        }
    }
    // As after a restart: read from the store, not from the engine that sent it.
    let again = block_on(w.restarted().prompt_text(&w.conv, &record.fingerprint)).unwrap();
    assert_eq!(again, text(&w, &record.fingerprint));
}

#[test]
fn a_text_given_to_many_calls_is_kept_once() {
    let mut w = world();
    let (first, _) = turn(&w);
    assert_eq!(w.store.prompt_texts_kept(), 4, "the prompt and three files");
    let (second, _) = turn(&w);
    assert_eq!(second, first, "the same instructions");
    assert_eq!(w.store.prompt_texts_kept(), 4);

    // Another conversation of the workspace is given the same files: none is kept again.
    w.conv = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap()
    .id;
    let (third, _) = turn(&w);
    assert_eq!(third.sources, first.sources);
    let prompts = BTreeSet::from([&first.fingerprint, &third.fingerprint]).len();
    assert_eq!(w.store.prompt_texts_kept(), 3 + prompts);
}

#[test]
fn a_text_is_read_only_through_a_conversation_it_was_given_in() {
    let w = world();
    let (record, _) = turn(&w);
    let silent = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap()
    .id;
    for named in record.fingerprints() {
        assert!(text(&w, named).is_some());
        assert_eq!(text_in(&w, &silent, named), None, "no call of its own yet");
    }
    // A fingerprint no message names, and what is not a fingerprint at all.
    assert_eq!(text(&w, &fingerprint("never sent")), None);
    for bad in ["", "abc", &record.fingerprint.to_uppercase(), "%"] {
        let refused = block_on(w.engine.prompt_text(&w.conv, bad));
        assert!(matches!(refused, Err(EngineError::Invalid(_))), "{bad:?}");
    }
    let unknown = ConversationId::parse(&format!("c_{:026}", 999)).unwrap();
    let missing = block_on(w.engine.prompt_text(&unknown, &record.fingerprint));
    assert!(matches!(missing, Err(EngineError::NotFound { .. })));
}

/// A call recorded before texts were kept: its record is there, its texts are not.
#[test]
fn a_record_saved_without_its_texts_answers_not_stored() {
    let w = world();
    let (record, _) = turn(&w);
    let old = PromptSources::new("An older prompt.", record.sources.clone());
    let mut answer: Message = w.messages().pop().unwrap();
    answer.prompt_sources = Some(old.clone());
    let saved = ChangeSet {
        messages: vec![answer],
        ..Default::default()
    };
    block_on(w.store.commit(saved)).unwrap();
    assert_eq!(text(&w, &old.fingerprint), None, "named, never kept");
    assert!(
        text(&w, &old.sources[0].fingerprint).is_some(),
        "kept since"
    );
}

/// A set that only saves a message again, removing none: what its record alone named goes at
/// once, and what another message still names stays.
#[test]
fn saving_a_message_again_drops_the_texts_it_no_longer_names() {
    let w = world();
    let (record, _) = turn(&w);
    assert_eq!(turn(&w).0, record, "a second answer naming the same texts");
    assert_eq!(w.store.prompt_texts_kept(), 4);
    let answers: Vec<Message> = w.messages().into_iter().rev().step_by(2).collect();
    let [second, first] = &answers[..] else {
        panic!("two answers: {answers:?}");
    };
    let save = |answer: &Message, record: Option<&PromptSources>| {
        let mut answer = answer.clone();
        assert_eq!(answer.role, Role::Assistant);
        answer.prompt_sources = record.cloned();
        let saved = ChangeSet {
            messages: vec![answer],
            ..Default::default()
        };
        block_on(w.store.commit(saved)).unwrap();
    };
    let rules = &record.sources[0];
    let less = PromptSources::new("Another prompt.", vec![rules.clone()]);

    // The first answer names the rules alone: the second still names every text.
    save(first, Some(&less));
    assert_eq!(w.store.prompt_texts_kept(), 4);
    assert!(text(&w, &record.fingerprint).is_some());

    // So does the second: the prompt and the two other files are named by no message.
    save(second, Some(&less));
    assert_eq!(w.store.prompt_texts_kept(), 1);
    assert_eq!(text(&w, &rules.fingerprint).as_deref(), Some(RULES_FILE));
    for gone in record.fingerprints().filter(|f| *f != rules.fingerprint) {
        assert_eq!(text(&w, gone), None);
    }

    // A record cleared: the rules stay until the last answer naming them loses its own.
    save(first, None);
    assert_eq!(w.store.prompt_texts_kept(), 1);
    save(second, None);
    assert_eq!(w.store.prompt_texts_kept(), 0);
}

#[test]
fn a_purge_drops_the_texts_no_other_conversation_names() {
    let mut w = world();
    let (record, _) = turn(&w);
    let first = w.conv.clone();
    // Outside any workspace: the rules are shared, the rest is its own.
    w.conv = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    let (home, _) = turn(&w);
    let rules = &record.sources[0].fingerprint;
    assert_eq!(home.sources[0].fingerprint, *rules);
    assert_eq!(w.store.prompt_texts_kept(), 6);

    // Hidden, not purged: Undo brings it back whole, so its texts stay.
    block_on(w.engine.delete(&first)).unwrap();
    assert_eq!(w.store.prompt_texts_kept(), 6);
    let hidden = block_on(w.engine.prompt_text(&first, rules));
    assert!(matches!(hidden, Err(EngineError::NotFound { .. })));

    assert_eq!(block_on(w.engine.finish_deletions()).unwrap(), 1);
    assert_eq!(
        w.store.prompt_texts_kept(),
        3,
        "the rules, Home's file, its prompt"
    );
    assert_eq!(text(&w, rules).as_deref(), Some(RULES_FILE));
    assert!(text(&w, &home.fingerprint).is_some());
    assert_eq!(
        text(&w, &record.fingerprint),
        None,
        "gone with its conversation"
    );

    block_on(w.engine.delete(&w.conv)).unwrap();
    assert_eq!(block_on(w.engine.finish_deletions()).unwrap(), 1);
    assert_eq!(w.store.prompt_texts_kept(), 0);
}

/// An outside agent is given its instructions once per segment: their texts are kept with the
/// segment's first answer, the note on tool names included.
#[test]
fn an_outside_segments_texts_are_kept_with_its_first_answer() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("First"),
        Do::EndStep,
        Do::Step,
        Do::Text("Second"),
        Do::EndStep,
        Do::Finish,
    ]);
    w.send("Go");
    let system = w.agent.requests().pop().unwrap().system;
    let kept = block_on(w.engine.prompt_text(&w.conv, &fingerprint(&system))).unwrap();
    assert_eq!(kept.as_deref(), Some(system.as_str()));
    let rules = block_on(w.engine.prompt_text(&w.conv, &fingerprint(RULES_FILE))).unwrap();
    assert_eq!(rules.as_deref(), Some(RULES_FILE));
}
