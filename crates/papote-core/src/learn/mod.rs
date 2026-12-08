//! Learning from conversations (wiki: Learning from conversations): the person picks past
//! conversations of a workspace and Papote's own **teacher** agent, `papote.teacher`, reads
//! them, finds where an agent went wrong or had to be corrected, and proposes small edits to
//! what the agents are told, on a `lessons` card the person applies or skips.
//!
//! The teacher is core-lent: it reads conversations, which no plugin may. It is not listed
//! among the workspace's agents (no chip entry, no `list_agents` row, no `call_agent`): only
//! `conversation.learn` starts it, with the ids it may read. It writes nothing itself: its only
//! write path is `papote.propose_lesson`, whose card the core writes on **Apply**.
//!
//! Its instructions are the Markdown file `teacher.md` ([`TEACHER_INSTRUCTIONS`]). A workspace
//! may override them with `.papote/agents/overrides/papote.teacher.md`, as for the Assistant:
//! when that file loads, its body replaces the built-in text; when it is missing or broken, the
//! built-in text runs. The override never widens the tools ([`teacher_filter`] always holds),
//! and a lesson may edit it (body only), seeding it from the built-in text when it is missing.

pub mod lesson;
pub mod transcript;

use crate::agent_file::ToolFilter;
use crate::provider::ToolSpec;
use crate::tools::wire_name;
use serde_json::{Value, json};

/// The teacher's name, stored on its conversations.
pub const TEACHER: &str = "papote.teacher";

/// The teacher's display name.
pub const TEACHER_LABEL: &str = "Teacher";

/// The tag of a teacher's conversation.
pub const LEARNING_TAG: &str = "learning";

/// `papote.read_conversation`.
pub const READ_CONVERSATION: &str = "papote.read_conversation";
/// `papote.read_instructions`.
pub const READ_INSTRUCTIONS: &str = "papote.read_instructions";
/// `papote.propose_lesson`.
pub const PROPOSE_LESSON: &str = "papote.propose_lesson";

/// The tools only the teacher is offered.
pub const TEACHER_ONLY: &[&str] = &[READ_CONVERSATION, READ_INSTRUCTIONS, PROPOSE_LESSON];

/// What the teacher may be offered and call: its own tools, reading the project, proposing a
/// conversation for a missing tool (`call_agent`, mode `new` only, checked by the engine) or a
/// plugin, and housekeeping. Never a write tool: [`PROPOSE_LESSON`] is its only write path, so
/// the plugin source tools, which follow `papote.propose_plugin`, are denied by name.
pub fn teacher_filter() -> ToolFilter {
    let allow = [
        READ_CONVERSATION,
        READ_INSTRUCTIONS,
        PROPOSE_LESSON,
        "papote.call_agent",
        "papote.list_agents",
        "papote.propose_plugin",
        "papote.search_plugins",
        "papote.guide",
        "papote.tag",
        "papote.rename",
        "files.read",
        "files.search",
    ];
    let deny = [
        crate::add_plugin_source::ADD_PLUGIN_SOURCE,
        crate::add_plugin_source::RELOAD_PLUGIN_SOURCE,
    ];
    ToolFilter::new(
        Some(allow.iter().map(|s| (*s).to_owned()).collect()),
        deny.iter().map(|s| (*s).to_owned()).collect(),
    )
}

/// The teacher's built-in instructions, layer 4 of what it is sent: the Markdown file
/// `teacher.md` beside this module. A workspace's override
/// (`.papote/agents/overrides/papote.teacher.md`) replaces it when it loads.
pub const TEACHER_INSTRUCTIONS: &str = include_str!("teacher.md");

/// The teacher's override as a lesson or Customize first writes it: an agent file whose body is
/// the built-in text. Its front matter is fixed (the override's tools are never read).
pub fn teacher_override_seed() -> String {
    format!(
        "---\nname: teacher\ndescription: \"Papote's Teacher: learns from past conversations.\"\n---\n\n{}\n",
        TEACHER_INSTRUCTIONS.trim_end()
    )
}

/// The text of a teacher override file, when it loads: its body.
pub fn teacher_override_body(text: &str) -> Option<String> {
    crate::agent_file::parse(text).ok().map(|p| p.body)
}

/// The teacher's tools, offered besides the core's when the teacher runs.
pub fn teacher_tools() -> Vec<ToolSpec> {
    let tool = |name: &str, description: &str, input_schema: Value| ToolSpec {
        name: wire_name(name),
        description: description.to_owned(),
        input_schema,
    };
    vec![
        tool(
            READ_CONVERSATION,
            "One of the conversations the person selected for this run, from Papote's record: \
             its messages (with their ids), tool calls and results, cards and their outcomes, \
             and each turn's steps and cost. Long conversations come in pages: call again with \
             `from` as the end of the page says. Text a tool or a plugin brought in is marked as \
             data. Refuses a conversation the person did not select.",
            json!({
                "type": "object",
                "properties": {
                    "conversation": { "type": "string", "description": "Its id (c_...)." },
                    "from": { "type": "integer", "minimum": 0, "description": "The first message to read, by index; 0 if left out." }
                },
                "required": ["conversation"],
                "additionalProperties": false
            }),
        ),
        tool(
            READ_INSTRUCTIONS,
            "What the agents of this workspace are told: Papote's built-in rules, the \
             workspace's .papote/instructions.md (the file lessons usually edit) with its size \
             cap, and the list of agents with their files. With `agent`, that agent's file whole \
             (its front matter and body).",
            json!({
                "type": "object",
                "properties": {
                    "agent": { "type": "string", "description": "An agent's name, as listed." }
                },
                "additionalProperties": false
            }),
        ),
        tool(
            PROPOSE_LESSON,
            "Proposes lessons: edits to .papote/instructions.md, to a workspace agent's file \
             (.papote/agents/<name>.md, its body only) or to the Teacher's own override \
             (.papote/agents/overrides/papote.teacher.md, its body only). Shows the person a card with each edit's \
             diff and waits: each lesson is written only if they press Apply, maybe after editing \
             it. The result says, per lesson, applied, skipped or not written. Refused when a \
             target is not allowed, `old` is not found exactly once, the source is not a message \
             of a selected conversation, or a file would grow past its cap.",
            json!({
                "type": "object",
                "properties": {
                    "lessons": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": lesson::MAX_LESSONS,
                        "items": {
                            "type": "object",
                            "properties": {
                                "finding": { "type": "string", "description": "What went wrong, one line." },
                                "target": { "type": "string", "description": ".papote/instructions.md, .papote/agents/<name>.md or .papote/agents/overrides/papote.teacher.md." },
                                "source": {
                                    "type": "object",
                                    "properties": {
                                        "conversation": { "type": "string", "description": "The conversation's id (c_...)." },
                                        "message": { "type": "string", "description": "The message's id (m_...)." }
                                    },
                                    "required": ["conversation", "message"],
                                    "additionalProperties": false
                                },
                                "old": { "type": "string", "description": "The exact text replaced, found once in the file; empty to add at the end." },
                                "new": { "type": "string", "description": "Its replacement; empty to remove `old`." }
                            },
                            "required": ["finding", "target", "source", "old", "new"],
                            "additionalProperties": false
                        }
                    }
                },
                "required": ["lessons"],
                "additionalProperties": false
            }),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_text_comes_from_the_file() {
        assert!(TEACHER_INSTRUCTIONS.starts_with("You are the Teacher of Papote."));
        assert!(TEACHER_INSTRUCTIONS.contains("- Two good lessons beat ten weak ones."));
        assert_eq!(
            TEACHER_INSTRUCTIONS
                .matches("- Keep .papote/instructions.md general")
                .count(),
            1
        );
        assert!(TEACHER_INSTRUCTIONS.contains("papote.teacher.md"));
    }

    #[test]
    fn the_teacher_may_read_and_propose_but_not_write() {
        let f = teacher_filter();
        for name in TEACHER_ONLY {
            assert!(f.allows(name), "{name}");
        }
        assert!(f.allows("files.read") && f.allows("papote.ask"));
        for name in [
            "files.write",
            "files.edit",
            "papote.run_trimmed",
            "papote.set_settings",
            "papote.close",
            "git.status",
        ] {
            assert!(!f.allows(name), "{name}");
        }
        for t in teacher_tools() {
            assert_eq!(t.input_schema["additionalProperties"], false, "{}", t.name);
        }
    }
}
