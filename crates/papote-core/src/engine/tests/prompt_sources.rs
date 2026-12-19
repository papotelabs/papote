//! The record of what each model call was given ([`crate::prompt_sources`]): saved on the
//! answer the call made, naming the files that went in and fingerprinting the text sent; one
//! per segment for an outside agent.

use super::agents::{REVIEWER, start_with, with_agents};
use super::learn::Disk;
use super::outside::cc;
use super::outside_fake::Do;
use super::{World, world};
use crate::agent_file::AgentOrigin;
use crate::agents::{
    ASSISTANT_FILE, ASSISTANT_SOURCE, HOME_FILE, HOME_SOURCE, RULES_SOURCE, TEACHER_FILE,
    TEACHER_SOURCE,
};
use crate::automation::unattended::system_block;
use crate::fakes::block_on;
use crate::learn::lesson::INSTRUCTIONS_FILE;
use crate::message::{Message, Role};
use crate::prompt_sources::{
    PERMISSIONS_FILE, PERMISSIONS_SOURCE, PromptSource, PromptSourceKind as Kind, PromptSources,
    RULES_FILE, fingerprint,
};
use std::sync::Arc;

fn answers(w: &World) -> Vec<Message> {
    let messages = w.messages();
    messages
        .into_iter()
        .filter(|m| m.role == Role::Assistant)
        .collect()
}

/// The record on the answer of one more turn, and the text its call sent.
fn record_of_next_turn(w: &World) -> (PromptSources, String) {
    w.provider.push_text("Ok.");
    w.send("Hi");
    let system = w.provider.requests().pop().unwrap().system;
    let last = answers(w).pop().unwrap();
    (
        last.prompt_sources.expect("the answer has its record"),
        system,
    )
}

fn rules() -> PromptSource {
    PromptSource::papote(Kind::Rules, RULES_SOURCE, RULES_FILE)
}

fn permissions() -> PromptSource {
    PromptSource::papote(Kind::Permissions, PERMISSIONS_SOURCE, PERMISSIONS_FILE)
}

fn assistant() -> PromptSource {
    PromptSource::papote(Kind::Agent, ASSISTANT_SOURCE, ASSISTANT_FILE)
}

#[test]
fn an_answer_records_the_files_its_call_was_given_and_the_text_it_sent() {
    let w = world();
    let (record, system) = record_of_next_turn(&w);
    assert_eq!(record.fingerprint, fingerprint(&system));
    assert_eq!(record.sources, vec![rules(), permissions(), assistant()]);
    // Read back from the store, as after a restart; the person's message has none.
    let saved = w.messages();
    assert_eq!(saved[0].role, Role::User);
    assert_eq!(saved[0].prompt_sources, None);
    let engine = w.restarted();
    let again = block_on(engine.conversation_snapshot(&w.conv))
        .unwrap()
        .messages;
    let answer = &again[&saved[1].id];
    assert_eq!(answer.prompt_sources.as_ref(), Some(&record));
}

#[test]
fn a_workspace_agent_and_a_plugins_agent_are_named_by_their_file() {
    let (mut w, _) = with_agents();
    start_with(&mut w, "reviewer");
    let (record, _) = record_of_next_turn(&w);
    let reviewer = PromptSource::workspace(Kind::Agent, ".papote/agents/reviewer.md", REVIEWER);
    assert_eq!(record.sources.last(), Some(&reviewer));

    start_with(&mut w, "git.engineer");
    let (record, _) = record_of_next_turn(&w);
    let agent = record.sources.last().unwrap();
    assert_eq!(
        (&agent.kind, &agent.origin, agent.path.as_str()),
        (
            &Kind::Agent,
            &AgentOrigin::Plugin {
                plugin: "git".into()
            },
            "agents/engineer.md"
        )
    );
}

#[test]
fn the_workspace_instructions_and_an_override_are_named_only_when_written() {
    let (mut w, _) = with_agents();
    let disk = Arc::new(Disk::default());
    w.engine = w.restarted().with_agent_files(disk.clone());
    let put = |path: &str, text: &str| {
        disk.0.lock().unwrap().insert(path.into(), text.into());
    };
    put(INSTRUCTIONS_FILE, "  \n");
    let (record, _) = record_of_next_turn(&w);
    assert_eq!(record.sources, vec![rules(), permissions(), assistant()]);

    // As read from a Windows checkout: the fingerprint is the LF text's, as git stores it.
    put(INSTRUCTIONS_FILE, "Run cargo test.\r\n");
    let override_path = ".papote/agents/overrides/assistant.md";
    let own = "---\nname: assistant\ndescription: Mine.\n---\nBe brief.\n";
    put(override_path, own);
    let (record, system) = record_of_next_turn(&w);
    let instructions = PromptSource::workspace(
        Kind::WorkspaceInstructions,
        INSTRUCTIONS_FILE,
        "Run cargo test.\n",
    );
    let agent = PromptSource::workspace(Kind::Agent, override_path, own);
    assert_eq!(
        record.sources,
        vec![rules(), permissions(), instructions, agent]
    );
    assert!(system.ends_with("Be brief."), "{system}");
}

/// An unattended run's layer 4 ends with Papote's block: an agent file with an empty body is
/// still no source, while one with a body is named.
#[test]
fn an_unattended_run_names_its_agent_file_only_when_its_body_is_written() {
    let (mut w, _) = with_agents();
    let disk = Arc::new(Disk::default());
    w.engine = w.restarted().with_agent_files(disk.clone());
    let path = ".papote/agents/overrides/assistant.md";
    let put = |text: &str| {
        disk.0.lock().unwrap().insert(path.into(), text.into());
    };
    let sources_of_a_run = |w: &mut World| {
        w.provider.push_text("Note.");
        let opened = super::unattended::open(w);
        super::unattended::run(w, &opened);
        let system = w.provider.requests().pop().unwrap().system;
        let block = system_block(&opened.conversation, Some(64));
        assert!(system.trim_end().ends_with(&block), "{system}");
        let record = answers(w).pop().unwrap().prompt_sources.unwrap();
        (record.sources, system)
    };

    put("---\nname: assistant\ndescription: Mine.\n---\n");
    let (sources, _) = sources_of_a_run(&mut w);
    assert_eq!(sources, vec![rules(), permissions()]);

    let own = "---\nname: assistant\ndescription: Mine.\n---\nBe brief.\n";
    put(own);
    let (sources, system) = sources_of_a_run(&mut w);
    let agent = PromptSource::workspace(Kind::Agent, path, own);
    assert_eq!(sources, vec![rules(), permissions(), agent]);
    assert!(
        system.contains("Be brief.\n\n## Unattended run"),
        "{system}"
    );
}

#[test]
fn outside_a_workspace_the_home_file_is_named_and_no_permissions() {
    let mut w = world();
    w.conv = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    let (record, _) = record_of_next_turn(&w);
    let home = PromptSource::papote(Kind::Agent, HOME_SOURCE, HOME_FILE);
    assert_eq!(record.sources, vec![rules(), home]);
}

#[test]
fn the_teacher_is_named_by_its_shipped_file() {
    let (mut w, _) = super::learn::setup();
    w.provider.push_text("Nothing to learn.");
    super::learn::learn(&mut w);
    let first = answers(&w).into_iter().next().unwrap();
    let record = first.prompt_sources.unwrap();
    let teacher = PromptSource::papote(Kind::Agent, TEACHER_SOURCE, TEACHER_FILE);
    assert_eq!(record.sources.last(), Some(&teacher));
}

/// An outside agent is given its instructions once per segment: the record is on the segment's
/// first answer, fingerprinting the text sent, the note on tool names included.
#[test]
fn an_outside_segment_records_its_instructions_on_its_first_answer() {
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
    let answers: Vec<Option<PromptSources>> = w
        .messages()
        .into_iter()
        .filter(|m| m.role == Role::Assistant)
        .map(|m| m.prompt_sources)
        .collect();
    let [Some(first), None] = &answers[..] else {
        panic!("{answers:?}");
    };
    assert_eq!(first.fingerprint, fingerprint(&system));
    assert!(system.contains("mcp__papote__"), "{system}");
    assert_eq!(first.sources.first(), Some(&rules()));
}
