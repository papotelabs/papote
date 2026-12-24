//! A stand-in provider for working on the shell without a key: it streams back what the
//! person wrote, word by word, calls `papote.ask` when the message contains "ask", and calls the
//! demo plugin's `demo.roll_dice` when it contains "dice" or "roll" (and the plugin is offered),
//! and calls `papote.show_file` on the path of a message starting with "show " (when offered).
//! An image in the message is echoed as `[image]`.
//! Costs nothing. Started with `--provider demo`.
//!
//! # Scripts
//!
//! A user message may hold a fenced block whose info string is `demo`. It scripts what the
//! "model" does, one step per model turn, so a QA scenario is exact:
//!
//! ````text
//! ```demo
//! [
//!   {"say": "Reading the readme"},
//!   {"call": "files.read", "input": {"path": "README.md"}},
//!   {"calls": [{"call": "git.status"}, {"call": "git.log", "input": {"limit": 3}}]},
//!   {"say": "Done: {{result}}", "usage": {"input": 10, "output": 5}},
//!   {"error": "overloaded"}
//! ]
//! ```
//! ````
//!
//! The block is a JSON array of steps, or `{"steps": [...]}`. Every field is optional and an
//! unknown one is an error:
//!
//! - `say`: text streamed word by word. `{{result}}` is the text of the last tool result (empty
//!   when the last message is not one).
//! - `call` (+ `input`, default `{}`): one tool call; `calls`: a list of `{"call", "input"}`.
//!   A name is dotted (`files.read`) or wire (`files__read`). A call is emitted even when the
//!   tool is not offered, to test the refusal path. The text of a step streams before its calls.
//! - `error`: fail the call instead of streaming. `overloaded` is an unavailable error,
//!   `rate_limit` a rate limit, `context_full`, `authentication`; any other text is a generic
//!   error carrying it.
//! - `usage`: `{"input": n, "output": n}`, reported instead of zero.
//! - `stop`: the finish reason; `end_turn`, or `tool_use` when the step has calls.
//! - `delayMs`: milliseconds between words (default 40; 0 keeps tests fast).
//!
//! The step that runs is the one numbered like the assistant messages that follow the last user
//! message, which must hold the block: a script does not carry over to a later user message
//! without one (that one is echoed as without a script). When the steps run out the turn ends
//! with no text. A block that does not parse is answered with `Demo script error: <message>`.

mod script;
#[cfg(test)]
mod script_tests;
#[cfg(test)]
mod tests;

use async_trait::async_trait;
use papote_core::choice::{ModelOption, ProviderKind};
use papote_core::message::{Block, Message, Role};
use papote_core::provider::{
    EventStream, ModelPrice, ModelRequest, Provider, ProviderError, ProviderEvent, Usage,
};
use script::{DEFAULT_DELAY_MS, Turn};
use serde_json::json;
use std::collections::VecDeque;
use std::time::Duration;

/// The demo plugin's tool, as the model sees it.
const DICE_TOOL: &str = "demo__roll_dice";
/// `papote.show_file`, as the model sees it.
const SHOW_TOOL: &str = "papote__show_file";
/// The same, as the history keeps it.
const DICE_DOTTED: &str = "demo.roll_dice";

/// Whether the last assistant message called `tool` (dotted name).
fn last_call_was(request: &ModelRequest, tool: &str) -> bool {
    request
        .messages
        .iter()
        .rev()
        .find(|m| m.role == Role::Assistant)
        .is_some_and(|m| m.tool_calls().any(|(_, name, _)| name == tool))
}

/// The demo provider's only model. It takes no effort, so a chosen effort is ignored.
pub const DEMO_MODEL: &str = "demo";

/// The demo provider.
#[derive(Debug, Default)]
pub struct DemoProvider;

struct Words {
    events: VecDeque<ProviderEvent>,
    delay: Duration,
}

impl Words {
    fn new(events: VecDeque<ProviderEvent>, delay_ms: u64) -> Self {
        Self {
            events,
            delay: Duration::from_millis(delay_ms),
        }
    }
}

#[async_trait]
impl EventStream for Words {
    async fn next_event(&mut self) -> Option<Result<ProviderEvent, ProviderError>> {
        let event = self.events.pop_front()?;
        if matches!(event, ProviderEvent::TextDelta(_)) && !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        Some(Ok(event))
    }
}

fn text_of(message: &Message) -> String {
    message
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Text { text } => Some(text.as_str()),
            Block::ToolResult { content, .. } => Some(content.as_str()),
            // The demo reads no image (`takes_images` false): it echoes that one was there.
            Block::Image { .. } => Some("[image]"),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn last_text(request: &ModelRequest) -> (Role, String) {
    match request.messages.last() {
        Some(last) => (last.role, text_of(last)),
        None => (Role::User, String::new()),
    }
}

/// The scripted turn of `request`, when its last user message holds a `demo` block.
fn scripted(request: &ModelRequest) -> Option<Turn> {
    let at = request
        .messages
        .iter()
        .rposition(|m| m.role == Role::User)?;
    let block = script::find_block(&text_of(&request.messages[at]))?;
    let steps = match script::parse(&block) {
        Ok(steps) => steps,
        Err(message) => return Some(script::script_error(&message)),
    };
    let after = &request.messages[at + 1..];
    let index = after.iter().filter(|m| m.role == Role::Assistant).count();
    let result = match request.messages.last() {
        Some(last) if last.role == Role::Tool => text_of(last),
        _ => String::new(),
    };
    Some(match steps.get(index) {
        Some(step) => step.turn(&result, request.messages.len()),
        None => script::finished(),
    })
}

#[async_trait]
impl Provider for DemoProvider {
    fn name(&self) -> &str {
        "demo"
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::Demo
    }

    fn label(&self) -> &str {
        "Demo"
    }

    fn price(&self, _model: &str) -> ModelPrice {
        ModelPrice {
            input: 0.0,
            output: 0.0,
            cache_read: 0.0,
            cache_write: 0.0,
        }
    }

    fn models(&self) -> Vec<ModelOption> {
        // It takes no effort and reads no image.
        vec![ModelOption::new(DEMO_MODEL, "Demo")]
    }

    async fn stream(&self, request: &ModelRequest) -> Result<Box<dyn EventStream>, ProviderError> {
        match scripted(request) {
            Some(Turn::Error(error)) => return Err(error),
            Some(Turn::Events { events, delay_ms }) => {
                return Ok(Box::new(Words::new(events, delay_ms)));
            }
            None => {}
        }
        let (role, text) = last_text(request);
        let mut events = VecDeque::new();
        let lower = text.to_lowercase();
        let wants_dice = lower.contains("dice") || lower.contains("roll");
        let has_dice = request.tools.iter().any(|t| t.name == DICE_TOOL);
        let has_show = request.tools.iter().any(|t| t.name == SHOW_TOOL);
        let shown = text
            .get(..5)
            .filter(|head| head.eq_ignore_ascii_case("show "))
            .map(|_| text[5..].trim())
            .filter(|path| !path.is_empty());
        if let (Role::User, true, Some(path)) = (role, has_show, shown) {
            events.push_back(ProviderEvent::ToolCall {
                id: format!("demo_{}", request.messages.len()),
                name: SHOW_TOOL.into(),
                input: json!({ "paths": [path], "caption": "The demo shows this file" }),
            });
        } else if role == Role::User && wants_dice && has_dice {
            events.push_back(ProviderEvent::ToolCall {
                id: format!("demo_{}", request.messages.len()),
                name: DICE_TOOL.into(),
                input: json!({ "count": 2, "sides": 6 }),
            });
        } else if role == Role::User && lower.contains("ask") {
            events.push_back(ProviderEvent::ToolCall {
                id: format!("demo_{}", request.messages.len()),
                name: "papote__ask".into(),
                input: json!({ "questions": [ {
                    "question": "Which colour should the demo use?", "header": "Colour",
                    "options": [
                        { "label": "Violet", "description": "Papote's own colour" },
                        { "label": "Teal", "description": "The plugin colour" } ] } ] }),
            });
        } else {
            let reply = match role {
                Role::Tool if last_call_was(request, DICE_DOTTED) => {
                    format!("The demo plugin answered: {text}")
                }
                Role::Tool => format!("You answered: {text}"),
                Role::User if wants_dice => {
                    "The demo plugin is not available, so I cannot roll dice.".to_owned()
                }
                _ => format!("You said: {text}"),
            };
            for word in reply.split_inclusive(' ') {
                events.push_back(ProviderEvent::TextDelta(word.to_owned()));
            }
        }
        events.push_back(ProviderEvent::Usage(Usage::default()));
        events.push_back(ProviderEvent::Finished("end_turn".into()));
        Ok(Box::new(Words::new(events, DEFAULT_DELAY_MS)))
    }
}
