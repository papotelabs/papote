//! Parsing: Messages API stream events into normalized [`ProviderEvent`]s.
//!
//! Text and reasoning pass through as deltas; a tool call is emitted whole when its block
//! stops (its input arrives as JSON fragments); usage is emitted once, at `message_stop`, or
//! before the error when the answer fails first ([`Parser::salvage`]), so a failed attempt's
//! input tokens still count.

use crate::errors::error_from_body;
use papote_core::provider::{
    Parser, Parsing, ProviderError, ProviderErrorKind, ProviderEvent, RawFrame, Usage,
};
use serde_json::Value;
use std::collections::HashMap;

/// Makes one [`AnthropicParser`] per call.
#[derive(Debug, Clone, Copy, Default)]
pub struct AnthropicParsing;

impl Parsing for AnthropicParsing {
    fn parser(&self) -> Box<dyn Parser> {
        Box::new(AnthropicParser::default())
    }
}

struct ToolBlock {
    id: String,
    name: String,
    json: String,
}

/// State of one streamed answer.
#[derive(Default)]
pub struct AnthropicParser {
    tools: HashMap<u64, ToolBlock>,
    usage: Usage,
    stop_reason: Option<String>,
    finished: bool,
}

fn bad(what: &str) -> ProviderError {
    ProviderError::new(
        ProviderErrorKind::Other,
        format!("unexpected stream event: {what}"),
    )
}

fn count(v: &Value, key: &str) -> Option<u64> {
    v.get(key).and_then(Value::as_u64)
}

impl AnthropicParser {
    fn read_usage(&mut self, u: &Value) {
        if let Some(n) = count(u, "input_tokens") {
            self.usage.input_tokens = n;
        }
        if let Some(n) = count(u, "output_tokens") {
            self.usage.output_tokens = n;
        }
        if let Some(n) = count(u, "cache_read_input_tokens") {
            self.usage.cache_read_tokens = n;
        }
        if let Some(n) = count(u, "cache_creation_input_tokens") {
            self.usage.cache_write_tokens = n;
        }
    }
}

impl AnthropicParser {
    /// `content_block_start`: a text or redacted thinking block says its first part; a tool
    /// use block is kept until it stops, its input arriving in parts.
    fn block_start(
        &mut self,
        event: &Value,
        index: u64,
    ) -> Result<Option<ProviderEvent>, ProviderError> {
        let block = event
            .get("content_block")
            .ok_or_else(|| bad("content_block_start"))?;
        let str_of = |k: &str| block.get(k).and_then(Value::as_str).unwrap_or_default();
        Ok(match str_of("type") {
            "text" if !str_of("text").is_empty() => {
                Some(ProviderEvent::TextDelta(str_of("text").to_owned()))
            }
            "redacted_thinking" => Some(ProviderEvent::RedactedThinking(str_of("data").to_owned())),
            "tool_use" => {
                let tool = ToolBlock {
                    id: str_of("id").to_owned(),
                    name: str_of("name").to_owned(),
                    json: String::new(),
                };
                self.tools.insert(index, tool);
                None
            }
            _ => None,
        })
    }

    /// `content_block_delta`: a part of a block's text, thinking or signature, or of a tool
    /// use's input, which must have started.
    fn block_delta(
        &mut self,
        event: &Value,
        index: u64,
    ) -> Result<Option<ProviderEvent>, ProviderError> {
        let delta = event
            .get("delta")
            .ok_or_else(|| bad("content_block_delta"))?;
        let str_of = |k: &str| delta.get(k).and_then(Value::as_str).unwrap_or_default();
        Ok(match str_of("type") {
            "text_delta" => Some(ProviderEvent::TextDelta(str_of("text").to_owned())),
            "thinking_delta" => Some(ProviderEvent::ThinkingDelta(str_of("thinking").to_owned())),
            "signature_delta" => Some(ProviderEvent::ThinkingSignature(
                str_of("signature").to_owned(),
            )),
            "input_json_delta" => {
                let tool = self
                    .tools
                    .get_mut(&index)
                    .ok_or_else(|| bad("orphan input"))?;
                tool.json.push_str(str_of("partial_json"));
                None
            }
            _ => None,
        })
    }

    /// `content_block_stop`: a tool use block is whole, its input read (none is `{}`).
    fn block_stop(&mut self, index: u64) -> Result<Option<ProviderEvent>, ProviderError> {
        let Some(tool) = self.tools.remove(&index) else {
            return Ok(None);
        };
        let input = if tool.json.trim().is_empty() {
            Value::Object(Default::default())
        } else {
            serde_json::from_str(&tool.json).map_err(|_| bad("tool input not JSON"))?
        };
        Ok(Some(ProviderEvent::ToolCall {
            id: tool.id,
            name: tool.name,
            input,
        }))
    }
}

impl Parser for AnthropicParser {
    fn feed(&mut self, frame: RawFrame) -> Result<Vec<ProviderEvent>, ProviderError> {
        let event: Value = serde_json::from_str(&frame.data).map_err(|_| bad("not JSON"))?;
        let kind = event
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let index = count(&event, "index").unwrap_or(0);
        let mut out = Vec::new();
        match kind {
            "message_start" => {
                if let Some(u) = event.pointer("/message/usage") {
                    self.read_usage(u);
                }
            }
            "content_block_start" => out.extend(self.block_start(&event, index)?),
            "content_block_delta" => out.extend(self.block_delta(&event, index)?),
            "content_block_stop" => out.extend(self.block_stop(index)?),
            "message_delta" => {
                if let Some(reason) = event.pointer("/delta/stop_reason").and_then(Value::as_str) {
                    self.stop_reason = Some(reason.to_owned());
                }
                if let Some(u) = event.get("usage") {
                    self.read_usage(u);
                }
            }
            "message_stop" => {
                self.finished = true;
                out.push(ProviderEvent::Usage(self.usage));
                let reason = self.stop_reason.take().unwrap_or_else(|| "end_turn".into());
                out.push(ProviderEvent::Finished(reason));
            }
            "error" => return Err(error_from_body(None, &event)),
            _ => {} // `ping` and future event types.
        }
        Ok(out)
    }

    /// The usage read so far, once, when the answer did not reach `message_stop`.
    fn salvage(&mut self) -> Vec<ProviderEvent> {
        if self.finished || self.usage == Usage::default() {
            return Vec::new();
        }
        self.finished = true;
        vec![ProviderEvent::Usage(self.usage)]
    }

    fn finish(&mut self) -> Result<Vec<ProviderEvent>, ProviderError> {
        if self.finished {
            Ok(Vec::new())
        } else {
            Err(ProviderError::new(
                ProviderErrorKind::Unavailable,
                "the stream ended before the answer was whole",
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn frame(v: Value) -> RawFrame {
        RawFrame {
            event: v["type"].as_str().map(str::to_owned),
            data: v.to_string(),
        }
    }

    fn run(events: Vec<Value>) -> Result<Vec<ProviderEvent>, ProviderError> {
        let mut p = AnthropicParsing.parser();
        let mut out = Vec::new();
        for e in events {
            out.extend(p.feed(frame(e))?);
        }
        out.extend(p.finish()?);
        Ok(out)
    }

    #[test]
    fn text_tool_use_and_usage() {
        let out = run(vec![
            json!({"type":"message_start","message":{"usage":{"input_tokens":12,"output_tokens":1,"cache_read_input_tokens":3}}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
            json!({"type":"ping"}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hel"}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"lo"}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_1","name":"papote__ask","input":{}}}),
            json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"questions\":"}}),
            json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":" []}"}}),
            json!({"type":"content_block_stop","index":1}),
            json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":40}}),
            json!({"type":"message_stop"}),
        ])
        .unwrap();
        assert_eq!(
            out,
            vec![
                ProviderEvent::TextDelta("Hel".into()),
                ProviderEvent::TextDelta("lo".into()),
                ProviderEvent::ToolCall {
                    id: "toolu_1".into(),
                    name: "papote__ask".into(),
                    input: json!({ "questions": [] })
                },
                ProviderEvent::Usage(Usage {
                    input_tokens: 12,
                    output_tokens: 40,
                    cache_read_tokens: 3,
                    cache_write_tokens: 0
                }),
                ProviderEvent::Finished("tool_use".into()),
            ]
        );
    }

    #[test]
    fn thinking_and_signature() {
        let out = run(vec![
            json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Let me"}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"abc"}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_stop"}),
        ])
        .unwrap();
        assert_eq!(out[0], ProviderEvent::ThinkingDelta("Let me".into()));
        assert_eq!(out[1], ProviderEvent::ThinkingSignature("abc".into()));
    }

    #[test]
    fn an_error_event_or_a_cut_stream_fails() {
        let err = run(vec![
            json!({"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}),
        ])
        .unwrap_err();
        assert_eq!(err.kind, ProviderErrorKind::Unavailable);
        let cut = run(vec![json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"x"}})]).unwrap_err();
        assert_eq!(cut.kind, ProviderErrorKind::Unavailable);
    }
}
