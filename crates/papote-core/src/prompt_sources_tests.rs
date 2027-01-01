use super::*;
use crate::agent_file::{AgentText, assemble_with};
use crate::instructions::WorkspaceLayer;
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn a_fingerprint_is_the_git_blob_id_of_the_text() {
    // `git hash-object` of an empty file, and of "hello\n".
    assert_eq!(fingerprint(""), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
    assert_eq!(
        fingerprint("hello\n"),
        "ce013625030ba8dba906f756967f9e9ca394464a"
    );
}

#[test]
fn crlf_line_ends_give_the_blob_id_of_the_lf_text_and_a_lone_cr_is_kept() {
    assert_eq!(fingerprint("hello\r\n"), fingerprint("hello\n"));
    assert_eq!(fingerprint("a\r\nb\r\n"), fingerprint("a\nb\n"));
    assert_ne!(fingerprint("a\rb"), fingerprint("a\nb"));
    assert_ne!(fingerprint("a\rb"), fingerprint("ab"));
}

#[test]
fn a_short_fingerprint_keeps_twelve_digits() {
    let long = fingerprint("hello\n");
    assert_eq!(short(&long), "ce013625030b");
    assert_eq!(short("abc"), "abc");
}

#[test]
fn the_shipped_files_are_fingerprinted_whole_not_trimmed() {
    assert_eq!(RULES_FILE.trim_ascii(), crate::agents::RULES);
    // The file ends with its line end, which the trimmed text lacks: the whole is what git holds.
    assert_ne!(fingerprint(RULES_FILE), fingerprint(crate::agents::RULES));
    assert!(PERMISSIONS_SOURCE.ends_with("/permissions.md"));
    let lf = PERMISSIONS_FILE.replace("\r\n", "\n");
    assert!(lf.contains("\n## Permissions\n{level}\n"), "{lf}");
}

/// A file's entry is the whole file's, as git holds it, even when only some of its blocks were
/// written: the record names the version read, the whole prompt says what was sent.
#[test]
fn a_file_partly_written_is_named_by_the_whole_files_fingerprint() {
    let few = crate::conditions::Setup::default();
    let many = crate::conditions::Setup::offering(["papote.request_tool", "papote.get_settings"]);
    let rendered = |setup: &crate::conditions::Setup| {
        Layers {
            setup: setup.clone(),
            ..layers(None, None)
        }
        .render()
    };
    assert_ne!(rendered(&few), rendered(&many), "other blocks written");
    for setup in [few, many] {
        let l = Layers {
            setup,
            ..layers(None, None)
        };
        let sources = included(&l, None);
        assert_eq!(sources[0].fingerprint, fingerprint(RULES_FILE));
        assert_eq!(sources[0].path, crate::agents::RULES_SOURCE);
    }
}

/// The workspace's file is named when some of it is written for the setup, by the whole file's
/// fingerprint, markers included; not when every line of it was left out.
#[test]
fn the_workspace_file_is_named_whole_when_some_of_it_is_written() {
    let file = "<!-- when tool:git.stage -->\nPull first.\n<!-- end -->\n";
    let with = |setup: crate::conditions::Setup| Layers {
        setup,
        ..layers(
            Some(WorkspaceLayer {
                instructions: Some(file.into()),
                ..Default::default()
            }),
            None,
        )
    };
    let none = included(&with(Default::default()), None);
    assert_eq!(kinds(&none), [PromptSourceKind::Rules]);
    let some = included(
        &with(crate::conditions::Setup::offering(["git.stage"])),
        None,
    );
    assert_eq!(some[1].kind, PromptSourceKind::WorkspaceInstructions);
    assert_eq!(some[1].fingerprint, fingerprint(file));
}

fn layers(workspace: Option<WorkspaceLayer>, agent: Option<&str>) -> Layers {
    Layers {
        rules: crate::agents::RULES.to_owned(),
        setup: Default::default(),
        workspace,
        agent: agent.map(str::to_owned),
    }
}

fn kinds(sources: &[PromptSource]) -> Vec<PromptSourceKind> {
    sources.iter().map(|s| s.kind).collect()
}

#[test]
fn only_the_files_written_are_named_in_their_order() {
    use PromptSourceKind::*;
    let agent = PromptSource::workspace(Agent, ".papote/agents/x.md", "---\n---\nBody\n");

    // Outside a workspace: no permissions, no workspace instructions.
    let home = included(&layers(None, Some("Body")), Some(&agent));
    assert_eq!(kinds(&home), [Rules, Agent]);

    // A workspace whose instructions are blank.
    let blank = WorkspaceLayer {
        permissions: "## Permissions\nYour approval level is \"Mine\".".into(),
        instructions: Some(" \n".into()),
        ..Default::default()
    };
    let sources = included(&layers(Some(blank.clone()), Some("Body")), Some(&agent));
    assert_eq!(kinds(&sources), [Rules, Permissions, Agent]);

    // No permissions section written: its file is not named.
    let unwritten = WorkspaceLayer {
        permissions: " \n".into(),
        ..blank.clone()
    };
    let sources = included(&layers(Some(unwritten), Some("Body")), Some(&agent));
    assert_eq!(kinds(&sources), [Rules, Agent]);

    let written = WorkspaceLayer {
        instructions: Some("Be kind.\n".into()),
        ..blank
    };
    let sources = included(&layers(Some(written), Some("Body")), Some(&agent));
    assert_eq!(
        kinds(&sources),
        [Rules, Permissions, WorkspaceInstructions, Agent]
    );
    assert_eq!(sources[0].path, crate::agents::RULES_SOURCE);
    assert_eq!(sources[0].fingerprint, fingerprint(RULES_FILE));
    assert_eq!(sources[1].fingerprint, fingerprint(PERMISSIONS_FILE));
    assert_eq!(
        (sources[2].path.as_str(), &sources[2].origin),
        (".papote/instructions.md", &AgentOrigin::Workspace)
    );
    assert_eq!(sources[2].fingerprint, fingerprint("Be kind.\n"));

    // No agent text written (blank), or text from no file: no agent entry.
    assert_eq!(
        kinds(&included(&layers(None, Some(" ")), Some(&agent))),
        [Rules]
    );
    assert_eq!(kinds(&included(&layers(None, Some("Body")), None)), [Rules]);
}

#[test]
fn rules_other_than_the_shipped_file_are_named_as_configured() {
    let mut l = layers(None, None);
    l.rules = "Answer in one line.".into();
    let sources = included(&l, None);
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].path, CONFIGURED_RULES);
    assert_eq!(sources[0].fingerprint, fingerprint("Answer in one line."));
}

#[test]
fn the_record_is_written_camel_case_with_its_origin_tagged() {
    let record = PromptSources::new(
        "hello\n",
        vec![PromptSource::plugin(
            PromptSourceKind::Agent,
            "git",
            "agents/engineer.md",
            "",
        )],
    );
    let value = serde_json::to_value(&record).unwrap();
    assert_eq!(
        value,
        json!({
            "fingerprint": "ce013625030ba8dba906f756967f9e9ca394464a",
            "sources": [{
                "kind": "agent",
                "origin": { "kind": "plugin", "plugin": "git" },
                "path": "agents/engineer.md",
                "fingerprint": "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391",
            }],
        })
    );
    assert_eq!(
        serde_json::from_value::<PromptSources>(value).unwrap(),
        record
    );
    assert_eq!(
        serde_json::to_value(PromptSourceKind::WorkspaceInstructions).unwrap(),
        json!(PromptSourceKind::WorkspaceInstructions.name())
    );
}

/// A message saved before the record existed reads as having none, and one without a record is
/// written as before: no key.
#[test]
fn a_message_saved_before_the_record_reads_as_absent() {
    let old = json!({
        "id": format!("m_{:026}", 1), "conversationId": format!("c_{:026}", 1),
        "turnId": format!("r_{:026}", 1), "role": "assistant", "status": "complete",
        "createdAt": 1, "blocks": [{ "type": "text", "text": "Hi" }],
    });
    let message: crate::message::Message = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(message.prompt_sources, None);
    assert_eq!(serde_json::to_value(&message).unwrap(), old);
}

fn text(path: &str, text: &str) -> AgentText {
    AgentText {
        path: path.into(),
        text: Ok(text.into()),
    }
}

/// Each agent carries the file its instructions were read from: Papote's shipped file, the
/// workspace's or the plugin's, or the override that replaced it; none for a file not loaded.
#[test]
fn each_agent_carries_the_file_its_instructions_came_from() {
    let own = "---\nname: reviewer\ndescription: Reviews.\n---\nReview.\n";
    let lent = "---\nname: engineer\ndescription: Commits.\n---\nCommit.\n";
    let over = "---\ndescription: Mine.\n---\nBe brief.\n";
    let plugins = BTreeMap::from([("git".to_owned(), vec![text("agents/engineer.md", lent)])]);
    let agents = assemble_with(
        vec![
            text(".papote/agents/reviewer.md", own),
            text(".papote/agents/broken.md", "no header"),
        ],
        plugins,
        vec![text(".papote/agents/overrides/papote.settings.md", over)],
    );
    let source_of = |name: &str| {
        let agent = agents.iter().find(|a| a.entry.name.starts_with(name));
        let file = agent.unwrap().source.clone();
        // Carried with the text its fingerprint was taken from.
        if let Some(file) = &file {
            assert_eq!(file.source.fingerprint, fingerprint(&file.text));
        }
        file.map(|f| f.source)
    };
    use PromptSourceKind::Agent;
    assert_eq!(
        source_of("assistant"),
        Some(PromptSource::papote(
            Agent,
            crate::agents::ASSISTANT_SOURCE,
            crate::agents::ASSISTANT_FILE
        ))
    );
    assert_eq!(
        source_of("papote.settings"),
        Some(PromptSource::workspace(
            Agent,
            ".papote/agents/overrides/papote.settings.md",
            over
        ))
    );
    assert_eq!(
        source_of("reviewer"),
        Some(PromptSource::workspace(
            Agent,
            ".papote/agents/reviewer.md",
            own
        ))
    );
    assert_eq!(
        source_of("git.engineer"),
        Some(PromptSource::plugin(
            Agent,
            "git",
            "agents/engineer.md",
            lent
        ))
    );
    assert_eq!(source_of("broken"), None);
}
