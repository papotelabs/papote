//! A workspace's agents (wiki: Agent protocol › Agents are Markdown files): Papote's own (the
//! Assistant, the agent writer), the workspace's `.papote/agents/*.md` and the files its added
//! plugins lend, read again each time they are asked for, so an edited file counts from the next
//! conversation or turn.
//!
//! A turn takes its agent once, when its loop starts ([`RunAgent`]): the body of the file is
//! layer 4 of the instructions and its `tools`/`disallowedTools` filter what is offered and
//! what may be called. A conversation whose agent is no longer loaded (file deleted, broken,
//! plugin removed) gets the [`crate::agent_file::ALWAYS_PRESENT`] tools only, and says so in
//! layer 4: a missing file never widens what the agent may do.
//!
//! Outside any workspace the Assistant runs on its Home file ([`crate::agents::home`]). A turn
//! that moves its conversation into a workspace (`papote.create_workspace`) takes its agent
//! again there ([`Engine::publish_header`]), so its next step is the workspace's Assistant.

use super::{Engine, EngineError};
use crate::agent_file::{
    Agent, AgentEntry, AgentFiles, AgentOrigin, AgentsSnapshot, FileChoice, ToolFilter,
    assemble_with, assistant_agent, override_path, teacher_agent,
};
use crate::agents::{AGENT_WRITER, SETTINGS_AGENT, WORKSPACE_CONFIGURATOR};
use crate::choice::{ASSISTANT, AgentOption, ChoiceOptions};
use crate::conversation_tools::LiveTools;
use crate::ids::WorkspaceSlug;
use crate::learn::{TEACHER, teacher_filter, teacher_instructions, teacher_override_body};
use crate::prompt_sources::PromptSourceKind;
use crate::prompt_texts::SourceText;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The Assistant's display name.
const ASSISTANT_LABEL: &str = "Assistant";

/// The agent writer's display name; its name ([`AGENT_WRITER`]) stays what a conversation
/// stores and `papote.call_agent` takes.
const AGENT_WRITER_LABEL: &str = "Agent writer";

/// The Settings agent's display name; its name ([`SETTINGS_AGENT`]) is what is stored.
const SETTINGS_LABEL: &str = "Settings";

/// The workspace configurator's display name; its name ([`WORKSPACE_CONFIGURATOR`]) is what is
/// stored.
const WORKSPACE_CONFIGURATOR_LABEL: &str = "Workspace configurator";

/// What a turn takes from its agent.
#[derive(Debug, Clone)]
pub(super) struct RunAgent {
    /// Layer 4.
    pub instructions: Option<String>,
    /// The file [`RunAgent::instructions`] were read from and its text, for the call's record
    /// ([`crate::prompt_sources`]); `None` when they come from no file (an agent not found).
    pub source: Option<SourceText>,
    /// The tools its own file gives. What a step may use is [`RunAgent::effective`], with the
    /// conversation's live changes and the bounds below.
    pub own: ToolFilter,
    /// The files of the agents the turn was handed over from, first first: the bound of a
    /// handoff, each layer taking the conversation's live changes too.
    pub handed: Vec<ToolFilter>,
    /// A nested run's caller's tools as they stood when it called: the bound of the call.
    pub caller: Option<ToolFilter>,
    /// Taken outside any workspace: no longer the conversation's once it moves into one.
    pub outside: bool,
}

impl RunAgent {
    /// The tools a step may be offered and call, `live` being the conversation's changes that
    /// bear on the run: its file with them, within each agent it was handed over from (with
    /// them too: the person's decision does not lapse because the work moved agent), within
    /// its caller's.
    pub fn effective(&self, live: &LiveTools) -> ToolFilter {
        let layer = |f: &ToolFilter| {
            f.clone()
                .with_changes(live.added.clone(), live.removed.clone())
        };
        let mut filter = layer(&self.own);
        for from in &self.handed {
            filter = filter.within(layer(from));
        }
        if let Some(caller) = &self.caller {
            filter = filter.within(caller.clone());
        }
        filter
    }

    /// Check 4 of `papote.request_tool`: whether every filter the run is bounded by (each agent
    /// it was handed over from, with `live`; its caller) lets `name` through.
    pub fn within_bounds(&self, live: &LiveTools, name: &str) -> bool {
        let handed = self.handed.iter().all(|f| {
            f.clone()
                .with_changes(live.added.clone(), live.removed.clone())
                .allows(name)
        });
        handed
            && self
                .caller
                .as_ref()
                .is_none_or(|c| crate::tools::offered_to(c, name))
    }
}

impl Engine {
    /// Reads workspaces' agent files through `files` (the server's reads the disk); without
    /// it every workspace has Papote's own agents alone.
    pub fn with_agent_files(mut self, files: Arc<dyn AgentFiles>) -> Self {
        self.agent_files = files;
        self
    }

    /// Every agent of workspace `slug`, loaded or not: Papote's own (the Assistant, the agent
    /// writer), the workspace's files (none without a folder), then those of the plugins added
    /// to it. The slug must exist.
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
    /// ([`crate::agent_file::OVERRIDES_DIR`]), written first as the file it overrides, whole
    /// and verbatim (Papote's shipped file, [`crate::agents::file_of`], or the plugin's), when
    /// it does not exist yet. Answers the path, relative to the workspace's folder.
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
            AgentOrigin::Papote => crate::agents::file_of(name)
                .ok_or_else(|| EngineError::Invalid(format!("{name} has no file")))?
                .to_owned(),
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
        self.expect_written(&folder, &path, &seed);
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
            // The Assistant of a workspace gone runs on its shipped file.
            Err(EngineError::NotFound { .. }) if agent == ASSISTANT => {
                Ok(file_choice_in(&[], agent))
            }
            Err(e) => Err(e),
        }
    }

    /// What `turn` runs with when its agent is `agent`: [`Engine::run_agent`], its tools
    /// bounded by those of each agent the turn was handed over from
    /// ([`crate::conversation::Turn::handed_from`]), so a handoff never widens the caller's
    /// tools (wiki: Agent protocol › Calling another agent), and by those of the agents that
    /// bind the conversation for good ([`crate::conversation::Conversation::tool_bound`]: its caller's, those a
    /// handoff left), on every turn. The bound is read from the files as they are now: an
    /// agent no longer loaded leaves only the always-present tools.
    pub(super) async fn turn_agent(
        &self,
        slug: Option<&WorkspaceSlug>,
        conv: &crate::conversation::Conversation,
        turn: &crate::conversation::Turn,
        agent: &str,
    ) -> Result<RunAgent, EngineError> {
        let mut own = self.run_agent(slug, agent).await?;
        for from in conv.tool_bound.iter().chain(&turn.handed_from) {
            let caller = self.run_agent(slug, from).await?;
            own.handed.push(caller.own);
        }
        Ok(own)
    }

    /// What a turn of `agent` in `slug` (`None`: outside any workspace) runs with. The teacher
    /// is Papote's own, like the Assistant, but listed nowhere: only `conversation.learn`
    /// starts it. The agent writer, Papote's own too, is listed and runs as any listed agent
    /// does: on the body and the tools of its file, or of its override.
    ///
    /// Outside any workspace the Assistant runs on its Home file ([`crate::agents::home`]):
    /// its body, and none of its `tools`. What such a conversation is offered is
    /// [`crate::tools::core_tools_for`]`(false)`, held in code, so the file never widens nor
    /// narrows it. The conversation's agent stays `assistant`.
    pub(super) async fn run_agent(
        &self,
        slug: Option<&WorkspaceSlug>,
        agent: &str,
    ) -> Result<RunAgent, EngineError> {
        let outside = slug.is_none();
        if agent == ASSISTANT || agent.is_empty() {
            let Some(slug) = slug else {
                use crate::agents::{HOME_FILE, HOME_SOURCE};
                return Ok(RunAgent {
                    instructions: Some(crate::agents::home().body.clone()),
                    source: Some(SourceText::papote(
                        PromptSourceKind::Agent,
                        HOME_SOURCE,
                        HOME_FILE,
                    )),
                    own: ToolFilter::default(),
                    handed: Vec::new(),
                    caller: None,
                    outside,
                });
            };
            // As the workspace has it: its override, when one loads; else Papote's shipped
            // file (also for a workspace that no longer exists).
            let a = (self.assistant(slug).await?).unwrap_or_else(assistant_agent);
            return Ok(RunAgent {
                own: a.filter(),
                handed: Vec::new(),
                caller: None,
                instructions: Some(a.instructions),
                source: a.source,
                outside,
            });
        }
        if agent == TEACHER {
            // The tools are the teacher's whatever its override says.
            let (instructions, source) = self.teacher_with_source(slug).await;
            return Ok(RunAgent {
                instructions: Some(instructions),
                source: Some(source),
                own: teacher_filter(),
                handed: Vec::new(),
                caller: None,
                outside,
            });
        }
        let found = match slug {
            Some(slug) => self.loaded_agent(slug, agent).await?,
            None => None,
        };
        Ok(match found {
            Some(a) => RunAgent {
                own: a.filter(),
                handed: Vec::new(),
                caller: None,
                instructions: Some(a.instructions),
                source: a.source,
                outside,
            },
            None => RunAgent {
                instructions: Some(format!(
                    "Your agent file (`{agent}`) is no longer found or no longer loads, so you \
                     have only papote__ask, papote__confirm and papote__notify. Tell the person."
                )),
                source: None,
                own: ToolFilter::always_present_only(),
                handed: Vec::new(),
                caller: None,
                outside,
            },
        })
    }

    /// The teacher's instructions in `slug`: the body of the workspace's override
    /// (`.papote/agents/overrides/papote.teacher.md`) when it exists and loads, else the
    /// built-in text. Never fails: a missing workspace or a file that cannot be read is the
    /// built-in text.
    pub(super) async fn teacher_instructions(&self, slug: Option<&WorkspaceSlug>) -> String {
        self.teacher_with_source(slug).await.0
    }

    /// [`Engine::teacher_instructions`] and the file they were read from: the override, or
    /// the Teacher's shipped file.
    async fn teacher_with_source(&self, slug: Option<&WorkspaceSlug>) -> (String, SourceText) {
        let path = override_path(TEACHER);
        if let Some(text) = self.teacher_override_text(slug).await
            && let Some(body) = teacher_override_body(&text)
        {
            let source = SourceText::workspace(PromptSourceKind::Agent, &path, &text);
            return (body, source);
        }
        use crate::agents::{TEACHER_FILE, TEACHER_SOURCE};
        let shipped = SourceText::papote(PromptSourceKind::Agent, TEACHER_SOURCE, TEACHER_FILE);
        (teacher_instructions().to_owned(), shipped)
    }

    /// The body of the teacher's override in `slug`, when there is one that loads.
    pub(super) async fn teacher_override(&self, slug: Option<&WorkspaceSlug>) -> Option<String> {
        teacher_override_body(&self.teacher_override_text(slug).await?)
    }

    /// The whole text of the teacher's override in `slug`, when it can be read.
    async fn teacher_override_text(&self, slug: Option<&WorkspaceSlug>) -> Option<String> {
        let folder = self.workspace(slug?).await.ok()?.folder?;
        self.agent_files
            .read_text(&folder, &override_path(TEACHER))
            .await
            .ok()?
    }

    /// The Assistant as workspace `slug` has it (with its override, if any); `None` for a
    /// workspace that no longer exists, so a turn there still runs on the shipped file.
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
/// [`Engine::agents`] lists them: a loaded agent's file (the Assistant's is its override when
/// one loads, else its shipped file, also where `agents` does not list it: outside a workspace).
/// The Teacher always takes its shipped file's, whatever an override says.
pub(super) fn file_choice_in(agents: &[Agent], agent: &str) -> FileChoice {
    // The best tier: finding what went wrong is the hardest reading there is (decision 9).
    if agent == TEACHER {
        return teacher_agent().entry.file_choice();
    }
    match agents.iter().find(|a| a.entry.name == agent) {
        Some(a) if a.entry.loaded() => a.entry.file_choice(),
        Some(_) => FileChoice::default(),
        None if agent == ASSISTANT => assistant_agent().entry.file_choice(),
        None => FileChoice::default(),
    }
}

/// The chip's entry: the display name of one of Papote's own agents, a file agent's name.
fn option_of(entry: &AgentEntry) -> AgentOption {
    let label = match entry.origin {
        AgentOrigin::Papote if entry.name == ASSISTANT => ASSISTANT_LABEL.to_owned(),
        AgentOrigin::Papote if entry.name == AGENT_WRITER => AGENT_WRITER_LABEL.to_owned(),
        AgentOrigin::Papote if entry.name == SETTINGS_AGENT => SETTINGS_LABEL.to_owned(),
        AgentOrigin::Papote if entry.name == WORKSPACE_CONFIGURATOR => {
            WORKSPACE_CONFIGURATOR_LABEL.to_owned()
        }
        _ => entry.name.clone(),
    };
    AgentOption {
        name: entry.name.clone(),
        label,
    }
}
