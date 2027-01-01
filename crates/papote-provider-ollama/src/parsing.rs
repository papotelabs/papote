//! Parsing: `/api/chat`'s lines into normalized [`ProviderEvent`]s.
//!
//! Each line is `{"message": {"content", "thinking", "tool_calls"}, "done": false}` until the
//! last, `{"done": true, "done_reason", "prompt_eval_count", "prompt_eval_cached_count",
//! "eval_count"}`. Text and reasoning pass through as deltas; a tool call comes whole in one
//! line (its arguments an object) and is given at once. An error is `{"error": "<text>"}`.
//!
//! Usage is given as soon as it is known and again when it changes, the whole of it each time:
//! first the network's estimate ([`CALL`]), then Ollama's counts from the last line
//! (`prompt_eval_count` counts the cached tokens too). When the answer fails first,
//! [`Parser::salvage`] gives what has not been given yet.
//!
//! An answer whose prompt and output together outgrew the size it ran with was written after
//! Ollama dropped part of the conversation (it shifts the context rather than stop): it fails,
//! never passes as whole.

use crate::errors;
use crate::stream::CALL;
use papote_core::provider::{
    Parser, Parsing, ProviderError, ProviderErrorKind, ProviderEvent, RawFrame, Usage,
};
use serde_json::Value;

/// Makes one [`OllamaParser`] per call.
#[derive(Debug, Clone, Copy, Default)]
pub struct OllamaParsing;

impl Parsing for OllamaParsing {
    fn parser(&self) -> Box<dyn Parser> {
        Box::new(OllamaParser::default())
    }
}

/// State of one streamed answer.
#[derive(Debug, Default)]
pub struct OllamaParser {
    usage: Usage,
    /// The usage given last: only a change is given again.
    reported: Usage,
    /// Ollama reported its own counts: the estimates stop applying.
    counted: bool,
    /// Characters of text, reasoning and tool arguments received, for the output estimate.
    produced: usize,
    /// Tool calls given, to name one that comes without an id.
    calls: usize,
    /// The size the call ran with, and whether it is the model's maximum ([`CALL`]).
    num_ctx: Option<(u64, bool)>,
    finished: bool,
}

fn bad(what: &str) -> ProviderError {
    ProviderError::new(
        ProviderErrorKind::Other,
        format!("unexpected line of Ollama's answer: {what}"),
    )
}

fn count(v: &Value, key: &str) -> Option<u64> {
    v.get(key).and_then(Value::as_u64)
}

/// The tokens of `chars` characters streamed, 4 a token rounded up, until Ollama counts.
fn tokens_of_chars(chars: usize) -> u64 {
    u64::try_from(chars.div_ceil(4)).unwrap_or(u64::MAX)
}

impl OllamaParser {
    /// The usage so far, when it is not what was last given (and is not nothing). Without
    /// counts from Ollama, the output is estimated from what streamed.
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

    /// The network's frame: the input estimate and the size sent.
    fn call(&mut self, data: &str) -> Vec<ProviderEvent> {
        let call: Value = serde_json::from_str(data).unwrap_or_default();
        if !self.counted {
            self.usage.input_tokens = count(&call, "input").unwrap_or(0);
        }
        if let Some(n) = count(&call, "numCtx") {
            let capped = call.get("capped").and_then(Value::as_bool) == Some(true);
            self.num_ctx = Some((n, capped));
        }
        self.usage_event().into_iter().collect()
    }

    /// One whole tool call: its name, its arguments (an object; a JSON string of one is read
    /// too), its id (`call_<n>` when it has none).
    fn tool_call(&mut self, call: &Value) -> Result<ProviderEvent, ProviderError> {
        let function = call.get("function");
        let name = function
            .and_then(|f| f.get("name"))
            .and_then(Value::as_str)
            .filter(|n| !n.is_empty())
            .ok_or_else(|| bad("tool call without a name"))?;
        let input = match function.and_then(|f| f.get("arguments")) {
            None | Some(Value::Null) => Value::Object(Default::default()),
            Some(v @ Value::Object(_)) => v.clone(),
            Some(Value::String(s)) if s.trim().is_empty() => Value::Object(Default::default()),
            Some(Value::String(s)) => serde_json::from_str(s)
                .ok()
                .filter(Value::is_object)
                .ok_or_else(|| bad("tool input not a JSON object"))?,
            Some(_) => return Err(bad("tool input not a JSON object")),
        };
        let id = match call.get("id").and_then(Value::as_str) {
            Some(id) if !id.is_empty() => id.to_owned(),
            _ => format!("call_{}", self.calls),
        };
        self.calls += 1;
        self.produced = self.produced.saturating_add(input.to_string().len());
        Ok(ProviderEvent::ToolCall {
            id,
            name: name.to_owned(),
            input,
        })
    }

    /// `message`: text, reasoning and tool calls.
    fn message(&mut self, m: &Value, out: &mut Vec<ProviderEvent>) -> Result<(), ProviderError> {
        for (key, event) in [
            (
                "thinking",
                ProviderEvent::ThinkingDelta as fn(String) -> ProviderEvent,
            ),
            ("content", ProviderEvent::TextDelta),
        ] {
            if let Some(t) = m.get(key).and_then(Value::as_str).filter(|t| !t.is_empty()) {
                self.produced = self.produced.saturating_add(t.chars().count());
                out.push(event(t.to_owned()));
            }
        }
        if let Some(calls) = m.get("tool_calls").and_then(Value::as_array) {
            for call in calls {
                out.push(self.tool_call(call)?);
            }
        }
        Ok(())
    }

    /// The last line: Ollama's counts, then the stop reason; an error when the answer
    /// outgrew the size it ran with.
    fn done(&mut self, line: &Value, out: &mut Vec<ProviderEvent>) -> Result<(), ProviderError> {
        let prompt = count(line, "prompt_eval_count");
        let output = count(line, "eval_count");
        if let Some(n) = prompt {
            let cached = count(line, "prompt_eval_cached_count").unwrap_or(0).min(n);
            self.usage.input_tokens = n - cached;
            self.usage.cache_read_tokens = cached;
            self.counted = true;
        }
        if let Some(n) = output {
            self.usage.output_tokens = n;
            self.counted = true;
        }
        if let (Some((num_ctx, capped)), Some(p), Some(o)) = (self.num_ctx, prompt, output)
            && p.saturating_add(o) > num_ctx
        {
            // `salvage` gives the usage just read.
            return Err(errors::shifted(num_ctx, capped));
        }
        self.finished = true;
        out.extend(self.usage_event());
        let reason = line
            .get("done_reason")
            .and_then(Value::as_str)
            .filter(|r| !r.is_empty())
            .unwrap_or("stop");
        out.push(ProviderEvent::Finished(reason.to_owned()));
        Ok(())
    }
}

impl Parser for OllamaParser {
    fn feed(&mut self, frame: RawFrame) -> Result<Vec<ProviderEvent>, ProviderError> {
        if frame.event.as_deref() == Some(CALL) {
            return Ok(self.call(&frame.data));
        }
        if self.finished {
            return Ok(Vec::new());
        }
        let line: Value = serde_json::from_str(&frame.data).map_err(|_| bad("not JSON"))?;
        if !line.is_object() {
            return Err(bad("not an object"));
        }
        if line.get("error").is_some_and(|e| !e.is_null()) {
            return Err(errors::from_body(None, &line));
        }
        let mut out = Vec::new();
        if let Some(m) = line.get("message") {
            self.message(m, &mut out)?;
        }
        if line.get("done").and_then(Value::as_bool) == Some(true) {
            self.done(&line, &mut out)?;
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

    /// A stream that ends before its `done` line was cut short.
    fn finish(&mut self) -> Result<Vec<ProviderEvent>, ProviderError> {
        if self.finished {
            Ok(Vec::new())
        } else {
            Err(ProviderError::new(
                ProviderErrorKind::Unavailable,
                "Ollama's answer ended before it was whole",
            ))
        }
    }
}

#[cfg(test)]
#[path = "parsing_tests.rs"]
mod tests;
