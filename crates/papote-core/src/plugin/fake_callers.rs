//! The parts of [`super::fake::FakePlugins`] about who calls: the conversation each tool call
//! was made for (Browser plugin decision 14: the host acts for it), the activity reporter, and
//! the guard that counts a cancelled call.

use super::activity::Activity;
use super::fake::FakePlugins;
use super::names::PluginId;
use crate::ids::ConversationId;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Where the fake's tool calls report their activities: the engine's refusal desk in a test.
#[derive(Clone)]
pub struct Reporter(pub std::sync::Arc<dyn Fn(&Activity) + Send + Sync>);

impl std::fmt::Debug for Reporter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reporter")
    }
}

/// Counts the drop of a hanging call: the engine cancelled it.
pub(crate) struct Cancelled<'a>(pub(crate) &'a AtomicUsize);

impl Drop for Cancelled<'_> {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// What the fake does while it serves a tool call made for a conversation, before it answers:
/// what a real host does meanwhile (the Browser plugin's origin gate holds an `open` on the
/// engine's desk).
#[derive(Clone)]
pub struct DuringCall(pub std::sync::Arc<CallHook>);

/// What [`DuringCall`] runs: given the conversation, the plugin and the bare tool.
pub type CallHook = dyn Fn(&ConversationId, &PluginId, &str) + Send + Sync;

impl std::fmt::Debug for DuringCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DuringCall")
    }
}

/// The conversations the tool calls were made for, in order.
#[derive(Debug, Default)]
pub(crate) struct FakeCallers {
    tools: Mutex<Vec<ConversationId>>,
    during: Mutex<Option<DuringCall>>,
}

impl FakeCallers {
    /// Records a tool call of `plugin`'s `tool` made for `conversation`, and runs the
    /// [`DuringCall`] hook on it.
    pub(crate) fn tool(&self, conversation: &ConversationId, plugin: &PluginId, tool: &str) {
        self.tools
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(conversation.clone());
        let during = self
            .during
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let Some(DuringCall(hook)) = during {
            hook(conversation, plugin, tool);
        }
    }
}

impl FakePlugins {
    /// Runs `hook` during each tool call made for a conversation from now on.
    pub fn set_during_call(&self, hook: DuringCall) {
        *self
            .callers
            .during
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = Some(hook);
    }

    /// The conversation of each tool call made through [`super::PluginHost::call_tool_for`].
    pub fn tool_conversations(&self) -> Vec<ConversationId> {
        self.callers
            .tools
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
}
