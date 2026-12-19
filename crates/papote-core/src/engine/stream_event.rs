//! A model's streamed events laid into the message they build, each published as it lands.

use super::Engine;
use crate::ids::ToolCallId;
use crate::message::{Block, Message};
use crate::path;
use crate::provider::ProviderEvent;
use crate::time::Timestamp;
use crate::tools::dotted_name;
use crate::view::PatchOp;

impl Engine {
    /// Adds a streamed event to the message and publishes it: `append` for more text in the
    /// same block, `set` for a new or changed block. `call_started` is stamped on a tool call
    /// it adds: `None` in Papote's loop, which stamps a call when it runs it
    /// ([`Engine::mark_call_started`]); now for an outside agent, which runs its calls itself.
    pub(super) fn add_to_message(
        &self,
        msg: &mut Message,
        event: ProviderEvent,
        call_started: Option<Timestamp>,
    ) {
        let id = msg.id.to_string();
        let last = msg.blocks.len().saturating_sub(1);
        let appended = match (&event, msg.blocks.last_mut()) {
            (ProviderEvent::TextDelta(delta), Some(Block::Text { text }))
            | (
                ProviderEvent::ThinkingDelta(delta),
                Some(Block::Thinking {
                    text,
                    signature: None,
                }),
            ) => {
                text.push_str(delta);
                Some(delta.clone())
            }
            (ProviderEvent::ThinkingSignature(sig), Some(Block::Thinking { signature, .. })) => {
                *signature = Some(sig.clone());
                None
            }
            _ => {
                let block = match event {
                    ProviderEvent::TextDelta(text) => Block::Text { text },
                    ProviderEvent::ThinkingDelta(text) => Block::Thinking {
                        text,
                        signature: None,
                    },
                    ProviderEvent::RedactedThinking(data) => Block::RedactedThinking { data },
                    ProviderEvent::ToolCall { id, name, input } => Block::ToolCall {
                        id: ToolCallId(id),
                        name: dotted_name(&name),
                        input,
                        started_at: call_started,
                    },
                    // A signature with no reasoning block, usage and the end add no block.
                    _ => return,
                };
                msg.blocks.push(block);
                let i = msg.blocks.len() - 1;
                let op = PatchOp::set(path!["messages", id, "blocks", i], &msg.blocks[i]);
                self.publish_streamed(msg, op);
                return;
            }
        };
        let op = match appended {
            Some(text) => PatchOp::Append {
                path: path!["messages", id, "blocks", last, "text"],
                text,
            },
            None => PatchOp::set(path!["messages", id, "blocks", last], &msg.blocks[last]),
        };
        self.publish_streamed(msg, op);
    }
}
