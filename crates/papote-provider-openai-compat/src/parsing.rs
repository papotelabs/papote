//! Parsing: chat-completions chunks into normalized [`ProviderEvent`]s.
//!
//! Text passes through as deltas (reasoning too, when a service streams it). Tool calls arrive
//! in pieces keyed by `index`; each is emitted whole once `finish_reason` comes (or at
//! `[DONE]`).
//!
//! Usage is emitted as soon as it is known and again when it changes, each time the whole usage
//! so far (the last one counts, none is added to another): first the input tokens the network
//! estimated ([`ESTIMATE`]), so a call the person stops is charged at least that, then the
//! service's own counts from whichever chunk carries them. A service that reports none leaves
//! the estimate, with the output estimated from what streamed. When the answer fails first,
//! [`Parser::salvage`] gives what has not been given yet.
//!
//! A reply cut at the token limit (`finish_reason: length`) inside a tool call is an error that
//! says so, given once the stream has ended so that the usage after the cut is read first.

use crate::errors::error_from_body;
use crate::estimate::tokens_of_chars;
use crate::network::{DONE, ESTIMATE};
use papote_core::provider::{
    Parser, Parsing, ProviderError, ProviderErrorKind, ProviderEvent, RawFrame, Usage,
};
use papote_provider_http::text::cut_in_tool_call;
use serde_json::Value;
use std::collections::HashMap;

/// Makes one [`CompatParser`] per call.
#[derive(Debug, Clone, Copy, Default)]
pub struct CompatParsing;

impl Parsing for CompatParsing {
    fn parser(&self) -> Box<dyn Parser> {
        Box::new(CompatParser::default())
    }
}

/// A tool call being received.
#[derive(Debug, Default)]
struct ToolCall {
    id: String,
    name: String,
    arguments: String,
}

/// State of one streamed answer.
#[derive(Debug, Default)]
pub struct CompatParser {
    /// The calls in the order they began.
    tools: Vec<ToolCall>,
    /// Where in `tools` the call of each `index` is.
    by_index: HashMap<u64, usize>,
    usage: Usage,
    /// The usage given last: only a change is given again.
    reported: Usage,
    /// The service reported its own counts: the estimates stop applying.
    counted: bool,
    /// Characters of text, reasoning and tool arguments received, for the output estimate.
    produced: usize,
    finish_reason: Option<String>,
    /// The tool a cut at the token limit left unfinished, to fail with once the stream ends.
    cut: Option<String>,
    finished: bool,
}

fn bad(what: &str) -> ProviderError {
    ProviderError::new(
        ProviderErrorKind::Other,
        format!("unexpected stream chunk: {what}"),
    )
}

fn count(v: &Value, pointer: &str) -> Option<u64> {
    v.pointer(pointer).and_then(Value::as_u64)
}

impl CompatParser {
    /// `usage`: `prompt_tokens` counts the cached ones too, which are billed apart.
    fn read_usage(&mut self, u: &Value) {
        let cached = count(u, "/prompt_tokens_details/cached_tokens").unwrap_or(0);
        if let Some(n) = count(u, "/prompt_tokens") {
            self.usage.input_tokens = n.saturating_sub(cached);
            self.usage.cache_read_tokens = cached.min(n);
            self.counted = true;
        }
        if let Some(n) = count(u, "/completion_tokens") {
            self.usage.output_tokens = n;
            self.counted = true;
        }
    }

    /// The usage so far, when it is not what was last given (and is not nothing). Without
    /// counts from the service, the output is estimated from what streamed.
    fn usage_event(&mut self) -> Option<ProviderEvent> {
        if !self.counted {
            self.usage.output_tokens = tokens_of_chars(self.produced);
        }
        if self.usage == self.reported || self.usage == Usage::default() {
            return None;
        }
        self.reported = self.usage;
        Some(ProviderEvent::Usage(self.usage))
    }

    /// One piece of a tool call. A piece names its call by `index` (its place in the list when
    /// it has none); a piece bringing a new `id` at an index already taken starts another call,
    /// as some services give every call index 0.
    fn tool_piece(&mut self, piece: &Value, position: usize) {
        let index = count(piece, "/index").unwrap_or(position as u64);
        let id = piece.get("id").and_then(Value::as_str).unwrap_or_default();
        let function = piece.get("function");
        let name = function
            .and_then(|f| f.get("name"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        let arguments = match function.and_then(|f| f.get("arguments")) {
            Some(Value::String(s)) => s.clone(),
            // Some services send the arguments whole, as an object.
            Some(v @ Value::Object(_)) => v.to_string(),
            _ => String::new(),
        };
        let at = match self.by_index.get(&index) {
            Some(&at) if id.is_empty() || [id, ""].contains(&self.tools[at].id.as_str()) => at,
            _ => {
                self.tools.push(ToolCall::default());
                self.by_index.insert(index, self.tools.len() - 1);
                self.tools.len() - 1
            }
        };
        let call = &mut self.tools[at];
        if call.id.is_empty() {
            call.id = id.to_owned();
        }
        // A name comes once, or in pieces; a service that repeats it whole is not doubled.
        if call.name != name {
            call.name.push_str(name);
        }
        call.arguments.push_str(&arguments);
        self.produced = self.produced.saturating_add(arguments.len());
    }

    /// The calls received so far, whole, in the order they began. Their arguments must be a
    /// JSON object once joined (none is `{}`). When the reply was `cut` at the token limit, a
    /// call that is not whole is not an error here: it is noted ([`Self::cut`]) and the error
    /// comes when the stream ends, after the usage.
    fn take_tools(&mut self, cut: bool) -> Result<Vec<ProviderEvent>, ProviderError> {
        self.by_index.clear();
        let mut out = Vec::with_capacity(self.tools.len());
        for (n, call) in std::mem::take(&mut self.tools).into_iter().enumerate() {
            if call.name.is_empty() {
                if cut {
                    self.cut = Some(String::new());
                    break;
                }
                return Err(bad("tool call without a name"));
            }
            let input = if call.arguments.trim().is_empty() {
                Value::Object(Default::default())
            } else if let Ok(input) = serde_json::from_str(&call.arguments) {
                input
            } else if cut {
                self.cut = Some(call.name);
                break;
            } else {
                return Err(bad("tool input not JSON"));
            };
            let id = if call.id.is_empty() {
                format!("call_{n}")
            } else {
                call.id
            };
            out.push(ProviderEvent::ToolCall {
                id,
                name: call.name,
                input,
            });
        }
        Ok(out)
    }

    /// The answer is whole: its last tool calls, its usage, its finish reason.
    fn end(&mut self) -> Result<Vec<ProviderEvent>, ProviderError> {
        let cut = self.finish_reason.as_deref() == Some("length");
        let mut out = self.take_tools(cut)?;
        // A failed answer gives its usage through `salvage`, not here.
        if let Some(name) = self.cut.take() {
            return Err(cut_in_tool_call(&name));
        }
        self.finished = true;
        out.extend(self.usage_event());
        let reason = self.finish_reason.take().unwrap_or_else(|| "stop".into());
        out.push(ProviderEvent::Finished(reason));
        Ok(out)
    }

    /// `choices[0].delta`: text (a string, or parts for services that stream reasoning apart),
    /// reasoning, and tool-call pieces.
    fn delta(&mut self, delta: &Value, out: &mut Vec<ProviderEvent>) {
        match delta.get("content") {
            Some(Value::String(t)) if !t.is_empty() => {
                out.push(ProviderEvent::TextDelta(t.clone()))
            }
            Some(Value::Array(parts)) => out.extend(parts.iter().flat_map(part)),
            _ => {}
        }
        for key in ["reasoning_content", "reasoning"] {
            if let Some(t) = delta
                .get(key)
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty())
            {
                out.push(ProviderEvent::ThinkingDelta(t.to_owned()));
            }
        }
        if let Some(pieces) = delta.get("tool_calls").and_then(Value::as_array) {
            for (position, piece) in pieces.iter().enumerate() {
                self.tool_piece(piece, position);
            }
        }
    }
}

/// The events of one content part: `{type: text, text}`, or `{type: thinking, thinking}` whose
/// `thinking` is text or a list of text parts.
fn part(p: &Value) -> Vec<ProviderEvent> {
    let text = |v: &Value| v.get("text").and_then(Value::as_str).map(str::to_owned);
    match p.get("type").and_then(Value::as_str) {
        Some("text") => text(p)
            .filter(|t| !t.is_empty())
            .map(ProviderEvent::TextDelta)
            .into_iter()
            .collect(),
        Some("thinking") => match p.get("thinking") {
            Some(Value::String(t)) => vec![ProviderEvent::ThinkingDelta(t.clone())],
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(text)
                .filter(|t| !t.is_empty())
                .map(ProviderEvent::ThinkingDelta)
                .collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

impl Parser for CompatParser {
    fn feed(&mut self, frame: RawFrame) -> Result<Vec<ProviderEvent>, ProviderError> {
        if frame.event.as_deref() == Some(ESTIMATE) {
            if !self.counted {
                self.usage.input_tokens = frame.data.trim().parse().unwrap_or(0);
            }
            return Ok(self.usage_event().into_iter().collect());
        }
        if frame.data.trim() == DONE {
            return if self.finished {
                Ok(Vec::new())
            } else {
                self.end()
            };
        }
        let chunk: Value = serde_json::from_str(&frame.data).map_err(|_| bad("not JSON"))?;
        if !chunk.is_object() {
            return Err(bad("not an object"));
        }
        if chunk.get("error").is_some_and(|e| !e.is_null()) {
            return Err(error_from_body(None, &chunk));
        }
        let mut out = Vec::new();
        let first = chunk
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|c| c.first());
        if let Some(choice) = first {
            if let Some(delta) = choice.get("delta") {
                self.delta(delta, &mut out);
                self.produced = out.iter().fold(self.produced, |n, e| match e {
                    ProviderEvent::TextDelta(t) | ProviderEvent::ThinkingDelta(t) => {
                        n.saturating_add(t.chars().count())
                    }
                    _ => n,
                });
            }
            if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
                self.finish_reason = Some(reason.to_owned());
                // Every piece of every call came before the finish reason.
                out.extend(self.take_tools(reason == "length")?);
            }
        }
        if let Some(u) = chunk.get("usage").filter(|u| u.is_object()) {
            self.read_usage(u);
            out.extend(self.usage_event());
        }
        Ok(out)
    }

    /// The usage read and not yet given, when the answer did not reach its end.
    fn salvage(&mut self) -> Vec<ProviderEvent> {
        if self.finished {
            return Vec::new();
        }
        self.finished = true;
        self.usage_event().into_iter().collect()
    }

    /// A stream that ends without `[DONE]` is whole when a finish reason came (some services
    /// close without it); else it was cut short.
    fn finish(&mut self) -> Result<Vec<ProviderEvent>, ProviderError> {
        if self.finished {
            Ok(Vec::new())
        } else if self.finish_reason.is_some() {
            self.end()
        } else {
            Err(ProviderError::new(
                ProviderErrorKind::Unavailable,
                "the stream ended before the answer was whole",
            ))
        }
    }
}

#[cfg(test)]
#[path = "parsing_tests.rs"]
mod tests;
