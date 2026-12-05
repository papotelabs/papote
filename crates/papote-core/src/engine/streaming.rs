//! The answers still streaming, kept in memory as their topic's clients see them.
//!
//! The store holds a `streaming` message with no blocks until it ends: its text so far exists
//! only in the patches published since. A first `sub` to its conversation during the stream
//! would read the empty message, and the next `append` to `blocks/0/text` would not apply.
//! So every patch to a streaming message is applied to a copy here too, under the same lock as
//! its publication, and [`Engine::with_streaming`] hands the copies to the server, under that
//! lock, to lay over the store's snapshot: no patch can be published between the copy read
//! and the server's handling of the patches it buffered.

use super::Engine;
use crate::ids::{ConversationId, MessageId};
use crate::message::{Message, MessageStatus};
use crate::path;
use crate::view::{PatchOp, PathSeg, Topic, apply};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, MutexGuard};

/// The streaming messages of each conversation, as JSON, as published so far.
#[derive(Default)]
pub(super) struct Streaming(Mutex<HashMap<ConversationId, BTreeMap<MessageId, Value>>>);

impl Streaming {
    fn lock(&self) -> MutexGuard<'_, HashMap<ConversationId, BTreeMap<MessageId, Value>>> {
        // A panic while holding it leaves the map usable: at worst a copy misses a patch,
        // and the message's final `set` replaces it.
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl Engine {
    /// Publishes a whole message on its conversation's topic. A `streaming` one is kept in
    /// memory from now on; any other status (complete, stopped, interrupted) ends its copy.
    pub(super) fn publish_message(&self, msg: &Message) {
        let topic = Topic::Conversation(msg.conversation_id.clone());
        let op = PatchOp::set(path!["messages", msg.id.to_string()], msg);
        let mut live = self.streaming.lock();
        if msg.status == MessageStatus::Streaming {
            if let PatchOp::Set { value, .. } = &op {
                live.entry(msg.conversation_id.clone())
                    .or_default()
                    .insert(msg.id.clone(), value.clone());
            }
        } else if let Some(messages) = live.get_mut(&msg.conversation_id) {
            messages.remove(&msg.id);
            if messages.is_empty() {
                live.remove(&msg.conversation_id);
            }
        }
        self.ports.sink.publish(&topic, vec![op]);
    }

    /// Publishes `op`, whose path is inside the streaming message `msg` (a block, or a block's
    /// text), and applies it to the message's copy.
    pub(super) fn publish_streamed(&self, msg: &Message, op: PatchOp) {
        let topic = Topic::Conversation(msg.conversation_id.clone());
        let mut live = self.streaming.lock();
        let copy = live
            .get_mut(&msg.conversation_id)
            .and_then(|messages| messages.get_mut(&msg.id));
        if let Some(copy) = copy {
            let inner = match &op {
                PatchOp::Set { path, value } => PatchOp::Set {
                    path: path.iter().skip(2).cloned().collect(),
                    value: value.clone(),
                },
                PatchOp::Append { path, text } => PatchOp::Append {
                    path: path.iter().skip(2).cloned().collect(),
                    text: text.clone(),
                },
            };
            if apply(copy, &inner).is_err() {
                // Cannot happen with the engine's own patches; the copy is dropped rather
                // than kept wrong, and a `sub` meanwhile reads the store's.
                if let Some(messages) = live.get_mut(&msg.conversation_id) {
                    messages.remove(&msg.id);
                }
            }
        }
        self.ports.sink.publish(&topic, vec![op]);
    }

    /// Forgets the conversation's streaming copies: called when the loop that drove it lets
    /// go, so a turn that ended on an error leaves none behind.
    pub(super) fn forget_streaming(&self, id: &ConversationId) {
        self.streaming.lock().remove(id);
    }

    /// Calls `with` on the conversation's streaming messages, each as its path in the
    /// `conversation/<id>` snapshot (`["messages", id]`) and its value with every patch
    /// published to it so far, while no patch to them can be published: the server lays them
    /// over the store's snapshot and drops the patches under them it buffered meanwhile.
    pub fn with_streaming<R>(
        &self,
        id: &ConversationId,
        with: impl FnOnce(Vec<(Vec<PathSeg>, Value)>) -> R,
    ) -> R {
        let live = self.streaming.lock();
        let messages = live
            .get(id)
            .into_iter()
            .flatten()
            .map(|(msg, value)| (path!["messages", msg.to_string()], value.clone()))
            .collect();
        with(messages)
    }
}
