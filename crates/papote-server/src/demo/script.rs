//! The demo provider's scripts: parsing a `demo` fenced block and turning one step into the
//! events of one model turn. See the module docs of [`super`] for the format.

use papote_core::provider::{ProviderError, ProviderErrorKind, ProviderEvent, Usage};
use papote_core::tools::wire_name;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::VecDeque;

/// The per-word delay when a step gives no `delayMs`.
pub const DEFAULT_DELAY_MS: u64 = 40;

/// One tool call of a step.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Call {
    /// The tool, dotted (`files.read`) or wire (`files__read`).
    call: String,
    /// Its arguments; `{}` when absent.
    #[serde(default = "empty_object")]
    input: Value,
}

fn empty_object() -> Value {
    json!({})
}

/// The usage a step reports.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StepUsage {
    /// Input tokens.
    #[serde(default)]
    input: u64,
    /// Output tokens.
    #[serde(default)]
    output: u64,
}

/// One model turn.
#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Step {
    /// Text to stream; `{{result}}` is the last tool result.
    say: Option<String>,
    /// A tool call.
    call: Option<String>,
    /// The arguments of `call`.
    input: Option<Value>,
    /// Several tool calls.
    #[serde(default)]
    calls: Vec<Call>,
    /// Fail the turn with this error instead of streaming.
    error: Option<String>,
    /// The usage to report.
    usage: Option<StepUsage>,
    /// The finish reason.
    stop: Option<String>,
    /// Milliseconds between words.
    delay_ms: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wrapper {
    steps: Vec<Step>,
}

/// What a step makes the provider do.
#[derive(Debug)]
pub enum Turn {
    /// Stream these events, pausing `delay_ms` before each text delta.
    Events {
        /// The events, ending with `Finished`.
        events: VecDeque<ProviderEvent>,
        /// Milliseconds before each text delta.
        delay_ms: u64,
    },
    /// Fail the call.
    Error(ProviderError),
}

/// The first `demo` fenced block of `text`, if any. An unclosed block runs to the end.
pub fn find_block(text: &str) -> Option<String> {
    let mut body: Option<Vec<&str>> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        match body.as_mut() {
            None if trimmed
                .strip_prefix("```")
                .is_some_and(|i| i.trim() == "demo") =>
            {
                body = Some(Vec::new());
            }
            None => {}
            Some(_) if trimmed == "```" => break,
            Some(lines) => lines.push(line),
        }
    }
    body.map(|lines| lines.join("\n"))
}

/// Parses a block: a JSON array of steps, or `{"steps": [...]}`. The error is serde's message.
pub fn parse(block: &str) -> Result<Vec<Step>, String> {
    let value: Value = serde_json::from_str(block).map_err(|e| e.to_string())?;
    let steps = match value {
        Value::Object(_) => serde_json::from_value::<Wrapper>(value).map(|w| w.steps),
        other => serde_json::from_value::<Vec<Step>>(other),
    };
    steps.map_err(|e| e.to_string())
}

fn error_for(text: &str) -> ProviderError {
    let kind = match text.trim().to_lowercase().as_str() {
        "overloaded" | "unavailable" => ProviderErrorKind::Unavailable,
        "rate_limit" | "rate limit" | "rate_limited" => ProviderErrorKind::RateLimit,
        "context_full" | "context full" => ProviderErrorKind::ContextFull,
        "authentication" | "auth" => ProviderErrorKind::Authentication,
        _ => ProviderErrorKind::Other,
    };
    ProviderError::new(kind, text)
}

impl Step {
    /// The turn this step makes. `result` fills `{{result}}`; `seed` makes the call ids unique
    /// across turns.
    pub fn turn(&self, result: &str, seed: usize) -> Turn {
        if let Some(error) = &self.error {
            return Turn::Error(error_for(error));
        }
        let mut events = VecDeque::new();
        if let Some(say) = &self.say {
            for word in say.replace("{{result}}", result).split_inclusive(' ') {
                events.push_back(ProviderEvent::TextDelta(word.to_owned()));
            }
        }
        let single = self.call.iter().map(|name| Call {
            call: name.clone(),
            input: self.input.clone().unwrap_or_else(empty_object),
        });
        let mut calls = 0;
        for call in single.chain(self.calls.iter().map(|c| Call {
            call: c.call.clone(),
            input: c.input.clone(),
        })) {
            events.push_back(ProviderEvent::ToolCall {
                id: format!("demo_{seed}_{calls}"),
                name: wire_name(&call.call),
                input: call.input,
            });
            calls += 1;
        }
        events.push_back(ProviderEvent::Usage(self.usage.as_ref().map_or_else(
            Usage::default,
            |u| Usage {
                input_tokens: u.input,
                output_tokens: u.output,
                ..Usage::default()
            },
        )));
        let default_stop = if calls > 0 { "tool_use" } else { "end_turn" };
        events.push_back(ProviderEvent::Finished(
            self.stop.clone().unwrap_or_else(|| default_stop.into()),
        ));
        Turn::Events {
            events,
            delay_ms: self.delay_ms.unwrap_or(DEFAULT_DELAY_MS),
        }
    }
}

/// The turn when the script has no step left: nothing said, the turn ends.
pub fn finished() -> Turn {
    Turn::Events {
        events: VecDeque::from([
            ProviderEvent::Usage(Usage::default()),
            ProviderEvent::Finished("end_turn".into()),
        ]),
        delay_ms: 0,
    }
}

/// The turn that tells the QA author what is wrong with the script.
pub fn script_error(message: &str) -> Turn {
    let reply = format!("Demo script error: {message}");
    Turn::Events {
        events: reply
            .split_inclusive(' ')
            .map(|w| ProviderEvent::TextDelta(w.to_owned()))
            .chain([
                ProviderEvent::Usage(Usage::default()),
                ProviderEvent::Finished("end_turn".into()),
            ])
            .collect(),
        delay_ms: 0,
    }
}
