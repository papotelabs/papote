//! Parsing: Messages API stream events into normalized [`ProviderEvent`]s.
//!
//! Text and reasoning pass through as deltas; a tool call is emitted whole when its block
//! stops (its input arrives as JSON fragments). Usage is emitted as soon as it is known and
//! again each time it grows: the input and cache counts at `message_start`, the output count
//! at `message_delta`, each time the whole usage so far (the last one counts, none is added to
//! another), so an answer the person stops is still charged what was read. When the answer
//! fails first, [`Parser::salvage`] gives what has not been given yet.
//!
//! A reply cut at `max_tokens` inside a tool call is an error that says so: its input is
//! unfinished, so the call cannot be made.

use crate::errors::error_from_body;
use papote_core::provider::{
    Parser, Parsing, ProviderError, ProviderErrorKind, ProviderEvent, RawFrame, Usage,
};
use papote_provider_http::text::cut_in_tool_call;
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
    /// The usage given last: only a change is given again.
    reported: Usage,
    stop_reason: Option<String>,
    /// The tool whose input did not parse when its block stopped. Whether that is a fault or
    /// a cut at the token limit is known only at `message_delta`.
    broken_tool: Option<String>,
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

    /// The usage so far, when it is not what was last given (and is not nothing).
    fn usage_event(&mut self) -> Option<ProviderEvent> {
        if self.usage == self.reported || self.usage == Usage::default() {
            return None;
        }
        self.reported = self.usage;
        Some(ProviderEvent::Usage(self.usage))
    }

    /// The tool a cut at the token limit left unfinished: one whose input did not parse, else
    /// the first still receiving its input.
    fn unfinished_tool(&self) -> Option<String> {
        self.broken_tool.clone().or_else(|| {
            self.tools
                .iter()
                .min_by_key(|(index, _)| **index)
                .map(|(_, tool)| tool.name.clone())
        })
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

    /// `content_block_stop`: a tool use block is whole, its input read (none is `{}`). An input
    /// that is not JSON is kept as broken, not failed on yet: a cut at the token limit says so
    /// in the `message_delta` that follows.
    fn block_stop(&mut self, index: u64) -> Result<Option<ProviderEvent>, ProviderError> {
        let Some(tool) = self.tools.remove(&index) else {
            return Ok(None);
        };
        let input = if tool.json.trim().is_empty() {
            Value::Object(Default::default())
        } else if let Ok(input) = serde_json::from_str(&tool.json) {
            input
        } else {
            self.broken_tool.get_or_insert(tool.name);
            return Ok(None);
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
                out.extend(self.usage_event());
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
                // A failed answer gives its usage through `salvage`, not here.
                if self.stop_reason.as_deref() == Some("max_tokens")
                    && let Some(name) = self.unfinished_tool()
                {
                    return Err(cut_in_tool_call(&name));
                }
                out.extend(self.usage_event());
            }
            "message_stop" => {
                if self.broken_tool.is_some() {
                    return Err(bad("tool input not JSON"));
                }
                self.finished = true;
                out.extend(self.usage_event());
                let reason = self.stop_reason.take().unwrap_or_else(|| "end_turn".into());
                out.push(ProviderEvent::Finished(reason));
            }
            "error" => return Err(error_from_body(None, &event)),
            _ => {} // `ping` and future event types.
        }
        Ok(out)
    }

    /// The usage read and not yet given, when the answer did not reach `message_stop`.
    fn salvage(&mut self) -> Vec<ProviderEvent> {
        if self.finished {
            return Vec::new();
        }
        self.finished = true;
        self.usage_event().into_iter().collect()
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
                // Known at `message_start`, so a stop before the end is still charged.
                ProviderEvent::Usage(Usage {
                    input_tokens: 12,
                    output_tokens: 1,
                    cache_read_tokens: 3,
                    cache_write_tokens: 0
                }),
                ProviderEvent::TextDelta("Hel".into()),
                ProviderEvent::TextDelta("lo".into()),
                ProviderEvent::ToolCall {
                    id: "toolu_1".into(),
                    name: "papote__ask".into(),
                    input: json!({ "questions": [] })
                },
                // The whole usage so far, not the output count alone.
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
    fn usage_is_given_when_known_and_again_only_when_it_changes() {
        let mut p = AnthropicParsing.parser();
        let start = json!({"type":"message_start","message":{"usage":{"input_tokens":100,"output_tokens":1}}});
        let first = p.feed(frame(start)).unwrap();
        assert_eq!(
            first,
            vec![ProviderEvent::Usage(Usage {
                input_tokens: 100,
                output_tokens: 1,
                ..Usage::default()
            })]
        );
        // The answer is stopped (the stream dropped) here: the engine kept that usage.
        let same = json!({"type":"message_delta","delta":{},"usage":{"output_tokens":1}});
        assert!(p.feed(frame(same)).unwrap().is_empty(), "nothing new");
        let grown = json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":9}});
        let events = p.feed(frame(grown)).unwrap();
        assert_eq!(events.len(), 1);
        assert!(matches!(&events[0], ProviderEvent::Usage(u) if u.output_tokens == 9));
        let end = p.feed(frame(json!({"type":"message_stop"}))).unwrap();
        assert_eq!(end, vec![ProviderEvent::Finished("end_turn".into())]);
        assert!(p.salvage().is_empty(), "a whole answer salvages nothing");
    }

    #[test]
    fn a_failure_after_the_usage_was_given_does_not_give_it_twice() {
        let mut p = AnthropicParsing.parser();
        let given = p
            .feed(frame(
                json!({"type":"message_start","message":{"usage":{"input_tokens":7}}}),
            ))
            .unwrap();
        assert_eq!(given.len(), 1);
        let overloaded = json!({"type":"error","error":{"type":"overloaded_error","message":"x"}});
        assert!(p.feed(frame(overloaded)).is_err());
        assert!(p.salvage().is_empty(), "the engine already has it");
    }

    fn tool_cut(stop: &str, close_block: bool) -> Result<Vec<ProviderEvent>, ProviderError> {
        let mut events = vec![
            json!({"type":"message_start","message":{"usage":{"input_tokens":5}}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_1","name":"files__write","input":{}}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\"a\",\"text\":\"abc"}}),
        ];
        if close_block {
            events.push(json!({"type":"content_block_stop","index":0}));
        }
        events.push(json!({"type":"message_delta","delta":{"stop_reason":stop},"usage":{"output_tokens":64}}));
        events.push(json!({"type":"message_stop"}));
        run(events)
    }

    #[test]
    fn a_cut_at_the_token_limit_inside_a_tool_call_says_so() {
        for close_block in [true, false] {
            let err = tool_cut("max_tokens", close_block).unwrap_err();
            assert_eq!(err.kind, ProviderErrorKind::Other);
            assert!(
                err.message.contains("cut at the token limit")
                    && err.message.contains("files__write"),
                "{err:?}"
            );
        }
    }

    #[test]
    fn a_tool_input_that_is_not_json_without_a_cut_is_still_an_error() {
        let err = tool_cut("tool_use", true).unwrap_err();
        assert!(err.message.contains("tool input not JSON"), "{err:?}");
    }

    #[test]
    fn a_cut_inside_a_tool_call_still_gives_the_usage() {
        let mut p = AnthropicParsing.parser();
        for e in [
            json!({"type":"message_start","message":{"usage":{"input_tokens":5}}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"t","name":"x__y","input":{}}}),
        ] {
            p.feed(frame(e)).unwrap();
        }
        let cut = json!({"type":"message_delta","delta":{"stop_reason":"max_tokens"},"usage":{"output_tokens":64}});
        assert!(p.feed(frame(cut)).is_err());
        let salvaged = p.salvage();
        assert!(matches!(&salvaged[..], [ProviderEvent::Usage(u)] if u.output_tokens == 64));
    }

    #[test]
    fn a_text_reply_cut_at_the_token_limit_is_finished_as_such() {
        let out = run(vec![
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"x"}}),
            json!({"type":"message_delta","delta":{"stop_reason":"max_tokens"},"usage":{"output_tokens":2}}),
            json!({"type":"message_stop"}),
        ])
        .unwrap();
        assert_eq!(
            out.last(),
            Some(&ProviderEvent::Finished("max_tokens".into()))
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
