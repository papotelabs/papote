//! The parts of [`super::fake::FakePlugins`] about who calls: the conversation each tool call
//! was made for (Browser plugin decision 14: the host acts for it), the activity reporter, and
//! the guard that counts a cancelled call.

use super::activity::Activity;
use super::confirm_ask::{ConfirmAskAnswer, ConfirmAskParams, ConfirmDesk, PluginConfirmAsk};
use super::fake::FakePlugins;
use super::grant_desk::{GrantAnswer, GrantAsk, GrantDesk};
use super::names::PluginId;
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::permission_items::Act;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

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

/// A plugin's access that its permissions do not list, asked of the approval level during each
/// tool call ([`FakePlugins::set_grant_asking`]): what a real host does when a runner reaches it.
#[derive(Clone)]
struct Asking {
    desk: Arc<GrantDesk>,
    act: Act,
    answers: Arc<Mutex<Vec<GrantAnswer>>>,
}

/// A plugin's own `confirm.ask` during each tool call ([`FakePlugins::set_confirm_asking`]).
#[derive(Clone)]
struct Confirming {
    desk: Arc<ConfirmDesk>,
    params: ConfirmAskParams,
    answers: Arc<Mutex<Vec<ConfirmAskAnswer>>>,
}

/// The conversations the tool calls were made for, in order.
#[derive(Default)]
pub(crate) struct FakeCallers {
    tools: Mutex<Vec<ConversationId>>,
    during: Mutex<Option<DuringCall>>,
    asking: Mutex<Option<Asking>>,
    confirming: Mutex<Option<Confirming>>,
}

impl std::fmt::Debug for FakeCallers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FakeCallers")
    }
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

impl FakeCallers {
    /// The question the fake's plugin asks during the call it serves for `conversation`, when
    /// one is set: it waits for the answer and keeps it.
    pub(crate) async fn ask(
        &self,
        workspace: &WorkspaceSlug,
        conversation: &ConversationId,
        plugin: &PluginId,
    ) {
        let asking = self
            .asking
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let Some(asking) = asking else {
            return;
        };
        let question = GrantAsk {
            workspace: workspace.clone(),
            plugin: plugin.clone(),
            conversation: conversation.clone(),
            act: asking.act.clone(),
        };
        let answer = match asking.desk.ask(question) {
            Ok(asked) => asked.await,
            Err(e) => GrantAnswer::Refused(e.to_string()),
        };
        asking
            .answers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(answer);
    }

    /// The plugin's own `confirm.ask` during the call it serves for `conversation`, when one is
    /// set: it waits for the person's answer and keeps it.
    pub(crate) async fn confirm(
        &self,
        workspace: &WorkspaceSlug,
        conversation: &ConversationId,
        plugin: &PluginId,
    ) {
        let confirming = self
            .confirming
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let Some(confirming) = confirming else {
            return;
        };
        let question = PluginConfirmAsk {
            workspace: workspace.clone(),
            plugin: plugin.clone(),
            plugin_name: format!("The {plugin} plugin"),
            conversation: conversation.clone(),
            params: confirming.params.clone(),
        };
        let answer = match confirming.desk.ask(question) {
            Ok(asked) => asked.await,
            Err(e) => ConfirmAskAnswer::declined(&e.to_string()),
        };
        confirming
            .answers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(answer);
    }
}

impl FakePlugins {
    /// During each tool call made for a conversation from now on, asks `desk` whether the
    /// plugin may reach `act`, waits for the answer and pushes it to `answers`.
    pub fn set_grant_asking(
        &self,
        desk: Arc<GrantDesk>,
        act: Act,
        answers: Arc<Mutex<Vec<GrantAnswer>>>,
    ) {
        *self
            .callers
            .asking
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = Some(Asking { desk, act, answers });
    }

    /// During each tool call made for a conversation from now on, the plugin asks the person
    /// `params` through `desk` (`confirm.ask`), waits for the answer and pushes it to
    /// `answers`.
    pub fn set_confirm_asking(
        &self,
        desk: Arc<ConfirmDesk>,
        params: ConfirmAskParams,
        answers: Arc<Mutex<Vec<ConfirmAskAnswer>>>,
    ) {
        *self
            .callers
            .confirming
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = Some(Confirming {
            desk,
            params,
            answers,
        });
    }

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
