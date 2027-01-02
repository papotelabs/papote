//! The Assistant's `upfrontTools`: each one a core tool a workspace's conversation is offered,
//! so a rename there fails here rather than quietly defer an essential tool.

use super::assistant;
use crate::tools::{core_tools_for, dotted_name};

#[test]
fn the_assistants_upfront_tools_are_all_core_tools_of_a_workspace() {
    let listed = assistant()
        .upfront_tools
        .as_ref()
        .expect("the Assistant names its upfront tools");
    assert!(!listed.is_empty());
    // The core's tools, the command tools beside them (`papote.run_trimmed`,
    // `papote.read_output`): a workspace whose engine runs commands offers both.
    let core: Vec<String> = core_tools_for(true)
        .into_iter()
        .chain(crate::command::command_tools())
        .map(|t| dotted_name(&t.name))
        .collect();
    for name in listed {
        assert!(!name.contains('*'), "{name}: named one by one");
        assert!(core.contains(name), "{name} is no core tool of a workspace");
    }
    // It names no plugin: a plugin marks its own essential tools in its manifest.
    assert!(
        listed.iter().all(|n| n.starts_with("papote.")),
        "{listed:?}"
    );
    assert!(
        assistant().tools.is_none(),
        "every tool is still offered, upfront or not"
    );
}
