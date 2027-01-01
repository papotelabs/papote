//! The core's tools that do not wait on the person, plus `papote.confirm`'s card: the
//! dispatch of every core tool of this kind, `papote.window_console` (reads the window's
//! console, offered always), `papote.find_place` (ready `show:` links, offered always),
//! `papote.show_secret` and `papote.show_file` (cards that wait for nobody),
//! `papote.guide` (a plugin's guide, or Papote's guide to writing one), the workspace's settings, and the housekeeping on the
//! conversation (`papote.close`; `papote.tag` and `papote.list_conversations` are run in
//! `tag_tools`, `papote.rename` in `rename_tools`). The notifications
//! (`papote.notify`, `papote.request_restart`, a button's press) are in `notify_tools`.

use super::Engine;
use super::drive::Run;
use super::tools::ToolStep;
use crate::add_plugin_source::{ADD_PLUGIN_SOURCE, RELOAD_PLUGIN_SOURCE};
use crate::agent_defaults_tool::{GET_AGENT_DEFAULTS, SET_AGENT_DEFAULTS};
use crate::agents_tool::{self, LIST_AGENTS};
use crate::call_agent::CALL_AGENT;
use crate::card::CardBody;
use crate::confirm::{self, CONFIRM, parse_confirm};
use crate::conversation_level_tool::SET_CONVERSATION_LEVEL;
use crate::create_workspace::CREATE_WORKSPACE;
use crate::delete_conversation::DELETE_CONVERSATION;
use crate::delete_workspace::DELETE_WORKSPACE;
use crate::edit_conversation::EDIT_CONVERSATION;
use crate::find_place::FIND_PLACE;
use crate::global_settings_tool::{GET_GLOBAL_SETTINGS, SET_GLOBAL_SETTINGS};
use crate::housekeeping::{
    CLOSE, CLOSE_RESULT, GUIDE, NO_GUIDE, RENAME, TAG, UNKNOWN_PLUGIN, builtin_guide, parse_close,
    parse_guide,
};
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::list_conversations::LIST_CONVERSATIONS;
use crate::message::{Block, Role, ToolFailure};
use crate::notify::{self, NOTIFY};
use crate::permission_tools::{LIST_PERMISSIONS, REQUEST_PERMISSION};
use crate::plugin::PluginError;
use crate::plugin::added::PluginGrant;
use crate::plugin::secrets::{SecretReadError, SecretSource};
use crate::prepared_tools::{DELETE_PREPARED, LIST_PREPARED, SET_PREPARED};
use crate::read_activity::READ_ACTIVITY;
use crate::request_restart::{self, REQUEST_RESTART, parse_request_restart};
use crate::request_tool::REQUEST_TOOL;
use crate::restart_plugin::RESTART_PLUGIN;
use crate::search_plugins::SEARCH_PLUGINS;
use crate::security_settings_tool::{GET_SECURITY_SETTINGS, SET_SECURITY_SETTINGS};
use crate::send_message::SEND_MESSAGE;
use crate::set_conversation_state::SET_CONVERSATION_STATE;
use crate::settings_tool::{self, GET_SETTINGS, SET_SETTINGS};
use crate::show_file::SHOW_FILE;
use crate::show_secret::{
    self, LOCKED, NOT_SET, SHOW_SECRET, SecretRef, UNKNOWN_REFERENCE, parse_show_secret,
};
use crate::start_tools::{CLOSE_CONVERSATION, STOP_CONVERSATION, WAIT_CONVERSATION};
use crate::window_console::WindowConsole;
use crate::window_console_tool::{WINDOW_CONSOLE, parse_window_console, render};
use serde_json::Value;
use std::sync::Arc;

/// The core's tools whose call needs the plugins added to the workspace, read once per batch.
pub(super) const NEEDS_ADDED: &[&str] = &[
    crate::propose::PROPOSE_PLUGIN,
    FIND_PLACE,
    SEARCH_PLUGINS,
    show_secret::SHOW_SECRET,
    notify::NOTIFY,
];

/// `papote.confirm`'s result in a conversation whose level asks nothing of everyday acts
/// (*Only most important*, *Never ask*).
pub(super) const NEVER_ASKS_CONFIRMED: &str =
    "Confirmed. (Not asked: this conversation's approval level does not ask for this.)";

pub(super) fn failed(content: impl Into<String>) -> ToolStep {
    ToolStep::Done {
        content: content.into(),
        is_error: true,
    }
}

pub(super) fn done(content: impl Into<String>) -> ToolStep {
    ToolStep::Done {
        content: content.into(),
        is_error: false,
    }
}

impl Engine {
    /// Sets where `papote.show_secret` checks that a secret is set, and where **Show** and
    /// **Copy** read it: the secret store
    /// ([`crate::secret_store::service::SecretService`]). By default
    /// [`crate::plugin::secrets::NoSecretStore`]: every secret is unset, so the tool answers
    /// `secret is not set`.
    pub fn with_secret_source(mut self, secrets: Arc<dyn SecretSource>) -> Self {
        self.secrets = secrets;
        self
    }

    /// Sets the store `papote.window_console` reads: the server's, which the shell's
    /// `windowConsole.report` feeds. By default an empty one of the engine's own, so the tool
    /// answers that nothing was received.
    pub fn with_window_console(mut self, console: Arc<WindowConsole>) -> Self {
        self.window_console = console;
        self
    }

    /// Runs one of the core tools of this module; `None` for any other name. Tools that need
    /// a workspace are unknown outside one (they were not offered).
    pub(super) async fn core_tool(
        &self,
        run: &Run,
        id: &ToolCallId,
        name: &str,
        input: &Value,
        added: &[PluginGrant],
    ) -> Option<ToolStep> {
        Some(match name {
            CONFIRM => self.confirm_tool(run, id, input),
            NOTIFY => self.notify(run, id, input, added),
            // Read-only: nothing is sent to the window.
            WINDOW_CONSOLE => match parse_window_console(input) {
                Ok(query) => done(render(&self.window_console.windows(), &query)),
                Err(e) => failed(e),
            },
            // In and outside a workspace; outside one, only the shell's places.
            FIND_PLACE => self.find_place_tool(run, input, added),
            // Unknown outside the dev loop: it was not offered.
            REQUEST_RESTART if self.dev_loop => match parse_request_restart(input) {
                Ok(data) => self.show_notification(run, id, data, request_restart::ASKED),
                Err(e) => failed(e),
            },
            GET_SETTINGS
            | SET_SETTINGS
            | GET_AGENT_DEFAULTS
            | SET_AGENT_DEFAULTS
            | GET_SECURITY_SETTINGS
            | SET_SECURITY_SETTINGS
            | LIST_PERMISSIONS
            | REQUEST_PERMISSION
            | REQUEST_TOOL
            | LIST_AGENTS
            | CALL_AGENT
            | SHOW_SECRET
            | SHOW_FILE
            | GUIDE
            | SEARCH_PLUGINS
            | ADD_PLUGIN_SOURCE
            | RELOAD_PLUGIN_SOURCE
            | RESTART_PLUGIN
            | LIST_CONVERSATIONS
            | READ_ACTIVITY
            | EDIT_CONVERSATION
            | SET_CONVERSATION_STATE
            | DELETE_CONVERSATION
            | WAIT_CONVERSATION
            | STOP_CONVERSATION
            | CLOSE_CONVERSATION
            | LIST_PREPARED
            | SET_PREPARED
            | DELETE_PREPARED
            | SEND_MESSAGE => match &run.conv.workspace {
                None => failed(format!("unknown tool: {name}")),
                Some(ws) => match self.core_tool_gate(run, id, name, input).await {
                    Some(stopped) => stopped,
                    None => self.workspace_tool(run, ws, id, name, input, added).await,
                },
            },
            CLOSE if run.turn.is_nested() => failed("a called agent cannot close the conversation"),
            // Its own conversation anywhere; another only of the same workspace.
            TAG => self.tag_tool(run, input).await,
            RENAME => self.rename_tool(run, input).await,
            // Papote's own settings belong to no workspace: served in one and outside any.
            GET_GLOBAL_SETTINGS => self.get_global_settings_tool(input).await,
            // Held on the gate's card when the turn's level asks; else applied at once.
            SET_GLOBAL_SETTINGS => self.set_global_settings_tool(run, id, input).await,
            // The conversation's own level, in a workspace or outside any: held on the gate's
            // card unless the turn's level lets it through.
            SET_CONVERSATION_LEVEL => self.set_conversation_level_tool(run, id, input).await,
            // Judged as `tool:papote.create_workspace`, held on the gate's card when asked.
            CREATE_WORKSPACE => match self.core_tool_gate(run, id, name, input).await {
                Some(stopped) => stopped,
                None => self.create_workspace_tool(run, input).await,
            },
            DELETE_WORKSPACE => self.delete_workspace_tool(run, id, input).await,
            // Takes effect when the turn completes ([`close_requested`]); refused above to a
            // called agent.
            CLOSE => match parse_close(input) {
                Ok(()) => done(CLOSE_RESULT),
                Err(e) => failed(e),
            },
            _ => return None,
        })
    }

    /// The core tools offered only in a workspace, run in `ws`.
    pub(super) async fn workspace_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        id: &ToolCallId,
        name: &str,
        input: &Value,
        added: &[PluginGrant],
    ) -> ToolStep {
        match name {
            GET_SETTINGS => self.get_settings_tool(ws, input).await,
            SET_SETTINGS => self.set_settings_tool(run, ws, id, input).await,
            GET_AGENT_DEFAULTS => self.get_agent_defaults_tool(ws, input).await,
            // Held on the gate's card when the turn's level asks; else applied at once.
            SET_AGENT_DEFAULTS => self.set_agent_defaults_tool(run, ws, id, input).await,
            GET_SECURITY_SETTINGS => self.get_security_settings_tool(run, ws, input).await,
            // Held on the gate's card, unless the turn's level denies it or never asks.
            SET_SECURITY_SETTINGS => self.set_security_settings_tool(run, ws, id, input).await,
            LIST_PERMISSIONS => self.list_permissions_tool(run, ws, input).await,
            REQUEST_PERMISSION => self.request_permission_tool(run, ws, id, input).await,
            REQUEST_TOOL => self.request_tool_tool(run, id, input).await,
            LIST_AGENTS => self.list_agents_tool(run, ws, input).await,
            CALL_AGENT => self.call_agent_tool(run, id, input).await,
            SHOW_SECRET => self.reference_card(run, ws, id, input, added).await,
            SHOW_FILE => self.show_file_tool(run, id, input).await,
            GUIDE => self.guide(ws, input).await,
            SEARCH_PLUGINS => self.search_plugins_tool(input, added).await,
            // The gate's card, at every approval level but one that never asks.
            ADD_PLUGIN_SOURCE => self.add_plugin_source_tool(run, ws, id, input).await,
            RELOAD_PLUGIN_SOURCE => self.reload_plugin_source_tool(run, ws, input).await,
            // Held on the gate's card when the turn's level asks; else restarted at once.
            RESTART_PLUGIN => self.restart_plugin_tool(run, ws, id, input).await,
            // The gate's card, at every approval level but one that never asks.
            SEND_MESSAGE => self.send_message_tool(run, ws, id, input).await,
            // Read-only: titles, tags and dates of this workspace's conversations.
            LIST_CONVERSATIONS => self.list_conversations_tool(run, ws, input).await,
            // Judged as `tool:papote.read_activity` (medium) before it gets here; read-only.
            READ_ACTIVITY => self.read_activity_tool(ws, input).await,
            // Offered by name only: the permission to change conversations the caller did not
            // start.
            EDIT_CONVERSATION => self.edit_conversation_tool(run, ws, input).await,
            // Offered by name only too, each a permission of its own: the state of another
            // conversation, and its deletion. Never the calling conversation.
            SET_CONVERSATION_STATE => self.set_conversation_state_tool(run, ws, input).await,
            DELETE_CONVERSATION => self.delete_conversation_tool(run, ws, input).await,
            // Only the conversations this one started; no card.
            WAIT_CONVERSATION => self.wait_conversation_tool(run, input).await,
            STOP_CONVERSATION => self.stop_conversation_tool(run, input).await,
            CLOSE_CONVERSATION => self.close_conversation_tool(run, input).await,
            // Offered by name only; set is judged as a settings change, delete by the gate.
            LIST_PREPARED | SET_PREPARED | DELETE_PREPARED => {
                self.prepared_tool(run, ws, id, name, input).await
            }
            _ => failed(format!("unknown tool: {name}")),
        }
    }

    /// `papote.confirm`: its card, or the go-ahead at once in a conversation whose level asks
    /// nothing of everyday acts ([`Engine::asks_nothing`]).
    fn confirm_tool(&self, run: &Run, id: &ToolCallId, input: &Value) -> ToolStep {
        match parse_confirm(input) {
            Ok(_) if self.asks_nothing(run) => done(NEVER_ASKS_CONFIRMED),
            Ok(data) => {
                let text = confirm::fallback(&data);
                let body = CardBody::Confirmation(data);
                let card = self.new_card(&run.turn, Some(id.clone()), body, text);
                ToolStep::Show(Box::new(card))
            }
            Err(e) => failed(e),
        }
    }

    /// `papote.list_agents`: the workspace's agents, read again now, so an agent file edited
    /// or a plugin added during the conversation shows.
    async fn list_agents_tool(&self, run: &Run, ws: &WorkspaceSlug, input: &Value) -> ToolStep {
        if let Err(e) = agents_tool::parse_list(input) {
            return failed(e);
        }
        match self.agents(ws).await {
            Ok(agents) => {
                let entries: Vec<_> = agents.into_iter().map(|a| a.entry).collect();
                done(agents_tool::listed(&entries, &run.choice.agent))
            }
            Err(e) => failed(e.to_string()),
        }
    }

    async fn get_settings_tool(&self, ws: &WorkspaceSlug, input: &Value) -> ToolStep {
        if let Err(e) = settings_tool::parse_get(input) {
            return failed(e);
        }
        match self.workspace(ws).await {
            Ok(w) => done(settings_tool::get_text(&w.settings)),
            Err(e) => failed(e.to_string()),
        }
    }

    /// `papote.set_settings`: held on the gate's card where the level asks about a setting it
    /// changes, or applied at once where it allows them all (Only most important, Never ask).
    /// A confirmed card runs [`Engine::apply_settings_call`].
    async fn set_settings_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let patch = match settings_tool::parse_set(input) {
            Ok(p) => p,
            Err(e) => return failed(e),
        };
        // The level judges each setting the call changes (`settings.change:maxCostPerTurn`):
        // any Deny refuses the call, any Ask holds it on the card, else it is applied.
        let keys: Vec<String> = match serde_json::to_value(&patch) {
            Ok(Value::Object(fields)) => fields
                .into_iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, _)| k)
                .collect(),
            _ => Vec::new(),
        };
        let verdicts: Vec<_> = keys
            .iter()
            .map(|k| self.judge(run, &format!("settings.change:{k}")).state)
            .collect();
        if verdicts.contains(&crate::permission_items::State::Deny) {
            return failed(
                "refused by the agent's approval level: it may not change these settings here"
                    .to_owned(),
            );
        }
        if !verdicts.contains(&crate::permission_items::State::Ask) && !verdicts.is_empty() {
            return self.apply_settings(ws, &patch, false).await;
        }
        let now = match self.workspace(ws).await {
            Ok(w) => w.settings,
            Err(e) => return failed(e.to_string()),
        };
        let data = settings_tool::confirmation(&now, &patch);
        let text = confirm::fallback(&data);
        let card = self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(data),
            text,
        );
        ToolStep::Show(Box::new(card))
    }

    /// Runs a `papote.set_settings` call the person confirmed on the gate's card.
    pub(super) async fn apply_settings_call(&self, run: &Run, input: &Value) -> ToolStep {
        let Some(ws) = &run.conv.workspace else {
            return failed(format!("unknown tool: {}", settings_tool::SET_SETTINGS));
        };
        match settings_tool::parse_set(input) {
            Ok(patch) => self.apply_settings(ws, &patch, true).await,
            Err(e) => failed(e),
        }
    }

    async fn apply_settings(
        &self,
        ws: &WorkspaceSlug,
        patch: &crate::conversation::SettingsPatch,
        asked: bool,
    ) -> ToolStep {
        let before = match self.workspace(ws).await {
            Ok(w) => w.settings,
            Err(e) => return failed(e.to_string()),
        };
        match self.set_settings(ws, patch).await {
            Ok(_) => done(settings_tool::changed_text(&before, patch, asked)),
            Err(e) => failed(e.to_string()),
        }
    }

    /// `papote.show_secret`'s card: it shows the reference and its label, never the value. It
    /// asks the store only whether a value is set; **Show** and **Copy** read the value later,
    /// for the person alone ([`super::secret_reveal`]).
    async fn reference_card(
        &self,
        run: &Run,
        workspace: &WorkspaceSlug,
        id: &ToolCallId,
        input: &Value,
        added: &[PluginGrant],
    ) -> ToolStep {
        let (data, named) = match parse_show_secret(input) {
            Ok(parsed) => parsed,
            Err(e) => return failed(e),
        };
        // `secret:workspace/<id>` is only proposed: there are no workspace secrets.
        let SecretRef::Plugin(plugin, secret) = named else {
            return failed(UNKNOWN_REFERENCE);
        };
        if !declared_in(added, &plugin, &secret) {
            return failed(UNKNOWN_REFERENCE);
        }
        match self.secrets.is_set(workspace, &plugin, &secret).await {
            Ok(true) => {}
            Ok(false) => return failed(NOT_SET),
            Err(SecretReadError::Locked) => {
                return ToolStep::FailedWith {
                    content: LOCKED.into(),
                    failure: ToolFailure::SecretStoreLocked,
                };
            }
            Err(SecretReadError::Unavailable(why)) => {
                return failed(format!("the secret could not be read: {why}"));
            }
        }
        let text = show_secret::fallback(&data);
        let mut card = self.new_card(&run.turn, Some(id.clone()), CardBody::Secret(data), text);
        card.status = None;
        ToolStep::Shown {
            content: show_secret::SHOWN.into(),
            card: Box::new(card),
        }
    }

    async fn guide(&self, slug: &WorkspaceSlug, input: &Value) -> ToolStep {
        let plugin = match parse_guide(input) {
            Ok(plugin) => plugin,
            Err(e) => return failed(e),
        };
        // Papote's own guide: a reserved id, so no plugin of that id can be shadowed.
        if let Some(text) = builtin_guide(&plugin) {
            return done(text.to_owned());
        }
        match self.ports.plugins.guide(slug, &plugin).await {
            Ok(Some(text)) => done(text),
            Ok(None) => failed(NO_GUIDE),
            Err(PluginError::NotFound { .. }) => failed(UNKNOWN_PLUGIN),
            Err(e) => failed(e.to_string()),
        }
    }
}

/// Whether `plugin` is added (`added`) and its recorded grant declares the secret `id`.
pub(super) fn declared_in(
    added: &[PluginGrant],
    plugin: &crate::plugin::names::PluginId,
    id: &str,
) -> bool {
    added
        .iter()
        .find(|g| &g.plugin == plugin)
        .is_some_and(|g| g.permissions.secrets.iter().any(|s| s.id == id))
}

/// Whether the turn `run` drives called `papote.close` and got its result: the conversation
/// then ends when the turn completes.
pub(super) fn close_requested(run: &Run) -> bool {
    let mine = || run.history.iter().filter(|m| m.turn_id == run.turn.id);
    mine()
        .filter(|m| m.role == Role::Assistant)
        .flat_map(|m| m.tool_calls())
        .filter(|(_, name, _)| *name == CLOSE)
        .any(|(id, _, _)| {
            mine().filter(|m| m.role == Role::Tool).any(|m| {
                m.blocks.iter().any(|b| {
                    matches!(b, Block::ToolResult { tool_call_id, is_error: false, .. } if tool_call_id == id)
                })
            })
        })
}
