//! The core's tools that do not wait on the person, plus `papote.confirm`'s card:
//! `papote.notify`, `papote.request_restart` (dev loop only), `papote.window_console` (reads
//! the window's console, offered always) and `papote.show_secret` (a card
//! that waits for nobody), `papote.guide`
//! (a plugin's guide), and the housekeeping on the conversation (`papote.tag`,
//! `papote.rename`, `papote.close`). Also the press of a notification's button.

use super::drive::Run;
use super::tools::ToolStep;
use super::{Engine, EngineError};
use crate::agents_tool::{self, LIST_AGENTS};
use crate::call_agent::CALL_AGENT;
use crate::card::{CardAnswer, CardBody, CardOutcome};
use crate::confirm::{self, CONFIRM, parse_confirm};
use crate::create_workspace::CREATE_WORKSPACE;
use crate::delete_workspace::DELETE_WORKSPACE;
use crate::housekeeping::{
    CLOSE, CLOSE_RESULT, GUIDE, NO_GUIDE, RENAME, TAG, UNKNOWN_PLUGIN, apply_tags, parse_close,
    parse_guide, parse_title, renamed,
};
use crate::ids::ToolCallId;
use crate::ids::WorkspaceSlug;
use crate::message::{Block, Role, ToolFailure};
use crate::notify::{
    self, NOTIFY, NotificationData, NotificationOutcome, NotifyAction, RATE_LIMITED, command_parts,
    parse_notify, take_slot_of,
};
use crate::plugin::PluginError;
use crate::plugin::added::PluginGrant;
use crate::plugin::secrets::{SecretReadError, SecretSource};
use crate::request_restart::{self, REQUEST_RESTART, parse_request_restart};
use crate::search_plugins::SEARCH_PLUGINS;
use crate::settings_tool::{self, GET_SETTINGS, SET_SETTINGS};
use crate::show_secret::{
    self, LOCKED, NOT_SET, SHOW_SECRET, SecretRef, UNKNOWN_REFERENCE, parse_show_secret,
};
use crate::store::ChangeSet;
use crate::window_console::WindowConsole;
use crate::window_console_tool::{WINDOW_CONSOLE, parse_window_console, render};
use serde_json::Value;
use std::sync::Arc;

/// The core's tools whose call needs the plugins added to the workspace, read once per batch.
pub(super) const NEEDS_ADDED: &[&str] = &[
    crate::propose::PROPOSE_PLUGIN,
    SEARCH_PLUGINS,
    show_secret::SHOW_SECRET,
    notify::NOTIFY,
];

/// `papote.confirm`'s result in a conversation set to never ask.
pub(super) const NEVER_ASKS_CONFIRMED: &str =
    "Confirmed. (Not asked: this conversation is set to never ask.)";

fn failed(content: impl Into<String>) -> ToolStep {
    ToolStep::Done {
        content: content.into(),
        is_error: true,
    }
}

fn done(content: impl Into<String>) -> ToolStep {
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
            // Unknown outside the dev loop: it was not offered.
            REQUEST_RESTART if self.dev_loop => match parse_request_restart(input) {
                Ok(data) => self.show_notification(run, id, data, request_restart::ASKED),
                Err(e) => failed(e),
            },
            GET_SETTINGS | SET_SETTINGS | LIST_AGENTS | CALL_AGENT | SHOW_SECRET | GUIDE
            | SEARCH_PLUGINS => match &run.conv.workspace {
                None => failed(format!("unknown tool: {name}")),
                Some(ws) => self.workspace_tool(run, ws, id, name, input, added).await,
            },
            CLOSE if run.turn.is_nested() => failed("a called agent cannot close the conversation"),
            TAG => self.tag_tool(run, input),
            RENAME => self.rename_tool(run, input),
            CREATE_WORKSPACE => self.create_workspace_tool(run, input).await,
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
    async fn workspace_tool(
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
            LIST_AGENTS => self.list_agents_tool(run, ws, input).await,
            CALL_AGENT => self.call_agent_tool(run, id, input).await,
            SHOW_SECRET => self.show_secret(run, ws, id, input, added).await,
            GUIDE => self.guide(ws, input).await,
            SEARCH_PLUGINS => self.search_plugins_tool(input, added).await,
            _ => failed(format!("unknown tool: {name}")),
        }
    }

    /// `papote.confirm`: its card, or the go-ahead at once in a conversation set to never ask.
    fn confirm_tool(&self, run: &Run, id: &ToolCallId, input: &Value) -> ToolStep {
        match parse_confirm(input) {
            Ok(_) if !run.choice.approval_mode.asks_important() => done(NEVER_ASKS_CONFIRMED),
            Ok(data) => {
                let text = confirm::fallback(&data);
                let body = CardBody::Confirmation(data);
                let card = self.new_card(&run.turn, Some(id.clone()), body, text);
                ToolStep::Show(Box::new(card))
            }
            Err(e) => failed(e),
        }
    }

    /// `papote.tag`: the conversation's header with its new tags; unchanged tags save nothing.
    fn tag_tool(&self, run: &Run, input: &Value) -> ToolStep {
        match apply_tags(&run.conv.tags, input) {
            Ok((tags, text)) if tags == run.conv.tags => done(text),
            Ok((tags, text)) => {
                let mut conv = run.conv.clone();
                conv.tags = tags;
                conv.updated_at = self.ports.clock.now();
                ToolStep::Header {
                    content: text,
                    conv: Box::new(conv),
                }
            }
            Err(e) => failed(e),
        }
    }

    /// `papote.rename`: the conversation's header with its new title.
    fn rename_tool(&self, run: &Run, input: &Value) -> ToolStep {
        match parse_title(input) {
            Ok(title) => {
                let mut conv = run.conv.clone();
                conv.title = title;
                conv.updated_at = self.ports.clock.now();
                ToolStep::Header {
                    content: renamed(&conv.title),
                    conv: Box::new(conv),
                }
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
            Ok(w) => done(serde_json::to_string_pretty(&w.settings).unwrap_or_default()),
            Err(e) => failed(e.to_string()),
        }
    }

    /// `papote.set_settings`: held on the gate's card, or applied at once in a conversation
    /// set to never ask. A confirmed card runs [`Engine::apply_settings_call`].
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
        if !run.choice.approval_mode.asks_important() {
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

    fn notify(&self, run: &Run, id: &ToolCallId, input: &Value, added: &[PluginGrant]) -> ToolStep {
        let data = match parse_notify(input) {
            Ok(data) => data,
            Err(e) => return failed(e),
        };
        if let Some(NotifyAction::Command { command, .. }) = &data.action {
            if !self.command_offered(command, added, run.conv.workspace.as_ref()) {
                return failed(format!("unknown command: {command}"));
            }
        }
        self.show_notification(run, id, data, notify::SHOWN)
    }

    /// Shows a `notification` card answering the call `id` with `result`, within the rate limit
    /// that `papote.notify` and `papote.request_restart` share; the bell entry follows it
    /// ([`Engine::tell_notified`]).
    fn show_notification(
        &self,
        run: &Run,
        id: &ToolCallId,
        data: NotificationData,
        result: &str,
    ) -> ToolStep {
        let fits = {
            let mut sent = self.notified.lock().unwrap_or_else(|p| p.into_inner());
            take_slot_of(&mut sent, &run.conv.id, self.ports.clock.now())
        };
        if !fits {
            return failed(RATE_LIMITED);
        }
        let text = notify::fallback(&data);
        let mut card = self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Notification(data),
            text,
        );
        card.status = None;
        ToolStep::Shown {
            content: result.into(),
            card: Box::new(card),
        }
    }

    /// Whether `<plugin>.<command>` is a `shell.command` of a plugin added to this workspace
    /// whose `when` holds, as far as the core can judge it (wiki: Core tools and cards,
    /// `papote.notify`): `workspaceHas` and `setting` read from the plugin's view in the
    /// workspace, as the shell reads them. `file` (the open file) is a fact of the shell only,
    /// which judges it again when the button is pressed.
    fn command_offered(
        &self,
        command: &str,
        added: &[PluginGrant],
        workspace: Option<&WorkspaceSlug>,
    ) -> bool {
        let Some((plugin, cmd)) = command_parts(command) else {
            return false;
        };
        if !added.iter().any(|g| g.plugin.as_str() == plugin) {
            return false;
        }
        let found = self.ports.plugins.found();
        let Some(entry) = found
            .get(plugin)
            .and_then(|m| m.contribute.commands.iter().find(|c| c.id == cmd))
        else {
            return false;
        };
        let Some(when) = &entry.when else {
            return true;
        };
        let Some(workspace) = workspace else {
            return false;
        };
        let snapshot = self.ports.plugins.snapshot(workspace);
        let view = snapshot.get(plugin);
        let has = |path: &String| view.is_some_and(|v| v.workspace_has.get(path) == Some(&true));
        let value = |key: &String| {
            view.and_then(|v| v.settings.as_ref())
                .and_then(|s| s.values.get(key))
        };
        when.workspace_paths().iter().all(has)
            && when
                .setting
                .iter()
                .flatten()
                .all(|(key, wanted)| value(key) == Some(wanted))
    }

    async fn show_secret(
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
        match self.ports.plugins.guide(slug, &plugin).await {
            Ok(Some(text)) => done(text),
            Ok(None) => failed(NO_GUIDE),
            Err(PluginError::NotFound { .. }) => failed(UNKNOWN_PLUGIN),
            Err(e) => failed(e.to_string()),
        }
    }

    /// The person pressed a notification's button: the shell ran its link or command, and the
    /// card's outcome becomes `{ pressed: true }`. Pressing again changes nothing. The card
    /// waits for nobody, so the conversation is not held.
    pub(super) async fn press_notification(
        &self,
        mut card: crate::card::Card,
        answer: &CardAnswer,
    ) -> Result<(), EngineError> {
        let has_button = matches!(
            &card.body,
            CardBody::Notification(NotificationData {
                action: Some(_),
                ..
            })
        );
        if !matches!(answer, CardAnswer::Notification {}) {
            return Err(EngineError::Invalid(
                "this answer does not fit a notification card".into(),
            ));
        }
        if !has_button {
            return Err(EngineError::Invalid(
                "this notification has no button".into(),
            ));
        }
        if card.outcome.is_some() {
            return Ok(());
        }
        card.outcome = Some(CardOutcome::Notification(NotificationOutcome {
            pressed: true,
        }));
        self.commit(ChangeSet {
            cards: vec![card.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_card(&card);
        Ok(())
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
