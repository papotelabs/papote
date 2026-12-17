//! Parsing: Chat Completions stream chunks into normalized [`ProviderEvent`]s.
//!
//! Each `data:` frame is a chunk `{choices: [{index, delta, finish_reason}], usage}`; the stream
//! ends with `data: [DONE]`. Text and reasoning (`reasoning_content` or `reasoning`, which some
//! compatible servers send) pass through as deltas. A tool call arrives in parts keyed by its
//! `index`: its id and name first, its arguments as JSON fragments; the calls are given whole
//! once the choice has a `finish_reason`. Usage comes in a last chunk with no choice, and is
//! given once at `[DONE]`, or before the error when the answer fails first
//! ([`Parser::salvage`]), so a failed attempt's input tokens still count.

use crate::errors::error_from_body;
use papote_core::provider::{
    Parser, Parsing, ProviderError, ProviderErrorKind, ProviderEvent, RawFrame, Usage,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The most tool calls one answer may make: past it the stream is refused, not kept in memory.
const MAX_TOOL_CALLS: usize = 128;

/// The most bytes of tool arguments one answer may stream, all calls together.
const MAX_ARGUMENTS: usize = 16 * 1024 * 1024;

/// Makes one [`CompatParser`] per call.
#[derive(Debug, Clone, Copy, Default)]
pub struct CompatParsing;

impl Parsing for CompatParsing {
    fn parser(&self) -> Box<dyn Parser> {
        Box::new(CompatParser::default())
    }
}

#[derive(Default)]
struct ToolSlot {
    id: String,
    name: String,
    arguments: String,
}

/// State of one streamed answer.
#[derive(Default)]
pub struct CompatParser {
    tools: BTreeMap<u64, ToolSlot>,
    arguments: usize,
    usage: Usage,
    finish_reason: Option<String>,
    /// The tool calls were given (at the `finish_reason`); none may follow.
    calls_given: bool,
    /// `[DONE]` was read, or the end given: later frames are ignored.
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

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|t| !t.is_empty())
}

impl CompatParser {
    /// `usage`: `prompt_tokens` include the cached ones, which are billed apart.
    fn read_usage(&mut self, u: &Value) {
        let cached = count(u, "/prompt_tokens_details/cached_tokens").unwrap_or(0);
        if let Some(n) = count(u, "/prompt_tokens") {
            self.usage.input_tokens = n.saturating_sub(cached);
            self.usage.cache_read_tokens = cached.min(n);
        }
        if let Some(n) = count(u, "/completion_tokens") {
            self.usage.output_tokens = n;
        }
    }

    /// One choice's `delta`.
    fn delta(&mut self, delta: &Value, out: &mut Vec<ProviderEvent>) -> Result<(), ProviderError> {
        if let Some(t) = text(delta, "reasoning_content").or_else(|| text(delta, "reasoning")) {
            out.push(ProviderEvent::ThinkingDelta(t.to_owned()));
        }
        if let Some(t) = text(delta, "content") {
            out.push(ProviderEvent::TextDelta(t.to_owned()));
        }
        if let Some(t) = text(delta, "refusal") {
            out.push(ProviderEvent::TextDelta(t.to_owned()));
        }
        if let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) {
            for call in calls {
                self.tool_delta(call)?;
            }
        }
        Ok(())
    }

    /// A part of a tool call. Without an `index` (some servers send each call whole), a call
    /// with a new id takes the next slot and one without an id continues the last.
    fn tool_delta(&mut self, call: &Value) -> Result<(), ProviderError> {
        if self.calls_given {
            return Err(bad("a tool call after the answer's end"));
        }
        let id = text(call, "id");
        let index = match call.get("index").and_then(Value::as_u64) {
            Some(i) => i,
            None => self.implicit_index(id),
        };
        if !self.tools.contains_key(&index) && self.tools.len() >= MAX_TOOL_CALLS {
            return Err(bad(&format!("more than {MAX_TOOL_CALLS} tool calls")));
        }
        let function = call.get("function").unwrap_or(&Value::Null);
        let pieces = match function.get("arguments") {
            Some(Value::String(s)) => s.clone(),
            // Some servers send the arguments parsed, whole.
            Some(v @ Value::Object(_)) => v.to_string(),
            _ => String::new(),
        };
        self.arguments += pieces.len();
        if self.arguments > MAX_ARGUMENTS {
            return Err(bad("tool arguments over 16 MiB"));
        }
        let slot = self.tools.entry(index).or_default();
        if let Some(id) = id
            && slot.id.is_empty()
        {
            slot.id = id.to_owned();
        }
        if let Some(name) = text(function, "name")
            && slot.name.is_empty()
        {
            slot.name = name.to_owned();
        }
        slot.arguments.push_str(&pieces);
        Ok(())
    }

    fn implicit_index(&self, id: Option<&str>) -> u64 {
        let last = self.tools.keys().next_back().copied();
        if let Some(id) = id {
            if let Some((i, _)) = self.tools.iter().find(|(_, s)| s.id == id) {
                return *i;
            }
            return last.map_or(0, |l| l.saturating_add(1));
        }
        last.unwrap_or(0)
    }

    /// The tool calls, whole, in index order; once.
    fn calls(&mut self) -> Result<Vec<ProviderEvent>, ProviderError> {
        if self.calls_given {
            return Ok(Vec::new());
        }
        self.calls_given = true;
        // Cut by the output cap, a call is unfinished: say so rather than blame the server.
        let capped = self.finish_reason.as_deref() == Some("length");
        let broken = |what: &str| {
            if capped {
                ProviderError::new(
                    ProviderErrorKind::Other,
                    "the answer hit the output cap (max tokens) in the middle of a tool call",
                )
            } else {
                bad(what)
            }
        };
        std::mem::take(&mut self.tools)
            .into_iter()
            .map(|(index, slot)| {
                if slot.name.is_empty() {
                    return Err(broken("a tool call without a name"));
                }
                let input = if slot.arguments.trim().is_empty() {
                    json!({})
                } else {
                    serde_json::from_str(&slot.arguments)
                        .map_err(|_| broken("tool input not JSON"))?
                };
                let id = if slot.id.is_empty() {
                    format!("call_{index}")
                } else {
                    slot.id
                };
                Ok(ProviderEvent::ToolCall {
                    id,
                    name: slot.name,
                    input,
                })
            })
            .collect()
    }

    /// The answer is whole: the calls not given yet, the usage, the stop reason.
    fn end(&mut self) -> Result<Vec<ProviderEvent>, ProviderError> {
        let mut out = self.calls()?;
        self.finished = true;
        out.push(ProviderEvent::Usage(self.usage));
        let reason = self.finish_reason.take().unwrap_or_else(|| "stop".into());
        out.push(ProviderEvent::Finished(reason));
        Ok(out)
    }
}

impl Parser for CompatParser {
    fn feed(&mut self, frame: RawFrame) -> Result<Vec<ProviderEvent>, ProviderError> {
        if self.finished {
            return Ok(Vec::new());
        }
        let data = frame.data.trim();
        if data == "[DONE]" {
            return self.end();
        }
        let parsed: Result<Value, _> = serde_json::from_str(data);
        if frame.event.as_deref() == Some("error") {
            let body = parsed.unwrap_or_else(|_| json!({ "error": data }));
            return Err(error_from_body(None, &body));
        }
        let chunk = parsed.map_err(|_| bad("not JSON"))?;
        if chunk.get("error").is_some_and(|e| !e.is_null()) {
            return Err(error_from_body(None, &chunk));
        }
        let mut out = Vec::new();
        if let Some(u) = chunk.get("usage").filter(|u| u.is_object()) {
            self.read_usage(u);
        }
        let choices = chunk.get("choices").and_then(Value::as_array);
        // One answer is asked for (no `n`): only the first choice is read.
        for choice in choices
            .into_iter()
            .flatten()
            .filter(|c| c.get("index").and_then(Value::as_u64).unwrap_or(0) == 0)
        {
            if let Some(delta) = choice.get("delta").filter(|d| d.is_object()) {
                self.delta(delta, &mut out)?;
            }
            if let Some(reason) = text(choice, "finish_reason") {
                self.finish_reason = Some(reason.to_owned());
                out.extend(self.calls()?);
            }
        }
        Ok(out)
    }

    /// The usage read so far, once, when the answer did not end.
    fn salvage(&mut self) -> Vec<ProviderEvent> {
        if self.finished || self.usage == Usage::default() {
            return Vec::new();
        }
        self.finished = true;
        vec![ProviderEvent::Usage(self.usage)]
    }

    /// A stream that ended with a `finish_reason` but no `[DONE]` (some servers omit it) is
    /// whole; one with neither was cut short.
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
