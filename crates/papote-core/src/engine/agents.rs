//! A workspace's agents (wiki: Agent protocol › Agents are Markdown files): the Assistant, the
//! workspace's `.papote/agents/*.md` and the files its added plugins lend, read again each time
//! they are asked for, so an edited file counts from the next conversation or turn.
//!
//! A turn takes its agent once, when its loop starts ([`RunAgent`]): the body of the file is
//! layer 4 of the instructions and its `tools`/`disallowedTools` filter what is offered and
//! what may be called. A conversation whose agent is no longer loaded (file deleted, broken,
//! plugin removed) gets the [`crate::agent_file::ALWAYS_PRESENT`] tools only, and says so in
//! layer 4: a missing file never widens what the agent may do.

use super::{Engine, EngineError};
use crate::agent_file::{
    Agent, AgentEntry, AgentFiles, AgentOrigin, AgentsSnapshot, FileChoice, Tier, ToolFilter,
    assemble_with, override_path,
};
use crate::choice::{ASSISTANT, AgentOption, ChoiceOptions};
use crate::ids::WorkspaceSlug;
use crate::learn::{TEACHER, TEACHER_INSTRUCTIONS, teacher_filter, teacher_override_body};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The Assistant's display name.
const ASSISTANT_LABEL: &str = "Assistant";

/// The Assistant's own instructions, its layer 4: who it is. Fixed text, so the prompt of an
/// Assistant conversation stays the same from step to step for the provider's cache.
pub const ASSISTANT_INSTRUCTIONS: &str = "You are the Assistant of Papote.";

/// What a turn takes from its agent.
#[derive(Debug, Clone)]
pub(super) struct RunAgent {
    /// Layer 4.
    pub instructions: Option<String>,
    /// The tools it may be offered and call.
    pub filter: ToolFilter,
}

impl Engine {
    /// Reads workspaces' agent files through `files` (the server's reads the disk); without
    /// it every workspace has the Assistant alone.
    pub fn with_agent_files(mut self, files: Arc<dyn AgentFiles>) -> Self {
        self.agent_files = files;
        self
    }

    /// Every agent of workspace `slug`, loaded or not: the Assistant, the workspace's files
    /// (none without a folder), then those of the plugins added to it. The slug must exist.
    pub async fn agents(&self, slug: &WorkspaceSlug) -> Result<Vec<Agent>, EngineError> {
        let ws = self.workspace(slug).await?;
        let (workspace, overrides) = match &ws.folder {
            Some(folder) => (
                self.agent_files.workspace_files(folder).await,
                self.agent_files.override_files(folder).await,
            ),
            None => (Vec::new(), Vec::new()),
        };
        let mut plugins = BTreeMap::new();
        for grant in self.ports.store.added_plugins(slug).await? {
            let id = grant.plugin.as_str();
            let files = self.ports.plugins.agent_files(id).await;
            if !files.is_empty() {
                plugins.insert(id.to_owned(), files);
            }
        }
        Ok(assemble_with(workspace, plugins, overrides))
    }

    /// The workspace file to open for agent `name` of `slug`: a workspace agent's own file, or
    /// the override of Papote's own or of a plugin's agent
    /// ([`crate::agent_file::OVERRIDES_DIR`]), written first
    /// from the built-in text or the plugin's file when it does not exist yet. Answers the
    /// path, relative to the workspace's folder.
    pub async fn agent_override(
        &self,
        slug: &WorkspaceSlug,
        name: &str,
    ) -> Result<String, EngineError> {
        let ws = self.workspace(slug).await?;
        let Some(folder) = ws.folder.clone() else {
            return Err(EngineError::Invalid(format!(
                "workspace {slug} has no folder to keep an agent file in"
            )));
        };
        let agents = self.agents(slug).await?;
        let Some(agent) = agents.into_iter().find(|a| a.entry.name == name) else {
            return Err(EngineError::Invalid(format!(
                "no agent named {name} in workspace {slug}"
            )));
        };
        if let Some(path) = &agent.entry.override_path {
            return Ok(path.clone());
        }
        let seed = match &agent.entry.origin {
            AgentOrigin::Workspace => {
                return agent
                    .entry
                    .path
                    .clone()
                    .ok_or_else(|| EngineError::Invalid(format!("{name} has no file")));
            }
            AgentOrigin::Papote => format!(
                "---\nname: {name}\ndescription: \"{}\"\n---\n\n{ASSISTANT_INSTRUCTIONS}\n",
                agent
                    .entry
                    .description
                    .replace('\\', "\\\\")
                    .replace('"', "\\\"")
            ),
            AgentOrigin::Plugin { plugin } => {
                if !agent.entry.loaded() {
                    return Err(EngineError::Invalid(format!(
                        "{name} does not load, so it cannot be overridden"
                    )));
                }
                let path = agent.entry.path.clone().unwrap_or_default();
                let files = self.ports.plugins.agent_files(plugin).await;
                match files.into_iter().find(|f| f.path == path).map(|f| f.text) {
                    Some(Ok(text)) => text,
                    Some(Err(e)) => {
                        return Err(EngineError::Invalid(format!(
                            "{plugin}'s {path} could not be read: {e}"
                        )));
                    }
                    None => {
                        return Err(EngineError::Invalid(format!(
                            "{plugin} no longer lends {path}"
                        )));
                    }
                }
            }
        };
        let path = override_path(name);
        self.agent_files
            .write_text(&folder, &path, &seed)
            .await
            .map_err(|e| EngineError::Invalid(format!("{path} could not be written: {e}")))?;
        Ok(path)
    }

    /// The snapshot of `workspace/<slug>/agents`.
    pub async fn agents_snapshot(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<AgentsSnapshot, EngineError> {
        let agents = self.agents(slug).await?;
        Ok(AgentsSnapshot {
            agents: agents.into_iter().map(|a| a.entry).collect(),
        })
    }

    /// What the chip offers in workspace `slug`: its loaded agents; outside any workspace
    /// (`None`), the Assistant alone.
    pub async fn choice_options_in(
        &self,
        slug: Option<&WorkspaceSlug>,
    ) -> Result<ChoiceOptions, EngineError> {
        Ok(self.agent_choices(slug).await?.1)
    }

    /// The agents of `slug` (none outside a workspace) and what the chip offers from them,
    /// read once for a request that needs both.
    pub(super) async fn agent_choices(
        &self,
        slug: Option<&WorkspaceSlug>,
    ) -> Result<(Vec<Agent>, ChoiceOptions), EngineError> {
        let mut options = self.choice_options();
        let Some(slug) = slug else {
            return Ok((Vec::new(), options));
        };
        let agents = self.agents(slug).await?;
        options.agents = agents
            .iter()
            .filter(|a| a.entry.loaded())
            .map(|a| option_of(&a.entry))
            .collect();
        Ok((agents, options))
    }

    /// The agent file step of a new conversation of `agent` in `slug`: its model (exact or a
    /// tier) and effort.
    pub(super) async fn file_choice(
        &self,
        slug: &WorkspaceSlug,
        agent: &str,
    ) -> Result<FileChoice, EngineError> {
        if agent == TEACHER {
            return Ok(file_choice_in(&[], agent));
        }
        match self.agents(slug).await {
            Ok(agents) => Ok(file_choice_in(&agents, agent)),
            // The Assistant of a workspace gone runs on the built-in text.
            Err(EngineError::NotFound { .. }) if agent == ASSISTANT => Ok(FileChoice::default()),
            Err(e) => Err(e),
        }
    }

    /// What `turn` runs with when its agent is `agent`: [`Engine::run_agent`], its tools
    /// bounded by those of each agent the turn was handed over from
    /// ([`crate::conversation::Turn::handed_from`]), so a handoff never widens the caller's
    /// tools (wiki: Agent protocol › Calling another agent). The bound is read from the files
    /// as they are now: an agent no longer loaded leaves only the always-present tools.
    pub(super) async fn turn_agent(
        &self,
        slug: Option<&WorkspaceSlug>,
        turn: &crate::conversation::Turn,
        agent: &str,
    ) -> Result<RunAgent, EngineError> {
        let mut own = self.run_agent(slug, agent).await?;
        for from in &turn.handed_from {
            let caller = self.run_agent(slug, from).await?;
            own.filter = own.filter.within(caller.filter);
        }
        Ok(own)
    }

    /// What a turn of `agent` in `slug` (`None`: outside any workspace) runs with. The teacher
    /// is Papote's own, like the Assistant, but listed nowhere: only `conversation.learn`
    /// starts it.
    pub(super) async fn run_agent(
        &self,
        slug: Option<&WorkspaceSlug>,
        agent: &str,
    ) -> Result<RunAgent, EngineError> {
        if agent == ASSISTANT || agent.is_empty() {
            // The workspace's override, when it has one that loads; else the built-in text.
            let own = match slug {
                Some(slug) => self.assistant(slug).await?.filter(|a| {
                    a.entry.override_path.is_some() && a.entry.override_problem.is_none()
                }),
                None => None,
            };
            return Ok(match own {
                Some(a) => RunAgent {
                    filter: a.filter(),
                    instructions: Some(a.instructions),
                },
                None => RunAgent {
                    instructions: Some(ASSISTANT_INSTRUCTIONS.to_owned()),
                    filter: ToolFilter::default(),
                },
            });
        }
        if agent == TEACHER {
            // The tools are the teacher's whatever its override says.
            return Ok(RunAgent {
                instructions: Some(self.teacher_instructions(slug).await),
                filter: teacher_filter(),
            });
        }
        let found = match slug {
            Some(slug) => self.loaded_agent(slug, agent).await?,
            None => None,
        };
        Ok(match found {
            Some(a) => RunAgent {
                filter: a.filter(),
                instructions: Some(a.instructions),
            },
            None => RunAgent {
                instructions: Some(format!(
                    "Your agent file (`{agent}`) is no longer found or no longer loads, so you \
                     have only papote__ask, papote__confirm and papote__notify. Tell the person."
                )),
                filter: ToolFilter::always_present_only(),
            },
        })
    }

    /// The teacher's instructions in `slug`: the body of the workspace's override
    /// (`.papote/agents/overrides/papote.teacher.md`) when it exists and loads, else the
    /// built-in text. Never fails: a missing workspace or a file that cannot be read is the
    /// built-in text.
    pub(super) async fn teacher_instructions(&self, slug: Option<&WorkspaceSlug>) -> String {
        self.teacher_override(slug)
            .await
            .unwrap_or_else(|| TEACHER_INSTRUCTIONS.to_owned())
    }

    /// The body of the teacher's override in `slug`, when there is one that loads.
    pub(super) async fn teacher_override(&self, slug: Option<&WorkspaceSlug>) -> Option<String> {
        let folder = self.workspace(slug?).await.ok()?.folder?;
        let text = self
            .agent_files
            .read_text(&folder, &override_path(TEACHER))
            .await
            .ok()??;
        teacher_override_body(&text)
    }

    /// The Assistant as workspace `slug` has it (with its override, if any); `None` for a
    /// workspace that no longer exists, so a turn there still runs on the built-in text.
    async fn assistant(&self, slug: &WorkspaceSlug) -> Result<Option<Agent>, EngineError> {
        match self.agents(slug).await {
            Ok(agents) => Ok(agents.into_iter().find(|a| a.entry.name == ASSISTANT)),
            Err(EngineError::NotFound { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub(super) async fn loaded_agent(
        &self,
        slug: &WorkspaceSlug,
        name: &str,
    ) -> Result<Option<Agent>, EngineError> {
        Ok(self
            .agents(slug)
            .await?
            .into_iter()
            .find(|a| a.entry.loaded() && a.entry.name == name))
    }
}

/// The agent file step of a new conversation of `agent`, from its workspace's `agents` as
/// [`Engine::agents`] lists them: the Assistant's override (when one loads) or a loaded agent's
/// file; the Teacher always takes the best tier.
pub(super) fn file_choice_in(agents: &[Agent], agent: &str) -> FileChoice {
    // Finding what went wrong is the hardest reading there is (decision 9).
    if agent == TEACHER {
        return FileChoice {
            tier: Some(Tier::Best),
            ..FileChoice::default()
        };
    }
    agents
        .iter()
        .find(|a| a.entry.name == agent)
        .filter(|a| match agent == ASSISTANT {
            // Its override's model and effort, when it has one that loads.
            true => a.entry.override_path.is_some() && a.entry.override_problem.is_none(),
            false => a.entry.loaded(),
        })
        .map(|a| a.entry.file_choice())
        .unwrap_or_default()
}

/// The chip's entry: the Assistant's display name, a file agent's name.
fn option_of(entry: &AgentEntry) -> AgentOption {
    let label = match entry.origin {
        AgentOrigin::Papote if entry.name == ASSISTANT => ASSISTANT_LABEL.to_owned(),
        _ => entry.name.clone(),
    };
    AgentOption {
        name: entry.name.clone(),
        label,
    }
}
