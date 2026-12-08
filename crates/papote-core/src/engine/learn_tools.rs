//! The teacher's tools in the loop (wiki: Core tools and cards › `papote.read_conversation`,
//! `papote.propose_lesson`, `papote.instructions`), and the person's answer to its `lessons`
//! card: the core checks every target and writes only on **Apply**.

use super::agents::ASSISTANT_INSTRUCTIONS;
use super::drive::Run;
use super::tools::ToolStep;
use super::{Engine, EngineError};
use crate::agent_file::{Agent, AgentOrigin, override_path};
use crate::card::CardBody;
use crate::conversation::Conversation;
use crate::ids::{ConversationId, ToolCallId};
use crate::learn::lesson::{
    INSTRUCTIONS_FILE, Lesson, LessonsData, apply_edit, check_result, check_target, fallback,
    parse_lessons,
};
use crate::learn::transcript::page;
use crate::learn::{
    PROPOSE_LESSON, READ_CONVERSATION, READ_INSTRUCTIONS, TEACHER, TEACHER_ONLY,
    teacher_override_seed,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Where lessons are written: the workspace's folder, the cap on a file, and the files of
/// the workspace's own agents that load (the only targets besides the instructions).
pub(super) struct LessonContext {
    pub folder: String,
    pub cap: usize,
    pub targets: Vec<String>,
}

/// A proposal while its lessons are checked: each target's text as the lessons so far leave
/// it, and the message ids of each source conversation read.
struct Proposal {
    context: LessonContext,
    texts: BTreeMap<String, String>,
    messages: BTreeMap<ConversationId, BTreeSet<String>>,
}

fn failed(content: impl Into<String>) -> ToolStep {
    ToolStep::Done {
        content: content.into(),
        is_error: true,
    }
}

fn done(content: impl Into<String>) -> ToolStep {
    ToolStep::Done {
        content: content.into(),
        is_error: false,
    }
}

impl Engine {
    /// Runs a teacher-only tool, or refuses the teacher a `papote.call_agent` that is not a
    /// proposed conversation; `None` for any other call. To any other agent the teacher's tools
    /// are unknown (they were not offered).
    pub(super) async fn teacher_tool(
        &self,
        run: &Run,
        id: &ToolCallId,
        name: &str,
        input: &Value,
    ) -> Option<ToolStep> {
        let teacher = run.choice.agent == TEACHER && !run.turn.is_nested();
        if name == crate::call_agent::CALL_AGENT {
            let new = input.get("mode").and_then(Value::as_str) == Some("new");
            return (teacher && !new).then(|| {
                failed("the teacher only proposes conversations: call it with mode \"new\"")
            });
        }
        if !TEACHER_ONLY.contains(&name) {
            return None;
        }
        let ws = run.conv.workspace.as_ref();
        let (true, Some(ws)) = (teacher, ws) else {
            return Some(failed(format!("unknown tool: {name}")));
        };
        Some(match name {
            READ_CONVERSATION => self.read_conversation(run, input).await,
            READ_INSTRUCTIONS => match self.read_instructions(ws, input).await {
                Ok(text) => done(text),
                Err(e) => failed(e),
            },
            PROPOSE_LESSON => self.propose_lesson(run, id, input).await,
            _ => failed(format!("unknown tool: {name}")),
        })
    }

    async fn read_conversation(&self, run: &Run, input: &Value) -> ToolStep {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Args {
            conversation: ConversationId,
            #[serde(default)]
            from: usize,
        }
        let args: Args = match serde_json::from_value(input.clone()) {
            Ok(a) => a,
            Err(e) => return failed(format!("invalid params: {e}")),
        };
        if !run.conv.learning_from.contains(&args.conversation) {
            return failed("conversation not selected for this run");
        }
        let id = &args.conversation;
        let Some(slug) = run.conv.workspace.as_ref() else {
            return failed("this conversation has no workspace");
        };
        let cap = match self.workspace(slug).await {
            Ok(ws) => ws.settings.read_page_max_bytes as usize,
            Err(e) => return failed(e.to_string()),
        };
        let read = async {
            let Some(conv) = self.ports.store.conversation(id).await? else {
                return Ok(None);
            };
            let turns = self.ports.store.turns(id).await?;
            let messages = self.record_messages(id).await?;
            let cards = self.ports.store.cards(id).await?;
            let feedback = self.ports.store.feedback(id).await?;
            Ok::<_, EngineError>(Some((conv, turns, messages, cards, feedback)))
        };
        match read.await {
            Ok(Some((conv, turns, messages, cards, feedback))) => {
                if args.from > 0 && args.from >= messages.len() {
                    return failed(format!(
                        "from {} is past the last message ({})",
                        args.from,
                        messages.len().saturating_sub(1)
                    ));
                }
                let p = page(
                    &conv,
                    &turns,
                    &messages,
                    &cards,
                    &feedback,
                    args.from,
                    Some(cap),
                );
                done(p.text)
            }
            Ok(None) => failed("unknown conversation: it was deleted"),
            Err(e) => failed(e.to_string()),
        }
    }

    /// What the agents of `slug` are told, or one agent's file whole.
    async fn read_instructions(
        &self,
        slug: &crate::ids::WorkspaceSlug,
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
        if let Some(name) = args.agent {
            let agent = agents
                .iter()
                .find(|a| a.entry.name == name)
                .ok_or_else(|| format!("no agent named {name}"))?;
            return self.agent_text(ws.folder.as_deref(), agent).await;
        }
        let mut out = format!(
            "## Papote's built-in rules (every agent; they ship with Papote: never a target)\n{}\n\n\
             ## The Assistant's own instructions (never a target)\n{}\n\n",
            self.config.system_prompt.trim_end(),
            assistant_in_effect(&agents),
        );
        let teacher_path = override_path(TEACHER);
        let teacher = match self.teacher_override(Some(slug)).await {
            Some(body) => format!("The workspace's override {teacher_path} is in effect:\n{body}"),
            None => format!(
                "The built-in text is in effect (no override that loads):\n{}",
                self.teacher_instructions(Some(slug)).await
            ),
        };
        out.push_str(&format!(
            "## Your own instructions (the Teacher's)\nA lesson about how the Teacher works may \
             edit {teacher_path}, body only; it is created from the built-in text when missing. \
             {teacher}\n\n"
        ));
        let cap = ws.settings.instructions_max_bytes;
        match &ws.folder {
            None => out.push_str(
                "## .papote/instructions.md\nThis workspace has no folder: no lesson can be \
                 written. Say so in your report.\n\n",
            ),
            Some(folder) => match self.agent_files.read_text(folder, INSTRUCTIONS_FILE).await {
                Ok(Some(text)) => out.push_str(&format!(
                    "## {INSTRUCTIONS_FILE} (every agent of the workspace; {} of {cap} bytes)\n{}\n\n",
                    text.len(),
                    text.trim_end()
                )),
                Ok(None) => out.push_str(&format!(
                    "## {INSTRUCTIONS_FILE} (cap {cap} bytes)\nIt does not exist yet: the first \
                     applied lesson creates it.\n\n"
                )),
                Err(e) => out.push_str(&format!(
                    "## {INSTRUCTIONS_FILE}\nIt could not be read: {e}\n\n"
                )),
            },
        }
        out.push_str("## Agents\n");
        for a in &agents {
            out.push_str(&format!("- {}\n", agent_line(a)));
        }
        out.push_str("Give `agent` to read one agent's file whole.");
        Ok(out)
    }

    async fn agent_text(&self, folder: Option<&str>, agent: &Agent) -> Result<String, String> {
        let e = &agent.entry;
        match (&e.origin, folder, &e.path) {
            (AgentOrigin::Papote, ..) => Ok(format!(
                "{} is Papote's own: never a target. {}",
                e.name,
                assistant_in_effect(std::slice::from_ref(agent))
            )),
            (AgentOrigin::Workspace, Some(folder), Some(path)) => {
                match self.agent_files.read_text(folder, path).await? {
                    Some(text) => Ok(format!("{path} (a lesson may edit its body):\n{text}")),
                    None => Err(format!("{path} is no longer there")),
                }
            }
            (AgentOrigin::Plugin { plugin }, ..) => Ok(format!(
                "{} is lent by the plugin {plugin}: never a target (its update would overwrite \
                 the file). Put its lesson in {INSTRUCTIONS_FILE} under a heading naming it. Its \
                 instructions:\n{}",
                e.name, agent.instructions
            )),
            _ => Err(format!("{} has no file to read", e.name)),
        }
    }

    async fn propose_lesson(&self, run: &Run, id: &ToolCallId, input: &Value) -> ToolStep {
        let lessons = match parse_lessons(input) {
            Ok(l) => l,
            Err(e) => return failed(e),
        };
        let context = match self.lesson_context(&run.conv).await {
            Ok(c) => c,
            Err(e) => return failed(e),
        };
        let mut proposal = Proposal {
            context,
            texts: BTreeMap::new(),
            messages: BTreeMap::new(),
        };
        for (i, l) in lessons.iter().enumerate() {
            if let Err(e) = self.check_proposed(run, i + 1, l, &mut proposal).await {
                return failed(e);
            }
        }
        let data = LessonsData {
            title: run.conv.title.clone(),
            lessons,
        };
        let text = fallback(&data);
        // Always shown and waited on, whatever the approval mode.
        ToolStep::Show(Box::new(self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Lessons(data),
            text,
        )))
    }

    /// Checks lesson `n` of a proposal: a target that may be edited, a source message of a
    /// conversation selected for the run, and an edit that applies to the target's text as the
    /// lessons before it left it, within the cap.
    async fn check_proposed(
        &self,
        run: &Run,
        n: usize,
        l: &Lesson,
        proposal: &mut Proposal,
    ) -> Result<(), String> {
        let at = |e: String| format!("lesson {n}: {e}");
        check_target(&l.target, &proposal.context.targets).map_err(at)?;
        let conv = &l.source.conversation;
        if !run.conv.learning_from.contains(conv) {
            return Err(at(
                "the source must be a message of a conversation selected for this run".into(),
            ));
        }
        if !proposal.messages.contains_key(conv) {
            let messages = self
                .record_messages(conv)
                .await
                .map_err(|e| e.to_string())?;
            let ids = messages.into_iter().map(|m| m.id.to_string()).collect();
            proposal.messages.insert(conv.clone(), ids);
        }
        if !proposal.messages[conv].contains(l.source.message.as_str()) {
            return Err(at(format!(
                "message {} is not in conversation {conv}",
                l.source.message
            )));
        }
        let folder = &proposal.context.folder;
        let current = self
            .current_text(folder, &l.target, &mut proposal.texts)
            .await
            .map_err(at)?;
        let after = apply_edit(&current, &l.old, &l.new).map_err(at)?;
        check_result(&l.target, &current, &after, proposal.context.cap).map_err(at)?;
        proposal.texts.insert(l.target.clone(), after);
        Ok(())
    }

    /// The workspace's folder, its cap and the files of its own agents that load.
    pub(super) async fn lesson_context(
        &self,
        conv: &Conversation,
    ) -> Result<LessonContext, String> {
        let slug = conv
            .workspace
            .as_ref()
            .ok_or("this conversation is in no workspace")?;
        let ws = self.workspace(slug).await.map_err(|e| e.to_string())?;
        let folder = ws
            .folder
            .ok_or("this workspace has no folder: no lesson can be written")?;
        let agents = self.agents(slug).await.map_err(|e| e.to_string())?;
        let targets = agents
            .into_iter()
            .filter(|a| a.entry.origin == AgentOrigin::Workspace && a.entry.loaded())
            .filter_map(|a| a.entry.path)
            .collect();
        Ok(LessonContext {
            folder,
            cap: ws.settings.instructions_max_bytes as usize,
            targets,
        })
    }

    /// `target`'s text as earlier lessons of this answer left it, else as on disk.
    pub(super) async fn current_text(
        &self,
        folder: &str,
        target: &str,
        texts: &mut BTreeMap<String, String>,
    ) -> Result<String, String> {
        if let Some(t) = texts.get(target) {
            return Ok(t.clone());
        }
        let read = self
            .agent_files
            .read_text(folder, target)
            .await
            .map_err(|e| format!("{target} could not be read: {e}"))?;
        // The teacher's override, missing, starts from the built-in text, as Customize seeds it;
        // the file is written once, with the lesson applied.
        let t = match read {
            Some(t) => t,
            None if target == override_path(TEACHER) => teacher_override_seed(),
            None => String::new(),
        };
        texts.insert(target.to_owned(), t.clone());
        Ok(t)
    }
}

/// One agent in `papote.read_instructions`'s list.
fn agent_line(a: &Agent) -> String {
    let e = &a.entry;
    let path = e.path.as_deref().unwrap_or_default();
    let what = match (&e.origin, &e.problem) {
        (_, Some(p)) => format!("{path}, not loaded: {}", p.message),
        (AgentOrigin::Papote, _) => "built in: never a target".to_owned(),
        (AgentOrigin::Workspace, _) => format!("workspace file {path}: a lesson may edit its body"),
        (AgentOrigin::Plugin { plugin }, _) => format!(
            "lent by the plugin {plugin} ({path}): never a target; its lessons go in \
             {INSTRUCTIONS_FILE} under a heading naming it"
        ),
    };
    if e.description.is_empty() {
        format!("{}: {what}", e.name)
    } else {
        format!("{}: {what}. {}", e.name, e.description)
    }
}

/// The Assistant's instructions as its turns run them, from `agents` as `Engine::agents` lists
/// them: the workspace's override when one loads (as `Engine::run_agent` reads it), else the
/// built-in text. Neither is a lesson's target.
fn assistant_in_effect(agents: &[Agent]) -> String {
    let own = agents.iter().find_map(|a| {
        let e = &a.entry;
        let path = e.override_path.as_deref()?;
        (e.name == crate::choice::ASSISTANT && e.override_problem.is_none()).then_some((path, a))
    });
    match own {
        Some((path, a)) => format!(
            "The workspace's override {path} is in effect:\n{}",
            a.instructions
        ),
        None => format!("The built-in text is in effect:\n{ASSISTANT_INSTRUCTIONS}"),
    }
}
