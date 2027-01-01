//! The Browser plugin's origin gate (wiki: Browser plugin, decision 3; build piece 4): an
//! agent's `open` of a host that is neither local, allowed nor private holds its tool call on
//! the gate's `confirmation` card, as a manifest-marked tool is held ([`super::gate`]).
//!
//! The plugin host finds the host while the plugin serves the call and puts an
//! [`OriginHold`] on the call's ticket of the [`OriginDesk`]; when the call returns, the engine
//! drops the plugin's result and shows the card, which names the host (`data.host`). The turn
//! waits. **Allow once** lends the host to the conversation until its turn ends,
//! **Always allow** adds it to the
//! plugin's `allowedHosts` in the workspace, marked `(from a card)` so it stays refused when it
//! leads to a private address (a host typed there may), as the person's own save, recording
//! their approval
//! of the value when the manifest marks the setting `sensitive` (decided 2026-11-27: a value
//! nobody approved, such as one a cloned repository's settings file brings, is not honoured),
//! and lends it, so it applies at once; either runs
//! the call again, which now opens the page. **Decline** ends the call with an error result
//! carrying the person's reason.

use super::drive::Run;
use super::{Engine, EngineError};
use crate::card::{Card, CardBody};
use crate::card_text::{code_block, cut};
use crate::confirm::{
    ACTION_MAX, ConfirmDecision, ConfirmSource, ConfirmWhy, ConfirmationData, fallback,
};
use crate::conversation::Conversation;
use crate::ids::ToolCallId;
use crate::plugin::browser::origin::{
    ALLOWED_HOSTS, HostEntry, allowed_entries, carded_entry, host_entry,
};
use crate::plugin::browser::{BROWSER_OPEN, OriginDesk, OriginHold};
use crate::plugin::names::PluginId;
use crate::plugin::settings::SettingType;
use crate::plugin::settings::service::SettingsService;
use serde_json::{Value, json};
use std::sync::Arc;

/// Most characters of the held call shown on the card.
const CALL_MAX: usize = 2_000;

impl Engine {
    /// The desk where the plugin host holds an agent's `open` for the person: hand it to the
    /// host's browser link, so the host and the engine share it.
    pub fn origin_desk(&self) -> Arc<OriginDesk> {
        self.origins.clone()
    }

    /// Shares `desk` with the plugin host (the server makes one and gives it to both).
    pub fn with_origin_desk(mut self, desk: Arc<OriginDesk>) -> Self {
        self.origins = desk;
        self
    }

    /// Saves **Always allow**'s hosts through `settings`, the service behind the person's
    /// `plugin.settings.set`: the value is checked against the schema and, for a `sensitive`
    /// `allowedHosts`, its approval recorded before it is written.
    pub fn with_settings(mut self, settings: SettingsService) -> Self {
        self.settings = Some(settings);
        self
    }

    /// The gate's card holding a call of `plugin`'s `tool` whose `open` of `hold.host` waits
    /// for the person.
    pub(super) fn origin_card(
        &self,
        run: &Run,
        id: &ToolCallId,
        plugin: &PluginId,
        tool: &str,
        hold: OriginHold,
    ) -> Card {
        let action = cut(&format!("Open {}", hold.host), ACTION_MAX);
        let call = json!({ "url": hold.url }).to_string();
        let details = code_block(&format!("{BROWSER_OPEN} {call}"), "", CALL_MAX);
        let why = ConfirmWhy::OutsideWorkspace;
        let data = ConfirmationData {
            tool: Some(format!("{plugin}.{tool}")),
            host: Some(hold.host),
            ..ConfirmationData::of(ConfirmSource::Gate, action, details, why)
        };
        let text = fallback(&data);
        self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(data),
            text,
        )
    }

    /// What an answer to a `confirmation` card does beyond resuming the turn: on a card naming
    /// a host, **Allow once** lends it to the conversation and **Always allow** writes it into
    /// the plugin's `allowedHosts` first. **Always allow** on a card naming none is refused.
    pub(super) async fn answer_origin(
        &self,
        conv: &Conversation,
        data: &ConfirmationData,
        decision: ConfirmDecision,
    ) -> Result<(), EngineError> {
        if data.first_use {
            if decision == ConfirmDecision::AlwaysAllowed {
                self.always_allow_tool(conv, data).await?;
            }
            return Ok(());
        }
        let Some(host) = &data.host else {
            if decision == ConfirmDecision::AlwaysAllowed {
                return Err(EngineError::Invalid(
                    "this card offers no Always allow".into(),
                ));
            }
            return Ok(());
        };
        match decision {
            ConfirmDecision::Declined => return Ok(()),
            ConfirmDecision::Confirmed => {}
            ConfirmDecision::AlwaysAllowed => self.always_allow_host(conv, data, host).await?,
        }
        self.origins.lend(&conv.id, host);
        Ok(())
    }

    /// **Always allow** on a first-use card: records the card's plugin tool in the plugin's
    /// grant in the conversation's workspace, or an MCP link's tool among the link's allowed
    /// tools there, so it runs without asking there from now on.
    async fn always_allow_tool(
        &self,
        conv: &Conversation,
        data: &ConfirmationData,
    ) -> Result<(), EngineError> {
        let (plugin, tool) = data
            .tool
            .as_deref()
            .and_then(|t| t.split_once('.'))
            .ok_or_else(|| EngineError::Invalid("this card names no plugin tool".into()))?;
        let ws = conv.workspace.as_ref().ok_or_else(|| {
            EngineError::Conflict("this conversation has no workspace to allow a tool in".into())
        })?;
        if self.always_allow_link_tool(ws, plugin, tool).await? {
            return Ok(());
        }
        self.gateway
            .allow_tool(ws, plugin, tool)
            .await
            .map_err(|e| EngineError::Conflict(format!("could not allow {plugin}.{tool}: {e}")))
    }

    /// Adds `host` to the `allowedHosts` setting of the card's plugin in the conversation's
    /// workspace, kept as the schema says: a list, or one comma-separated string.
    async fn always_allow_host(
        &self,
        conv: &Conversation,
        data: &ConfirmationData,
        host: &str,
    ) -> Result<(), EngineError> {
        let plugin = data
            .tool
            .as_deref()
            .and_then(|t| t.split_once('.'))
            .map(|(plugin, _)| plugin)
            .ok_or_else(|| EngineError::Invalid("this card names no plugin".into()))?;
        let ws = conv.workspace.as_ref().ok_or_else(|| {
            EngineError::Conflict("this conversation has no workspace to allow a host in".into())
        })?;
        let page = self
            .ports
            .plugins
            .settings(ws, plugin)
            .map_err(|e| EngineError::Conflict(e.to_string()))?;
        let mut entries = allowed_entries(page.settings.values.get(ALLOWED_HOSTS));
        // Marked as the card's, so it stays judged by its addresses (origin rules, CARD_MARK).
        // A row already naming the host, typed or from a card, is kept as it is.
        let wanted = host_entry(host);
        let wanted = wanted.as_ref().and_then(HostEntry::host);
        let named = |e: &String| {
            wanted.is_some() && host_entry(e).as_ref().and_then(HostEntry::host) == wanted
        };
        if !entries.iter().any(named) {
            entries.push(carded_entry(host));
        }
        let schema = page.schema.get(ALLOWED_HOSTS);
        let as_list = schema.is_none_or(|s| s.kind == SettingType::Array);
        let sensitive = schema.is_some_and(|s| s.sensitive);
        let value = if as_list {
            Value::from(entries)
        } else {
            Value::from(entries.join(", "))
        };
        let written = match &self.settings {
            Some(settings) => settings.set(ws, plugin, ALLOWED_HOSTS, Some(value)).await,
            None if sensitive => {
                return Err(EngineError::Conflict(format!(
                    "could not add {host} to {ALLOWED_HOSTS}: Papote has no store for the \
                     approval this setting needs"
                )));
            }
            None => {
                self.ports
                    .plugins
                    .write_setting(ws, plugin, ALLOWED_HOSTS, Some(value))
                    .await
            }
        };
        written.map_err(|e| {
            EngineError::Conflict(format!("could not add {host} to {ALLOWED_HOSTS}: {e}"))
        })?;
        Ok(())
    }
}
