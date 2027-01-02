//! `papote.read_instructions` (wiki: Core tools and cards): what the agents of a workspace are
//! told, and for each file whether a lesson may edit it there and at which path
//! ([`LessonTargets`]), so the teacher never has to guess a target.

use super::Engine;
use crate::agent_file::{Agent, AgentEntry, AgentOrigin, override_path};
use crate::agents::{
    ASSISTANT_SOURCE, HOME_SOURCE, RULES_SOURCE, SOURCES, TEACHER_SOURCE, source_of,
};
use crate::choice::ASSISTANT;
use crate::ids::WorkspaceSlug;
use crate::learn::lesson::INSTRUCTIONS_FILE;
use crate::learn::targets::{LessonTargets, plugin_file_target};
use crate::learn::{TEACHER, teacher_override_seed};
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;

/// What the teacher is told of a lesson on one of Papote's own files.
const NEXT_BUILD: &str =
    "The change ships with the next build of Papote and reaches no conversation before it.";

impl Engine {
    /// The files of the workspace's `folder` a lesson may edit, its `agents` being as
    /// [`Engine::agents`] lists them: its own agent files that load, the agent files of plugins
    /// read from a local folder inside it, and Papote's own shipped files when it holds them.
    /// A source file counts only when the file port reads it: the port checks, on the disk, what
    /// [`plugin_file_target`] can only tell from the paths.
    pub(super) async fn lesson_targets(&self, folder: &str, agents: &[Agent]) -> LessonTargets {
        let mut targets = LessonTargets::default();
        for agent in agents.iter().filter(|a| a.entry.loaded()) {
            let Some(path) = &agent.entry.path else {
                continue;
            };
            match &agent.entry.origin {
                AgentOrigin::Papote => {}
                AgentOrigin::Workspace => targets.workspace_agents.push(path.clone()),
                AgentOrigin::Plugin { plugin } => {
                    let target = (self.ports.plugins.source_folder(plugin))
                        .and_then(|dir| plugin_file_target(Path::new(folder), &dir, path));
                    if let Some(target) = target
                        && self.holds(folder, &target).await
                    {
                        targets
                            .plugin_agents
                            .insert(agent.entry.name.clone(), target);
                    }
                }
            }
        }
        for path in SOURCES {
            if self.holds(folder, path).await {
                targets.own.push(path);
            }
        }
        targets
    }

    /// Whether the file port reads `path` under `folder`: it is there, and one it may touch.
    async fn holds(&self, folder: &str, path: &str) -> bool {
        matches!(self.agent_files.read_text(folder, path).await, Ok(Some(_)))
    }

    /// What the agents of `slug` are told, or one agent's file whole.
    pub(super) async fn read_instructions(
        &self,
        slug: &WorkspaceSlug,
        input: &Value,
    ) -> Result<String, String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Args {
            #[serde(default)]
            agent: Option<String>,
        }
        let args: Args =
            serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
        let ws = self.workspace(slug).await.map_err(|e| e.to_string())?;
        let agents = self.agents(slug).await.map_err(|e| e.to_string())?;
        let folder = ws.folder.as_deref();
        let targets = match folder {
            Some(folder) => self.lesson_targets(folder, &agents).await,
            None => LessonTargets::default(),
        };
        if let Some(name) = args.agent {
            if name == TEACHER {
                return self.teacher_text(folder, &targets).await;
            }
            let agent = agents
                .iter()
                .find(|a| a.entry.name == name)
                .ok_or_else(|| format!("no agent named {name}"))?;
            return self.agent_text(folder, agent, &targets).await;
        }
        let mut out = self.rules_section(folder, &targets).await;
        out.push_str(&assistant_section(&agents, &targets));
        out.push_str(&self.home_section(folder, &targets).await);
        out.push_str(&self.teacher_section(slug, &targets).await);
        let cap = ws.settings.instructions_max_bytes;
        match folder {
            None => out.push_str(
                "## .papote/instructions.md\nThis workspace has no folder: no lesson can be \
                 written. Say so in your report.\n\n",
            ),
            Some(folder) => match self.agent_files.read_text(folder, INSTRUCTIONS_FILE).await {
                Ok(Some(text)) => out.push_str(&format!(
                    "## {INSTRUCTIONS_FILE} (every agent of the workspace; {} of {cap} bytes)\n\
                     {}\n\n{}\n\n",
                    text.len(),
                    crate::conditions::WORKSPACE_SYNTAX,
                    text.trim_end()
                )),
                Ok(None) => out.push_str(&format!(
                    "## {INSTRUCTIONS_FILE} (cap {cap} bytes)\nIt does not exist yet: the first \
                     applied lesson creates it. {}\n\n",
                    crate::conditions::WORKSPACE_SYNTAX
                )),
                Err(e) => out.push_str(&format!(
                    "## {INSTRUCTIONS_FILE}\nIt could not be read: {e}\n\n"
                )),
            },
        }
        out.push_str("## Agents\n");
        for a in &agents {
            out.push_str(&format!("- {}\n", agent_line(a, &targets)));
        }
        out.push_str("Give `agent` to read one agent's file whole.");
        Ok(out)
    }

    /// Papote's rules as every agent is sent them and, when the workspace holds their source,
    /// the file a lesson would edit.
    async fn rules_section(&self, folder: Option<&str>, targets: &LessonTargets) -> String {
        let in_effect = self.config.system_prompt.trim();
        let file = match folder {
            Some(folder) if targets.holds_own(RULES_SOURCE) => {
                let read = self.agent_files.read_text(folder, RULES_SOURCE).await;
                read.ok().flatten()
            }
            _ => None,
        };
        let Some(file) = file else {
            return format!(
                "## Papote's built-in rules (every agent; they ship with Papote: never a \
                 target)\n{in_effect}\n\n"
            );
        };
        let file = file.trim();
        let built = match file == in_effect {
            true => String::new(),
            false => format!(
                "\n\nThe running Papote was built with another text, in effect until the next \
                 build:\n{in_effect}"
            ),
        };
        format!(
            "## Papote's built-in rules (every agent)\nThis workspace holds their source, \
             {RULES_SOURCE}: a lesson may edit it. {NEXT_BUILD} The file as it is now:\n\
             {file}{built}\n\n"
        )
    }

    /// The Assistant's instructions on Home ([`crate::agents::home`]): what a conversation
    /// started outside any workspace ran on until it moved into one, so the teacher can tell
    /// what its first steps were told; and, when the workspace holds their source, the file a
    /// lesson would edit. No agent of the workspace: `agent` reads no file for it.
    async fn home_section(&self, folder: Option<&str>, targets: &LessonTargets) -> String {
        const WHAT: &str = "A conversation started outside any workspace (on Home) ran on them, \
                            in place of the Assistant's own, until it moved into a workspace.";
        let file = match folder {
            Some(folder) if targets.holds_own(HOME_SOURCE) => {
                let read = self.agent_files.read_text(folder, HOME_SOURCE).await;
                read.ok().flatten()
            }
            _ => None,
        };
        match file {
            Some(file) => format!(
                "## The Assistant's instructions on Home\n{WHAT} This workspace holds the source \
                 of their file, {HOME_SOURCE}: a lesson may edit its body. {NEXT_BUILD} The file \
                 as it is now:\n{}\n\n",
                file.trim_end()
            ),
            None => format!(
                "## The Assistant's instructions on Home (never a target)\n{WHAT} The built-in \
                 text:\n{}\n\n",
                crate::agents::home().body
            ),
        }
    }

    /// The Teacher's own instructions in effect, and where a lesson on them goes.
    async fn teacher_section(&self, slug: &WorkspaceSlug, targets: &LessonTargets) -> String {
        let teacher_path = override_path(TEACHER);
        let teacher = match self.teacher_override(Some(slug)).await {
            Some(body) => format!("The workspace's override {teacher_path} is in effect:\n{body}"),
            None => format!(
                "The built-in text is in effect (no override that loads):\n{}",
                self.teacher_instructions(Some(slug)).await
            ),
        };
        let source = match targets.holds_own(TEACHER_SOURCE) {
            true => format!(
                " This workspace also holds the source of the built-in text, {TEACHER_SOURCE}: \
                 a lesson may edit its body too (give `agent` \"{TEACHER}\" to read both files \
                 whole). {NEXT_BUILD} An override that loads keeps running in its place here."
            ),
            false => String::new(),
        };
        format!(
            "## Your own instructions (the Teacher's)\nA lesson about how the Teacher works may \
             edit {teacher_path}, body only; it is created from the built-in text when missing.\
             {source} {teacher}\n\n"
        )
    }

    /// The Teacher's files whole: its override in the workspace (or what a lesson would first
    /// write it as) and, when the workspace holds it, the source of its built-in file.
    async fn teacher_text(
        &self,
        folder: Option<&str>,
        targets: &LessonTargets,
    ) -> Result<String, String> {
        let path = override_path(TEACHER);
        let own = match folder {
            Some(folder) => self.agent_files.read_text(folder, &path).await?,
            None => None,
        };
        let mut out = match own {
            Some(text) => format!(
                "{path} (the Teacher's override in this workspace: a lesson may edit its \
                 body):\n{text}"
            ),
            None => format!(
                "{path} does not exist yet: a lesson on it first writes it as the built-in \
                 file, which is:\n{}",
                teacher_override_seed()
            ),
        };
        if let Some(folder) = folder.filter(|_| targets.holds_own(TEACHER_SOURCE)) {
            let text = self.file_text(folder, TEACHER_SOURCE).await?;
            out.push_str(&format!(
                "\n\n{TEACHER_SOURCE} (the source of the built-in file, which this workspace \
                 holds: a lesson may edit its body. {NEXT_BUILD}):\n{text}"
            ));
        }
        Ok(out)
    }

    /// One agent's file whole, and whether a lesson may edit it here.
    async fn agent_text(
        &self,
        folder: Option<&str>,
        agent: &Agent,
        targets: &LessonTargets,
    ) -> Result<String, String> {
        let e = &agent.entry;
        if let (AgentOrigin::Plugin { plugin }, Some(folder), Some(target)) =
            (&e.origin, folder, targets.plugin_agent(&e.name))
        {
            let overridden = match (&e.override_path, &e.override_problem) {
                (Some(path), None) => format!(
                    "\n\nIn this workspace the override {path} runs in its place; an override \
                     is never a target."
                ),
                _ => String::new(),
            };
            return Ok(format!(
                "{target} ({} is lent by the plugin {plugin}, which is read from this \
                 workspace's folder: a lesson may edit its body, and ships with the plugin):\n\
                 {}{overridden}",
                e.name,
                self.file_text(folder, target).await?
            ));
        }
        if let (AgentOrigin::Papote, Some(folder), Some(source)) =
            (&e.origin, folder, own_source(e, targets))
        {
            return Ok(format!(
                "{source} ({} is Papote's own, and this workspace holds its source: a lesson \
                 may edit its body. {NEXT_BUILD}):\n{}\n\n{}",
                e.name,
                self.file_text(folder, source).await?,
                own_in_effect(agent)
            ));
        }
        match (&e.origin, folder, &e.path) {
            (AgentOrigin::Papote, ..) => Ok(format!(
                "{} is Papote's own: never a target. {}",
                e.name,
                own_in_effect(agent)
            )),
            (AgentOrigin::Workspace, Some(folder), Some(path)) => Ok(format!(
                "{path} (a lesson may edit its body):\n{}",
                self.file_text(folder, path).await?
            )),
            (AgentOrigin::Plugin { plugin }, ..) => Ok(format!(
                "{} is lent by the plugin {plugin}, which is installed or read from a folder \
                 outside this workspace's: never a target here (an update would overwrite the \
                 file). Put its lesson in {INSTRUCTIONS_FILE} under a heading naming it. Its \
                 instructions:\n{}",
                e.name, agent.instructions
            )),
            _ => Err(format!("{} has no file to read", e.name)),
        }
    }

    /// The text of `path` under `folder`, which was there a moment ago.
    async fn file_text(&self, folder: &str, path: &str) -> Result<String, String> {
        match self.agent_files.read_text(folder, path).await? {
            Some(text) => Ok(text),
            None => Err(format!("{path} is no longer there")),
        }
    }
}

/// The Assistant's instructions in effect, and whether a lesson may edit their source here.
fn assistant_section(agents: &[Agent], targets: &LessonTargets) -> String {
    let in_effect = assistant_in_effect(agents);
    match targets.holds_own(ASSISTANT_SOURCE) {
        true => format!(
            "## The Assistant's own instructions\nThis workspace holds the source of its file, \
             {ASSISTANT_SOURCE}: a lesson may edit its body (give `agent` \"assistant\" to read \
             the file whole). {NEXT_BUILD} {in_effect}\n\n"
        ),
        false => format!("## The Assistant's own instructions (never a target)\n{in_effect}\n\n"),
    }
}

/// One agent in `papote.read_instructions`'s list: its file, and whether a lesson may edit it.
fn agent_line(a: &Agent, targets: &LessonTargets) -> String {
    let e = &a.entry;
    let path = e.path.as_deref().unwrap_or_default();
    let what = match (&e.origin, &e.problem) {
        (_, Some(p)) => format!("{path}, not loaded: {}", p.message),
        (AgentOrigin::Papote, _) => match own_source(e, targets) {
            Some(source) => format!(
                "built in; this workspace holds its source, {source}: a lesson may edit its \
                 body (it ships with the next build of Papote)"
            ),
            None => "built in: never a target".to_owned(),
        },
        (AgentOrigin::Workspace, _) => format!("workspace file {path}: a lesson may edit its body"),
        (AgentOrigin::Plugin { plugin }, _) => match targets.plugin_agent(&e.name) {
            Some(target) => format!(
                "lent by the plugin {plugin}, read from this workspace's folder: a lesson may \
                 edit the body of {target}"
            ),
            None => format!(
                "lent by the plugin {plugin} ({path}): never a target here; its lessons go in \
                 {INSTRUCTIONS_FILE} under a heading naming it"
            ),
        },
    };
    if e.description.is_empty() {
        format!("{}: {what}", e.name)
    } else {
        format!("{}: {what}. {}", e.name, e.description)
    }
}

/// The source file of Papote's own agent `e` (the Assistant's, the agent writer's), when the
/// workspace holds it: the file a lesson on that agent edits there.
fn own_source(e: &AgentEntry, targets: &LessonTargets) -> Option<&'static str> {
    source_of(&e.name).filter(|source| targets.holds_own(source))
}

/// The Assistant's instructions as its turns run them, from `agents` as `Engine::agents` lists
/// them ([`own_in_effect`]); the body of its shipped file where they do not list it.
fn assistant_in_effect(agents: &[Agent]) -> String {
    match agents.iter().find(|a| a.entry.name == ASSISTANT) {
        Some(a) => own_in_effect(a),
        None => format!(
            "The built-in text is in effect:\n{}",
            crate::agents::assistant().body
        ),
    }
}

/// The instructions of `a`, one of Papote's own agents a workspace lists, as its turns run
/// them: the workspace's override when one loads (as `Engine::run_agent` reads it), else the
/// body of its shipped file. An override is never a lesson's target.
fn own_in_effect(a: &Agent) -> String {
    match (&a.entry.override_path, &a.entry.override_problem) {
        (Some(path), None) => format!(
            "The workspace's override {path} is in effect (an override is never a target):\n{}",
            a.instructions
        ),
        _ => format!("The built-in text is in effect:\n{}", a.instructions),
    }
}
