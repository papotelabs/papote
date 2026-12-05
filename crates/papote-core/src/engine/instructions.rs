//! The instructions of a step, gathered through the ports and written by
//! [`crate::instructions::Layers::render`]: Papote's rules, the workspace and the plugins the
//! agent can propose, a note per added plugin, the agent's own (the body of its file; the
//! Assistant's fixed text).

use super::drive::Run;
use super::home::OUTSIDE_WORKSPACE_NOTE;
use super::{Engine, EngineError};
use crate::ids::WorkspaceSlug;
use crate::instructions::{Layers, PluginLine, ProposableLine, WorkspaceLayer};
use crate::learn::lesson::INSTRUCTIONS_FILE;
use crate::plugin::added::proposable;
use crate::propose::PROPOSE_PLUGIN;

impl Engine {
    /// The instructions of one model call of `run`'s conversation, read again at every step, so a plugin
    /// added or removed, a workspace renamed or a conversation moved into a workspace counts
    /// from the next step. Outside any workspace: the rules and [`OUTSIDE_WORKSPACE_NOTE`].
    pub(super) async fn system_prompt_for(&self, run: &Run) -> Result<String, EngineError> {
        let conv = &run.conv;
        let rules = &self.config.system_prompt;
        let layers = match &conv.workspace {
            None => Layers {
                rules: format!("{rules}\n\n{OUTSIDE_WORKSPACE_NOTE}"),
                workspace: None,
                agent: run.agent.instructions.clone(),
            },
            Some(slug) => Layers {
                rules: rules.clone(),
                workspace: Some(
                    self.workspace_layer(slug, run.agent.filter.allows(PROPOSE_PLUGIN))
                        .await?,
                ),
                // Layer 4: the agent file's body; the Assistant's fixed text for the Assistant.
                agent: run.agent.instructions.clone(),
            },
        };
        Ok(layers.render())
    }

    /// Whether Settings › Experimental has experimental plugins on, read now.
    pub(super) fn experimental_plugins(&self) -> bool {
        self.flag_source.flags().experimental_plugins
    }

    /// Layers 2 and 3 of `slug`: its name and folder, and the plugins added to it, sorted by
    /// id, each with its manifest's name, `note` and whether it has a guide, as found now. A
    /// plugin added but no longer found is listed by its id alone. When `can_propose` (the
    /// agent may call `papote.propose_plugin`), the "plugins first" rule and the installed
    /// plugins it could propose follow.
    async fn workspace_layer(
        &self,
        slug: &WorkspaceSlug,
        can_propose: bool,
    ) -> Result<WorkspaceLayer, EngineError> {
        let ws = self.workspace(slug).await?;
        let added = self.ports.store.added_plugins(slug).await?;
        let found = self.ports.plugins.found();
        let mut plugins: Vec<PluginLine> = added
            .iter()
            .map(|grant| {
                let id = grant.plugin.as_str();
                let manifest = found.get(id);
                PluginLine {
                    id: id.to_owned(),
                    name: manifest.map(|m| m.name.clone()),
                    note: manifest.and_then(|m| m.note.clone()),
                    has_guide: manifest.is_some_and(|m| m.guide.is_some()),
                }
            })
            .collect();
        plugins.sort_by(|a, b| a.id.cmp(&b.id));
        let proposable = if can_propose {
            proposable(&found, &added, self.experimental_plugins())
                .into_iter()
                .map(|m| ProposableLine {
                    id: m.id.to_string(),
                    name: m.name.clone(),
                    description: m.description.clone(),
                })
                .collect()
        } else {
            Vec::new()
        };
        // Unreadable: left out, as an agent file that does not load is; never a failed step.
        let instructions = match &ws.folder {
            Some(folder) => self
                .agent_files
                .read_text(folder, INSTRUCTIONS_FILE)
                .await
                .ok()
                .flatten(),
            None => None,
        };
        Ok(WorkspaceLayer {
            name: ws.name,
            folder: ws.folder,
            plugins,
            can_propose,
            proposable,
            instructions,
        })
    }
}
