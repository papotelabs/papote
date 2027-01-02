//! Agent files (wiki: Agent protocol › Agents are Markdown files, The agent file): a YAML
//! front matter in Claude Code's format, then the body, the agent's own instructions (layer 4
//! of [`crate::instructions`]).
//!
//! A workspace's agents are `.papote/agents/*.md` in its folder (never `.claude/agents/`); a
//! plugin's are the files its manifest's `agents` lists, named `<plugin>.<name>` outside it;
//! Papote's own (the Assistant, the agent writer, the Teacher) are files too, shipped with it
//! ([`crate::agents`]).
//! The core parses and checks ([`parse`]), lists ([`list`]) and
//! filters tools ([`ToolFilter`]); reading the files is the server's and the plugin host's
//! ([`AgentFiles`], [`crate::plugin::PluginHost::agent_files`]).
//!
//! A file that breaks a rule (no front matter, no `name` or `description`, a bad value, a name
//! taken) is listed with its [`AgentProblem`] and not loaded: no conversation can run it. A key
//! Papote does not know is kept in [`AgentEntry::ignored`], and a Claude Code tool name with no
//! equivalent in [`AgentEntry::unmapped_tools`]; a bare model id in [`AgentEntry::ignored_model`];
//! a bad `icon` or `color`, cosmetic only, in [`AgentEntry::ignored_values`] ([`look`]); none
//! stops the file from loading.

mod edit;
mod filter;
mod list;
mod look;
mod parse;
mod upfront;

pub use edit::{FileEdit, edit_tools};
pub(crate) use filter::glob as tool_glob;
pub use filter::{ALWAYS_PRESENT, ToolFilter};
pub use list::{
    agent_writer_agent, assemble, assemble_with, assistant_agent, assistant_entry, settings_agent,
    teacher_agent, workspace_configurator_agent,
};
pub use look::AgentColor;
pub use parse::{ParsedAgent, parse, parse_override};
pub use upfront::{mark_deferred, upfront};

use crate::choice::{ChoicePatch, Effort};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Where a workspace's agent files are, relative to its folder.
pub const AGENTS_DIR: &str = ".papote/agents";

/// Where a workspace's overrides of Papote's own and of plugins' agents are, relative to its
/// folder: `<agent name>.md` (`assistant.md`, `docker.engineer.md`). Not read as workspace
/// agents: [`AgentFiles::workspace_files`] reads [`AGENTS_DIR`] only, not its subfolders.
pub const OVERRIDES_DIR: &str = ".papote/agents/overrides";

/// The override file of agent `name`, relative to the workspace's folder.
pub fn override_path(name: &str) -> String {
    format!("{OVERRIDES_DIR}/{name}.md")
}

/// The largest agent file read; a bigger one is listed with a problem.
pub const MAX_AGENT_FILE: usize = 256 * 1024;

/// Where an agent comes from: Settings › Agents groups the list by it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum AgentOrigin {
    /// Papote's own (the Assistant, the agent writer): the file it ships with
    /// ([`crate::agents`]), none in the workspace.
    Papote,
    /// A file of the workspace's `.papote/agents/`.
    Workspace,
    /// A file a plugin lends, listed under `agents` in its manifest.
    Plugin {
        /// The plugin's id, the prefix of the agent's name.
        plugin: String,
    },
}

/// A tier, mapped to a model per provider in Settings › Providers & models (wiki: Providers ›
/// Tiers; [`crate::tiers`]). Ordered cheapest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Tier {
    /// The cheapest, quickest (`haiku` in a Claude Code file).
    Fast,
    /// The middle one (`sonnet`).
    Balanced,
    /// The most capable (`opus`).
    Best,
}

/// The `model` of an agent file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum AgentModel {
    /// A tier, any provider.
    Tier {
        /// Which.
        tier: Tier,
    },
    /// An exact `provider/model`.
    Exact {
        /// The provider's id (`anthropic`).
        provider: String,
        /// The model at that provider.
        model: String,
    },
}

/// Why an agent file is not loaded, or why a value of it was ignored
/// ([`AgentEntry::ignored_values`]), for Settings › Agents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentProblem {
    /// The front-matter field at fault, when one is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub field: Option<String>,
    /// What is wrong, in a sentence for the person.
    pub message: String,
}

impl AgentProblem {
    /// A problem of the whole file.
    pub fn file(message: impl Into<String>) -> Self {
        Self {
            field: None,
            message: message.into(),
        }
    }

    /// A problem of one field.
    pub fn field(field: &str, message: impl Into<String>) -> Self {
        Self {
            field: Some(field.to_owned()),
            message: message.into(),
        }
    }
}

/// One agent of a workspace as Settings › Agents and the chip list it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentEntry {
    /// The name a conversation stores and `call_agent` takes: `assistant` and
    /// `papote.agent-writer` for Papote's own, a workspace agent's bare name, `<plugin>.<name>`
    /// for a plugin's. For a file not loaded, its name if it has one, else its file name
    /// without `.md`.
    pub name: String,
    /// When to use it; empty for a file not loaded without one.
    pub description: String,
    /// Where it comes from.
    pub origin: AgentOrigin,
    /// Its file: relative to the workspace's folder (`.papote/agents/reviewer.md`) or to the
    /// plugin's (`agents/engineer.md`); absent for Papote's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<String>,
    /// The file's `model`; absent: inherits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<AgentModel>,
    /// The file's `effort`; absent: inherits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub effort: Option<Effort>,
    /// The allowlist, as Papote names (Claude Code names mapped); absent: every tool, but for
    /// an agent a plugin lends, which then has its plugin's own tools only ([`Agent::filter`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tools: Option<Vec<String>>,
    /// The denylist, as Papote names; it wins over `tools`.
    pub disallowed_tools: Vec<String>,
    /// The file's `upfrontTools`, as Papote names: the tools whose definitions a provider that
    /// can defer the others sends at the start of the request ([`mark_deferred`]). Absent: every
    /// tool upfront. Never what the agent is offered or may call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub upfront_tools: Option<Vec<String>>,
    /// A bare model id the file names (`claude-opus-4-6`), ignored with a warning: the agent
    /// runs on the usual model order. Absent: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ignored_model: Option<String>,
    /// Front-matter keys Papote does not know, ignored (`permissionMode`).
    pub ignored: Vec<String>,
    /// Tool names with no Papote equivalent, ignored (`NotebookEdit`).
    pub unmapped_tools: Vec<String>,
    /// The file's `icon`, a Lucide icon name of the right shape (the shell draws a placeholder
    /// for one Lucide lacks); absent: the shell derives the icon from the name. Never set on the
    /// Assistant, which always wears Papote's own mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// The file's `color`; absent: the shell derives the colouring from the name. Never set on
    /// the Assistant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub color: Option<AgentColor>,
    /// Values of known fields ignored with a warning, each with its field and the values
    /// accepted: a bad `icon` or `color`, or either on the Assistant. The agent loads without
    /// them. Absent: none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<AgentProblem>>", optional)]
    pub ignored_values: Vec<AgentProblem>,
    /// Why the file is not loaded; absent: it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub problem: Option<AgentProblem>,
    /// The workspace's override of Papote's own or of a plugin's agent
    /// (`.papote/agents/overrides/<name>.md`), when the file exists. A loaded override replaces
    /// the built-in instructions or the plugin's file; absent for a workspace's own agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub override_path: Option<String>,
    /// Why the override does not load: the built-in instructions or the plugin's file run
    /// instead. Absent: no override, or it loads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub override_problem: Option<AgentProblem>,
}

impl AgentEntry {
    /// Whether a conversation can run it.
    pub fn loaded(&self) -> bool {
        self.problem.is_none()
    }

    /// The *agent file* step of the choice order ([`crate::agent_default`]): an exact
    /// `provider/model` and the effort in the patch, or a tier, mapped later on whichever
    /// provider the steps above it leave (wiki: Providers › Tiers).
    pub fn file_choice(&self) -> FileChoice {
        let (provider, model, tier) = match &self.model {
            Some(AgentModel::Exact { provider, model }) => {
                (Some(provider.clone()), Some(model.clone()), None)
            }
            Some(AgentModel::Tier { tier }) => (None, None, Some(*tier)),
            None => (None, None, None),
        };
        FileChoice {
            patch: ChoicePatch {
                provider,
                model,
                effort: self.effort.map(Some),
                ..Default::default()
            },
            tier,
        }
    }
}

/// The agent file's step of the choice order: what it sets outright, and the tier it asks for.
/// A tier cannot be a model until the provider is known, so it is applied after the Settings
/// default ([`crate::choice::ChoiceOptions::resolve_default`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileChoice {
    /// An exact `provider/model` and the effort; empty for a file that names neither (the
    /// Assistant's, as shipped).
    pub patch: ChoicePatch,
    /// The tier the file's `model` names, if it names one.
    pub tier: Option<Tier>,
}

/// An agent of a workspace: its entry and, when loaded, its instructions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    /// What is listed.
    pub entry: AgentEntry,
    /// The body of its file (or of its override), layer 4 of the instructions: for one of
    /// Papote's own without an override that loads, the body of its shipped file. Empty for a
    /// file not loaded.
    pub instructions: String,
    /// The file [`Agent::instructions`] were read from, fingerprinted whole, with its text:
    /// the override when one loads, else the agent's own file (Papote's shipped one for its
    /// own agents). `None` for a file not loaded.
    pub source: Option<crate::prompt_texts::SourceText>,
}

impl Agent {
    /// The tools it may be offered. A workspace's own file means what it says, and so does one
    /// Papote ships (the agent writer's list is its filter): no `tools`, every tool. An agent a
    /// plugin lends is bounded ([`lent_allowlist`]): its plugin's own tools and
    /// the ones its file names, never every tool by leaving the list out (wiki: Plugin abuse
    /// review, finding 4).
    pub fn filter(&self) -> ToolFilter {
        let allow = match &self.entry.origin {
            AgentOrigin::Plugin { plugin } => {
                Some(lent_allowlist(plugin, self.entry.tools.as_deref()))
            }
            AgentOrigin::Papote | AgentOrigin::Workspace => self.entry.tools.clone(),
        };
        ToolFilter::new(allow, self.entry.disallowed_tools.clone())
    }
}

/// What an agent lent by `plugin` may be offered, its file's `tools` being `listed`: the
/// plugin's own tools (`<plugin>.*`), then each name it lists whose plugin part is written out.
/// A name whose plugin part holds a `*` (`*`, `*.read`, `fi*.write`) is left out: it would
/// reach plugins the file does not name, and a lent agent reaches only the tools it names.
/// `git.*` names one plugin and is kept. The core's tools are named one by one: `papote.*` or
/// `papote.de*` would hand a plugin's agent every core tool (deleting a workspace, changing its
/// settings), so a core name holding a `*` is left out too.
pub fn lent_allowlist(plugin: &str, listed: Option<&[String]>) -> Vec<String> {
    let mut allow = vec![format!("{plugin}.*")];
    for name in listed.unwrap_or_default() {
        let (plugin_part, tool_part) = name.split_once('.').unwrap_or((name.as_str(), ""));
        let core_glob = plugin_part == crate::plugin::names::CORE_ID && tool_part.contains('*');
        if !plugin_part.contains('*') && !core_glob && !allow.contains(name) {
            allow.push(name.clone());
        }
    }
    allow
}

/// An agent file as read: its path (relative, as [`AgentEntry::path`]) and its text, or why
/// it could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentText {
    /// Relative path, `/`-separated.
    pub path: String,
    /// The text, or the reading error for the person.
    pub text: Result<String, String>,
}

/// Reads a workspace's agent files. The server's reads the disk; [`NoAgentFiles`] reads none.
#[async_trait::async_trait]
pub trait AgentFiles: Send + Sync {
    /// The `.md` files of [`AGENTS_DIR`] under `folder` (a workspace's folder), sorted by
    /// path. None when the folder or [`AGENTS_DIR`] is not there. A file larger than
    /// [`MAX_AGENT_FILE`] or not UTF-8 is listed with its error.
    async fn workspace_files(&self, folder: &str) -> Vec<AgentText>;

    /// The `.md` files of [`OVERRIDES_DIR`] under `folder`, as [`Self::workspace_files`].
    async fn override_files(&self, folder: &str) -> Vec<AgentText> {
        let _ = folder;
        Vec::new()
    }

    /// The text of `path` under `folder`: `.papote/instructions.md`, an agent file of
    /// [`AGENTS_DIR`], an override of [`OVERRIDES_DIR`], or a source file a lesson may edit
    /// ([`crate::learn::targets`]: one of Papote's own shipped files at its repository path, an
    /// agent file of a plugin read from a local folder inside `folder`). The implementation
    /// refuses any other path. `Ok(None)` when it does not exist; an error, for the person,
    /// when it cannot be read or is not UTF-8.
    async fn read_text(&self, folder: &str, path: &str) -> Result<Option<String>, String> {
        let _ = (folder, path);
        Ok(None)
    }

    /// Whether `folder` (a workspace's) is a Git repository as the Git plugin opens one: the
    /// top of a repository whose git directory lies inside it (`.git` a folder, or a file whose
    /// `gitdir:` leads inside); a subfolder of a repository, or a worktree of one elsewhere, is
    /// not. Read at each step for the conditions of the instructions
    /// ([`crate::conditions::Condition::Git`]), so a look at the disk and no process. `false`
    /// when it cannot tell.
    async fn is_git_repository(&self, folder: &str) -> bool {
        let _ = folder;
        false
    }

    /// Writes `text` to `path` under `folder`: a lesson the person applied, or an override
    /// seeded from the agent it overrides. Same paths as [`Self::read_text`]. A file under
    /// `.papote` is made with its folder when missing; a source file is only ever replaced,
    /// never created.
    async fn write_text(&self, folder: &str, path: &str, text: &str) -> Result<(), String> {
        let _ = (folder, path, text);
        Err("this Papote cannot write the workspace's files".into())
    }
}

/// No agent files: every workspace has Papote's own agents alone.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoAgentFiles;

#[async_trait::async_trait]
impl AgentFiles for NoAgentFiles {
    async fn workspace_files(&self, _folder: &str) -> Vec<AgentText> {
        Vec::new()
    }
}

/// The agents of a workspace, the snapshot of the topic `workspace/<slug>/agents`: Papote's
/// own first (the Assistant, then the agent writer), then the workspace's files by path, then
/// the plugins' by plugin and path.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentsSnapshot {
    /// Every agent, loaded or not.
    pub agents: Vec<AgentEntry>,
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod writer_tests;
