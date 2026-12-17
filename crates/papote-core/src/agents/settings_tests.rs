//! The Settings agent's shipped file: its name, tier, effort and tools, and that its body says
//! what the tools it names hold.

use super::*;
use crate::agent_file::{AgentModel, Tier, ToolFilter};

/// The Settings agent is its file: the balanced tier, a low effort, and the tools it lists,
/// each a core tool a workspace's conversation is offered. Its name is the file's under the
/// core's id, which no plugin may take.
#[test]
fn the_settings_agents_file_names_its_name_tier_effort_and_tools() {
    use crate::plugin::names::CORE_ID;
    let s = settings();
    assert_eq!(SETTINGS_AGENT, format!("{CORE_ID}.{}", s.name));
    assert_eq!(SETTINGS_AGENT, "papote.settings");
    assert_eq!(SETTINGS_SOURCE, "crates/papote-core/src/agents/settings.md");
    assert_eq!(
        s.model,
        Some(AgentModel::Tier {
            tier: Tier::Balanced
        })
    );
    assert_eq!(s.effort, Some(crate::choice::Effort::Low));
    assert!(s.body.starts_with("You are Papote's Settings agent."));
    assert!(
        s.description
            .contains("Use when the person asks to change or check a setting.")
    );

    let tools = s.tools.as_ref().expect("it lists its tools");
    let core: Vec<String> = crate::tools::core_tools_for(true)
        .iter()
        .map(|t| crate::tools::dotted_name(&t.name))
        .collect();
    let named = [
        crate::settings_tool::GET_SETTINGS,
        crate::settings_tool::SET_SETTINGS,
        crate::agent_defaults_tool::GET_AGENT_DEFAULTS,
        crate::agent_defaults_tool::SET_AGENT_DEFAULTS,
        crate::conversation_level_tool::SET_CONVERSATION_LEVEL,
        crate::global_settings_tool::GET_GLOBAL_SETTINGS,
        crate::global_settings_tool::SET_GLOBAL_SETTINGS,
        crate::security_settings_tool::GET_SECURITY_SETTINGS,
        crate::security_settings_tool::SET_SECURITY_SETTINGS,
        crate::permission_tools::LIST_PERMISSIONS,
        crate::agents_tool::LIST_AGENTS,
        crate::find_place::FIND_PLACE,
        crate::ask::ASK,
        crate::notify::NOTIFY,
        crate::housekeeping::CLOSE,
    ];
    assert_eq!(tools, &named.map(String::from), "its tools, in order");
    for name in tools {
        assert!(core.contains(name), "{name} is no core tool of a workspace");
    }
    // It changes settings and nothing else: no file, no program, no other agent.
    let filter = ToolFilter::new(s.tools.clone(), s.disallowed_tools.clone());
    for name in [
        "files.read",
        "files.write",
        "git.commit",
        "papote.run_trimmed",
        "papote.call_agent",
        "papote.request_permission",
        "papote.read_conversation",
        "terminal.run",
    ] {
        assert!(!filter.allows(name), "{name}");
    }
}

/// Its body sends it to each tool it has, by the name a model calls it by, and holds the rules
/// that keep a change the person's: a secret's value is never read, a decline ends it.
#[test]
fn the_settings_agents_body_names_its_tools_and_its_rules() {
    let s = settings();
    for tool in s.tools.iter().flatten() {
        if [crate::notify::NOTIFY, crate::housekeeping::CLOSE].contains(&tool.as_str()) {
            continue;
        }
        let wire = crate::tools::wire_name(tool);
        assert!(s.body.contains(&wire), "{wire}");
    }
    for said in [
        "Read before changing, and change only what the person asked",
        "Never guess on a risky change",
        "Never read or ask for a secret's value",
        "Settings › Secrets",
        "When the person declines the card, stop and say so.",
        "before → after",
        "Appearance, Notifications",
        // "Stop asking me": the most permissive level, one card, no scope question.
        "the person accepts the risk",
        "papote__set_conversation_level with `never`",
        "no question about scope",
        "only when the person says so",
        "overrides the rule below on risky changes, for this case only",
        "the running turn keeps its old level",
        "say first that you cannot change it",
        "`approvalLevel`",
    ] {
        assert!(s.body.contains(said), "{said}");
    }
}

/// An override is first written from the file: it fits the default cap with room to add.
#[test]
fn the_settings_agents_file_leaves_room_under_the_default_cap() {
    let cap = crate::conversation::WorkspaceSettings::default().instructions_max_bytes;
    assert!(
        SETTINGS_FILE.len() + 512 <= cap as usize,
        "{} bytes of {cap}",
        SETTINGS_FILE.len()
    );
}
