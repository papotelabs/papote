//! The instructions of a step, gathered through the ports and written by
//! [`crate::instructions::Layers::render`]: Papote's rules and the Permissions section, written
//! for the step's setup ([`crate::conditions::Setup`]: the tools it offers, the plugins added,
//! whether the workspace's folder is a Git repository) and the conversation's level, the
//! workspace and the plugins the agent can propose, a note per added plugin, the agent's own
//! (the body of its file; the Assistant's fixed text, or its Home file's outside any
//! workspace).

use super::drive::Run;
use super::{Engine, EngineError};
use crate::conditions::Setup;
use crate::ids::WorkspaceSlug;
use crate::instructions::{Layers, LinkLine, PluginLine, ProposableLine, WorkspaceLayer};
use crate::learn::lesson::INSTRUCTIONS_FILE;
use crate::plugin::added::proposable;
use crate::prompt_texts::IncludedFiles;
use crate::propose::PROPOSE_PLUGIN;
use crate::provider::ToolSpec;
use crate::tools::dotted_name;

impl Engine {
    /// The instructions of one model call of `run`'s conversation, read again at every step, so a plugin
    /// added or removed, a workspace renamed or a conversation moved into a workspace counts
    /// from the next step. Outside any workspace layers 2 and 3 are empty: the rules, then the
    /// agent's own, which for the Assistant is its Home file ([`crate::agents::home`]) and says
    /// what a conversation lacks there.
    ///
    /// `offered` is the list the step is served ([`Engine::tools_for`]), tools loaded on demand
    /// included: what the conditions on a tool are judged by, so a block is written exactly
    /// when the agent has the tool it names.
    ///
    /// With the text, the files that went into it and their texts
    /// ([`crate::prompt_texts::IncludedFiles`]): the caller makes the call's record from them
    /// and the text it sends ([`IncludedFiles::record`]), which may add to it.
    pub(super) async fn system_prompt_for(
        &self,
        run: &Run,
        offered: &[ToolSpec],
    ) -> Result<(String, IncludedFiles), EngineError> {
        let conv = &run.conv;
        let mut setup = Setup {
            tools: offered.iter().map(|t| dotted_name(&t.name)).collect(),
            ..Setup::default()
        };
        let workspace = match &conv.workspace {
            None => None,
            Some(slug) => Some(self.workspace_layer_of(run, slug, &mut setup).await?),
        };
        let mut layers = Layers {
            rules: self.config.system_prompt.clone(),
            setup,
            workspace,
            // Layer 4: the agent file's body; the Assistant's fixed text for the Assistant.
            agent: run.agent.instructions.clone(),
        };
        // The files are named from the agent's own text, before the block Papote writes: an
        // agent file with an empty body is not a source, even when the block follows it.
        let files = IncludedFiles::of(&layers, run.agent.source.as_ref());
        if let Some(slug) = &conv.workspace {
            let folder = layers.workspace.as_ref().and_then(|w| w.folder.as_deref());
            self.watch_instruction_files(slug, folder, &files).await?;
        }
        // An unattended run's layer 4 ends with what Papote tells it of the run.
        if let Some(block) = self.unattended_block(run) {
            layers.agent = Some(match layers.agent.take() {
                Some(own) => format!("{own}\n\n{block}"),
                None => block,
            });
        }
        // A secret conversation's agent is told so, in the same words on every step.
        if conv.secret {
            layers.agent = Some(match layers.agent.take() {
                Some(own) => format!("{own}\n\n{}", super::secret::CONTEXT_LINE),
                None => super::secret::CONTEXT_LINE.to_owned(),
            });
        }
        Ok((layers.render(), files))
    }

    /// Layers 2 and 3 for `run`, in `slug`: the workspace and its plugins, then the MCP links
    /// its turn offers (frozen for the turn, as their tools are), and whether the agent may
    /// propose a plugin. Puts the workspace's facts into `setup` (the plugins added, whether
    /// its folder is a Git repository), then writes the Permissions section for it, by the
    /// level `run`'s acts are judged by: a called agent's is its caller's.
    async fn workspace_layer_of(
        &self,
        run: &Run,
        slug: &WorkspaceSlug,
        setup: &mut Setup,
    ) -> Result<WorkspaceLayer, EngineError> {
        let filter = &run.tool_filter();
        let mut layer = self
            .workspace_layer(slug, filter.allows(PROPOSE_PLUGIN), setup)
            .await?;
        layer.links = self
            .turn_links(run)
            .await
            .links()
            .map(|l| LinkLine {
                id: l.id.to_string(),
                name: l.name.clone(),
            })
            .collect();
        let here = run.level_here();
        layer.permissions =
            crate::permission_text::render(&here.level, &here.always_deny, &run.sizes, setup);
        Ok(layer)
    }

    /// Whether Settings › Experimental has experimental plugins on, read now.
    pub(super) fn experimental_plugins(&self) -> bool {
        self.flag_source.flags().experimental_plugins
    }

    /// Layers 2 and 3 of `slug`: its name and folder, and the plugins added to it, sorted by
    /// id, each with its manifest's name, `note`, `instructions`, whether its tools map names a
    /// tool and whether it has a guide, as found now. A
    /// plugin added but no longer found is listed by its id alone. When `can_propose` (the
    /// agent may call `papote.propose_plugin`), the "plugins first" rule and the installed
    /// plugins it could propose follow. The plugins added and whether the folder is a Git
    /// repository go into `setup`.
    async fn workspace_layer(
        &self,
        slug: &WorkspaceSlug,
        can_propose: bool,
        setup: &mut Setup,
    ) -> Result<WorkspaceLayer, EngineError> {
        let ws = self.workspace(slug).await?;
        // A plugin held back (given to another copy) brings no note or guide.
        let added = self.added_in_force(slug).await?;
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
                    instructions: manifest.map(|m| m.instructions.clone()).unwrap_or_default(),
                    // From the manifest's tools map: the host's list is the step's, already in
                    // the setup, and says nothing of a plugin that offers none to this agent.
                    lends_tools: manifest.is_some_and(|m| !m.tools.is_empty()),
                    has_guide: manifest.is_some_and(|m| m.guide.is_some()),
                }
            })
            .collect();
        plugins.sort_by(|a, b| a.id.cmp(&b.id));
        setup.plugins = plugins.iter().map(|p| p.id.clone()).collect();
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
        setup.git = match &ws.folder {
            Some(folder) => self.agent_files.is_git_repository(folder).await,
            None => false,
        };
        Ok(WorkspaceLayer {
            permissions: String::new(),
            name: ws.name,
            folder: ws.folder,
            plugins,
            can_propose,
            proposable,
            links: Vec::new(),
            instructions,
        })
    }
}
