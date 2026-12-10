//! `papote.find_place` in the loop (wiki: Show links, The catalogue tool): the shell's places,
//! and in a workspace those of the plugins added to it, read now, ranked
//! ([`crate::find_place`]). No card, no wait: it reads the manifests and the shipped table.

use super::Engine;
use super::drive::Run;
use super::tools::ToolStep;
use crate::find_place::{parse_find_place, rank, render, shell_candidates};
use crate::find_place_plugins::plugin_places;
use crate::plugin::added::PluginGrant;
use serde_json::Value;

impl Engine {
    /// `papote.find_place` for the conversation of `run`; `added` are the plugins added to its
    /// workspace (empty outside one). A plugin only installed or offered lends no place, and a
    /// tab whose `when` is false now lends none.
    pub(super) fn find_place_tool(
        &self,
        run: &Run,
        input: &Value,
        added: &[PluginGrant],
    ) -> ToolStep {
        let args = match parse_find_place(input) {
            Ok(args) => args,
            Err(e) => return ToolStep::error(e),
        };
        let workspace = run.conv.workspace.as_ref();
        let mut places = shell_candidates(workspace);
        if let Some(ws) = workspace {
            let found = self.ports.plugins.found();
            for grant in added {
                let plugin = grant.plugin.as_str();
                if let Some(manifest) = found.get(plugin) {
                    let shows = |tab: &crate::plugin::contribute::TabEntry| {
                        self.when_holds(plugin, tab.when.as_ref(), Some(ws))
                    };
                    places.extend(plugin_places(manifest, ws, &shows));
                }
            }
        }
        ToolStep::ok(render(&rank(places, &args.words), !args.words.is_empty()))
    }
}
