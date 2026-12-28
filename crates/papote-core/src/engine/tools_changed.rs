//! Whether a call an outside agent asked for changed the tools it is offered (wiki: Agent
//! protocol › Tools of a conversation, the Claude Code row). A segment's list is fixed when it
//! starts, so after such a call the engine ends the segment and the turn goes on in a new one,
//! which lists what the call's result promised
//! ([`SegmentEnd::ToolsChanged`](super::outside::SegmentEnd::ToolsChanged)). What the agent
//! does with the list is its adapter's: Claude Code's lists the tools added since its session
//! started as tools to load on demand, so the start of its request, and its prompt cache,
//! stay as they were.
//!
//! Only the calls of [`MAY_CHANGE_TOOLS`] are looked at, and the list is compared before and
//! after the call, never with the segment's own: a tool the person added while the segment ran
//! still waits for the next message, and a call that changed nothing (already added, an error,
//! a refusal, a plugin with no tool) ends no segment, since each one started costs a model
//! call.

use super::Engine;
use super::drive::Run;
use super::signal::{Flag, race};
use super::tools::plugin_tool;
use crate::add_plugin_source::{ADD_PLUGIN_SOURCE, RELOAD_PLUGIN_SOURCE};
use crate::call_agent::CALL_AGENT;
use crate::link_mcp::LINK_MCP;
use crate::permission_tools::REQUEST_PERMISSION;
use crate::propose::PROPOSE_PLUGIN;
use crate::provider::ToolSpec;
use crate::request_tool::REQUEST_TOOL;
use crate::restart_plugin::RESTART_PLUGIN;
use crate::tools::dotted_name;
use std::collections::BTreeSet;

/// The core tools whose call may change, at once, the tools their caller is offered: a tool
/// added to the conversation, a plugin added to the workspace, read again from its folder or
/// started again (a backend lists its tools when it starts; a grant of a folder starts it
/// again), an MCP link turned on, and a called agent, which may have done any of these.
const MAY_CHANGE_TOOLS: &[&str] = &[
    REQUEST_TOOL,
    PROPOSE_PLUGIN,
    LINK_MCP,
    ADD_PLUGIN_SOURCE,
    RELOAD_PLUGIN_SOURCE,
    RESTART_PLUGIN,
    REQUEST_PERMISSION,
    CALL_AGENT,
];

/// What a run was offered before a call that may change it ([`Engine::tools_before`]).
pub(super) struct Offered {
    /// Its tools.
    tools: Vec<ToolSpec>,
    /// The plugins whose start was already under way
    /// ([`PluginHost::unsettled`](crate::plugin::PluginHost::unsettled)): the call did not
    /// start them, so its result does not wait for them.
    unsettled: BTreeSet<String>,
}

impl Engine {
    /// What `run` is offered before a call of `name`, when that call may change it; `None` for
    /// any other call, which reads nothing, and when the person stopped the turn meanwhile.
    pub(super) async fn tools_before(&self, run: &Run, name: &str, stop: &Flag) -> Option<Offered> {
        if !MAY_CHANGE_TOOLS.contains(&name) {
            return None;
        }
        // The list first: reading it starts the plugins never started, under way from then on.
        let tools = self.tools_for(run, stop).await?;
        let unsettled = self.unsettled_plugins(run);
        Some(Offered { tools, unsettled })
    }

    /// Whether `run` is offered other tools now than `before`, what [`Engine::tools_before`]
    /// read: a tool more or less, or one whose description or arguments changed. Never for a
    /// call that was not looked at, nor once the person stopped the turn.
    ///
    /// A backend lists its tools when it starts, so the starts the call caused (a plugin it
    /// added, read again from its folder or started again) are waited for first, their
    /// component's compile included
    /// ([`PluginHost::settle_starts`](crate::plugin::PluginHost::settle_starts)): what is read
    /// here is what the next segment lists. That wait ends when each has started or failed to,
    /// or when the person stops the turn. A plugin already starting before the call is not
    /// waited for: a call that has nothing to do with it goes on at once. While it still
    /// starts it has no list yet, which is not a change: its tools are left out of both sides,
    /// so the segment keeps the list it has rather than start again without them.
    pub(super) async fn tools_changed(
        &self,
        run: &Run,
        before: Option<Offered>,
        stop: &Flag,
    ) -> bool {
        let Some(before) = before else {
            return false;
        };
        let listed = async {
            if let Some(workspace) = &run.conv.workspace {
                let plugins = &self.ports.plugins;
                plugins.settle_starts(workspace, &before.unsettled).await;
            }
            self.tools_split(run).await.0
        };
        let Some(after) = race(stop, listed).await else {
            return false;
        };
        after != before.tools && differ(&before.tools, &after, &self.unsettled_plugins(run))
    }

    /// The plugins of `run`'s workspace whose start is under way, as the host has them now.
    fn unsettled_plugins(&self, run: &Run) -> BTreeSet<String> {
        match &run.conv.workspace {
            Some(workspace) => self.ports.plugins.unsettled(workspace),
            None => BTreeSet::new(),
        }
    }
}

/// Whether `before` and `after` hold other tools, in any order, those of the `starting`
/// plugins left out.
fn differ(before: &[ToolSpec], after: &[ToolSpec], starting: &BTreeSet<String>) -> bool {
    let known = |tools: &[ToolSpec]| {
        let mut known: Vec<ToolSpec> = tools
            .iter()
            .filter(|t| {
                plugin_tool(&dotted_name(&t.name))
                    .is_none_or(|(plugin, _)| !starting.contains(plugin.as_str()))
            })
            .cloned()
            .collect();
        known.sort_by(|a, b| a.name.cmp(&b.name));
        known
    };
    known(before) != known(after)
}

#[cfg(test)]
mod tests {
    use super::differ;
    use crate::provider::ToolSpec;
    use serde_json::json;
    use std::collections::BTreeSet;

    fn tool(name: &str, description: &str) -> ToolSpec {
        ToolSpec {
            name: name.into(),
            description: description.into(),
            input_schema: json!({ "type": "object" }),
        }
    }

    #[test]
    fn a_tool_more_less_or_changed_differs_and_another_order_does_not() {
        let none = BTreeSet::new();
        let (ask, build) = (tool("papote__ask", ""), tool("app__build", ""));
        let both = [ask.clone(), build.clone()];
        let alone = std::slice::from_ref(&ask);
        assert!(differ(alone, &both, &none), "one more");
        assert!(differ(&both, alone, &none), "one less");
        let reworded = [ask.clone(), tool("app__build", "Builds the project.")];
        assert!(differ(&both, &reworded, &none), "another description");
        let mut schema = both.clone();
        schema[1].input_schema = json!({ "type": "object", "required": ["target"] });
        assert!(differ(&both, &schema, &none), "other arguments");
        assert!(!differ(&both, &[build, ask], &none), "the same, reordered");
    }

    #[test]
    fn the_tools_of_a_plugin_still_starting_are_not_compared() {
        let starting: BTreeSet<String> = ["app".to_owned()].into();
        let (ask, build) = (tool("papote__ask", ""), tool("app__build", ""));
        let before = [ask.clone(), build];
        // Its list is not known yet: gone from the host's answer, which is not a change.
        assert!(!differ(&before, std::slice::from_ref(&ask), &starting));
        // Another plugin's tool still counts, and so does a core tool.
        let more = [ask.clone(), tool("git__status", "")];
        assert!(differ(&before, &more, &starting));
        assert!(differ(&before, &[], &starting));
    }
}
