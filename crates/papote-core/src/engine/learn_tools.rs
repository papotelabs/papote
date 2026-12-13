//! The teacher's tools in the loop (wiki: Core tools and cards › `papote.read_conversation`,
//! `papote.propose_lesson`), and what a proposal is checked against: the core checks every
//! target and writes only on **Apply** ([`super::learn_answer`]). `papote.read_instructions` is
//! [`super::learn_read`].

use super::drive::Run;
use super::tools::ToolStep;
use super::{Engine, EngineError};
use crate::agent_file::override_path;
use crate::card::CardBody;
use crate::conversation::Conversation;
use crate::ids::{ConversationId, ToolCallId};
use crate::learn::lesson::{
    INSTRUCTIONS_FILE, Lesson, LessonsData, apply_edit, check_result, check_target, fallback,
    parse_lessons,
};
use crate::learn::targets::LessonTargets;
use crate::learn::transcript::page;
use crate::learn::{
    PROPOSE_LESSON, READ_CONVERSATION, READ_INSTRUCTIONS, TEACHER, TEACHER_ONLY,
    teacher_override_seed,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Where lessons are written: the workspace's folder, the cap on a file, and the files a
/// lesson may edit there besides the instructions and the Teacher's override.
pub(super) struct LessonContext {
    pub folder: String,
    pub cap: usize,
    pub targets: LessonTargets,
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
        // Added to an ordinary conversation (`papote.request_tool`, the person): reached only
        // once the call check found it offered; any conversation of the workspace.
        if name == READ_CONVERSATION && !teacher && ws.is_some() {
            return Some(self.read_conversation(run, input, false).await);
        }
        let (true, Some(ws)) = (teacher, ws) else {
            return Some(failed(format!("unknown tool: {name}")));
        };
        Some(match name {
            READ_CONVERSATION => self.read_conversation(run, input, true).await,
            READ_INSTRUCTIONS => match self.read_instructions(ws, input).await {
                Ok(text) => done(text),
                Err(e) => failed(e),
            },
            PROPOSE_LESSON => self.propose_lesson(run, id, input).await,
            _ => failed(format!("unknown tool: {name}")),
        })
    }

    /// `papote.read_conversation`: the teacher's reads only the conversations selected for its
    /// lesson run (`selected_only`); one added to an ordinary conversation reads any
    /// conversation of its workspace.
    async fn read_conversation(&self, run: &Run, input: &Value, selected_only: bool) -> ToolStep {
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
        if selected_only && !run.conv.learning_from.contains(&args.conversation) {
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
            // Another workspace's reads as no conversation at all.
            Ok(Some((conv, ..))) if conv.workspace.as_ref() != Some(slug) => {
                failed("unknown conversation: this workspace has none with that id")
            }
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

    /// The workspace's folder, its cap and the files a lesson may edit there, read now
    /// ([`Engine::lesson_targets`]).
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
        let targets = self.lesson_targets(&folder, &agents).await;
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
        let t = match read {
            Some(t) => t,
            // The first lesson creates the instructions file.
            None if target == INSTRUCTIONS_FILE => String::new(),
            // The teacher's override, missing, starts as the shipped file, whole; it is written
            // once, with the lesson applied.
            None if target == override_path(TEACHER) => teacher_override_seed().to_owned(),
            // An agent's file or a source file is edited, never created.
            None => return Err(format!("{target} is no longer there")),
        };
        texts.insert(target.to_owned(), t.clone());
        Ok(t)
    }
}
