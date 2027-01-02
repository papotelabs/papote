//! An MCP link tool's call (wiki: External MCP servers › Calls and results): through the
//! registry to the outside server, its images kept as attachments of the tool message
//! ([`super::tool_images`]), one Activity entry for the call.
//!
//! No card can come back: the registry's reading drops the server's `_meta`. A failure is the
//! call's error result with the reason, and changes the link's saved status, never the turn's
//! list; it is not repeated.

use super::Engine;
use super::EngineError;
use super::drive::Run;
use super::links::LinkCall;
use super::plugin_call::PluginEnded;
use crate::link::LinkError;
use crate::message::ToolFailure;
use crate::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use crate::plugin::names::GrantOwner;
use serde_json::Value;

impl Engine {
    /// Calls the link tool `call` with `input`. Its text is saved as the server sent it: the
    /// model reads it between the markers of outside data (`crate::history`).
    pub(super) async fn call_link(
        &self,
        run: &Run,
        call: LinkCall,
        input: &Value,
    ) -> Result<PluginEnded, EngineError> {
        // Read now, not at the gate: MCP servers turned off while the call waited on its card
        // sends nothing.
        let Some(registry) = self.live_registry() else {
            return Ok(PluginEnded::failed(format!(
                "unknown tool: {}",
                call.dotted
            )));
        };
        let started = self.ports.clock.now();
        let called = registry.call(&call.link, &call.server_name, input).await;
        let took_ms = self.ports.clock.now().0.saturating_sub(started.0);
        self.log_link_call(run, &call, called.as_ref().err(), took_ms);
        let outcome = match called {
            Ok(outcome) => outcome,
            Err(LinkError::SecretStoreLocked) => {
                let mut ended = PluginEnded::failed(LinkError::SecretStoreLocked.to_string());
                ended.failure = Some(ToolFailure::SecretStoreLocked);
                return Ok(ended);
            }
            Err(e) => return Ok(PluginEnded::failed(format!("{}: {e}", call.dotted))),
        };
        let mut ended = PluginEnded::failed(outcome.content);
        ended.is_error = outcome.is_error;
        let (images, notes) = self.keep_tool_images(&run.conv.id, outcome.images).await?;
        ended.images = images;
        for note in notes {
            super::tool_images::push_line(&mut ended.content, &note);
        }
        Ok(ended)
    }

    /// One Activity entry for the call: the link as owner, the tool, the outcome and the time
    /// it took. Never its arguments or result. Outside a workspace (never offered) nothing.
    fn log_link_call(&self, run: &Run, call: &LinkCall, error: Option<&LinkError>, took_ms: i64) {
        let (Some(ws), Some(owner)) = (&run.conv.workspace, call.link.id.as_plugin_id()) else {
            return;
        };
        let (outcome, reason) = match error {
            None => (ActivityOutcome::Allowed, format!("MCP call, {took_ms} ms")),
            Some(e) => (
                ActivityOutcome::Failed,
                format!("MCP call, {took_ms} ms: {e}"),
            ),
        };
        let mut entry = Activity::one(
            ws.clone(),
            GrantOwner::from(owner),
            ActivityInterface::Mcp,
            call.dotted.clone(),
            outcome,
            0,
            Some(reason),
        );
        // As the agent's other tool calls: the kind and the conversation it was made in.
        entry.kind = Some(crate::plugin::activity_kinds::TOOL_CALL.to_owned());
        entry.conversation = Some(run.conv.id.to_string());
        // The gateway's activity sink takes every entry, not only grant changes; nothing of a
        // secret conversation reaches it ([`Engine::log_activity`]).
        self.log_activity(entry);
    }
}
