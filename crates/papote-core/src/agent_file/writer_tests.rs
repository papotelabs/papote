//! Papote's own agent writer among a workspace's agents: listed right after the Assistant in
//! every workspace, as its shipped file says (its tools being its filter), replaced by the
//! workspace's override, and its name kept from every other file. The Settings agent, listed
//! right after it, the same way.

use super::*;
use crate::agents::{AGENT_WRITER, AGENT_WRITER_FILE};
use crate::choice::Effort;
use crate::prompt_sources::PromptSourceKind;
use crate::prompt_texts::SourceText;
use std::collections::BTreeMap;

/// The workspace's override of the agent writer.
const OVERRIDE: &str = ".papote/agents/overrides/papote.agent-writer.md";

fn text(path: &str, body: &str) -> AgentText {
    AgentText {
        path: path.to_owned(),
        text: Ok(body.to_owned()),
    }
}

/// What the plugin `git` lends.
fn git() -> BTreeMap<String, Vec<AgentText>> {
    let engineer = "---\nname: engineer\ndescription: Commits.\n---\nCommit with care.\n";
    [("git".to_owned(), vec![text("agents/engineer.md", engineer)])].into()
}

#[test]
fn every_workspace_lists_the_agent_writer_right_after_the_assistant() {
    let mine = text(
        ".papote/agents/a.md",
        "---\nname: a\ndescription: d\n---\nGo.\n",
    );
    let bare = assemble(Vec::new(), BTreeMap::new());
    assert_eq!(bare.len(), 4, "a workspace without files or plugins");
    let full = assemble(vec![mine], git());
    let names: Vec<&str> = full.iter().map(|a| a.entry.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "assistant",
            "papote.agent-writer",
            "papote.settings",
            "papote.workspace-configurator",
            "a",
            "git.engineer"
        ]
    );
    for agents in [bare, full] {
        assert_eq!(agents[0], assistant_agent());
        assert_eq!(agents[1], agent_writer_agent());
        assert_eq!(agents[2], settings_agent());
        assert_eq!(agents[3], workspace_configurator_agent());
    }
}

/// The Settings agent among a workspace's agents: its shipped file, tools included as its
/// filter, and replaced by the workspace's override under its own name.
#[test]
fn the_settings_agent_is_its_shipped_file_and_an_override_replaces_it() {
    use crate::agents::{SETTINGS_AGENT, SETTINGS_FILE};
    const OWN: &str = ".papote/agents/overrides/papote.settings.md";
    let shipped = crate::agents::settings();
    let s = settings_agent();
    let e = &s.entry;
    assert_eq!(e.name, "papote.settings");
    assert_eq!(e.origin, AgentOrigin::Papote);
    assert_eq!((e.path.as_ref(), e.override_path.as_ref()), (None, None));
    assert!(e.loaded());
    assert_eq!(e.description, shipped.description);
    let choice = e.file_choice();
    assert_eq!(choice.tier, Some(Tier::Balanced));
    assert_eq!(choice.patch.effort, Some(Some(Effort::Low)));
    assert_eq!(s.instructions, shipped.body);
    let filter = s.filter();
    for name in [
        "papote.get_settings",
        "papote.set_agent_defaults",
        "papote.set_security_settings",
        "papote.find_place",
        "papote.ask",
    ] {
        assert!(filter.allows(name), "{name}");
    }
    for name in ["files.write", "papote.run_trimmed", "papote.call_agent"] {
        assert!(!filter.allows(name), "{name}");
    }

    // Customize first writes the shipped file, verbatim: it changes nothing.
    assert_eq!(override_path(SETTINGS_AGENT), OWN);
    let seeded = assemble_with(Vec::new(), git(), vec![text(OWN, SETTINGS_FILE)]);
    let mut same = settings_agent();
    same.entry.override_path = Some(OWN.to_owned());
    // Read from the override, the same text as the shipped file.
    let kind = PromptSourceKind::Agent;
    same.source = Some(SourceText::workspace(kind, OWN, SETTINGS_FILE));
    assert_eq!(seeded[2], same);
    let own = "---\ndescription: Ours.\ntools: [papote.get_settings]\n---\nOur way.\n";
    let agents = assemble_with(Vec::new(), git(), vec![text(OWN, own)]);
    assert_eq!(agents[1], agent_writer_agent(), "not touched");
    let s = &agents[2];
    assert_eq!(s.entry.name, SETTINGS_AGENT);
    assert_eq!(s.entry.override_problem, None);
    assert_eq!(
        (s.entry.description.as_str(), s.instructions.as_str()),
        ("Ours.", "Our way.")
    );
    assert!(
        !s.filter().allows("papote.set_settings"),
        "the override's tools"
    );
}

#[test]
fn the_agent_writer_is_its_shipped_file_tools_included() {
    let shipped = crate::agents::agent_writer();
    let w = agent_writer_agent();
    let e = &w.entry;
    assert_eq!(e.name, AGENT_WRITER);
    assert_eq!(e.name, "papote.agent-writer");
    assert_eq!(e.origin, AgentOrigin::Papote);
    assert_eq!((e.path.as_ref(), e.override_path.as_ref()), (None, None));
    assert!(e.loaded());
    assert!(e.ignored.is_empty() && e.unmapped_tools.is_empty());
    assert_eq!(e.ignored_model, None);
    // Settings › Agents and `papote.list_agents` show the file's description, tier and effort.
    assert_eq!(e.description, shipped.description);
    assert_eq!(e.model, Some(AgentModel::Tier { tier: Tier::Best }));
    assert_eq!(e.effort, Some(Effort::High));
    let choice = e.file_choice();
    assert_eq!(choice.tier, Some(Tier::Best));
    assert_eq!(choice.patch.effort, Some(Some(Effort::High)));
    // A run of it gets the file's body, and the file's tools as its filter.
    assert_eq!(w.instructions, shipped.body);
    assert_eq!(e.tools, shipped.tools);
    assert!(e.tools.is_some(), "never every tool");
    let filter = w.filter();
    for name in [
        "files.write",
        "git.diff",
        "papote.list_agents",
        "papote.ask",
    ] {
        assert!(filter.allows(name), "{name}");
    }
    for name in ["git.push", "papote.run_trimmed", "papote.call_agent"] {
        assert!(!filter.allows(name), "{name}");
    }
}

#[test]
fn an_override_replaces_the_agent_writer_and_keeps_its_name_and_origin() {
    let own = "---\nname: whatever\ndescription: Ours.\nmodel: fast\ntools: [files.read]\n---\nOur way.\n";
    let agents = assemble_with(Vec::new(), git(), vec![text(OVERRIDE, own)]);
    assert_eq!(override_path(AGENT_WRITER), OVERRIDE);
    assert_eq!(agents.len(), 5);
    assert_eq!(agents[0], assistant_agent(), "the Assistant is not touched");
    let w = &agents[1];
    assert_eq!(w.entry.name, AGENT_WRITER, "its own `name` is not read");
    assert_eq!(w.entry.origin, AgentOrigin::Papote);
    assert_eq!(w.entry.path, None);
    assert_eq!(w.entry.override_path.as_deref(), Some(OVERRIDE));
    assert_eq!(w.entry.override_problem, None);
    assert_eq!(w.entry.description, "Ours.");
    assert_eq!(w.instructions, "Our way.");
    assert_eq!(w.entry.model, Some(AgentModel::Tier { tier: Tier::Fast }));
    assert_eq!(w.entry.effort, None, "the override names none");
    assert!(w.filter().allows("files.read"));
    assert!(!w.filter().allows("files.write"), "the override's tools");
    assert_eq!(agents[2], settings_agent(), "nor the Settings agent");
    assert_eq!(
        agents[3],
        workspace_configurator_agent(),
        "nor the configurator"
    );
    assert_eq!(agents[4].entry.name, "git.engineer");
    assert_eq!(agents[4].entry.override_path, None);
}

#[test]
fn the_shipped_file_as_its_override_changes_nothing_and_a_broken_one_leaves_it_running() {
    // Customize first writes the shipped file, verbatim: its `name: agent-writer` is not read.
    let seeded = assemble_with(
        Vec::new(),
        BTreeMap::new(),
        vec![text(OVERRIDE, AGENT_WRITER_FILE)],
    );
    let mut same = agent_writer_agent();
    same.entry.override_path = Some(OVERRIDE.to_owned());
    let kind = PromptSourceKind::Agent;
    same.source = Some(SourceText::workspace(kind, OVERRIDE, AGENT_WRITER_FILE));
    assert_eq!(seeded[1], same);
    let shipped = agent_writer_agent().source.unwrap();
    let read = same.source.as_ref().unwrap();
    assert_eq!(
        read.source.fingerprint, shipped.source.fingerprint,
        "the same text"
    );
    assert_eq!(read.text, shipped.text);

    let broken = assemble_with(
        Vec::new(),
        BTreeMap::new(),
        vec![text(OVERRIDE, "no front matter")],
    );
    let w = &broken[1];
    assert!(w.entry.loaded());
    assert!(w.entry.override_problem.is_some());
    assert_eq!(w.entry.override_path.as_deref(), Some(OVERRIDE));
    assert_eq!(w.instructions, crate::agents::agent_writer().body);
    assert_eq!(
        w.filter(),
        agent_writer_agent().filter(),
        "the file's tools"
    );
}

/// Nothing else takes the agent writer's name: a workspace file cannot be named with a `.`, no
/// plugin is `papote`, and were one read all the same, its file would find the name taken.
#[test]
fn nothing_else_takes_the_agent_writers_name() {
    let writer = "---\nname: agent-writer\ndescription: d\n---\nMine.\n";
    let dotted = "---\nname: papote.agent-writer\ndescription: d\n---\nMine.\n";
    let workspace = vec![
        text(".papote/agents/agent-writer.md", writer),
        text(".papote/agents/papote.agent-writer.md", dotted),
    ];
    let lent = vec![text("agents/agent-writer.md", writer)];
    let agents = assemble(workspace, [("papote".to_owned(), lent)].into());
    let rows: Vec<(&str, bool)> = agents
        .iter()
        .map(|a| (a.entry.name.as_str(), a.entry.loaded()))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("assistant", true),
            ("papote.agent-writer", true),
            ("papote.settings", true),
            ("papote.workspace-configurator", true),
            // A workspace's own `agent-writer` is another agent, by its bare name.
            ("agent-writer", true),
            (
                "papote.agent-writer (.papote/agents/papote.agent-writer.md)",
                false
            ),
            ("papote.agent-writer (agents/agent-writer.md)", false),
        ]
    );
    assert_eq!(agents[1], agent_writer_agent(), "Papote's own keeps it");
    let dotted = agents[5].entry.problem.as_ref().unwrap();
    assert_eq!(dotted.field.as_deref(), Some("name"), "{}", dotted.message);
    let lent = agents[6].entry.problem.as_ref().unwrap();
    assert!(
        lent.message.contains("already used by Papote's own agent"),
        "{}",
        lent.message
    );
    assert!(agents[6].instructions.is_empty());
}

/// The workspace configurator among a workspace's agents: its shipped file, no tools list (so
/// every tool), and replaced by the workspace's override under its own name.
#[test]
fn the_workspace_configurator_is_its_shipped_file_and_an_override_replaces_it() {
    use crate::agents::{WORKSPACE_CONFIGURATOR, WORKSPACE_CONFIGURATOR_FILE};
    const OWN: &str = ".papote/agents/overrides/papote.workspace-configurator.md";
    let shipped = crate::agents::workspace_configurator();
    let c = workspace_configurator_agent();
    let e = &c.entry;
    assert_eq!(e.name, "papote.workspace-configurator");
    assert_eq!(e.origin, AgentOrigin::Papote);
    assert_eq!((e.path.as_ref(), e.override_path.as_ref()), (None, None));
    assert!(e.loaded());
    assert_eq!(e.description, shipped.description);
    let choice = e.file_choice();
    assert_eq!(choice.tier, Some(Tier::Best));
    assert_eq!(choice.patch.effort, Some(Some(Effort::High)));
    assert_eq!(c.instructions, shipped.body);
    assert_eq!(e.tools, None);
    assert!(c.filter().allows("files.write") && c.filter().allows("papote.call_agent"));

    // Customize first writes the shipped file, verbatim: it changes nothing.
    assert_eq!(override_path(WORKSPACE_CONFIGURATOR), OWN);
    let seeded = assemble_with(
        Vec::new(),
        git(),
        vec![text(OWN, WORKSPACE_CONFIGURATOR_FILE)],
    );
    let mut same = workspace_configurator_agent();
    same.entry.override_path = Some(OWN.to_owned());
    let kind = PromptSourceKind::Agent;
    same.source = Some(SourceText::workspace(
        kind,
        OWN,
        WORKSPACE_CONFIGURATOR_FILE,
    ));
    assert_eq!(seeded[3], same);

    let own = "---\nname: x\ndescription: Ours.\ntools: [files.read]\n---\nOur way.\n";
    let agents = assemble_with(Vec::new(), git(), vec![text(OWN, own)]);
    assert_eq!(agents[2], settings_agent(), "not touched");
    let c = &agents[3];
    assert_eq!(c.entry.name, WORKSPACE_CONFIGURATOR);
    assert_eq!(c.entry.override_problem, None);
    assert_eq!(
        (c.entry.description.as_str(), c.instructions.as_str()),
        ("Ours.", "Our way.")
    );
    assert!(!c.filter().allows("files.write"), "the override's tools");
}
