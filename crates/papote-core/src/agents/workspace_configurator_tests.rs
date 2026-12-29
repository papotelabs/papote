//! The workspace configurator's shipped file: its name, tier, effort and tools, and its body.

use super::*;
use crate::agent_file::{AgentModel, Tier};

/// The configurator is its file: the best tier, a high effort and no `tools` list, so every
/// tool. Its name is the file's under the core's id, which no plugin may take.
#[test]
fn the_workspace_configurators_file_names_its_name_tier_effort_and_no_tools() {
    use crate::plugin::names::CORE_ID;
    let w = workspace_configurator();
    assert_eq!(WORKSPACE_CONFIGURATOR, format!("{CORE_ID}.{}", w.name));
    assert_eq!(WORKSPACE_CONFIGURATOR, "papote.workspace-configurator");
    assert_eq!(
        WORKSPACE_CONFIGURATOR_SOURCE,
        "crates/papote-core/src/agents/workspace-configurator.md"
    );
    assert_eq!(w.model, Some(AgentModel::Tier { tier: Tier::Best }));
    assert_eq!(w.effort, Some(crate::choice::Effort::High));
    assert_eq!(w.tools, None, "every tool, like the Assistant");
    assert!(w.disallowed_tools.is_empty());
    assert!(w.ignored.is_empty() && w.unmapped_tools.is_empty());
    assert!(
        w.body
            .starts_with("You are Papote's workspace configurator.")
    );
}

/// It reads the use cases through the guide it is served by.
#[test]
fn the_workspace_configurators_body_names_the_workspaces_guide() {
    assert!(
        workspace_configurator()
            .body
            .contains("papote__guide with plugin `workspaces`")
    );
}

/// An override is first written from the file: it fits the default cap with room to add.
#[test]
fn the_workspace_configurators_file_leaves_room_under_the_default_cap() {
    let cap = crate::conversation::WorkspaceSettings::default().instructions_max_bytes;
    assert!(
        WORKSPACE_CONFIGURATOR_FILE.len() + 512 <= cap as usize,
        "{} bytes of {cap}",
        WORKSPACE_CONFIGURATOR_FILE.len()
    );
}
