//! A workspace's agents from its files and its plugins', with name clashes settled
//! (wiki: Agent protocol › Names of agents).
//!
//! **Clashes:** names are unique per workspace. Papote's own come first (`assistant`, then
//! `papote.agent-writer`, then `papote.settings`, then `papote.workspace-configurator`), then the workspace's files by path, then
//! each plugin's by plugin id and path; a file whose name is already taken is listed with a
//! problem, not loaded, so the first keeps it. A plugin's agents are `<plugin>.<name>` and a workspace's names have no `.`,
//! so the two never clash; within one plugin, two files of one name clash the same way.
//! `papote` is no plugin's id, so nothing but Papote's own agent is `papote.<name>`; were a
//! plugin of that id read all the same, its file would find the name taken. Personal agents
//! (`~/.papote/agents/`) are not read: the spec only proposes them.

use super::{
    Agent, AgentEntry, AgentOrigin, AgentProblem, AgentText, ParsedAgent, parse, parse_override,
};
use crate::agents::{AGENT_WRITER, SETTINGS_AGENT, WORKSPACE_CONFIGURATOR};
use crate::choice::ASSISTANT;
use crate::prompt_sources::PromptSourceKind;
use crate::prompt_texts::SourceText;
use std::collections::{BTreeMap, BTreeSet};

/// An entry of `name` with nothing read from a file yet.
fn blank_entry(name: String, origin: AgentOrigin, path: Option<String>) -> AgentEntry {
    AgentEntry {
        name,
        description: String::new(),
        origin,
        path,
        model: None,
        effort: None,
        tools: None,
        disallowed_tools: Vec::new(),
        upfront_tools: None,
        ignored_model: None,
        ignored: Vec::new(),
        unmapped_tools: Vec::new(),
        icon: None,
        color: None,
        ignored_values: Vec::new(),
        problem: None,
        override_path: None,
        override_problem: None,
    }
}

/// One of Papote's own agents, named `name`, as its shipped file ([`crate::agents`]) says:
/// `file` parsed from `text`, which is at `source` in Papote's repository.
fn own_agent(name: &str, file: &ParsedAgent, text: &str, source: &str) -> Agent {
    let mut entry = blank_entry(name.to_owned(), AgentOrigin::Papote, None);
    let instructions = entry.take_parsed(file.clone());
    Agent {
        entry,
        instructions,
        source: Some(SourceText::papote(PromptSourceKind::Agent, source, text)),
    }
}

/// Papote's own Assistant, first in every list, as its shipped file
/// ([`crate::agents::ASSISTANT_FILE`]) says: its description, its model and tools if it names
/// any, and its body as instructions. What runs where no workspace overrides it.
pub fn assistant_agent() -> Agent {
    use crate::agents::{ASSISTANT_FILE, ASSISTANT_SOURCE, assistant};
    own_agent(ASSISTANT, assistant(), ASSISTANT_FILE, ASSISTANT_SOURCE)
}

/// Papote's own agent writer ([`AGENT_WRITER`]), second in every workspace's list, as its
/// shipped file ([`crate::agents::AGENT_WRITER_FILE`]) says: its description, tier, effort and
/// body, and its `tools`, which are its filter ([`Agent::filter`]) as a workspace agent's are.
/// What runs where no workspace overrides it.
pub fn agent_writer_agent() -> Agent {
    use crate::agents::{AGENT_WRITER_FILE, AGENT_WRITER_SOURCE, agent_writer};
    own_agent(
        AGENT_WRITER,
        agent_writer(),
        AGENT_WRITER_FILE,
        AGENT_WRITER_SOURCE,
    )
}

/// Papote's own Settings agent ([`SETTINGS_AGENT`]), third in every workspace's list, as its
/// shipped file ([`crate::agents::SETTINGS_FILE`]) says: its description, tier, effort and
/// body, and its `tools` as its filter. What runs where no workspace overrides it.
pub fn settings_agent() -> Agent {
    use crate::agents::{SETTINGS_FILE, SETTINGS_SOURCE, settings};
    own_agent(SETTINGS_AGENT, settings(), SETTINGS_FILE, SETTINGS_SOURCE)
}

/// Papote's own workspace configurator ([`WORKSPACE_CONFIGURATOR`]), fourth in every
/// workspace's list, as its shipped file ([`crate::agents::WORKSPACE_CONFIGURATOR_FILE`]) says:
/// its description, tier, effort and body. It lists no `tools`, so it has every tool. What runs
/// where no workspace overrides it.
pub fn workspace_configurator_agent() -> Agent {
    use crate::agents::{
        WORKSPACE_CONFIGURATOR_FILE, WORKSPACE_CONFIGURATOR_SOURCE, workspace_configurator,
    };
    own_agent(
        WORKSPACE_CONFIGURATOR,
        workspace_configurator(),
        WORKSPACE_CONFIGURATOR_FILE,
        WORKSPACE_CONFIGURATOR_SOURCE,
    )
}

/// The Teacher, as its shipped file ([`crate::agents::TEACHER_FILE`]) says: its tier and its
/// built-in instructions. Listed nowhere (only `conversation.learn` starts it), and run with
/// [`crate::learn::teacher_filter`], never with this entry's tools.
pub fn teacher_agent() -> Agent {
    use crate::agents::{TEACHER_FILE, TEACHER_SOURCE, teacher};
    own_agent(
        crate::learn::TEACHER,
        teacher(),
        TEACHER_FILE,
        TEACHER_SOURCE,
    )
}

/// The Assistant's entry in Settings › Agents, without an override.
pub fn assistant_entry() -> AgentEntry {
    assistant_agent().entry
}

/// Every agent of a workspace: Papote's own (the Assistant, the agent writer, the Settings
/// agent, the workspace configurator), then
/// `workspace`'s files, then each plugin's (`plugins`: plugin id → its files), each list in
/// path order.
pub fn assemble(
    workspace: Vec<AgentText>,
    plugins: BTreeMap<String, Vec<AgentText>>,
) -> Vec<Agent> {
    assemble_with(workspace, plugins, Vec::new())
}

/// [`assemble`], with the workspace's `overrides` ([`super::OVERRIDES_DIR`]): the one named
/// like one of Papote's own agents or a loaded plugin agent replaces its description, model,
/// effort, tool lists (`upfrontTools` included: one it leaves out is every tool upfront) and
/// instructions; its own `name` is not read (and may be left out), the agent
/// keeps its name and origin (a plugin's stays bounded by [`super::lent_allowlist`]). One that
/// does not load leaves the agent as it was, with [`AgentEntry::override_problem`]. Overrides of
/// no such agent are not listed.
pub fn assemble_with(
    mut workspace: Vec<AgentText>,
    plugins: BTreeMap<String, Vec<AgentText>>,
    overrides: Vec<AgentText>,
) -> Vec<Agent> {
    let mut overrides: BTreeMap<String, AgentText> = overrides
        .into_iter()
        .filter_map(|file| {
            let name = file
                .path
                .strip_prefix(super::OVERRIDES_DIR)?
                .strip_prefix('/')?
                .strip_suffix(".md")?
                .to_owned();
            Some((name, file))
        })
        .collect();
    let mut out = Vec::new();
    // The name taken → the path that took it (`None`: Papote's own).
    let mut taken: BTreeMap<String, Option<String>> = BTreeMap::new();
    for own in [
        assistant_agent(),
        agent_writer_agent(),
        settings_agent(),
        workspace_configurator_agent(),
    ] {
        taken.insert(own.entry.name.clone(), None);
        let file = overrides.remove(&own.entry.name);
        out.push(overridden(own, file));
    }
    workspace.sort_by(|a, b| a.path.cmp(&b.path));
    for file in workspace {
        out.push(one(file, None, &mut taken));
    }
    for (plugin, mut files) in plugins {
        files.sort_by(|a, b| a.path.cmp(&b.path));
        for file in files {
            let agent = one(file, Some(&plugin), &mut taken);
            let own = if agent.entry.loaded() {
                overrides.remove(&agent.entry.name)
            } else {
                None
            };
            out.push(overridden(agent, own));
        }
    }
    unique_names(&mut out);
    out
}

/// Gives each agent not loaded whose name another row already lists a name of its own,
/// `<name> (<path>)`: a name is unique per workspace (wiki: Agent protocol › Names of agents),
/// Settings › Agents and the chip key their rows by it, and only a loaded agent holds its name.
/// A broken file is named after its file, so it may take a loaded agent's name as well as a
/// clashing one.
fn unique_names(agents: &mut [Agent]) {
    let loaded: BTreeSet<String> = agents
        .iter()
        .filter(|a| a.entry.loaded())
        .map(|a| a.entry.name.clone())
        .collect();
    let mut listed = BTreeSet::new();
    for agent in agents.iter_mut().filter(|a| !a.entry.loaded()) {
        let entry = &mut agent.entry;
        let clashes = loaded.contains(&entry.name) || !listed.insert(entry.name.clone());
        if let (true, Some(path)) = (clashes, &entry.path) {
            entry.name = format!("{} ({path})", entry.name);
        }
    }
}

/// `agent` with its override `file` applied, when there is one.
fn overridden(mut agent: Agent, file: Option<AgentText>) -> Agent {
    let Some(file) = file else {
        return agent;
    };
    let parsed = file
        .text
        .map_err(|e| AgentProblem::file(format!("The file could not be read: {e}")))
        .and_then(|text| parse_override(&text).map(|p| (p, text)));
    match parsed {
        Err(problem) => agent.entry.override_problem = Some(problem),
        Ok((p, text)) => {
            agent.instructions = agent.entry.take_parsed(p);
            let kind = PromptSourceKind::Agent;
            agent.source = Some(SourceText::workspace(kind, &file.path, &text));
        }
    }
    agent.entry.override_path = Some(file.path);
    agent
}

impl AgentEntry {
    /// Takes what `p` says of the agent, its name aside (the caller settles it, before):
    /// description, model, effort, tool lists, look and warnings. The Assistant takes no look:
    /// it always wears Papote's own mark, so an `icon` or `color` its override sets is listed
    /// as ignored. Returns its body, the agent's instructions.
    fn take_parsed(&mut self, p: ParsedAgent) -> String {
        self.description = p.description;
        self.model = p.model;
        self.effort = p.effort;
        self.tools = p.tools;
        self.disallowed_tools = p.disallowed_tools;
        self.upfront_tools = p.upfront_tools;
        self.ignored_model = p.ignored_model;
        self.ignored = p.ignored;
        self.unmapped_tools = p.unmapped_tools;
        self.ignored_values = p.ignored_values;
        if self.name == ASSISTANT {
            let set = [("icon", p.icon.is_some()), ("color", p.color.is_some())];
            for (field, _) in set.into_iter().filter(|(_, set)| *set) {
                self.ignored_values
                    .push(super::look::assistant_ignores(field));
            }
            self.icon = None;
            self.color = None;
        } else {
            self.icon = p.icon;
            self.color = p.color;
        }
        p.body
    }
}

/// One file as an agent: parsed, prefixed with its plugin, checked against the names taken.
fn one(
    file: AgentText,
    plugin: Option<&str>,
    taken: &mut BTreeMap<String, Option<String>>,
) -> Agent {
    let full = |bare: &str| match plugin {
        Some(p) => format!("{p}.{bare}"),
        None => bare.to_owned(),
    };
    let origin = match plugin {
        Some(p) => AgentOrigin::Plugin {
            plugin: p.to_owned(),
        },
        None => AgentOrigin::Workspace,
    };
    let mut entry = blank_entry(full(stem(&file.path)), origin, Some(file.path.clone()));
    let parsed = file
        .text
        .map_err(|e| AgentProblem::file(format!("The file could not be read: {e}")))
        .and_then(|text| parse(&text).map(|p| (p, text)));
    let (parsed, text) = match parsed {
        Ok(read) => read,
        Err(problem) => {
            entry.problem = Some(problem);
            return Agent {
                entry,
                instructions: String::new(),
                source: None,
            };
        }
    };
    let kind = PromptSourceKind::Agent;
    let source = match plugin {
        Some(p) => SourceText::plugin(kind, p, &file.path, &text),
        None => SourceText::workspace(kind, &file.path, &text),
    };
    entry.name = full(&parsed.name);
    let instructions = entry.take_parsed(parsed);
    if let Some(by) = taken.get(&entry.name) {
        let by = match by {
            Some(path) => format!("by {path}"),
            None => "by Papote's own agent".to_owned(),
        };
        entry.problem = Some(AgentProblem::field(
            "name",
            format!("The name “{}” is already used {by}.", entry.name),
        ));
        return Agent {
            entry,
            instructions: String::new(),
            source: None,
        };
    }
    taken.insert(entry.name.clone(), Some(file.path));
    Agent {
        entry,
        instructions,
        source: Some(source),
    }
}

/// The file name without its folder and `.md`.
fn stem(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.strip_suffix(".md").unwrap_or(file)
}
